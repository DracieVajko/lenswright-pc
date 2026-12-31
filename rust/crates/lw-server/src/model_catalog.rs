use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

use lw_engine::{discover, ModelFile, ModelKind};

use crate::{catalogue::CompatibilityProfile, AppState};

/// Labels the WebUI and Python app use for the Models tab groups.
pub fn kind_labels() -> Value {
    json!([
        {"id": "image", "label": "Image generation"},
        {"id": "audio", "label": "Transcription (Whisper)"},
        {"id": "upscale", "label": "Upscale"},
        {"id": "ocr", "label": "OCR / document"},
        {"id": "restoration", "label": "Restoration"},
        {"id": "vlm", "label": "Vision-language (VLM)"},
        {"id": "tts", "label": "Text to speech"},
        {"id": "custom", "label": "Custom (own URL)"}
    ])
}

fn group_id(file: &ModelFile) -> String {
    match file.id.split_once('/') {
        Some((head, _)) => head.to_string(),
        None => file.id.clone(),
    }
}

fn catalog_kind(file: &ModelFile) -> &'static str {
    match file.kind {
        ModelKind::Diffusion => "image",
        ModelKind::Les => "vlm",
        ModelKind::Other => {
            let path = file.id.to_ascii_lowercase();
            if path.contains("whisper") || path.contains("ggml-") || path.contains("qwen3-asr") {
                "audio"
            } else if lw_engine::is_voice_model(Path::new(&file.id)) {
                "tts"
            } else if path.contains("realesrgan")
                || path.contains("swinir")
                || path.contains("upscale")
            {
                "upscale"
            } else if path.contains("ocr") || path.contains("docling") || path.contains("paddle") {
                "ocr"
            } else if path.contains("ddcolor")
                || path.contains("deoldify")
                || path.contains("colorize")
            {
                "restoration"
            } else {
                "custom"
            }
        }
    }
}

fn engine_for(kind: &str) -> &'static str {
    match kind {
        "image" | "upscale" => "stable-diffusion.cpp",
        "audio" => "whisper.cpp",
        "vlm" => "llama.cpp-omni",
        // Kept on the disk, but no built-in engine runs these files.
        "ocr" | "restoration" => "none",
        _ => "custom",
    }
}

