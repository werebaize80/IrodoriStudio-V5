pub use base64::{engine::general_purpose::STANDARD as BASE64, Engine as ENGINE};
use reqwest::blocking::Client;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::json;
use std::env;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, RunEvent};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

mod audio;
mod download;
mod generate;
mod gpu;
mod hf;
mod server;
mod tags;
mod voices;

pub const NOTICE_VERSION: &str = "2026-09-04-v1";
pub const CREATE_NO_WINDOW: u32 = 0x08000000;
pub const SERVER_START_TIMEOUT: Duration = Duration::from_secs(900);
pub const UV_VERSION: &str = "0.12.9";
pub const UV_ZIP_SHA256: &str = "ddbfcee1ac615a0499f6aa97b5ec8ebdf3ee4a7714a48055ec2ba0030e3cf810";
pub const UV_ZIP_SIZE: u64 = 16_895_034;
pub const PYTHON_VERSION: &str = "3.12";
pub const DEFAULT_PORT: u16 = 8089;

pub const IRODORI_TTS_REVISION: &str = "8761685dfca6fa5fd56a4f1db0316f8254a4ee6a";
pub const IRODORI_SERVER_REVISION: &str = "28e96954b99f00815287d2aefad7e7b4fe9e0687";
pub const SILENTCIPHER_REVISION: &str = "d46d7d0893a583d8968ab3a6626e2289faec9152";
pub const DACVAE_REVISION: &str = "414c20785fc3a28373073ea8ef7a1316eeeaca6e";

pub const V5_SMALL_MODEL: &str = "Aratako/Irodori-TTS-v5-Small";
pub const V5_SMALL_REVISION: &str = "3cb234a8a617ae9acfbb96daf86580800ba4e482";
pub const V5_SMALL_QUANTIZED_MODEL: &str = "Aratako/Irodori-TTS-v5-Small-Quantized/int8-weight-only";
pub const V5_SMALL_QUANTIZED_REVISION: &str = "7d55569c9b1c54fc2713a4cf93e8d7d21187b3f1";

const FFMPEG_DOWNLOAD_URLS: [&str; 2] = [
    "https://github.com/GyanD/codexffmpeg/releases/download/9.0.2/ffmpeg-9.0.2-essentials_build.zip",
    "https://www.gyan.dev/ffmpeg/builds/packages/ffmpeg-9.0.2-essentials_build.zip",
];
const FFMPEG_ZIP_SHA256: &str = "60f467265b1e312373dbcd92200c2618a74850f98d3d078e94296bb3fa2047ba";
const FFMPEG_ZIP_SIZE: u64 = 114_768_076;

#[derive(Default)]
pub struct RuntimeState {
    pub process: Mutex<Option<ManagedProcess>>,
    pub verified_pid: Mutex<Option<u32>>,
}

