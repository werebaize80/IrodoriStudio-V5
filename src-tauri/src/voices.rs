use crate::{
    convert_reference_to_wav, ensure_directories, iso_now, load_json, path_is_within,
    portable_paths, reference_needs_conversion, remove_created_files, safe_file_name, save_json,
    PortablePaths, Upload, Voice, VoiceDraft, BASE64,
};
use base64::Engine;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const MAX_VOICE_ICON_BYTES: usize = 5 * 1024 * 1024;

pub fn default_voice() -> Voice {
    Voice {
        id: "none".to_string(),
        name: "VoiceDesign（参照なし）".to_string(),
        icon_path: None,
        icon_data_url: None,
        voice_caption: "落ち着いた自然な声".to_string(),
        references: Vec::new(),
        updated_at: iso_now(),
    }
}

fn image_format(value: &str) -> Option<(&'static str, &'static str)> {
    let extension = Path::new(value)
        .extension()
        .and_then(|extension| extension.to_str())?
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" => Some(("image/png", "png")),
        "jpg" | "jpeg" => Some(("image/jpeg", "jpg")),
        "webp" => Some(("image/webp", "webp")),
        "gif" => Some(("image/gif", "gif")),
        "bmp" => Some(("image/bmp", "bmp")),
        _ => None,
    }
}

pub fn resolve_voice_file(value: &str, voices_dir: &Path) -> Option<PathBuf> {
    let raw = PathBuf::from(value);
    let mut candidates = vec![raw.clone()];
    if !raw.is_absolute() {
        candidates.push(voices_dir.join(&raw));
        if let Some(file_name) = raw.file_name() {
            candidates.push(voices_dir.join(file_name));
        }
    } else if let Some(file_name) = raw.file_name() {
        candidates.push(voices_dir.join(file_name));
    }
    candidates
        .into_iter()
        .find(|candidate| candidate.is_file() && path_is_within(candidate, voices_dir))
}

fn normalize_voice_file_reference(value: &str, voices_dir: &Path) -> Option<String> {
    resolve_voice_file(value, voices_dir).and_then(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string)
    })
}

fn load_voice_icon_data(value: &str, voices_dir: &Path) -> Option<String> {
    let (mime, _) = image_format(value)?;
    let path = resolve_voice_file(value, voices_dir)?;
    let bytes = fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > MAX_VOICE_ICON_BYTES {
        return None;
    }
    Some(format!("data:{mime};base64,{}", BASE64.encode(bytes)))
}

fn hydrate_voice_icon(voice: &mut Voice, voices_dir: &Path) {
    voice.icon_data_url = voice
        .icon_path
        .as_deref()
        .and_then(|path| load_voice_icon_data(path, voices_dir));
}

fn save_voice_catalog(voices_dir: &Path, voices: &[Voice]) -> Result<(), String> {
    let storage = voices
        .iter()
        .cloned()
        .map(|mut voice| {
            voice.icon_data_url = None;
            voice
        })
        .collect::<Vec<_>>();
    save_json(&voices_dir.join("studio-voices.json"), &storage)
}

fn write_voice_aliases(voices_dir: &Path, voices: &[Voice]) -> Result<(), String> {
    let mut aliases = Map::new();
    for voice in voices
        .iter()
        .filter(|voice| voice.id != "none" && !voice.references.is_empty())
    {
        let files: Vec<String> = voice
            .references
            .iter()
            .filter_map(|path| {
                Path::new(path)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(str::to_string)
            })
            .collect();
        if files.len() == 1 {
            aliases.insert(voice.id.clone(), Value::String(files[0].clone()));
        } else if !files.is_empty() {
            aliases.insert(voice.id.clone(), json!({ "ref_wavs": files }));
        }
    }
    save_json(&voices_dir.join("voices.json"), &aliases)
}

