use std::collections::BTreeMap;
use serde_json::{json, Value};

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
            if path.contains("whisper") || path.contains("ggml-") {
                "audio"
            } else if path.contains("realesrgan") || path.contains("swinir") || path.contains("upscale") {
                "upscale"
            } else if path.contains("ocr") || path.contains("docling") || path.contains("paddle") {
                "ocr"
            } else if path.contains("ddcolor") || path.contains("deoldify") || path.contains("colorize") {
                "restoration"
            } else {
                "custom"
            }
        }
    }
}

fn engine_for(kind: &str) -> &'static str {
    match kind {
        "image" => "stable-diffusion.cpp",
        "audio" => "whisper.cpp",
        "vlm" => "llama.cpp-omni",
        "upscale" | "ocr" | "restoration" => "onnxruntime",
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
        let kind = catalog_kind(group[0]);
        let engine = engine_for(kind);
        let bytes: u64 = group.iter().map(|f| f.size_bytes).sum();
        let size_gb = bytes as f64 / 1_000_000_000.0;
        let need = match kind {
            "vlm" => 12.0,
            "image" => 8.0,
            "audio" => 2.0,
            _ => 1.0,
        };
        let entry = custom.iter().find(|c| c["id"].as_str() == Some(id));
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
            "size_mb": (bytes / 1_000_000) as u64,
            "size_bytes": bytes,
            "estimated_ram_gb": need,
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
        let state_name = progress.as_ref().map(|p| p.state.clone()).unwrap_or_else(|| "idle".into());
        let percent = progress.as_ref().map(|p| p.percent).unwrap_or(0);
        let error = progress.as_ref().map(|p| p.error.clone()).unwrap_or_default();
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
        let root = std::env::temp_dir().join(format!("lw-cat-{stamp}"));
        std::fs::create_dir_all(root.join("DreamShaper_8")).unwrap();
        std::fs::write(root.join("DreamShaper_8").join("model.safetensors"), b"12345").unwrap();
        std::fs::write(root.join("ggml-tiny.bin"), b"123").unwrap();
        let mut state = AppState::new(root.clone());
        state.model_manager = Arc::new(ModelManager::new(
            root.clone(),
            root.join("custom.json"),
        ));
        (state, root)
    }

    #[test]
    fn groups_files_and_labels_kinds() {
        let (state, root) = state();
        let value = catalog_json(&state, &CompatibilityProfile::local());
        let models = value["models"].as_array().unwrap();
        assert_eq!(models.len(), 2);
        let dream = models.iter().find(|m| m["id"] == "DreamShaper_8").unwrap();
        assert_eq!(dream["kind"], "image");
        assert_eq!(dream["installed"], true);
        let whisper = models.iter().find(|m| m["id"] == "ggml-tiny.bin").unwrap();
        assert_eq!(whisper["kind"], "audio");
        assert_eq!(value["kinds"].as_array().unwrap().len(), 7);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn custom_entries_appear_before_download() {
        let (mut state, root) = state();
        let manager = Arc::new(ModelManager::new(root.clone(), root.join("custom.json")));
        manager
            .add("remote", "image", "https://example.invalid/a.gguf", "Remote")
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