pub struct ManagedProcess {
    pub child: Child,
    pub pid: u32,
    pub started_at: SystemTime,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PortablePaths {
    pub root: String,
    pub data: String,
    pub voices: String,
    pub favorites: String,
    pub history: String,
    pub temp: String,
    pub models: String,
    pub logs: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ComponentStatus {
    pub id: String,
    pub label: String,
    pub installed: bool,
    pub required: bool,
    pub detail: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentInfo {
    pub windows: String,
    pub architecture: String,
    pub cpu: String,
    pub gpu: String,
    pub cuda_available: bool,
    pub bf16_supported: bool,
    pub python: String,
    pub uv: String,
    pub ffmpeg: String,
    pub free_space_gb: Option<f64>,
    pub writable: bool,
    pub irodori_root: String,
    pub server_root: String,
    pub components: Vec<ComponentStatus>,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    pub setup_required: bool,
    pub notice_version: String,
    pub notice_acknowledged_at: Option<String>,
    pub paths: PortablePaths,
    pub environment: EnvironmentInfo,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SetupRecord {
    pub notice_version: String,
    pub notice_acknowledged_at: Option<String>,
    pub install_step: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PinnedTag {
    pub id: String,
    pub label: String,
    pub tag: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TagPalettePrefs {
    pub order: Vec<String>,
    pub pinned_tags: Vec<PinnedTag>,
}

fn default_cfg_scale_text() -> f32 {
    3.0
}
fn default_cfg_scale_speaker() -> f32 {
    5.0
}
fn default_cfg_scale_voice() -> f32 {
    3.0
}
fn default_cfg_scale_style() -> f32 {
    5.0
}
fn default_cfg_scale_tag() -> f32 {
    5.0
}
fn default_split_mode() -> String {
    "blank-line".to_string()
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TtsConfig {
    pub server_root: String,
    pub irodori_root: String,
    pub python_path: String,
    pub voices_dir: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portable_root: Option<String>,
    pub server_url: String,
    pub port: u16,
    pub api_key: String,
    pub model: String,
    pub model_revision: String,
    pub default_voice: String,
    pub speed: f32,
    pub num_steps: u32,
    #[serde(default = "default_cfg_scale_text")]
    pub cfg_scale_text: f32,
    #[serde(default = "default_cfg_scale_speaker")]
    pub cfg_scale_speaker: f32,
    #[serde(default = "default_cfg_scale_voice")]
    pub cfg_scale_voice: f32,
    #[serde(default = "default_cfg_scale_style")]
    pub cfg_scale_style: f32,
    #[serde(default = "default_cfg_scale_tag")]
    pub cfg_scale_tag: f32,
    pub seed: Option<i64>,
    pub model_precision: String,
    pub codec_precision: String,
    pub model_device: String,
    pub codec_device: String,
    pub schedule: String,
    pub sway_coefficient: f32,
    pub auto_start: bool,
    pub stop_on_exit: bool,
    #[serde(default)]
    pub tag_palette_order: Vec<String>,
    #[serde(default)]
    pub pinned_tags: Vec<PinnedTag>,
    #[serde(default = "default_split_mode")]
    pub split_mode: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TtsStatus {
    pub healthy: bool,
    pub running: bool,
    pub owned_by_studio: bool,
    pub pid: Option<u32>,
    pub port: u16,
    pub model_loaded: bool,
    pub message: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub icon_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_data_url: Option<String>,
    #[serde(default, alias = "caption")]
    pub voice_caption: String,
    pub references: Vec<String>,
    pub updated_at: String,
}

#[derive(Debug, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct VoiceDraft {
    pub id: Option<String>,
    pub name: String,
    pub icon_path: Option<String>,
    #[serde(default, alias = "caption")]
    pub voice_caption: String,
    pub references: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Upload {
    pub name: String,
    pub data: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Generation {
    pub id: String,
    pub audio_path: String,
    #[serde(default)]
    pub peaks: Vec<f32>,
    pub text: String,
    pub voice_id: Option<String>,
    pub voice_name: String,
    #[serde(default)]
    pub voice_caption: String,
    #[serde(default)]
    pub style_caption: String,
    pub seed: Option<i64>,
    pub preset: String,
    pub model: String,
    pub model_revision: String,
    pub created_at: String,
    pub is_favorite: bool,
    pub exists: bool,
    pub duration_seconds: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continued_from: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub component: String,
    pub installed: bool,
    pub message: String,
    pub path: String,
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ModelInstallProgress {
    pub model: String,
    pub file: String,
    pub percent: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct HfCheckpointSource {
    pub repo_id: String,
    pub subfolder: Option<String>,
}

pub fn split_hf_checkpoint_source(source: &str) -> Result<HfCheckpointSource, String> {
    let raw = source.trim().trim_matches('/');
    if raw.is_empty() {
        return Err("音声モデルの指定が空です。".to_string());
    }
    let parts = raw.split('/').collect::<Vec<_>>();
    if parts
        .iter()
        .any(|part| part.is_empty() || *part == "." || *part == "..")
    {
        return Err(format!("音声モデルの指定が正しくありません: {source}"));
    }
    match parts.as_slice() {
        [owner, repository] => Ok(HfCheckpointSource {
            repo_id: format!("{owner}/{repository}"),
            subfolder: None,
        }),
        [owner, repository, subfolder] => Ok(HfCheckpointSource {
            repo_id: format!("{owner}/{repository}"),
            subfolder: Some((*subfolder).to_string()),
        }),
        _ => Err(format!(
            "音声モデルは owner/repository または owner/repository/variant の形式で指定してください: {source}"
        )),
    }
}

pub fn app_root() -> Result<PathBuf, String> {
    env::current_exe()
        .map_err(|error| format!("アプリの場所を取得できない: {error}"))?
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "アプリの親フォルダを取得できない".to_string())
}

pub fn portable_paths() -> Result<PortablePaths, String> {
    let root = app_root()?;
    Ok(PortablePaths {
        data: root.join("data").to_string_lossy().into_owned(),
        voices: root.join("data").join("voices").to_string_lossy().into_owned(),
        favorites: root
            .join("data")
            .join("favorites")
            .to_string_lossy()
            .into_owned(),
        history: root.join("data").join("history").to_string_lossy().into_owned(),
        temp: root.join("data").join("temp").to_string_lossy().into_owned(),
        models: root.join("models").to_string_lossy().into_owned(),
        logs: root.join("data").join("logs").to_string_lossy().into_owned(),
        root: root.to_string_lossy().into_owned(),
    })
}

pub fn paths_as_path() -> Result<(PathBuf, PortablePaths), String> {
    let root = app_root()?;
    let paths = portable_paths()?;
    Ok((root, paths))
}

pub fn ensure_directories() -> Result<PortablePaths, String> {
    let (root, paths) = paths_as_path()?;
    for path in [
        root.join("runtime"),
        root.join("irodori"),
        root.join("server"),
        root.join("models"),
        root.join("licenses"),
        PathBuf::from(&paths.data),
        PathBuf::from(&paths.voices),
        PathBuf::from(&paths.favorites),
        PathBuf::from(&paths.history),
        PathBuf::from(&paths.temp),
        PathBuf::from(&paths.logs),
    ] {
        fs::create_dir_all(&path)
            .map_err(|error| format!("フォルダを作れない {}: {error}", path.display()))?;
    }
    repair_portable_venv(&root);
    Ok(paths)
}

pub fn json_path(paths: &PortablePaths, file: &str) -> PathBuf {
    PathBuf::from(&paths.data).join(file)
}

pub fn load_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)
        .map_err(|error| format!("{}を読めない: {error}", path.display()))?;
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|error| format!("{}の形式が壊れている: {error}", path.display()))
}

pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let temp = path.with_extension("tmp");
    let text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    let _ = fs::remove_file(&temp);
    if let Err(error) = fs::write(&temp, text) {
        let _ = fs::remove_file(&temp);
        return Err(error.to_string());
    }
    let result = replace_file(&temp, path).map_err(|error| error.to_string());
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn replace_file(temp: &Path, destination: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        if destination.is_file() {
            let backup = destination.with_extension("bak");
            let _ = fs::remove_file(&backup);
            fs::rename(destination, &backup)?;
            match fs::rename(temp, destination) {
                Ok(()) => {
                    let _ = fs::remove_file(&backup);
                    Ok(())
                }
                Err(error) => {
                    let _ = fs::rename(&backup, destination);
                    Err(error)
                }
            }
        } else {
            fs::rename(temp, destination)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        fs::rename(temp, destination)
    }
}

pub fn remove_created_files(files: &[PathBuf]) {
    for path in files {
        let _ = fs::remove_file(path);
    }
}

pub fn iso_now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("unix:{seconds}")
}

pub fn path_is_within(path: &Path, parent: &Path) -> bool {
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    let Ok(parent) = parent.canonicalize() else {
        return false;
    };
    path.starts_with(parent)
}

pub fn safe_file_name(value: &str) -> String {
    let stem = Path::new(value)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("audio.wav");
    let sanitized: String = stem
        .chars()
        .map(|ch| {
            if "<>:\"/\\|?*".contains(ch) || ch.is_control() {
                '_'
            } else {
                ch
            }
        })
        .collect();
    if sanitized.is_empty() {
        "audio.wav".to_string()
    } else {
        sanitized
    }
}

fn normalized_path_text(value: &str) -> String {
    value
        .trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

fn relative_to_portable_root(value: &str, root: &Path) -> Option<String> {
    if !Path::new(value).is_absolute() {
        return None;
    }
    let value_text = normalized_path_text(value);
    let root_text = normalized_path_text(root.to_string_lossy().as_ref());
    if value_text == root_text {
        return Some(String::new());
    }
    value_text
        .strip_prefix(&(root_text + "\\"))
        .map(str::to_string)
}

fn rebase_path(value: &mut String, old_root: &Path, new_root: &Path) -> bool {
    let Some(relative) = relative_to_portable_root(value, old_root) else {
        return false;
    };
    let next = if relative.is_empty() {
        new_root.to_path_buf()
    } else {
        new_root.join(relative)
    };
    let next = next.to_string_lossy().into_owned();
    if *value == next {
        return false;
    }
    *value = next;
    true
}

fn parent_named(value: &str, name: &str) -> Option<PathBuf> {
    let path = PathBuf::from(value);
    if !path.is_absolute()
        || !path
            .file_name()
            .is_some_and(|file_name| file_name.eq_ignore_ascii_case(name))
    {
        return None;
    }
    path.parent().map(Path::to_path_buf)
}

fn runtime_parent(value: &str) -> Option<PathBuf> {
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return None;
    }
    let mut current = path.parent();
    while let Some(directory) = current {
        if directory
            .file_name()
            .is_some_and(|file_name| file_name.eq_ignore_ascii_case("runtime"))
        {
            return directory.parent().map(Path::to_path_buf);
        }
        current = directory.parent();
    }
    None
}

fn infer_legacy_portable_root(config: &TtsConfig) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for candidate in [
        parent_named(&config.server_root, "server"),
        parent_named(&config.irodori_root, "irodori"),
        parent_named(&config.voices_dir, "voices")
            .and_then(|data| parent_named(&data.to_string_lossy(), "data")),
        runtime_parent(&config.python_path),
    ] {
        let Some(candidate) = candidate else {
            continue;
        };
        if !candidates.iter().any(|existing: &PathBuf| {
            normalized_path_text(existing.to_string_lossy().as_ref())
                == normalized_path_text(candidate.to_string_lossy().as_ref())
        }) {
            candidates.push(candidate);
        }
    }

    let values = [
        config.server_root.as_str(),
        config.irodori_root.as_str(),
        config.python_path.as_str(),
        config.voices_dir.as_str(),
    ];
    candidates.into_iter().find(|candidate| {
        values
            .iter()
            .filter(|value| relative_to_portable_root(value, candidate).is_some())
            .count()
            >= 2
    })
}

fn rebase_portable_config_paths(config: &mut TtsConfig, root: &Path) -> bool {
    let current_root = root.to_string_lossy().into_owned();
    let old_root = config
        .portable_root
        .as_deref()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| infer_legacy_portable_root(config));
    let mut changed = false;

    if let Some(old_root) = old_root {
        if normalized_path_text(old_root.to_string_lossy().as_ref())
            != normalized_path_text(&current_root)
        {
            changed |= rebase_path(&mut config.server_root, &old_root, root);
            changed |= rebase_path(&mut config.irodori_root, &old_root, root);
            changed |= rebase_path(&mut config.python_path, &old_root, root);
            changed |= rebase_path(&mut config.voices_dir, &old_root, root);
        }
    }

    if config.portable_root.as_deref() != Some(current_root.as_str()) {
        config.portable_root = Some(current_root);
        changed = true;
    }
    changed
}

fn default_roots(root: &Path) -> (PathBuf, PathBuf) {
    (root.join("irodori"), root.join("server"))
}

fn find_file_recursive(root: &Path, file_name: &str) -> Option<PathBuf> {
    if !root.is_dir() {
        return None;
    }
    for entry in fs::read_dir(root).ok()?.flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case(file_name))
        {
            return Some(path);
        }
        let skip_directory = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| matches!(name, ".venv" | "env" | "Lib" | "site-packages"));
        if path.is_dir() && !skip_directory {
            if let Some(found) = find_file_recursive(&path, file_name) {
                return Some(found);
            }
        }
    }
    None
}

fn find_bundled_python(root: &Path) -> Option<PathBuf> {
    find_file_recursive(&root.join("runtime").join("python"), "python.exe")
}

fn repair_portable_venv(root: &Path) {
    let Some(python) = find_bundled_python(root) else {
        return;
    };
    let Some(python_home) = python.parent() else {
        return;
    };
    let portable_python_root = root.join("runtime").join("python");
    if !path_is_within(python_home, &portable_python_root) {
        return;
    }

    let config_path = root.join("runtime").join("env").join("pyvenv.cfg");
    let Ok(contents) = fs::read_to_string(&config_path) else {
        return;
    };
    let mut changed = false;
    let repaired = contents
        .lines()
        .map(|line| {
            let Some(value) = line.strip_prefix("home =") else {
                return line.to_string();
            };
            let configured_home = PathBuf::from(value.trim());
            if configured_home.is_absolute()
                && !path_is_within(&configured_home, &portable_python_root)
            {
                changed = true;
                format!("home = {}", python_home.display())
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\r\n");
    if !changed {
        return;
    }

    let temp = config_path.with_extension("cfg.tmp");
    if fs::write(&temp, format!("{repaired}\r\n")).is_ok() {
        let _ = fs::rename(temp, config_path);
    }
}

pub fn find_python(root: &Path, server_root: &Path, irodori_root: &Path) -> PathBuf {
    find_bundled_python(root)
        .or_else(|| {
            [
                root.join("runtime")
                    .join("env")
                    .join("Scripts")
                    .join("python.exe"),
                root.join("runtime").join("python.exe"),
                server_root.join(".venv").join("Scripts").join("python.exe"),
                irodori_root
                    .join(".venv")
                    .join("Scripts")
                    .join("python.exe"),
            ]
            .into_iter()
            .find(|path| path.is_file())
        })
        .unwrap_or_else(|| root.join("runtime").join("python.exe"))
}

pub fn default_tts_config() -> Result<TtsConfig, String> {
    let root = app_root()?;
    let (irodori_root, server_root) = default_roots(&root);
    Ok(TtsConfig {
        python_path: find_python(&root, &server_root, &irodori_root)
            .to_string_lossy()
            .into_owned(),
        server_root: server_root.to_string_lossy().into_owned(),
        irodori_root: irodori_root.to_string_lossy().into_owned(),
        voices_dir: root
            .join("data")
            .join("voices")
            .to_string_lossy()
            .into_owned(),
        portable_root: Some(root.to_string_lossy().into_owned()),
        server_url: "http://127.0.0.1".to_string(),
        port: DEFAULT_PORT,
        api_key: String::new(),
        model: V5_SMALL_QUANTIZED_MODEL.to_string(),
        model_revision: V5_SMALL_QUANTIZED_REVISION.to_string(),
        default_voice: "none".to_string(),
        speed: 1.0,
        num_steps: 40,
        cfg_scale_text: default_cfg_scale_text(),
        cfg_scale_speaker: default_cfg_scale_speaker(),
        cfg_scale_voice: default_cfg_scale_voice(),
        cfg_scale_style: default_cfg_scale_style(),
        cfg_scale_tag: default_cfg_scale_tag(),
        seed: None,
        model_precision: "fp32".to_string(),
        codec_precision: "fp32".to_string(),
        model_device: "auto".to_string(),
        codec_device: "auto".to_string(),
        schedule: "linear".to_string(),
        sway_coefficient: -1.0,
        auto_start: true,
        stop_on_exit: true,
        tag_palette_order: Vec::new(),
        pinned_tags: Vec::new(),
        split_mode: default_split_mode(),
    })
}

fn model_revision_for(model: &str) -> Option<&'static str> {
    if model == V5_SMALL_QUANTIZED_MODEL {
        Some(V5_SMALL_QUANTIZED_REVISION)
    } else if model == V5_SMALL_MODEL {
        Some(V5_SMALL_REVISION)
    } else {
        None
    }
}

fn normalize_model_revision(config: &mut TtsConfig) -> bool {
    let Some(revision) = model_revision_for(&config.model) else {
        return false;
    };
    if matches!(
        config.model_revision.trim(),
        "" | "main" | V5_SMALL_REVISION | V5_SMALL_QUANTIZED_REVISION
    ) && config.model_revision != revision
    {
        config.model_revision = revision.to_string();
        return true;
    }
    false
}

fn normalize_device_selection(config: &mut TtsConfig) -> bool {
    let selected_device = config.model_device.trim().to_ascii_lowercase();
    if !matches!(selected_device.as_str(), "auto" | "cpu" | "cuda") {
        return false;
    }
    let mut changed = false;
    if config.model_device != selected_device {
        config.model_device = selected_device.clone();
        changed = true;
    }
    if config.codec_device != selected_device {
        config.codec_device = selected_device;
        changed = true;
    }
    changed
}

pub fn enforce_supported_precision(config: &mut TtsConfig, bf16_supported: bool) -> bool {
    let bf16_usable = bf16_supported && !config.model_device.eq_ignore_ascii_case("cpu");
    let mut changed = false;
    for precision in [&mut config.model_precision, &mut config.codec_precision] {
        let allowed = precision == "fp32" || (precision == "bf16" && bf16_usable);
        if !allowed {
            *precision = "fp32".to_string();
            changed = true;
        }
    }
    changed
}

pub fn read_tts_config(paths: &PortablePaths) -> Result<TtsConfig, String> {
    let settings_path = json_path(paths, "settings.json");
    let settings_existed = settings_path.is_file();
    let mut config = load_json(&settings_path)
        .and_then(|value| value.map_or_else(default_tts_config, Ok))?;
    let root = PathBuf::from(&paths.root);
    let mut changed = rebase_portable_config_paths(&mut config, &root);
    changed |= normalize_model_revision(&mut config);
    changed |= normalize_device_selection(&mut config);
    if config.split_mode != "blank-line" && config.split_mode != "newline" {
        config.split_mode = default_split_mode();
        changed = true;
    }
    let configured = PathBuf::from(&config.python_path);
    let portable_env = root.join("runtime").join("env");
    if configured.is_file() && path_is_within(&configured, &portable_env) {
        if let Some(python) = find_bundled_python(&root) {
            let python = python.to_string_lossy().into_owned();
            if config.python_path != python {
                config.python_path = python;
                changed = true;
            }
        }
    }
    if changed && settings_existed {
        let _ = save_json(&settings_path, &config);
    }
    Ok(config)
}

fn probe_command(command: &str, args: &[&str]) -> String {
    let mut process = Command::new(command);
    process.args(args);
    #[cfg(target_os = "windows")]
    process.creation_flags(CREATE_NO_WINDOW);
    process
        .output()
        .ok()
        .and_then(|output| {
            if output.status.success() {
                String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .next()
                    .map(str::trim)
                    .map(str::to_string)
            } else {
                None
            }
        })
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "未検出".to_string())
}

fn check_writable(root: &Path) -> bool {
    let test = root.join(".irodori-write-test");
    match fs::write(&test, b"ok") {
        Ok(()) => {
            let _ = fs::remove_file(test);
            true
        }
        Err(_) => false,
    }
}

fn component_status(
    id: &str,
    label: &str,
    installed: bool,
    required: bool,
    detail: &str,
) -> ComponentStatus {
    ComponentStatus {
        id: id.to_string(),
        label: label.to_string(),
        installed,
        required,
        detail: detail.to_string(),
    }
}

fn has_dependencies(root: &Path, server_root: &Path, irodori_root: &Path) -> bool {
    let site_packages = [
        root.join("runtime")
            .join("env")
            .join("Lib")
            .join("site-packages"),
        server_root.join(".venv").join("Lib").join("site-packages"),
    ];
    let server_package_available = server_root.join("src").join("irodori_openai_tts").is_dir()
        || server_root.join("irodori_openai_tts").is_dir()
        || site_packages
            .iter()
            .any(|path| path.join("irodori_openai_tts").is_dir());
    let python_dependencies_installed = site_packages.iter().any(|path| {
        path.join("fastapi").is_dir()
            && path.join("uvicorn").is_dir()
            && path.join("torch").is_dir()
    });
    let irodori_package_available = irodori_root.join("irodori_tts").is_dir()
        || site_packages
            .iter()
            .any(|path| path.join("irodori_tts").is_dir());
    server_package_available
        && python_dependencies_installed
        && irodori_package_available
        && server_root.join("pyproject.toml").is_file()
}

fn has_model(root: &Path) -> bool {
    let Ok(paths) = portable_paths() else {
        return false;
    };
    let Some(config) = load_json::<TtsConfig>(&json_path(&paths, "settings.json"))
        .ok()
        .flatten()
        .or_else(|| default_tts_config().ok())
    else {
        return false;
    };
    if installed_model_checkpoint(root, &config.model).is_none() {
        return false;
    }
    hf::read_marker(&model_destination(root, &config.model)).is_none_or(|marker| {
        let wanted = config.model_revision.trim();
        wanted.is_empty() || marker.requested_revision == wanted || marker.commit == wanted
    })
}

fn cuda_fallback_marker(root: &Path) -> PathBuf {
    root.join("data").join("cuda-fallback.json")
}

pub fn cuda_support(root: &Path) -> gpu::CudaSupport {
    match gpu::detect() {
        gpu::CudaSupport::Supported(info) if cuda_fallback_marker(root).is_file() => {
            gpu::CudaSupport::Unsupported(
                info,
                "GPUでの動作確認に失敗したためCPUで動作します".to_string(),
            )
        }
        other => other,
    }
}

#[cfg(target_os = "windows")]
fn free_space_gb(root: &Path) -> Option<f64> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            free_to_caller: *mut u64,
            total: *mut u64,
            total_free: *mut u64,
        ) -> i32;
    }
    let wide = root
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let mut free = 0_u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then(|| free as f64 / 1024_f64.powi(3))
}

