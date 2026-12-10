use crate::audio::{wav_duration, wav_peaks, wav_peaks_from_path, DEFAULT_WAVE_BARS};
use crate::server::{health, server_base_url, server_diagnostic};
use crate::voices::load_voices;
use crate::{
    ensure_directories, iso_now, load_json, path_is_within, portable_paths, read_tts_config,
    save_json, Generation, PortablePaths, BASE64, CREATE_NO_WINDOW,
};
use base64::Engine;
use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use uuid::Uuid;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateSpeechInput {
    pub text: String,
    pub voice_id: Option<String>,
    pub style_caption: String,
    pub preset: String,
    pub seed_override: Option<i64>,
    pub num_steps_override: Option<u32>,
    pub cfg_scale_text: Option<f32>,
    pub cfg_scale_speaker: Option<f32>,
    pub cfg_scale_voice: Option<f32>,
    pub cfg_scale_style: Option<f32>,
    pub cfg_scale_tag: Option<f32>,
    pub continuation_wav: Option<String>,
    pub original_text: Option<String>,
}

pub fn resolve_generation_audio_path(
    value: &str,
    paths: &PortablePaths,
    is_favorite: bool,
) -> Option<PathBuf> {
    let root = PathBuf::from(&paths.root);
    let data = PathBuf::from(&paths.data);
    let temp = PathBuf::from(&paths.temp);
    let favorites = PathBuf::from(&paths.favorites);
    let raw = PathBuf::from(value);
    let mut candidates = Vec::new();
    if raw.is_absolute() {
        candidates.push(raw.clone());
    } else {
        candidates.push(root.join(&raw));
        candidates.push(temp.join(&raw));
        candidates.push(favorites.join(&raw));
    }
    if let Some(file_name) = raw.file_name() {
        if is_favorite {
            candidates.push(favorites.join(file_name));
            candidates.push(temp.join(file_name));
        } else {
            candidates.push(temp.join(file_name));
            candidates.push(favorites.join(file_name));
        }
    }
    candidates
        .into_iter()
        .find(|candidate| candidate.is_file() && path_is_within(candidate, &data))
}

pub fn load_generations(paths: &PortablePaths) -> Result<Vec<Generation>, String> {
    let history_path = PathBuf::from(&paths.history).join("generations.json");
    let mut generations: Vec<Generation> = load_json(&history_path)?.unwrap_or_default();
    let mut changed = false;
    for generation in &mut generations {
        if let Some(path) =
            resolve_generation_audio_path(&generation.audio_path, paths, generation.is_favorite)
        {
            let path_text = path.to_string_lossy().into_owned();
            if generation.audio_path != path_text {
                generation.audio_path = path_text;
                changed = true;
            }
            if generation.peaks.is_empty() {
                generation.peaks = wav_peaks_from_path(&path, DEFAULT_WAVE_BARS);
                if !generation.peaks.is_empty() {
                    changed = true;
                }
            }
        }
    }
    if changed {
        let _ = save_json(&history_path, &generations);
    }
    Ok(generations)
}

pub fn save_generations(paths: &PortablePaths, generations: &[Generation]) -> Result<(), String> {
    save_json(
        &PathBuf::from(&paths.history).join("generations.json"),
        &generations,
    )
}

pub fn steps_for_preset(configured: u32, preset: &str) -> u32 {
    match preset {
        "quality" => (configured.saturating_mul(3) / 2).clamp(configured, 100.max(configured)),
        _ => configured,
    }
}

#[tauri::command(rename_all = "camelCase")]
pub async fn generate_speech(request: GenerateSpeechInput) -> Result<Generation, String> {
    tauri::async_runtime::spawn_blocking(move || generate_speech_sync(request))
        .await
        .map_err(|error| format!("音声生成処理が中断されました: {error}"))?
}

