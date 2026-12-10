use crate::{
    bundled_uv, cuda_support, enforce_supported_precision, ensure_directories, environment_info,
    find_python, installed_model_checkpoint, json_path, load_json, path_is_within, portable_paths,
    read_tts_config, save_json, uv_command, ManagedProcess, PortablePaths, RuntimeState, TtsConfig,
    TtsStatus, CREATE_NO_WINDOW, SERVER_START_TIMEOUT,
};
use reqwest::blocking::Client;
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};
use tauri::State;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

pub fn server_base_url(config: &TtsConfig) -> String {
    let raw = config.server_url.trim().trim_end_matches('/');
    if let Ok(mut url) = reqwest::Url::parse(raw) {
        if url.port().is_none() {
            let _ = url.set_port(Some(config.port));
        }
        return url.as_str().trim_end_matches('/').to_string();
    }
    format!("{raw}:{}", config.port)
}

pub fn health(config: &TtsConfig) -> (bool, bool) {
    let url = format!("{}/health", server_base_url(config));
    let client = Client::builder()
        .timeout(Duration::from_millis(700))
        .build()
        .unwrap_or_else(|_| Client::new());
    let Ok(response) = client.get(url).send() else {
        return (false, false);
    };
    if !response.status().is_success() {
        return (false, false);
    }
    let payload: Value = response.json().unwrap_or_default();
    let loaded = payload
        .get("runtime")
        .and_then(|runtime| runtime.get("loaded"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    (true, loaded)
}

fn process_command_line(pid: u32) -> String {
    let script = format!(
        "$p = Get-CimInstance Win32_Process -Filter 'ProcessId = {pid}'; if ($p) {{ $p.CommandLine }}"
    );
    let mut command = Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);
    command
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_default()
}

pub fn process_exists(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
        const STILL_ACTIVE: u32 = 259;
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            fn GetExitCodeProcess(process: isize, code: *mut u32) -> i32;
            fn CloseHandle(handle: isize) -> i32;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle == 0 {
                return false;
            }
            let mut code = 0_u32;
            let ok = GetExitCodeProcess(handle, &mut code);
            CloseHandle(handle);
            ok != 0 && code == STILL_ACTIVE
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = pid;
        false
    }
}

fn managed_marker(paths: &PortablePaths) -> PathBuf {
    PathBuf::from(&paths.data).join("managed-server.json")
}

fn is_expected_server(pid: u32, config: &TtsConfig) -> bool {
    let command_line = process_command_line(pid).to_ascii_lowercase();
    command_line.contains("irodori_openai_tts")
        && (command_line.contains(&config.server_root.to_ascii_lowercase())
            || command_line.contains("irodori-tts"))
}