#[cfg(not(target_os = "windows"))]
fn free_space_gb(_root: &Path) -> Option<f64> {
    None
}

pub fn environment_info(root: &Path) -> EnvironmentInfo {
    let (irodori_root, server_root) = default_roots(root);
    let cuda = cuda_support(root);
    let cuda_available = cuda.is_supported();
    let uv_path = root.join("runtime").join("uv.exe");
    let ffmpeg_path = find_file_recursive(&root.join("runtime"), "ffmpeg.exe");
    let python_path = find_python(root, &server_root, &irodori_root);
    let sources_installed = source_is_current(&irodori_root, "infer.py", IRODORI_TTS_REVISION)
        && source_is_current(&server_root, "pyproject.toml", IRODORI_SERVER_REVISION)
        && source_is_current(
            &root.join("vendor").join("silentcipher"),
            "pyproject.toml",
            SILENTCIPHER_REVISION,
        )
        && source_is_current(&root.join("vendor").join("dacvae"), "setup.py", DACVAE_REVISION);
    let python_installed = python_path.is_file();
    let dependencies_installed = has_dependencies(root, &server_root, &irodori_root);
    EnvironmentInfo {
        windows: probe_command("cmd", &["/C", "ver"]),
        architecture: env::consts::ARCH.to_string(),
        cpu: env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "Windows CPU".to_string()),
        gpu: cuda.summary(),
        cuda_available,
        bf16_supported: cuda.supports_bf16(),
        python: if python_installed {
            python_path.to_string_lossy().into_owned()
        } else {
            "runtime\\python（未準備）".to_string()
        },
        uv: if uv_path.is_file() {
            uv_path.to_string_lossy().into_owned()
        } else {
            "runtime\\uv.exe（未準備）".to_string()
        },
        ffmpeg: if let Some(path) = ffmpeg_path.as_ref() {
            path.to_string_lossy().into_owned()
        } else {
            "runtime\\ffmpeg.exe（未準備）".to_string()
        },
        free_space_gb: free_space_gb(root),
        writable: check_writable(root),
        irodori_root: irodori_root.to_string_lossy().into_owned(),
        server_root: server_root.to_string_lossy().into_owned(),
        components: vec![
            component_status(
                "runtime",
                "実行環境",
                uv_path.is_file(),
                true,
                "uv（アプリ内で使用する実行ツール）",
            ),
            component_status("python", "Python", python_installed, true, "Python 3.12"),
            component_status(
                "sources",
                "音声生成プログラム",
                sources_installed,
                true,
                "Irodori-TTS v5 / Server",
            ),
            component_status(
                "dependencies",
                "必要な部品",
                dependencies_installed,
                true,
                if cuda_available {
                    "CUDA対応"
                } else {
                    "CPU対応"
                },
            ),
            component_status(
                "model",
                "音声モデル",
                has_model(root),
                true,
                "設定で選択中のモデル",
            ),
            component_status(
                "ffmpeg",
                "音声変換機能",
                ffmpeg_path.is_some(),
                true,
                "FFmpeg（音声変換に必要）",
            ),
        ],
    }
}