fn generate_speech_sync(req: GenerateSpeechInput) -> Result<Generation, String> {
    let input = req.text.trim();
    if input.is_empty() {
        return Err("音声に変換する文章を入力してください。".to_string());
    }
    if input.chars().count() > 4096 {
        return Err("1回に入力できる文章は4096文字までです。".to_string());
    }
    let paths = ensure_directories()?;
    let config = read_tts_config(&paths)?;
    let (healthy, _) = health(&config);
    if !healthy {
        return Err(format!(
            "音声生成サーバーに接続できません。上部の「サーバーを起動」から状態を確認してください。\n\n{}",
            server_diagnostic(&paths, &config)
        ));
    }
    let voices = load_voices(&paths)?;
    let selected = req
        .voice_id
        .as_deref()
        .and_then(|id| voices.iter().find(|voice| voice.id == id));
    let has_references = selected
        .map(|voice| !voice.references.is_empty())
        .unwrap_or(false);
    let effective_voice = if has_references {
        selected
            .map(|voice| voice.id.clone())
            .unwrap_or_else(|| config.default_voice.clone())
    } else {
        "none".to_string()
    };
    let voice_name = selected
        .map(|voice| voice.name.clone())
        .unwrap_or_else(|| "VoiceDesign（参照なし）".to_string());
    let voice_caption = if has_references {
        String::new()
    } else {
        selected
            .map(|voice| voice.voice_caption.trim().to_string())
            .unwrap_or_default()
    };
    let style_caption = req.style_caption.trim().to_string();

    let steps = req
        .num_steps_override
        .unwrap_or_else(|| steps_for_preset(config.num_steps, &req.preset));
    let requested_seed = req.seed_override.or(config.seed);

    let mut irodori = Map::new();
    irodori.insert("no_ref".to_string(), json!(!has_references));
    // v5では参照音声と voice_caption は排他。参照音声がない場合のみ voice_caption を送る。
    if !voice_caption.is_empty() {
        irodori.insert("voice_caption".to_string(), json!(voice_caption));
    }
    if !style_caption.is_empty() {
        irodori.insert("style_caption".to_string(), json!(style_caption));
    }

    let mut continued_from: Option<String> = None;
    if let (Some(cont_path), Some(orig_text)) = (
        req.continuation_wav
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        req.original_text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    ) {
        let resolved_cont = PathBuf::from(cont_path);
        if resolved_cont.is_file() && path_is_within(&resolved_cont, Path::new(&paths.data)) {
            irodori.insert(
                "continuation_wav".to_string(),
                json!(resolved_cont.to_string_lossy().into_owned()),
            );
            irodori.insert("original_text".to_string(), json!(orig_text));
            continued_from = Some(resolved_cont.to_string_lossy().into_owned());
        }
    }

    irodori.insert("num_steps".to_string(), json!(steps));
    irodori.insert(
        "cfg_scale_text".to_string(),
        json!(req.cfg_scale_text.unwrap_or(config.cfg_scale_text)),
    );
    irodori.insert(
        "cfg_scale_speaker".to_string(),
        json!(req.cfg_scale_speaker.unwrap_or(config.cfg_scale_speaker)),
    );
    irodori.insert(
        "cfg_scale_voice".to_string(),
        json!(req.cfg_scale_voice.unwrap_or(config.cfg_scale_voice)),
    );
    irodori.insert(
        "cfg_scale_style".to_string(),
        json!(req.cfg_scale_style.unwrap_or(config.cfg_scale_style)),
    );
    irodori.insert(
        "cfg_scale_tag".to_string(),
        json!(req.cfg_scale_tag.unwrap_or(config.cfg_scale_tag)),
    );
    if let Some(seed) = requested_seed {
        irodori.insert("seed".to_string(), json!(seed));
    }
    irodori.insert("t_schedule_mode".to_string(), json!(config.schedule));
    irodori.insert("sway_coeff".to_string(), json!(config.sway_coefficient));
    irodori.insert("chunking_enabled".to_string(), json!(false));

    let payload = json!({
        "model": "irodori-tts",
        "input": input,
        "voice": effective_voice,
        "response_format": "wav",
        "speed": config.speed,
        "irodori": Value::Object(irodori),
    });

    let client = Client::builder()
        .timeout(Duration::from_secs(900))
        .build()
        .map_err(|error| error.to_string())?;
    let mut request = client
        .post(format!("{}/v1/audio/speech", server_base_url(&config)))
        .json(&payload);
    if !config.api_key.is_empty() {
        request = request.bearer_auth(&config.api_key);
    }
    let response = request.send().map_err(|error| {
        format!(
            "Serverへ接続できない: {error}\n\n{}",
            server_diagnostic(&paths, &config)
        )
    })?;
    let status = response.status();
    let header_seed = response
        .headers()
        .get("x-irodori-seed")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<i64>().ok());
    let bytes = response
        .bytes()
        .map_err(|error| error.to_string())?
        .to_vec();
    if !status.is_success() {
        let server_message = String::from_utf8_lossy(&bytes);
        return Err(format!(
            "{}\n\n{}",
            if server_message.trim().is_empty() {
                "サーバーが音声生成に失敗しました。"
            } else {
                server_message.trim()
            },
            server_diagnostic(&paths, &config)
        ));
    }

    let id = Uuid::new_v4().to_string();
    let path = PathBuf::from(&paths.temp).join(format!("{id}.wav"));
    let temp = path.with_extension("wav.tmp");
    fs::write(&temp, &bytes).map_err(|error| error.to_string())?;
    fs::rename(&temp, &path).map_err(|error| error.to_string())?;

    let peaks = wav_peaks(&bytes, DEFAULT_WAVE_BARS);
    let duration_seconds = wav_duration(&bytes);
    let generation = Generation {
        id,
        audio_path: path.to_string_lossy().into_owned(),
        peaks,
        text: input.to_string(),
        voice_id: req.voice_id,
        voice_name,
        voice_caption,
        style_caption,
        seed: header_seed.or(requested_seed),
        preset: req.preset,
        model: config.model,
        model_revision: config.model_revision,
        created_at: iso_now(),
        is_favorite: false,
        exists: true,
        duration_seconds,
        continued_from,
    };

    let mut history = load_generations(&paths)?;
    history.push(generation.clone());
    save_generations(&paths, &history)?;
    Ok(generation)
}