fn status_for(runtime: &RuntimeState, paths: &PortablePaths, config: &TtsConfig) -> TtsStatus {
    let (healthy, model_loaded) = health(config);
    let mut owned_pid = None;
    let mut clear_marker = false;
    let mut startup_timed_out = false;
    if let Ok(mut guard) = runtime.process.lock() {
        let mut clear_owned_process = false;
        if let Some(process) = guard.as_mut() {
            match process.child.try_wait() {
                Ok(Some(_)) | Err(_) => {
                    clear_owned_process = true;
                    clear_marker = true;
                }
                Ok(None) => {
                    let timed_out = !healthy
                        && process
                            .started_at
                            .elapsed()
                            .map(|elapsed| elapsed >= SERVER_START_TIMEOUT)
                            .unwrap_or(false);
                    if timed_out {
                        kill_process_tree(&mut process.child);
                        clear_owned_process = true;
                        clear_marker = true;
                        startup_timed_out = true;
                    } else {
                        owned_pid = Some(process.pid);
                    }
                }
            }
        }
        if clear_owned_process {
            *guard = None;
        }
    }
    if owned_pid.is_none() && !startup_timed_out {
        if let Ok(Some(marker)) = load_json::<Value>(&managed_marker(paths)) {
            let pid = marker
                .get("pid")
                .and_then(Value::as_u64)
                .unwrap_or_default() as u32;
            let already_verified = runtime
                .verified_pid
                .lock()
                .map(|verified| *verified == Some(pid))
                .unwrap_or(false);
            if pid > 0 && process_exists(pid) && (already_verified || is_expected_server(pid, config))
            {
                owned_pid = Some(pid);
                if let Ok(mut verified) = runtime.verified_pid.lock() {
                    *verified = Some(pid);
                }
            } else {
                clear_marker = true;
                if let Ok(mut verified) = runtime.verified_pid.lock() {
                    *verified = None;
                }
            }
        }
    }
    if clear_marker {
        let _ = fs::remove_file(managed_marker(paths));
    }
    let running = owned_pid.is_some() || healthy;
    let watermark_disabled = watermark_warning(paths);
    TtsStatus {
        healthy,
        running,
        owned_by_studio: owned_pid.is_some(),
        pid: owned_pid,
        port: config.port,
        model_loaded,
        message: if healthy && model_loaded {
            if watermark_disabled {
                "利用可能。ただし音声識別用のウォーターマークが無効です。Windowsの開発者モードを確認してください。".to_string()
            } else {
                "利用可能".to_string()
            }
        } else if healthy {
            "利用可能（音声モデルは最初の生成時に読み込みます）".to_string()
        } else if startup_timed_out {
            "サーバーの起動に時間がかかっています。ログを確認してもう一度お試しください".to_string()
        } else if running {
            "起動中です。しばらくお待ちください".to_string()
        } else {
            "停止中。上部の「サーバーを起動」から起動できます".to_string()
        },
    }
}

fn log_file(paths: &PortablePaths) -> Result<File, String> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(PathBuf::from(&paths.logs).join("irodori-server.log"))
        .map_err(|error| error.to_string())
}

pub fn server_log_tail_lines(paths: &PortablePaths, max_lines: usize) -> String {
    let path = PathBuf::from(&paths.logs).join("irodori-server.log");
    let Ok(contents) = fs::read_to_string(path) else {
        return String::new();
    };
    let mut lines = contents.lines().rev().take(max_lines).collect::<Vec<_>>();
    lines.reverse();
    lines.join("\n")
}

pub fn server_log_tail(paths: &PortablePaths) -> String {
    server_log_tail_lines(paths, 12)
}

pub fn build_diagnostic_report(paths: &PortablePaths, status: Option<&TtsStatus>) -> String {
    let root = PathBuf::from(&paths.root);
    let env = environment_info(&root);
    let mut out = Vec::new();
    out.push("[アプリ情報]".to_string());
    out.push(format!("Version: IrodoriStudio V5 v{}", env!("CARGO_PKG_VERSION")));
    out.push(format!("OS: {} ({})", env.windows, env.architecture));
    out.push(format!("Root: {}", paths.root));
    out.push(String::new());

    out.push("[PC環境]".to_string());
    out.push(format!("CPU: {}", env.cpu));
    out.push(format!("GPU: {}", env.gpu));
    out.push(format!(
        "CUDA: {} / bf16: {}",
        if env.cuda_available { "利用可能" } else { "利用不可" },
        if env.bf16_supported { "対応" } else { "非対応" }
    ));
    out.push(format!(
        "空き容量: {} / 書き込み: {}",
        env.free_space_gb
            .map(|gb| format!("{gb:.1} GB"))
            .unwrap_or_else(|| "不明".to_string()),
        if env.writable { "可能" } else { "不可" }
    ));
    out.push(String::new());

    out.push("[導入状況]".to_string());
    for item in &env.components {
        out.push(format!(
            "- {} ({}): {} / {}",
            item.label,
            item.id,
            if item.installed { "導入済み" } else { "未準備" },
            item.detail
        ));
    }
    out.push(String::new());

    out.push("[モデル・推論設定]".to_string());
    match read_tts_config(paths) {
        Ok(config) => {
            out.push(format!("Server: {}:{}", config.server_url, config.port));
            out.push(format!(
                "Model: {} (rev: {})",
                config.model, config.model_revision
            ));
            out.push(format!(
                "ModelDevice/Precision: {} / {}",
                config.model_device, config.model_precision
            ));
            out.push(format!(
                "CodecDevice/Precision: {} / {}",
                config.codec_device, config.codec_precision
            ));
            out.push(format!(
                "Steps: {} / AutoStart: {} / StopOnExit: {}",
                config.num_steps, config.auto_start, config.stop_on_exit
            ));
        }
        Err(error) => {
            out.push(format!("設定読込エラー: {error}"));
        }
    }
    out.push(String::new());

    if let Some(st) = status {
        out.push("[サーバー状態]".to_string());
        out.push(format!(
            "Healthy: {} / Running: {} / Owned: {} / ModelLoaded: {}",
            st.healthy, st.running, st.owned_by_studio, st.model_loaded
        ));
        out.push(format!(
            "PID: {} / Port: {}",
            st.pid
                .map(|p| p.to_string())
                .unwrap_or_else(|| "なし".to_string()),
            st.port
        ));
        out.push(format!("Message: {}", st.message));
        out.push(String::new());
    }

    out.push("[サーバーログ（末尾120行）]".to_string());
    let log = server_log_tail_lines(paths, 120);
    if log.is_empty() {
        out.push("(サーバーログはまだありません)".to_string());
    } else {
        out.push(log);
    }

    out.join("\n")
}