fn app_state() -> Result<AppState, String> {
    let paths = portable_paths()?;
    let root = PathBuf::from(&paths.root);
    let setup =
        load_json::<SetupRecord>(&json_path(&paths, "setup.json"))?.unwrap_or(SetupRecord {
            notice_version: String::new(),
            notice_acknowledged_at: None,
            install_step: "environment".to_string(),
        });
    let environment = environment_info(&root);
    let missing_required = environment
        .components
        .iter()
        .any(|component| component.required && !component.installed);
    Ok(AppState {
        setup_required: setup.notice_version != NOTICE_VERSION
            || setup.notice_acknowledged_at.is_none()
            || missing_required,
        notice_version: NOTICE_VERSION.to_string(),
        notice_acknowledged_at: setup.notice_acknowledged_at,
        paths,
        environment,
    })
}

pub const READABLE_REFERENCE_EXTENSIONS: [&str; 5] = ["wav", "mp3", "flac", "ogg", "opus"];

pub fn reference_needs_conversion(path: &Path) -> bool {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    !READABLE_REFERENCE_EXTENSIONS.contains(&extension.as_str())
}

pub fn convert_reference_to_wav(root: &Path, source: &Path) -> Result<PathBuf, String> {
    let ffmpeg = find_file_recursive(&root.join("runtime"), "ffmpeg.exe").ok_or_else(|| {
        "この形式の音声を使うには変換が必要です。設定 → 環境確認で「音声変換機能」を準備してください。".to_string()
    })?;
    let target = source.with_extension("wav");
    let mut command = Command::new(ffmpeg);
    command
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(source)
        .args(["-vn", "-c:a", "pcm_s16le"])
        .arg(&target);
    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);
    let output = command.output().map_err(|error| error.to_string())?;
    if !output.status.success() || !target.is_file() {
        let _ = fs::remove_file(&target);
        let name = source
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("音声");
        return Err(format!(
            "「{name}」は音声として読み込めないため変換できませんでした。wav・mp3・m4a などの音声ファイルを選んでください。\n{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let _ = fs::remove_file(source);
    Ok(target)
}

const TEMP_AUDIO_RETENTION: Duration = Duration::from_secs(3 * 24 * 60 * 60);
const MAX_PLAIN_HISTORY: usize = 300;

fn cleanup_on_startup(paths: &PortablePaths) {
    if !Path::new(&paths.data).is_dir() {
        return;
    }
    let temp = PathBuf::from(&paths.temp);
    let now = SystemTime::now();
    for entry in fs::read_dir(&temp).into_iter().flatten().flatten() {
        let path = entry.path();
        let expired = entry
            .metadata()
            .ok()
            .filter(|meta| meta.is_file())
            .and_then(|meta| meta.modified().ok())
            .and_then(|modified| now.duration_since(modified).ok())
            .is_some_and(|age| age >= TEMP_AUDIO_RETENTION);
        if expired {
            let _ = fs::remove_file(path);
        }
    }
    let root = PathBuf::from(&paths.root);
    let installer = temp.join("installer");
    if installer.is_dir()
        && environment_info(&root)
            .components
            .iter()
            .all(|item| !item.required || item.installed)
    {
        let _ = fs::remove_dir_all(installer);
    }
    let history_path = PathBuf::from(&paths.history).join("generations.json");
    if history_path.is_file() {
        if let Ok(history) = generate::load_generations(paths) {
            let pruned = prune_history(history);
            let _ = generate::save_generations(paths, &pruned);
        }
    }
}

fn prune_history(history: Vec<Generation>) -> Vec<Generation> {
    let mut plain_kept = 0_usize;
    let mut kept = history
        .into_iter()
        .rev()
        .filter(|generation| {
            if generation.is_favorite {
                return true;
            }
            if !Path::new(&generation.audio_path).is_file() || plain_kept >= MAX_PLAIN_HISTORY {
                return false;
            }
            plain_kept += 1;
            true
        })
        .collect::<Vec<_>>();
    kept.reverse();
    kept
}

#[tauri::command]
fn initialize_app() -> Result<AppState, String> {
    if let Ok(paths) = portable_paths() {
        if Path::new(&paths.data).is_dir() {
            cleanup_on_startup(&paths);
        }
    }
    app_state()
}

#[tauri::command]
fn check_environment() -> Result<EnvironmentInfo, String> {
    let root = app_root()?;
    Ok(environment_info(&root))
}

#[tauri::command]
fn prepare_runtime() -> Result<(), String> {
    ensure_directories()?;
    let (root, _) = paths_as_path()?;
    let notice = root.join("VOICE_CLONING_NOTICE.txt");
    if !notice.is_file() {
        fs::write(notice, include_str!("../../VOICE_CLONING_NOTICE.txt"))
            .map_err(|error| error.to_string())?;
    }
    let third_party = root.join("THIRD_PARTY_NOTICES.txt");
    if !third_party.is_file() {
        fs::write(third_party, include_str!("../../THIRD_PARTY_NOTICES.txt"))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
fn acknowledge_notice(version: String) -> Result<(), String> {
    if version != NOTICE_VERSION {
        return Err("注意事項のバージョンが一致しません。".to_string());
    }
    let paths = ensure_directories()?;
    let record = SetupRecord {
        notice_version: version,
        notice_acknowledged_at: Some(iso_now()),
        install_step: "ready".to_string(),
    };
    save_json(&json_path(&paths, "setup.json"), &record)
}

#[tauri::command]
fn get_tts_config() -> Result<TtsConfig, String> {
    read_tts_config(&portable_paths()?)
}

#[tauri::command(rename_all = "camelCase")]
fn list_installed_models() -> Result<Vec<String>, String> {
    let paths = portable_paths()?;
    Ok(installed_model_ids(&PathBuf::from(paths.root)))
}

#[tauri::command]
fn save_tts_config(mut config: TtsConfig) -> Result<TtsConfig, String> {
    if config.port == 0 || config.server_url.trim().is_empty() {
        return Err("サーバーのURLとポート番号を確認してください。".to_string());
    }
    normalize_model_revision(&mut config);
    normalize_device_selection(&mut config);
    let paths = ensure_directories()?;
    enforce_supported_precision(
        &mut config,
        cuda_support(&PathBuf::from(&paths.root)).supports_bf16(),
    );
    save_json(&json_path(&paths, "settings.json"), &config)?;
    Ok(config)
}

#[tauri::command]
fn get_tag_palette_prefs() -> Result<TagPalettePrefs, String> {
    let config = read_tts_config(&portable_paths()?)?;
    Ok(TagPalettePrefs {
        order: config.tag_palette_order,
        pinned_tags: config.pinned_tags,
    })
}

#[tauri::command(rename_all = "camelCase")]
fn save_tag_palette_prefs(order: Vec<String>, pinned_tags: Vec<PinnedTag>) -> Result<(), String> {
    let paths = ensure_directories()?;
    let mut config = read_tts_config(&paths)?;
    config.tag_palette_order = order;
    config.pinned_tags = pinned_tags;
    save_json(&json_path(&paths, "settings.json"), &config)
}

#[tauri::command(rename_all = "camelCase")]
fn save_split_mode(split_mode: String) -> Result<String, String> {
    let normalized = if split_mode == "newline" {
        "newline".to_string()
    } else {
        "blank-line".to_string()
    };
    let paths = ensure_directories()?;
    let mut config = read_tts_config(&paths)?;
    config.split_mode = normalized.clone();
    save_json(&json_path(&paths, "settings.json"), &config)?;
    Ok(normalized)
}

pub fn uv_command(root: &Path, uv: &Path) -> Command {
    let mut command = Command::new(uv);
    command.env("UV_CACHE_DIR", root.join("data").join("uv-cache"));
    command.env("UV_PYTHON_INSTALL_DIR", root.join("runtime").join("python"));
    command.env("UV_NO_CONFIG", "1");
    command
}

pub fn bundled_uv(root: &Path) -> Option<PathBuf> {
    let path = root.join("runtime").join("uv.exe");
    path.is_file().then_some(path)
}

pub fn model_destination(root: &Path, model: &str) -> PathBuf {
    root.join("models").join(model.replace(['/', '\\'], "__"))
}

pub fn installed_model_checkpoint(root: &Path, model: &str) -> Option<PathBuf> {
    installed_model_checkpoint_in(&model_destination(root, model), model)
}

pub fn installed_model_checkpoint_in(destination: &Path, model: &str) -> Option<PathBuf> {
    let source = split_hf_checkpoint_source(model).ok()?;
    let checkpoint = source
        .subfolder
        .as_deref()
        .map(|folder| destination.join(folder))
        .unwrap_or_else(|| destination.to_path_buf());
    let model_file = checkpoint.join("model.safetensors");
    model_file.is_file().then_some(model_file)
}

fn installed_model_ids(root: &Path) -> Vec<String> {
    let models = root.join("models");
    let mut installed = fs::read_dir(models)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_dir()
                || path.file_name().and_then(|name| name.to_str()) == Some("hf-cache")
                || find_file_recursive(&path, "model.safetensors").is_none()
            {
                return None;
            }
            path.file_name()
                .and_then(|name| name.to_str())
                .map(|name| name.replace("__", "/"))
        })
        .collect::<Vec<_>>();
    installed.sort();
    installed.dedup();
    installed
}

pub fn emit_model_progress(app: Option<&AppHandle>, progress: ModelInstallProgress) {
    if let Some(app) = app {
        let _ = app.emit("model-install-progress", progress);
    }
}

fn download_zip(url: &str, destination: &Path, expected: &download::Expected) -> Result<(), String> {
    let client: Client = download::client()?;
    download::download_file(&client, url, destination, expected, &mut |_| {})
}

fn download_zip_with_fallback(
    urls: &[&str],
    destination: &Path,
    expected: &download::Expected,
) -> Result<(), String> {
    let mut errors = Vec::new();
    for url in urls {
        match download_zip(url, destination, expected) {
            Ok(()) => return Ok(()),
            Err(error) => errors.push(error),
        }
    }
    Err(format!(
        "FFmpegをダウンロードできませんでした。通信環境を確認して、もう一度実行してください。\n{}",
        errors.join("\n")
    ))
}

fn extract_zip(zip_path: &Path, destination: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|error| error.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let Some(enclosed) = entry.enclosed_name().map(|path| path.to_path_buf()) else {
            continue;
        };
        let output = destination.join(enclosed);
        if entry.is_dir() {
            fs::create_dir_all(&output).map_err(|error| error.to_string())?;
        } else {
            if let Some(parent) = output.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            let mut out = File::create(output).map_err(|error| error.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn copy_dir(source: &Path, destination: &Path) -> Result<(), String> {
    if !source.is_dir() {
        return Err(format!("{}が見つかりません。", source.display()));
    }
    fs::create_dir_all(destination).map_err(|error| error.to_string())?;
    for entry in fs::read_dir(source)
        .map_err(|error| error.to_string())?
        .flatten()
    {
        let from = entry.path();
        let to = destination.join(entry.file_name());
        if from.is_dir() {
            if from.file_name().and_then(|name| name.to_str()) == Some(".venv") {
                continue;
            }
            copy_dir(&from, &to)?;
        } else {
            fs::copy(from, to).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

const SOURCE_REVISION_FILE: &str = ".irodori-source-revision";

fn source_is_current(destination: &Path, marker: &str, revision: &str) -> bool {
    destination.join(marker).is_file()
        && fs::read_to_string(destination.join(SOURCE_REVISION_FILE))
            .map(|text| text.trim() == revision)
            .unwrap_or(false)
}

fn install_source(
    root: &Path,
    destination: &Path,
    staging: &Path,
    archive_name: &str,
    url: &str,
    marker: &str,
    revision: &str,
) -> Result<(), String> {
    if source_is_current(destination, marker, revision) {
        return Ok(());
    }
    if destination.exists() {
        fs::remove_dir_all(destination)
            .map_err(|error| format!("古い{}を削除できません: {error}", destination.display()))?;
    }
    install_source_files(root, destination, staging, archive_name, url, marker)?;
    fs::write(destination.join(SOURCE_REVISION_FILE), revision).map_err(|error| error.to_string())
}

fn install_source_files(
    root: &Path,
    destination: &Path,
    staging: &Path,
    archive_name: &str,
    url: &str,
    marker: &str,
) -> Result<(), String> {
    if root.join(marker).is_file() && root != destination {
        return copy_dir(root, destination);
    }
    let archive = staging.join(format!("{archive_name}.zip"));
    download_zip(
        url,
        &archive,
        &download::Expected {
            size: None,
            sha256: None,
        },
    )?;
    let extracted = staging.join(archive_name);
    fs::create_dir_all(&extracted).map_err(|error| error.to_string())?;
    extract_zip(&archive, &extracted)?;
    let source = fs::read_dir(&extracted)
        .map_err(|error| error.to_string())?
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.is_dir() && path.join(marker).is_file())
        .ok_or_else(|| format!("{archive_name}の展開先が見つかりません。"))?;
    copy_dir(&source, destination)
}

fn patch_project_dependency_sources(
    path: &Path,
    replacements: &[(&str, &str)],
    source_lines: &[&str],
) -> Result<(), String> {
    let original =
        fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut updated = original.clone();
    for (from, to) in replacements {
        if updated.contains(from) {
            updated = updated.replace(from, to);
        } else if !updated.contains(to) {
            return Err(format!(
                "{}にportable用の依存設定を追加できません。対象が見つかりません: {from}",
                path.display()
            ));
        }
    }
    if !source_lines.is_empty() {
        let marker = "[tool.uv.sources]\n";
        let crlf_marker = "[tool.uv.sources]\r\n";
        let insert_at = updated
            .find(marker)
            .map(|index| index + marker.len())
            .or_else(|| updated.find(crlf_marker).map(|index| index + crlf_marker.len()))
            .ok_or_else(|| format!("{}に[tool.uv.sources]がありません。", path.display()))?;
        let missing_lines = source_lines
            .iter()
            .copied()
            .filter(|line| !updated.contains(line))
            .collect::<Vec<_>>();
        if !missing_lines.is_empty() {
            let source_text = missing_lines.join("\n") + "\n";
            updated.insert_str(insert_at, &source_text);
        }
    }
    if updated != original {
        fs::write(path, updated).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

fn rewrite_project_text(path: &Path, from: &str, to: &str) -> Result<(), String> {
    let original =
        fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let updated = original.replace(from, to);
    if updated != original {
        fs::write(path, updated).map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

fn limit_uv_to_windows(path: &Path) -> Result<(), String> {
    let original =
        fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    if original
        .lines()
        .any(|line| line.trim_start().starts_with("environments ="))
    {
        return Ok(());
    }
    let marker = "[tool.uv]\n";
    let crlf_marker = "[tool.uv]\r\n";
    let insert_at = original
        .find(marker)
        .map(|index| index + marker.len())
        .or_else(|| original.find(crlf_marker).map(|index| index + crlf_marker.len()))
        .ok_or_else(|| format!("{}に[tool.uv]がありません。", path.display()))?;
    let mut updated = original;
    updated.insert_str(insert_at, "environments = [\"sys_platform == 'win32'\"]\n");
    fs::write(path, updated).map_err(|error| format!("{}: {error}", path.display()))
}

fn prepare_portable_dependency_sources(root: &Path, staging: &Path) -> Result<(), String> {
    let vendor = root.join("vendor");
    fs::create_dir_all(&vendor).map_err(|error| error.to_string())?;
    let silentcipher_archive = format!("silentcipher-{SILENTCIPHER_REVISION}");
    let silentcipher_url =
        format!("https://github.com/SesameAILabs/silentcipher/archive/{SILENTCIPHER_REVISION}.zip");
    install_source(
        &vendor,
        &vendor.join("silentcipher"),
        staging,
        &silentcipher_archive,
        &silentcipher_url,
        "pyproject.toml",
        SILENTCIPHER_REVISION,
    )?;
    let dacvae_archive = format!("dacvae-{DACVAE_REVISION}");
    let dacvae_url =
        format!("https://github.com/facebookresearch/dacvae/archive/{DACVAE_REVISION}.zip");
    install_source(
        &vendor,
        &vendor.join("dacvae"),
        staging,
        &dacvae_archive,
        &dacvae_url,
        "setup.py",
        DACVAE_REVISION,
    )?;

    let server_project = root.join("server").join("pyproject.toml");
    patch_project_dependency_sources(
        &server_project,
        &[(
            "irodori-tts @ git+https://github.com/Aratako/Irodori-TTS.git",
            "irodori-tts",
        )],
        &["irodori-tts = { path = \"../irodori\" }"],
    )?;
    limit_uv_to_windows(&server_project)?;
    let irodori_project = root.join("irodori").join("pyproject.toml");
    rewrite_project_text(&irodori_project, "silentcipher==1.0.5", "silentcipher")?;
    rewrite_project_text(
        &irodori_project,
        "silentcipher = { path = \"../vendor/silentcipher\" }\n",
        "",
    )?;
    patch_project_dependency_sources(
        &irodori_project,
        &[
            (
                &format!(
                    "silentcipher @ git+https://github.com/SesameAILabs/silentcipher.git@{SILENTCIPHER_REVISION}"
                ),
                "silentcipher",
            ),
            (
                "dacvae = { git = \"https://github.com/facebookresearch/dacvae\" }",
                "dacvae = { path = \"../vendor/dacvae\" }",
            ),
        ],
        &["silentcipher = { path = \"../vendor/silentcipher\" }"],
    )?;
    fs::write(
        root.join("server").join("uv.lock"),
        include_str!("../resources/server-uv.lock"),
    )
    .map_err(|error| format!("依存関係のロックファイルを書き込めません: {error}"))?;
    Ok(())
}

#[derive(Debug, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct InstallProgress {
    component: String,
    message: String,
}

fn emit_install_progress(app: Option<&AppHandle>, component: &str, message: &str) {
    if let Some(app) = app {
        let _ = app.emit(
            "install-progress",
            InstallProgress {
                component: component.to_string(),
                message: message.to_string(),
            },
        );
    }
}

fn run_with_progress(
    mut command: Command,
    app: Option<&AppHandle>,
    component: &str,
) -> Result<(), String> {
    use std::io::{BufRead, BufReader};
    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);
    command.env("NO_COLOR", "1");
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (sender, receiver) = std::sync::mpsc::channel::<String>();
    let mut readers = Vec::new();
    for stream in [
        stdout.map(|out| Box::new(out) as Box<dyn std::io::Read + Send>),
        stderr.map(|err| Box::new(err) as Box<dyn std::io::Read + Send>),
    ]
    .into_iter()
    .flatten()
    {
        let sender = sender.clone();
        readers.push(std::thread::spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut line = Vec::new();
            loop {
                let chunk = match reader.fill_buf() {
                    Ok([]) | Err(_) => break,
                    Ok(chunk) => chunk.to_vec(),
                };
                reader.consume(chunk.len());
                for byte in chunk {
                    if byte != b'\n' && byte != b'\r' {
                        line.push(byte);
                        continue;
                    }
                    let text = String::from_utf8_lossy(&line).trim().to_string();
                    line.clear();
                    if !text.is_empty() && sender.send(text).is_err() {
                        return;
                    }
                }
            }
            let text = String::from_utf8_lossy(&line).trim().to_string();
            if !text.is_empty() {
                let _ = sender.send(text);
            }
        }));
    }
    drop(sender);
    let mut recent = std::collections::VecDeque::with_capacity(40);
    for line in receiver {
        emit_install_progress(app, component, &line);
        if recent.len() == 40 {
            recent.pop_front();
        }
        recent.push_back(line);
    }
    for reader in readers {
        let _ = reader.join();
    }
    let status = child.wait().map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(recent.into_iter().collect::<Vec<_>>().join("\n"))
    }
}

fn verify_cuda_runtime(root: &Path) -> Result<(), String> {
    let python = root
        .join("runtime")
        .join("env")
        .join("Scripts")
        .join("python.exe");
    let mut command = Command::new(python);
    command.args([
        "-c",
        "import torch; assert torch.cuda.is_available(), 'CUDA unavailable'; \
         x = torch.ones(64, device='cuda'); print(float((x * 2).sum().item()))",
    ]);
    command.env("PYTHONNOUSERSITE", "1");
    #[cfg(target_os = "windows")]
    command.creation_flags(CREATE_NO_WINDOW);
    let output = command.output().map_err(|error| error.to_string())?;
    if output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "128.0" {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let lines = stderr.lines().collect::<Vec<_>>();
        Err(lines[lines.len().saturating_sub(20)..].join("\n"))
    }
}

fn install_environment_one(
    component: String,
    app: Option<&AppHandle>,
) -> Result<InstallResult, String> {
    let paths = ensure_directories()?;
    let root = PathBuf::from(&paths.root);
    let runtime = root.join("runtime");
    let staging = root.join("data").join("temp").join("installer");
    fs::create_dir_all(&staging).map_err(|error| error.to_string())?;
    match component.as_str() {
        "runtime" => {
            let archive = staging.join("uv.zip");
            let url = format!(
                "https://github.com/astral-sh/uv/releases/download/{UV_VERSION}/uv-x86_64-pc-windows-msvc.zip"
            );
            download_zip(
                &url,
                &archive,
                &download::Expected {
                    size: Some(UV_ZIP_SIZE),
                    sha256: Some(UV_ZIP_SHA256),
                },
            )?;
            extract_zip(&archive, &runtime)?;
            Ok(InstallResult {
                component,
                installed: runtime.join("uv.exe").is_file(),
                message: "実行環境を準備しました。次にPythonと必要な部品を準備できます。"
                    .to_string(),
                path: runtime.to_string_lossy().into_owned(),
            })
        }
        "python" => {
            let Some(uv) = bundled_uv(&root) else {
                return Err("先に実行環境を準備してください。".to_string());
            };
            let mut command = uv_command(&root, &uv);
            command.args([
                "python",
                "install",
                PYTHON_VERSION,
                "--install-dir",
                runtime.join("python").to_string_lossy().as_ref(),
            ]);
            run_with_progress(command, app, "python")?;
            Ok(InstallResult {
                component,
                installed: find_file_recursive(&runtime.join("python"), "python.exe").is_some(),
                message: format!("Python {PYTHON_VERSION}をアプリ内へ準備しました。"),
                path: runtime.join("python").to_string_lossy().into_owned(),
            })
        }
        "ffmpeg" => {
            if find_file_recursive(&runtime, "ffmpeg.exe").is_some() {
                return Ok(InstallResult {
                    component,
                    installed: true,
                    message: "音声変換機能は準備済みです。".to_string(),
                    path: runtime.to_string_lossy().into_owned(),
                });
            }
            let archive = staging.join("ffmpeg.zip");
            download_zip_with_fallback(
                &FFMPEG_DOWNLOAD_URLS,
                &archive,
                &download::Expected {
                    size: Some(FFMPEG_ZIP_SIZE),
                    sha256: Some(FFMPEG_ZIP_SHA256),
                },
            )?;
            extract_zip(&archive, &runtime)?;
            if find_file_recursive(&runtime, "ffmpeg.exe").is_none() {
                return Err("FFmpegの展開後にffmpeg.exeが見つかりません。".to_string());
            }
            Ok(InstallResult {
                component,
                installed: find_file_recursive(&runtime, "ffmpeg.exe").is_some(),
                message: "音声変換機能を準備しました。".to_string(),
                path: runtime.to_string_lossy().into_owned(),
            })
        }
        "sources" => {
            let (irodori_source, server_source) = default_roots(&root);
            let irodori_archive = format!("Irodori-TTS-{IRODORI_TTS_REVISION}");
            let irodori_url = format!(
                "https://github.com/Aratako/Irodori-TTS/archive/{IRODORI_TTS_REVISION}.zip"
            );
            install_source(
                &irodori_source,
                &root.join("irodori"),
                &staging,
                &irodori_archive,
                &irodori_url,
                "infer.py",
                IRODORI_TTS_REVISION,
            )?;
            let server_archive = format!("Irodori-TTS-Server-{IRODORI_SERVER_REVISION}");
            let server_url = format!(
                "https://github.com/Aratako/Irodori-TTS-Server/archive/{IRODORI_SERVER_REVISION}.zip"
            );
            install_source(
                &server_source,
                &root.join("server"),
                &staging,
                &server_archive,
                &server_url,
                "pyproject.toml",
                IRODORI_SERVER_REVISION,
            )?;
            prepare_portable_dependency_sources(&root, &staging)?;
            Ok(InstallResult {
                component,
                installed: root.join("server").join("pyproject.toml").is_file()
                    && root
                        .join("vendor")
                        .join("dacvae")
                        .join("setup.py")
                        .is_file(),
                message: "音声生成プログラム（v5）をアプリ内へ準備しました。".to_string(),
                path: root.to_string_lossy().into_owned(),
            })
        }
        "dependencies" => {
            let Some(uv) = bundled_uv(&root) else {
                return Err("先に実行環境を準備してください。".to_string());
            };
            let Some(python) = find_bundled_python(&root) else {
                return Err(format!("先にPython {PYTHON_VERSION}を準備してください。"));
            };
            let (detected_irodori_root, detected_server_root) = default_roots(&root);
            let server_project = if root.join("server").join("pyproject.toml").is_file() {
                root.join("server")
            } else {
                detected_server_root
            };
            if !root.join("irodori").join("pyproject.toml").is_file()
                || !server_project.join("pyproject.toml").is_file()
            {
                return Err("先に音声生成プログラムを準備してください。".to_string());
            }
            prepare_portable_dependency_sources(&root, &staging)?;
            let sync = |extra: &str| -> Result<(), String> {
                let mut command = uv_command(&root, &uv);
                command.args([
                    "sync",
                    "--frozen",
                    "--project",
                    server_project.to_string_lossy().as_ref(),
                    "--extra",
                    extra,
                ]);
                command.arg("--python").arg(&python);
                command.env("UV_PROJECT_ENVIRONMENT", runtime.join("env"));
                run_with_progress(command, app, "dependencies")
            };
            let mut extra = if cuda_support(&root).is_supported() {
                "cu128"
            } else {
                "cpu"
            };
            sync(extra)?;
            if extra == "cu128" {
                emit_install_progress(app, "dependencies", "GPUで動作するか確認しています…");
                if let Err(reason) = verify_cuda_runtime(&root) {
                    emit_install_progress(
                        app,
                        "dependencies",
                        "GPUで動作しなかったため、CPU版に切り替えています…",
                    );
                    let _ = save_json(
                        &cuda_fallback_marker(&root),
                        &json!({ "failedAt": iso_now(), "reason": reason }),
                    );
                    extra = "cpu";
                    sync(extra)?;
                } else {
                    let _ = fs::remove_file(cuda_fallback_marker(&root));
                }
            }
            Ok(InstallResult {
                component,
                installed: has_dependencies(&root, &server_project, &detected_irodori_root),
                message: if extra == "cpu" {
                    "CPU用の必要な部品を準備しました。".to_string()
                } else {
                    "GPU（CUDA）用の必要な部品を準備しました。".to_string()
                },
                path: runtime.join("env").to_string_lossy().into_owned(),
            })
        }
        "model" => {
            let config = read_tts_config(&paths)?;
            hf::install(&root, &config.model, &config.model_revision, app)
        }
        _ => Err("指定されたインストール項目は利用できません。".to_string()),
    }
}

fn install_environment_sync(
    component: String,
    app: Option<&AppHandle>,
) -> Result<InstallResult, String> {
    prepare_runtime()?;
    if component != "auto" {
        return install_environment_one(component, app);
    }
    let paths = ensure_directories()?;
    let root = PathBuf::from(&paths.root);
    let order = [
        "runtime",
        "python",
        "sources",
        "dependencies",
        "model",
        "ffmpeg",
    ];
    let environment = environment_info(&root);
    let missing: Vec<&str> = environment
        .components
        .iter()
        .filter(|item| item.required && !item.installed)
        .map(|item| item.id.as_str())
        .collect();
    if missing.is_empty() {
        return Ok(InstallResult {
            component,
            installed: true,
            message: "必要なコンポーネントはすべて準備済みです。".to_string(),
            path: root.to_string_lossy().into_owned(),
        });
    }
    let mut completed = Vec::new();
    for item in order {
        if missing.contains(&item) {
            completed.push(install_environment_one(item.to_string(), app)?.message);
        }
    }
    let remaining = environment_info(&root)
        .components
        .iter()
        .filter(|item| item.required && !item.installed)
        .map(|item| item.label.clone())
        .collect::<Vec<_>>();
    Ok(InstallResult {
        component,
        installed: remaining.is_empty(),
        message: if remaining.is_empty() {
            format!("環境の準備が完了しました。{}", completed.join(" "))
        } else {
            format!(
                "一部の準備が完了しました。未準備: {}。{}",
                remaining.join("、"),
                completed.join(" ")
            )
        },
        path: root.to_string_lossy().into_owned(),
    })
}

#[tauri::command(rename_all = "camelCase")]
async fn install_environment(app: AppHandle, component: String) -> Result<InstallResult, String> {
    tauri::async_runtime::spawn_blocking(move || install_environment_sync(component, Some(&app)))
        .await
        .map_err(|error| format!("環境の準備に失敗しました: {error}"))?
}

#[tauri::command(rename_all = "camelCase")]
async fn install_model(
    app: AppHandle,
    model: String,
    revision: String,
) -> Result<InstallResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let paths = ensure_directories()?;
        let root = PathBuf::from(&paths.root);
        hf::install(&root, &model, &revision, Some(&app))
    })
    .await
    .map_err(|error| format!("音声モデルの準備に失敗しました: {error}"))?
}

#[tauri::command(rename_all = "camelCase")]
async fn search_huggingface_models(query: String) -> Result<Vec<hf::SearchResult>, String> {
    tauri::async_runtime::spawn_blocking(move || hf::search(&query))
        .await
        .map_err(|error| format!("Hugging Faceの検索に失敗しました: {error}"))?
}

pub fn run() {
    if let Ok(root) = app_root() {
        let webview_dir = if root.join("data").is_dir() {
            root.join("data").join("webview")
        } else {
            env::temp_dir().join("IrodoriStudioV5-webview")
        };
        env::set_var("WEBVIEW2_USER_DATA_FOLDER", webview_dir);
    }
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(RuntimeState::default())
        .invoke_handler(tauri::generate_handler![
            initialize_app,
            check_environment,
            prepare_runtime,
            acknowledge_notice,
            voices::list_voices,
            voices::get_voice,
            voices::save_voice,
            voices::delete_voice,
            get_tts_config,
            list_installed_models,
            save_tts_config,
            get_tag_palette_prefs,
            save_tag_palette_prefs,
            save_split_mode,
            tags::search_tags,
            server::get_tts_status,
            server::get_diagnostic_report,
            server::start_tts,
            server::stop_tts,
            server::restart_tts,
            generate::generate_speech,
            generate::list_generations,
            generate::favorite_generation,
            generate::unfavorite_generation,
            generate::list_favorites,
            generate::export_favorite,
            generate::open_audio_folder,
            generate::read_audio_base64,
            install_environment,
            install_model,
            search_huggingface_models
        ]);
    let app = builder
        .build(tauri::generate_context!())
        .expect("error while building IrodoriStudio V5");
    app.run(|app_handle, event| {
        if matches!(event, RunEvent::ExitRequested { .. } | RunEvent::Exit) {
            let runtime = app_handle.state::<RuntimeState>();
            if let Ok(paths) = portable_paths() {
                let has_data = Path::new(&paths.data).is_dir();
                let has_process = runtime.process.lock().ok().is_some_and(|g| g.is_some());
                if has_data || has_process {
                    if let Ok(config) = read_tts_config(&paths) {
                        if config.stop_on_exit {
                            let _ = server::stop_process(&runtime, &paths, &config);
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::steps_for_preset;
    use crate::server::server_base_url;
    use serde_json::Value;
    use uuid::Uuid;

    #[test]
    fn only_formats_the_server_cannot_read_are_converted() {
        for name in ["a.wav", "b.mp3", "c.FLAC", "d.ogg", "e.opus"] {
            assert!(!reference_needs_conversion(Path::new(name)), "{name}");
        }
        for name in ["voice memo.m4a", "f.aac", "g.webm", "h.wma", "noext"] {
            assert!(reference_needs_conversion(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn quality_preset_raises_steps_with_a_cap() {
        assert_eq!(steps_for_preset(32, "standard"), 32);
        assert_eq!(steps_for_preset(32, "quality"), 48);
        assert_eq!(steps_for_preset(80, "quality"), 100);
        assert_eq!(steps_for_preset(120, "quality"), 120);
    }

    #[test]
    fn unsupported_precisions_fall_back_to_fp32() {
        let mut config = default_tts_config().unwrap();
        config.model_precision = "int8".to_string();
        config.codec_precision = "bf16".to_string();
        config.model_device = "auto".to_string();
        assert!(enforce_supported_precision(&mut config, false));
        assert_eq!(
            (config.model_precision.as_str(), config.codec_precision.as_str()),
            ("fp32", "fp32")
        );

        config.model_precision = "bf16".to_string();
        config.codec_precision = "bf16".to_string();
        assert!(!enforce_supported_precision(&mut config, true));
        assert_eq!(config.model_precision, "bf16");

        config.model_device = "cpu".to_string();
        assert!(enforce_supported_precision(&mut config, true));
        assert_eq!(config.model_precision, "fp32");
    }

    #[test]
    fn hf_checkpoint_source_splits_quantized_variant() {
        assert_eq!(
            split_hf_checkpoint_source(V5_SMALL_QUANTIZED_MODEL).expect("valid HF source"),
            HfCheckpointSource {
                repo_id: "Aratako/Irodori-TTS-v5-Small-Quantized".to_string(),
                subfolder: Some("int8-weight-only".to_string()),
            }
        );
        assert_eq!(
            split_hf_checkpoint_source(V5_SMALL_MODEL).expect("valid HF source"),
            HfCheckpointSource {
                repo_id: V5_SMALL_MODEL.to_string(),
                subfolder: None,
            }
        );
        assert!(split_hf_checkpoint_source("owner/repository/variant/extra").is_err());
    }

    #[test]
    fn server_base_url_uses_configured_port_8089() {
        let config = default_tts_config().expect("default config");
        assert_eq!(config.port, 8089);
        assert_eq!(server_base_url(&config), "http://127.0.0.1:8089");
    }

    #[test]
    fn portable_config_rebases_old_bundle_paths() {
        let old_root = PathBuf::from(r"C:\old\IrodoriStudioV5");
        let new_root = PathBuf::from(r"D:\new\IrodoriStudioV5");
        let mut config = default_tts_config().expect("default config");
        config.portable_root = None;
        config.server_root = old_root.join("server").to_string_lossy().into_owned();
        config.irodori_root = old_root.join("irodori").to_string_lossy().into_owned();
        config.python_path = old_root
            .join("runtime")
            .join("env")
            .join("Scripts")
            .join("python.exe")
            .to_string_lossy()
            .into_owned();
        config.voices_dir = old_root
            .join("data")
            .join("voices")
            .to_string_lossy()
            .into_owned();

        assert!(rebase_portable_config_paths(&mut config, &new_root));
        assert_eq!(
            config.server_root,
            new_root.join("server").to_string_lossy()
        );
        assert_eq!(
            config.irodori_root,
            new_root.join("irodori").to_string_lossy()
        );
        assert_eq!(
            config.voices_dir,
            new_root.join("data").join("voices").to_string_lossy()
        );
        assert_eq!(
            config.portable_root,
            Some(new_root.to_string_lossy().into_owned())
        );
    }

    #[test]
    fn model_revision_follows_selected_v5_model() {
        let mut config = default_tts_config().expect("default config");
        assert_eq!(config.model, V5_SMALL_QUANTIZED_MODEL);
        assert_eq!(config.model_revision, V5_SMALL_QUANTIZED_REVISION);

        config.model = V5_SMALL_MODEL.to_string();
        config.model_revision = "main".to_string();
        assert!(normalize_model_revision(&mut config));
        assert_eq!(config.model_revision, V5_SMALL_REVISION);
    }

    #[test]
    fn save_json_replaces_existing_file_and_cleans_temporary_files() {
        let root = env::temp_dir().join(format!("irodori-v5-save-json-{}", Uuid::new_v4()));
        let path = root.join("settings.json");
        save_json(&path, &json!({ "value": 1 })).expect("first write");
        save_json(&path, &json!({ "value": 2 })).expect("replacement write");
        let saved: Value = load_json(&path)
            .expect("read saved json")
            .expect("saved json");

        assert_eq!(saved["value"], 2);
        assert!(!path.with_extension("tmp").exists());
        assert!(!path.with_extension("bak").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn v5_config_roundtrips_with_port_8089_and_tag_prefs() {
        let root = env::temp_dir().join(format!("irodori-v5-prefs-{}", Uuid::new_v4()));
        let path = root.join("settings.json");
        let mut config = default_tts_config().expect("default config");
        config.tag_palette_order = vec!["breathy giggle".to_string(), "sigh".to_string()];
        config.pinned_tags = vec![PinnedTag {
            id: "pin-1".to_string(),
            label: "くすくす笑い".to_string(),
            tag: "soft breathy giggle".to_string(),
        }];
        config.split_mode = "newline".to_string();

        save_json(&path, &config).expect("save config");
        let loaded: TtsConfig = load_json(&path)
            .expect("read config")
            .expect("config exists");

        assert_eq!(loaded.port, 8089);
        assert_eq!(loaded.split_mode, "newline");
        assert_eq!(loaded.pinned_tags.len(), 1);
        assert_eq!(loaded.pinned_tags[0].label, "くすくす笑い");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn trial_read_operations_do_not_create_folders_in_fresh_root() {
        let root = env::temp_dir().join(format!("irodori-v5-trial-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp root");
        let paths = PortablePaths {
            data: root.join("data").to_string_lossy().into_owned(),
            voices: root.join("data").join("voices").to_string_lossy().into_owned(),
            favorites: root.join("data").join("favorites").to_string_lossy().into_owned(),
            history: root.join("data").join("history").to_string_lossy().into_owned(),
            temp: root.join("data").join("temp").to_string_lossy().into_owned(),
            models: root.join("models").to_string_lossy().into_owned(),
            logs: root.join("data").join("logs").to_string_lossy().into_owned(),
            root: root.to_string_lossy().into_owned(),
        };

        let config = read_tts_config(&paths).expect("read default config");
        assert_eq!(config.port, DEFAULT_PORT);
        let voices = voices::load_voices(&paths).expect("load default voice");
        assert_eq!(voices.len(), 1);
        assert_eq!(voices[0].id, "none");
        let history = generate::load_generations(&paths).expect("load empty history");
        assert!(history.is_empty());
        cleanup_on_startup(&paths);

        for folder in ["data", "runtime", "irodori", "server", "models", "licenses"] {
            assert!(
                !root.join(folder).exists(),
                "folder should not exist on trial launch: {folder}"
            );
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn diagnostic_report_is_read_only_and_hides_api_key() {
        let root = env::temp_dir().join(format!("irodori-v5-diag-{}", Uuid::new_v4()));
        fs::create_dir_all(&root).expect("create temp root");
        let paths = PortablePaths {
            data: root.join("data").to_string_lossy().into_owned(),
            voices: root.join("data").join("voices").to_string_lossy().into_owned(),
            favorites: root.join("data").join("favorites").to_string_lossy().into_owned(),
            history: root.join("data").join("history").to_string_lossy().into_owned(),
            temp: root.join("data").join("temp").to_string_lossy().into_owned(),
            models: root.join("models").to_string_lossy().into_owned(),
            logs: root.join("data").join("logs").to_string_lossy().into_owned(),
            root: root.to_string_lossy().into_owned(),
        };

        let fresh_report = server::build_diagnostic_report(&paths, None);
        assert!(fresh_report.contains("IrodoriStudio V5"));
        assert!(fresh_report.contains("[PC環境]"));
        assert!(!root.join("data").exists());

        let mut config = default_tts_config().expect("default config");
        config.api_key = "super-secret-token-xyz".to_string();
        save_json(&json_path(&paths, "settings.json"), &config).expect("save settings");

        let report_with_cfg = server::build_diagnostic_report(&paths, None);
        assert!(!report_with_cfg.contains("super-secret-token-xyz"));
        let _ = fs::remove_dir_all(root);
    }
}