#[tauri::command]
pub fn list_generations() -> Result<Vec<Generation>, String> {
    let paths = portable_paths()?;
    let mut items: Vec<Generation> = load_generations(&paths)?
        .into_iter()
        .filter_map(|mut item| {
            let exists = Path::new(&item.audio_path).is_file();
            if !exists {
                return None;
            }
            item.exists = true;
            Some(item)
        })
        .collect();
    items.reverse();
    items.truncate(100);
    Ok(items)
}

#[tauri::command(rename_all = "camelCase")]
pub fn favorite_generation(generation_id: String) -> Result<Generation, String> {
    let paths = ensure_directories()?;
    let mut history = load_generations(&paths)?;
    let Some(index) = history
        .iter()
        .position(|generation| generation.id == generation_id)
    else {
        return Err("生成履歴が見つかりません。".to_string());
    };
    let source = PathBuf::from(&history[index].audio_path);
    if !source.is_file() {
        return Err("一時音声がすでに削除されています。もう一度生成してください。".to_string());
    }
    let target = PathBuf::from(&paths.favorites).join(format!("{}.wav", generation_id));
    fs::copy(&source, &target).map_err(|error| error.to_string())?;
    history[index].audio_path = target.to_string_lossy().into_owned();
    history[index].is_favorite = true;
    history[index].exists = true;
    let saved = history[index].clone();
    save_generations(&paths, &history)?;
    Ok(saved)
}