pub fn server_diagnostic(paths: &PortablePaths, config: &TtsConfig) -> String {
    let mut detail = format!(
        "接続先: {}/v1/audio/speech\nモデル: {}\nモデルrevision: {}\nモデルの機器: {}\nモデルの精度: {}\n音声データの機器: {}\n音声データの精度: {}",
        server_base_url(config),
        config.model,
        config.model_revision,
        config.model_device,
        config.model_precision,
        config.codec_device,
        config.codec_precision,
    );
    let log = server_log_tail(paths);
    if !log.is_empty() {
        detail.push_str("\n\nサーバーログ（末尾12行）:\n");
        detail.push_str(&log);
    }
    detail
}

fn watermark_warning(paths: &PortablePaths) -> bool {
    let log = server_log_tail(paths).to_ascii_lowercase();
    log.contains("winerror 1314") || log.contains("will not be watermarked")
}

fn build_server_command(
    root: &Path,
    paths: &PortablePaths,
    config: &TtsConfig,
) -> Result<(Command, String, Vec<String>), String> {
    let server_root = PathBuf::from(&config.server_root);
    let irodori_root = PathBuf::from(&config.irodori_root);
    let configured = PathBuf::from(&config.python_path);
    let portable_env = root.join("runtime").join("env");
    let python = if configured.is_file() && !path_is_within(&configured, &portable_env) {
        configured
    } else {
        find_python(root, &server_root, &irodori_root)
    };
    let mut command;
    let executable;
    let args: Vec<String>;
    if python.is_file() {
        executable = python.to_string_lossy().into_owned();
        args = vec![
            "-m".to_string(),
            "irodori_openai_tts".to_string(),
            "--host".to_string(),
            "127.0.0.1".to_string(),
            "--port".to_string(),
            config.port.to_string(),
        ];
        command = Command::new(&python);
        command.args(&args);
    } else {
        let Some(uv) = bundled_uv(root) else {
            return Err(
                "アプリ内のPythonまたは実行環境が見つかりません。設定画面の「環境確認」から準備してください。"
                    .to_string(),
            );
        };
        executable = uv.to_string_lossy().into_owned();
        args = vec![
            "run".to_string(),
            "--no-sync".to_string(),
            "--project".to_string(),
            config.server_root.clone(),
            "python".to_string(),
            "-m".to_string(),
            "irodori_openai_tts".to_string(),
            "--host".to_string(),
            "127.0.0.1".to_string(),
            "--port".to_string(),
            config.port.to_string(),
        ];
        command = uv_command(root, &uv);
        command.args(&args);
    }
    command.current_dir(&server_root);
    command.env_remove("PYTHONPATH");
    command.env("PYTHONNOUSERSITE", "1");
    let mut python_path = Vec::new();
    for source_root in [&server_root, &irodori_root] {
        for source in [source_root.join("src"), source_root.clone()] {
            let contains_python_package =
                source.join("irodori_openai_tts").is_dir() || source.join("irodori_tts").is_dir();
            if source.is_dir() && contains_python_package {
                python_path.push(source.to_string_lossy().into_owned());
            }
        }
    }
    if !python_path.is_empty() {
        if path_is_within(&python, &root.join("runtime")) {
            for site_packages in [
                root.join("runtime")
                    .join("env")
                    .join("Lib")
                    .join("site-packages"),
                server_root.join(".venv").join("Lib").join("site-packages"),
                irodori_root.join(".venv").join("Lib").join("site-packages"),
            ] {
                if site_packages.is_dir() {
                    python_path.push(site_packages.to_string_lossy().into_owned());
                }
            }
        }
        command.env("PYTHONPATH", python_path.join(";"));
    }
    command.env("IRODORI_HOST", "127.0.0.1");
    command.env("IRODORI_PORT", config.port.to_string());
    if let Some(checkpoint) = installed_model_checkpoint(root, &config.model) {
        command.env("IRODORI_CHECKPOINT", checkpoint);
        command.env_remove("IRODORI_HF_CHECKPOINT");
    } else {
        command.env_remove("IRODORI_CHECKPOINT");
        command.env("IRODORI_HF_CHECKPOINT", &config.model);
    }
    command.env("IRODORI_VOICES_DIR", &paths.voices);
    command.env("IRODORI_ALLOW_NO_REF_VOICE", "true");
    command.env("IRODORI_MODEL_DEVICE", &config.model_device);
    command.env("IRODORI_CODEC_DEVICE", &config.codec_device);
    command.env("IRODORI_MODEL_PRECISION", &config.model_precision);
    command.env("IRODORI_CODEC_PRECISION", &config.codec_precision);
    command.env("IRODORI_DEFAULT_NUM_STEPS", config.num_steps.to_string());
    command.env("IRODORI_DEFAULT_T_SCHEDULE_MODE", &config.schedule);
    command.env("IRODORI_DEFAULT_SWAY_COEFF", config.sway_coefficient.to_string());
    command.env("IRODORI_DEFAULT_CFG_SCALE_TEXT", config.cfg_scale_text.to_string());
    command.env("IRODORI_DEFAULT_CFG_SCALE_SPEAKER", config.cfg_scale_speaker.to_string());
    command.env("IRODORI_DEFAULT_CFG_SCALE_VOICE", config.cfg_scale_voice.to_string());
    command.env("IRODORI_DEFAULT_CFG_SCALE_STYLE", config.cfg_scale_style.to_string());
    command.env("IRODORI_DEFAULT_CFG_SCALE_TAG", config.cfg_scale_tag.to_string());
    command.env("IRODORI_MODEL_LOAD_TIMEOUT", "900");
    let hf_home = root.join("models").join("hf-cache");
    command.env("HF_HOME", &hf_home);
    command.env("HF_HUB_CACHE", hf_home.join("hub"));
    command.env("TORCH_HOME", root.join("models").join("torch-cache"));
    if !config.api_key.is_empty() {
        command.env("IRODORI_API_KEY", &config.api_key);
    }
    let log = log_file(paths)?;
    let err = log.try_clone().map_err(|error| error.to_string())?;
    command.stdout(Stdio::from(log));
    command.stderr(Stdio::from(err));
    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);
    Ok((command, executable, args))
}