pub fn load_voices(paths: &PortablePaths) -> Result<Vec<Voice>, String> {
    let voices_dir = PathBuf::from(&paths.voices);
    let path = voices_dir.join("studio-voices.json");
    let catalog_existed = path.is_file();
    let mut voices = load_json::<Vec<Voice>>(&path)?.unwrap_or_default();
    let mut changed = false;
    if !voices.iter().any(|voice| voice.id == "none") {
        voices.insert(0, default_voice());
        changed = true;
    }
    for voice in &mut voices {
        if let Some(icon_path) = voice.icon_path.clone() {
            if let Some(relative) = normalize_voice_file_reference(&icon_path, &voices_dir) {
                if voice.icon_path.as_deref() != Some(relative.as_str()) {
                    voice.icon_path = Some(relative);
                    changed = true;
                }
            }
        }
        let references = voice
            .references
            .iter()
            .map(|reference| {
                if let Some(relative) = normalize_voice_file_reference(reference, &voices_dir) {
                    if relative != *reference {
                        changed = true;
                    }
                    relative
                } else {
                    reference.clone()
                }
            })
            .collect();
        voice.references = references;
        for reference in &mut voice.references {
            let Some(ref_path) = resolve_voice_file(reference, &voices_dir) else {
                continue;
            };
            if !reference_needs_conversion(&ref_path) {
                continue;
            }
            if let Ok(converted) = convert_reference_to_wav(&PathBuf::from(&paths.root), &ref_path)
            {
                if let Some(relative) =
                    normalize_voice_file_reference(&converted.to_string_lossy(), &voices_dir)
                {
                    *reference = relative;
                    changed = true;
                }
            }
        }
        hydrate_voice_icon(voice, &voices_dir);
    }
    if changed && catalog_existed {
        let _ = save_voice_catalog(&voices_dir, &voices);
    }
    Ok(voices)
}

#[tauri::command]
pub fn list_voices() -> Result<Vec<Voice>, String> {
    load_voices(&portable_paths()?)
}

#[tauri::command(rename_all = "camelCase")]
pub fn get_voice(voice_id: String) -> Result<Voice, String> {
    load_voices(&portable_paths()?).map(|voices| {
        voices
            .into_iter()
            .find(|voice| voice.id == voice_id)
            .ok_or_else(|| "ボイスが見つかりません。".to_string())
    })?
}