/// Installed models grouped by their model folder, plus custom registry entries.
/// This is the shape `/v1/models/catalog` is expected to return:
/// `{models: [...], kinds: [...]}`.
pub fn catalog_json(state: &AppState, profile: &CompatibilityProfile) -> Value {
    let files = discover(&state.models_dir);
    let mut groups: BTreeMap<String, Vec<&ModelFile>> = BTreeMap::new();
    for file in &files {
        groups.entry(group_id(file)).or_default().push(file);
    }

    let custom = state.model_manager.list_custom();
    let custom_ids: std::collections::HashSet<String> = custom
        .iter()
        .filter_map(|c| c["id"].as_str().map(|s| s.to_string()))
        .collect();

    let mut models = Vec::new();
    for (id, group) in &groups {
        let entry = custom.iter().find(|c| c["id"].as_str() == Some(id));
        let has_projector = group.iter().any(|f| {
            f.id.to_ascii_lowercase().contains("mmproj") || matches!(f.kind, ModelKind::Les)
        });
        let file_kind = if has_projector {
            // A GGUF + mmproj pair runs on llama.cpp-omni (LES): OCR/VLM, never
            // an image generation model.
            let lower = group
                .iter()
                .map(|f| f.id.to_ascii_lowercase())
                .collect::<Vec<_>>()
                .join(" ");
            if lower.contains("qwen3-asr") {
                "audio"
            } else if lw_engine::is_voice_model(Path::new(&lower)) {
                "tts"
            } else if lower.contains("docling") || lower.contains("ocr") || lower.contains("paddle")
            {
                "ocr"
            } else {
                "vlm"
            }
        } else {
            catalog_kind(group[0])
        };
        let saved = state.model_manager.status(id);
        let kind = entry
            .and_then(|e| e["kind"].as_str())
            .filter(|k| !k.is_empty())
            // Written when the app downloaded it; still there when the models
            // stay and the app is installed again.
            .or_else(|| saved["kind"].as_str().filter(|k| !k.is_empty()))
            .unwrap_or(file_kind);
        let engine = if has_projector {
            "llama.cpp-omni"
        } else {
            engine_for(kind)
        };
        let bytes: u64 = group.iter().map(|f| f.size_bytes).sum();
        let size_gb = bytes as f64 / 1_000_000_000.0;
        // Weights plus a fixed runtime overhead, not a blanket constant: a
        // 2 GB checkpoint does not need 8 GB of RAM.
        let overhead = match kind {
            "vlm" | "image" => 2.0,
            "audio" => 1.0,
            _ => 0.5,
        };
        let need = ((size_gb * 1.2 + overhead).max(2.0) * 10.0).round() / 10.0;
        let gguf = group
            .iter()
            .filter(|f| f.id.to_ascii_lowercase().ends_with(".gguf"))
            .filter(|f| !f.id.to_ascii_lowercase().contains("mmproj"))
            .max_by_key(|f| f.size_bytes)
            .and_then(|f| lw_gguf::Gguf::read(&f.path).ok());
        let quant = gguf.as_ref().map(|g| g.quant()).unwrap_or("unknown");
        let architecture = gguf.as_ref().and_then(|g| g.architecture()).unwrap_or("");
        let context_length = gguf.as_ref().and_then(|g| g.context_length());
        let parameter_count = gguf.as_ref().map(|g| g.parameter_count()).unwrap_or(0);
        models.push(json!({
            "id": id,
            "object": "model",
            "owned_by": "lenswright",
            "kind": kind,
            "kind_label": kind_labels()
                .as_array()
                .and_then(|all| all.iter().find(|k| k["id"] == kind))
                .and_then(|k| k["label"].as_str())
                .unwrap_or(kind),
            "engine": engine,
            "label": entry.and_then(|e| e["label"].as_str()).unwrap_or(id),
            "description": format!("{} file(s) on disk", group.len()),
            "size_gb": (size_gb * 100.0).round() / 100.0,
            "size_mb": bytes / 1_000_000,
            "size_bytes": bytes,
            "estimated_ram_gb": need,
            "quant": quant,
            "architecture": architecture,
            "context_length": context_length,
            "parameter_count": parameter_count,
            "installed": true,
            "available": true,
            "path": state.models_dir.join(id).display().to_string(),
            "installed_gb": (size_gb * 100.0).round() / 100.0,
            "install_state": "idle",
            "install_progress": 0,
            "install_error": "",
            "has_source": entry.and_then(|e| e["url"].as_str()).is_some(),
            "downloadable": entry.and_then(|e| e["url"].as_str()).is_some(),
            "runs_on_device": true,
            "custom": custom_ids.contains(id),
            "compatibility": profile.evaluate(Some(size_gb), Some(need), engine),
        }));
    }

    // Custom entries that were added but not downloaded yet still belong in
    // the list so the UI can offer Install/Stop.
    for entry in &custom {
        let id = entry["id"].as_str().unwrap_or("");
        if id.is_empty() || groups.contains_key(id) {
            continue;
        }
        let progress = state.model_manager.progress(id);
        let state_name = progress
            .as_ref()
            .map(|p| p.state.clone())
            .unwrap_or_else(|| "idle".into());
        let percent = progress.as_ref().map(|p| p.percent).unwrap_or(0);
        let error = progress
            .as_ref()
            .map(|p| p.error.clone())
            .unwrap_or_default();
        let kind = entry["kind"].as_str().unwrap_or("custom");
        models.push(json!({
            "id": id,
            "object": "model",
            "owned_by": "lenswright",
            "kind": kind,
            "kind_label": kind,
            "engine": entry["engine"],
            "label": entry["label"],
            "description": "custom URL",
            "size_gb": 0.0,
            "size_mb": 0,
            "size_bytes": 0,
            "estimated_ram_gb": 0.0,
            "installed": false,
            "available": false,
            "path": state.models_dir.join(id).display().to_string(),
            "installed_gb": 0.0,
            "install_state": state_name,
            "install_progress": percent,
            "install_error": error,
            "has_source": true,
            "downloadable": true,
            "runs_on_device": true,
            "custom": true,
        }));
    }

    json!({"models": models, "kinds": kind_labels()})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ModelManager;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn state() -> (AppState, PathBuf) {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("lenswright-cat-{stamp}"));
        std::fs::create_dir_all(root.join("DreamShaper_8")).unwrap();
        std::fs::write(
            root.join("DreamShaper_8").join("model.safetensors"),
            b"12345",
        )
        .unwrap();
        std::fs::write(root.join("ggml-tiny.bin"), b"123").unwrap();
        let pair = root.join("granite-docling-gguf");
        std::fs::create_dir_all(&pair).unwrap();
        std::fs::write(pair.join("granite-docling-258M-BF16.gguf"), b"1234").unwrap();
        std::fs::write(pair.join("mmproj-model-f16.gguf"), b"12").unwrap();
        let speech = root.join("qwen3-asr-1.7b");
        std::fs::create_dir_all(&speech).unwrap();
        std::fs::write(speech.join("Qwen3-ASR-1.7B-BF16.gguf"), b"1234").unwrap();
        std::fs::write(speech.join("mmproj-Qwen3-ASR-1.7B-BF16.gguf"), b"12").unwrap();
        let voice = root.join("zonos3-mini-tts");
        std::fs::create_dir_all(&voice).unwrap();
        std::fs::write(voice.join("ZONOS3-Mini-Q8_0.gguf"), b"1234").unwrap();
        std::fs::write(voice.join("mmproj-ZONOS3-Mini-F32.gguf"), b"12").unwrap();
        let larger = root.join("realesrgan-anime");
        std::fs::create_dir_all(&larger).unwrap();
        std::fs::write(larger.join("RealESRGAN_x4plus_anime_6B.pth"), b"1").unwrap();
        // Only the note written at the download says what this one is.
        let noted = root.join("x4-tool");
        std::fs::create_dir_all(&noted).unwrap();
        std::fs::write(noted.join("tool.pth"), b"1").unwrap();
        std::fs::write(
            noted.join(".READY"),
            r#"{"id": "x4-tool", "kind": "upscale", "files": [{"path": "tool.pth"}]}"#,
        )
        .unwrap();
        let mut state = AppState::new(root.clone());
        state.model_manager = Arc::new(ModelManager::new(root.clone(), root.join("custom.json")));
        (state, root)
    }

    #[test]
    fn groups_files_and_labels_kinds() {
        let (state, root) = state();
        let value = catalog_json(&state, &CompatibilityProfile::local());
        let models = value["models"].as_array().unwrap();
        assert_eq!(models.len(), 7);
        // Not offered for describing pictures.
        let voice = models
            .iter()
            .find(|m| m["id"] == "zonos3-mini-tts")
            .unwrap();
        assert_eq!(voice["kind"], "tts");
        for id in ["realesrgan-anime", "x4-tool"] {
            let larger = models.iter().find(|m| m["id"] == id).unwrap();
            assert_eq!(larger["kind"], "upscale", "{id}");
            assert_eq!(larger["engine"], "stable-diffusion.cpp", "{id}");
        }
        let speech = models.iter().find(|m| m["id"] == "qwen3-asr-1.7b").unwrap();
        assert_eq!(speech["kind"], "audio");
        let dream = models.iter().find(|m| m["id"] == "DreamShaper_8").unwrap();
        assert_eq!(dream["kind"], "image");
        assert_eq!(dream["installed"], true);
        let whisper = models.iter().find(|m| m["id"] == "ggml-tiny.bin").unwrap();
        assert_eq!(whisper["kind"], "audio");
        let docling = models
            .iter()
            .find(|m| m["id"] == "granite-docling-gguf")
            .unwrap();
        assert_eq!(docling["kind"], "ocr");
        assert_eq!(value["kinds"].as_array().unwrap().len(), 8);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn custom_entries_appear_before_download() {
        let (mut state, root) = state();
        let manager = Arc::new(ModelManager::new(root.clone(), root.join("custom.json")));
        manager
            .add(
                "remote",
                "image",
                "https://example.invalid/a.gguf",
                "Remote",
            )
            .unwrap();
        state.model_manager = manager;
        let value = catalog_json(&state, &CompatibilityProfile::local());
        let remote = value["models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == "remote")
            .unwrap();
        assert_eq!(remote["installed"], false);
        assert_eq!(remote["has_source"], true);
        std::fs::remove_dir_all(root).unwrap();
    }
}