pub fn kill_process_tree(child: &mut Child) {
    #[cfg(target_os = "windows")]
    {
        let mut taskkill = Command::new("taskkill");
        taskkill.args(["/PID", &child.id().to_string(), "/T", "/F"]);
        taskkill.creation_flags(CREATE_NO_WINDOW);
        let _ = taskkill.output();
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn stop_process(
    runtime: &RuntimeState,
    paths: &PortablePaths,
    config: &TtsConfig,
) -> Result<(), String> {
    if let Ok(mut guard) = runtime.process.lock() {
        if let Some(mut process) = guard.take() {
            kill_process_tree(&mut process.child);
            let _ = fs::remove_file(managed_marker(paths));
            return Ok(());
        }
    }
    if let Some(marker) = load_json::<Value>(&managed_marker(paths))? {
        let pid = marker
            .get("pid")
            .and_then(Value::as_u64)
            .unwrap_or_default() as u32;
        if pid > 0 && process_exists(pid) && is_expected_server(pid, config) {
            let mut taskkill = Command::new("taskkill");
            taskkill.args(["/PID", &pid.to_string(), "/T", "/F"]);
            #[cfg(target_os = "windows")]
            taskkill.creation_flags(CREATE_NO_WINDOW);
            let _ = taskkill.output();
        }
        let _ = fs::remove_file(managed_marker(paths));
    }
    Ok(())
}

#[tauri::command]
pub fn get_tts_status(runtime: State<'_, RuntimeState>) -> Result<TtsStatus, String> {
    let paths = portable_paths()?;
    let config = read_tts_config(&paths)?;
    Ok(status_for(&runtime, &paths, &config))
}

#[tauri::command]
pub fn start_tts(runtime: State<'_, RuntimeState>) -> Result<TtsStatus, String> {
    let paths = ensure_directories()?;
    let config = read_tts_config(&paths)?;
    let current = status_for(&runtime, &paths, &config);
    if current.running {
        return Ok(current);
    }
    let root = PathBuf::from(&paths.root);
    let missing = environment_info(&root)
        .components
        .iter()
        .filter(|component| {
            component.required
                && !component.installed
                && matches!(
                    component.id.as_str(),
                    "runtime" | "python" | "sources" | "dependencies"
                )
        })
        .map(|component| component.label.clone())
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(format!(
            "サーバーを起動するために、次の項目を準備してください: {}。設定画面の「環境確認」から準備できます。",
            missing.join("、")
        ));
    }
    let mut config = config;
    if enforce_supported_precision(&mut config, cuda_support(&root).supports_bf16()) {
        save_json(&json_path(&paths, "settings.json"), &config)?;
    }
    let (mut command, executable, args) = build_server_command(&root, &paths, &config)?;
    let child = command
        .spawn()
        .map_err(|error| format!("Irodori-TTS Serverを起動できない: {error}"))?;
    let pid = child.id();
    if let Ok(mut guard) = runtime.process.lock() {
        *guard = Some(ManagedProcess {
            child,
            pid,
            started_at: SystemTime::now(),
        });
    }
    save_json(
        &managed_marker(&paths),
        &json!({ "pid": pid, "port": config.port, "executable": executable, "args": args }),
    )?;
    std::thread::sleep(Duration::from_millis(250));
    let status = status_for(&runtime, &paths, &config);
    if !status.running && !status.healthy {
        let detail = server_log_tail(&paths);
        let _ = fs::remove_file(managed_marker(&paths));
        return Err(if detail.is_empty() {
            "Irodori-TTS Serverが起動直後に終了しました。設定画面の環境確認とログを確認してください。"
                .to_string()
        } else {
            format!("Irodori-TTS Serverが起動直後に終了しました。\n\nログ:\n{detail}")
        });
    }
    Ok(status)
}

#[tauri::command]
pub fn stop_tts(runtime: State<'_, RuntimeState>) -> Result<TtsStatus, String> {
    let paths = ensure_directories()?;
    let config = read_tts_config(&paths)?;
    stop_process(&runtime, &paths, &config)?;
    Ok(status_for(&runtime, &paths, &config))
}

#[tauri::command]
pub fn restart_tts(runtime: State<'_, RuntimeState>) -> Result<TtsStatus, String> {
    let paths = ensure_directories()?;
    let config = read_tts_config(&paths)?;
    stop_process(&runtime, &paths, &config)?;
    drop(config);
    start_tts(runtime)
}

#[tauri::command]
pub fn get_diagnostic_report(runtime: State<'_, RuntimeState>) -> Result<String, String> {
    let paths = portable_paths()?;
    let status = read_tts_config(&paths)
        .ok()
        .map(|config| status_for(&runtime, &paths, &config));
    Ok(build_diagnostic_report(&paths, status.as_ref()))
}