#[tauri::command(rename_all = "camelCase")]
pub fn unfavorite_generation(generation_id: String) -> Result<(), String> {
    let paths = ensure_directories()?;
    let mut history = load_generations(&paths)?;
    let Some(index) = history
        .iter()
        .position(|generation| generation.id == generation_id)
    else {
        return Err("お気に入りが見つかりません。".to_string());
    };
    let audio = PathBuf::from(&history[index].audio_path);
    if path_is_within(&audio, Path::new(&paths.favorites)) {
        let _ = fs::remove_file(&audio);
    }
    history[index].is_favorite = false;
    if let Some(remaining) =
        resolve_generation_audio_path(&history[index].audio_path, &paths, false)
    {
        history[index].audio_path = remaining.to_string_lossy().into_owned();
        history[index].exists = true;
    } else {
        history[index].exists = false;
    }
    save_generations(&paths, &history)
}

#[tauri::command(rename_all = "camelCase")]
pub fn read_audio_base64(audio_path: String) -> Result<String, String> {
    let paths = portable_paths()?;
    let data_dir = Path::new(&paths.data);
    let direct = PathBuf::from(&audio_path);
    let resolved = if direct.is_file() && path_is_within(&direct, data_dir) {
        direct
    } else {
        resolve_generation_audio_path(&audio_path, &paths, false)
            .ok_or_else(|| "音声ファイルが見つかりません。".to_string())?
    };
    let bytes = fs::read(&resolved).map_err(|error| error.to_string())?;
    Ok(BASE64.encode(&bytes))
}

#[tauri::command]
pub fn list_favorites() -> Result<Vec<Generation>, String> {
    let paths = portable_paths()?;
    let mut result = load_generations(&paths)?
        .into_iter()
        .filter(|generation| generation.is_favorite)
        .collect::<Vec<_>>();
    for generation in &mut result {
        let path = PathBuf::from(&generation.audio_path);
        generation.exists = path.is_file();
        if generation.exists && generation.peaks.is_empty() {
            generation.peaks = wav_peaks_from_path(&path, DEFAULT_WAVE_BARS);
        }
    }
    result.sort_by(|left, right| right.created_at.cmp(&left.created_at));
    Ok(result)
}

#[tauri::command(rename_all = "camelCase")]
pub fn export_favorite(
    generation_id: String,
    destination: String,
    overwrite: Option<bool>,
) -> Result<(), String> {
    let paths = ensure_directories()?;
    let history = load_generations(&paths)?;
    let Some(generation) = history
        .iter()
        .find(|generation| generation.id == generation_id && generation.is_favorite)
    else {
        return Err("お気に入り音声が見つかりません。".to_string());
    };
    let source = PathBuf::from(&generation.audio_path);
    if !source.is_file() {
        return Err("お気に入りの元ファイルが見つかりません。".to_string());
    }
    let destination = PathBuf::from(destination);
    if destination.exists() && !overwrite.unwrap_or(false) {
        return Err(
            "保存先に同名ファイルがあります。上書き確認後にもう一度保存してください。".to_string(),
        );
    }
    fs::copy(source, destination)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[tauri::command(rename_all = "camelCase")]
pub fn open_audio_folder(generation_id: String) -> Result<(), String> {
    let paths = ensure_directories()?;
    let history = load_generations(&paths)?;
    let Some(generation) = history
        .iter()
        .find(|generation| generation.id == generation_id && generation.is_favorite)
    else {
        return Err("お気に入り音声が見つかりません。".to_string());
    };
    let path = PathBuf::from(&generation.audio_path);
    if !path.is_file() {
        return Err("お気に入りの元ファイルが見つかりません。".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        let mut command = Command::new("explorer");
        command.arg(format!("/select,{}", path.display()));
        command.creation_flags(CREATE_NO_WINDOW);
        command.spawn().map_err(|error| error.to_string())?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("xdg-open")
            .arg(path.parent().unwrap_or(Path::new(".")))
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}