#[tauri::command(rename_all = "camelCase")]
pub fn save_voice(
    voice: VoiceDraft,
    uploads: Vec<Upload>,
    icon: Option<Upload>,
) -> Result<Voice, String> {
    if voice.name.trim().is_empty() {
        return Err("ボイス名を入力してください。".to_string());
    }
    let paths = ensure_directories()?;
    let voices_dir = PathBuf::from(&paths.voices);
    let mut voices = load_voices(&paths)?;
    let previous_voices = voices.clone();
    let mut created_files = Vec::new();
    let id = voice
        .id
        .unwrap_or_else(|| format!("voice-{}", &Uuid::new_v4().to_string()[..8]));
    let previous_icon = voices
        .iter()
        .find(|item| item.id == id)
        .and_then(|item| item.icon_path.clone());
    let mut references = voice
        .references
        .into_iter()
        .filter_map(|path| {
            normalize_voice_file_reference(&path, &voices_dir)
                .or_else(|| Path::new(&path).is_file().then_some(path))
        })
        .collect::<Vec<_>>();
    for upload in uploads {
        let filename = format!(
            "{}-{}-{}",
            id,
            &Uuid::new_v4().to_string()[..8],
            safe_file_name(&upload.name)
        );
        let path = voices_dir.join(filename);
        let bytes = match BASE64
            .decode(&upload.data)
            .map_err(|error| format!("音声データを読めない: {error}"))
        {
            Ok(bytes) => bytes,
            Err(error) => {
                remove_created_files(&created_files);
                return Err(error);
            }
        };
        if let Err(error) = fs::write(&path, bytes) {
            let _ = fs::remove_file(&path);
            remove_created_files(&created_files);
            return Err(error.to_string());
        }
        let path = if reference_needs_conversion(&path) {
            match convert_reference_to_wav(&PathBuf::from(&paths.root), &path) {
                Ok(converted) => converted,
                Err(error) => {
                    let _ = fs::remove_file(&path);
                    remove_created_files(&created_files);
                    return Err(error);
                }
            }
        } else {
            path
        };
        created_files.push(path.clone());
        references.push(
            path.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("audio.wav")
                .to_string(),
        );
    }
    let mut icon_path = voice
        .icon_path
        .map(|path| normalize_voice_file_reference(&path, &voices_dir).unwrap_or(path));
    if let Some(upload) = icon {
        let (_, extension) = match image_format(&upload.name) {
            Some(format) => format,
            None => {
                remove_created_files(&created_files);
                return Err(
                    "アイコン画像はPNG、JPG、WEBP、GIF、BMPのいずれかを選択してください。"
                        .to_string(),
                );
            }
        };
        let bytes = match BASE64.decode(&upload.data) {
            Ok(bytes) => bytes,
            Err(error) => {
                remove_created_files(&created_files);
                return Err(format!("アイコン画像を読み込めません: {error}"));
            }
        };
        if bytes.is_empty() || bytes.len() > MAX_VOICE_ICON_BYTES {
            remove_created_files(&created_files);
            return Err("アイコン画像は5MB以下にしてください。".to_string());
        }
        let path = voices_dir.join(format!(
            "{id}-icon-{}.{}",
            &Uuid::new_v4().to_string()[..8],
            extension
        ));
        if let Err(error) = fs::write(&path, bytes) {
            let _ = fs::remove_file(&path);
            remove_created_files(&created_files);
            return Err(error.to_string());
        }
        created_files.push(path.clone());
        icon_path = Some(
            path.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("icon.png")
                .to_string(),
        );
    }
    let mut saved = Voice {
        id: id.clone(),
        name: voice.name.trim().to_string(),
        icon_path,
        icon_data_url: None,
        voice_caption: voice.voice_caption,
        references,
        updated_at: iso_now(),
    };
    hydrate_voice_icon(&mut saved, &voices_dir);
    if let Some(index) = voices.iter().position(|item| item.id == id) {
        voices[index] = saved.clone();
    } else {
        voices.push(saved.clone());
    }
    if let Err(error) = save_voice_catalog(&voices_dir, &voices) {
        remove_created_files(&created_files);
        return Err(error);
    }
    if let Err(error) = write_voice_aliases(&voices_dir, &voices) {
        let _ = save_voice_catalog(&voices_dir, &previous_voices);
        let _ = write_voice_aliases(&voices_dir, &previous_voices);
        remove_created_files(&created_files);
        return Err(error);
    }
    if let Some(previous) = previous_icon {
        if let Some(previous_path) = resolve_voice_file(&previous, &voices_dir) {
            let current_icon = saved
                .icon_path
                .as_deref()
                .and_then(|path| resolve_voice_file(path, &voices_dir));
            if Some(previous_path.clone()) != current_icon {
                let _ = fs::remove_file(previous_path);
            }
        }
    }
    Ok(saved)
}

#[tauri::command(rename_all = "camelCase")]
pub fn delete_voice(voice_id: String) -> Result<(), String> {
    if voice_id == "none" {
        return Err("VoiceDesignは削除できません。".to_string());
    }
    let paths = ensure_directories()?;
    let voices_dir = PathBuf::from(&paths.voices);
    let mut voices = load_voices(&paths)?;
    let Some(removed) = voices.iter().find(|voice| voice.id == voice_id).cloned() else {
        return Err("ボイスが見つかりません。".to_string());
    };
    voices.retain(|voice| voice.id != voice_id);
    save_voice_catalog(&voices_dir, &voices)?;
    write_voice_aliases(&voices_dir, &voices)?;
    for reference in removed.references {
        if let Some(path) = resolve_voice_file(&reference, &voices_dir) {
            let _ = fs::remove_file(path);
        }
    }
    if let Some(icon) = removed.icon_path {
        if let Some(path) = resolve_voice_file(&icon, &voices_dir) {
            let _ = fs::remove_file(path);
        }
    }
    Ok(())
}
