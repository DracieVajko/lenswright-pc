use std::fs;
use std::path::{Path, PathBuf};

/// Extensions the server knows how to hand to an engine.
pub const MODEL_EXTENSIONS: &[&str] = &[
    "gguf",
    "safetensors",
    "onnx",
    "ckpt",
    "pt",
    "pth",
    "bin",
    "litertlm",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModelKind {
    /// Image checkpoints for stable-diffusion.cpp or ONNX Runtime.
    Diffusion,
    /// GGUF + mmproj for llama.cpp-omni (LES / MiniCPM-V).
    Les,
    /// Anything else on disk (Whisper, NCNN, OCR, TTS...).
    Other,
}

impl ModelKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ModelKind::Diffusion => "image",
            ModelKind::Les => "les",
            ModelKind::Other => "custom",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModelFile {
    /// Relative path with forward slashes; stable across machines.
    pub id: String,
    pub path: PathBuf,
    pub kind: ModelKind,
    pub size_bytes: u64,
}

/// A model that reads text aloud, by the names of its file and folders.
pub fn is_voice_model(path: &Path) -> bool {
    const VOICES: &[&str] = &[
        "drama3", "drama-3", "s2-pro", "zonos", "voxcpm", "kokoro", "-tts",
    ];
    let path = path.to_string_lossy().to_ascii_lowercase();
    VOICES.iter().any(|name| path.contains(name))
}

pub fn classify(path: &Path) -> ModelKind {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let parent = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let whole = path.to_string_lossy().to_ascii_lowercase();
    // Speech models are listed by their own entry, never as a chat model.
    if whole.contains("qwen3-asr") || is_voice_model(path) {
        return ModelKind::Other;
    }
    if name.contains("mmproj")
        // A whole word: "realesrgan" is not one of them.
        || parent
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word == "les")
        || parent.contains("minicpm")
        || name.contains("minicpm")
    {
        return ModelKind::Les;
    }
    // OCR / VLM / speech checkpoints share the gguf/safetensors extension with
    // diffusion models; they must not be offered as image generation models.
    const NOT_DIFFUSION: &[&str] = &[
        "docling",
        "ocr",
        "whisper",
        "ggml-",
        "smolvlm",
        "moondream",
        "llava",
        "qwen2-vl",
        "qwen2.5-vl",
        "qwen3-vl",
        "gemma-3",
        "granite-vision",
        "phi-3-vision",
        "pixtral",
        "internvl",
        "vlm",
        "granite-speech",
        "qwen3-asr",
    ];
    if NOT_DIFFUSION.iter().any(|needle| whole.contains(needle)) {
        return ModelKind::Other;
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "gguf" | "safetensors" | "ckpt" => ModelKind::Diffusion,
        // ONNX is shared by diffusion, upscale and colorize. A path that
        // names a diffusion model (any ancestor, not just the parent) is the
        // only safe signal.
        "onnx"
            if ["lcm", "diffus", "stable-diffusion", "dreamshaper", "unet"]
                .iter()
                .any(|needle| whole.contains(needle)) =>
        {
            ModelKind::Diffusion
        }
        _ => ModelKind::Other,
    }
}

/// Walk `root` and list every file with a known model extension.
///
/// Hidden directories (`.staging`, `.cache`) are skipped, and the order is
/// deterministic (relative id) so API output and tests are stable.
pub fn discover(root: &Path) -> Vec<ModelFile> {
    let mut out = Vec::new();
    walk(root, root, &mut out, 0);
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<ModelFile>, depth: usize) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            walk(root, &path, out, depth + 1);
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !MODEL_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let id = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push(ModelFile {
            id,
            kind: classify(&path),
            path,
            size_bytes,
        });
    }
}

/// Find the chat model + projector pair in `dir`.
///
/// The LCO repack is preferred by name, then the largest non-mmproj GGUF.
/// For the projector the exact chat file wins over the OCR `4x` one, which is
/// not interchangeable (the same rule as the Android engine).
pub fn find_les_pair(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    if !dir.is_dir() {
        return None;
    }
    let mut ggufs = Vec::new();
    collect_gguf(dir, &mut ggufs, 0);
    let is_mmproj = |p: &Path| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.to_ascii_lowercase().contains("mmproj"))
            .unwrap_or(false)
    };
    let model = ggufs
        .iter()
        .filter(|p| !is_mmproj(p))
        .find(|p| {
            let n = p
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_ascii_lowercase();
            n.starts_with("lco-") || n.contains("q3gud") || n.contains("-les")
        })
        .cloned()
        .or_else(|| {
            ggufs
                .iter()
                .filter(|p| !is_mmproj(p))
                .max_by_key(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
                .cloned()
        })?;
    let mmprojs: Vec<PathBuf> = ggufs.drain(..).filter(|p| is_mmproj(p)).collect();
    let mmproj = mmprojs
        .iter()
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.eq_ignore_ascii_case("mmproj-model-f16.gguf"))
                .unwrap_or(false)
        })
        .or_else(|| {
            mmprojs.iter().find(|p| {
                !p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .contains("4x")
            })
        })
        .or_else(|| mmprojs.first())
        .cloned()?;
    Some((model, mmproj))
}

fn collect_gguf(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_gguf(&path, out, depth + 1);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("gguf"))
            .unwrap_or(false)
        {
            out.push(path);
        }
    }
}

/// Single-file diffusion checkpoints under `root` (mmproj excluded).
pub fn find_sd_weights(root: &Path) -> Vec<PathBuf> {
    discover(root)
        .into_iter()
        .filter(|m| {
            matches!(m.kind, ModelKind::Diffusion)
                && !m.id.to_ascii_lowercase().contains("mmproj")
                && matches!(
                    m.path.extension().and_then(|e| e.to_str()).unwrap_or(""),
                    "gguf" | "safetensors" | "ckpt" | "pt"
                )
        })
        .map(|m| m.path)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp(name: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("lenswright-engine-{name}-{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn classifies_known_checkpoints() {
        assert_eq!(classify(Path::new("a/sd15.gguf")), ModelKind::Diffusion);
        assert_eq!(
            classify(Path::new("a/mmproj-model-f16.gguf")),
            ModelKind::Les
        );
        assert_eq!(classify(Path::new("a/ggml-base.bin")), ModelKind::Other);
        assert_eq!(
            classify(Path::new("models/lcm-dreamshaper/unet/model.onnx")),
            ModelKind::Diffusion
        );
        assert_eq!(
            classify(Path::new(
                "granite-docling-gguf/granite-docling-258M-BF16.gguf"
            )),
            ModelKind::Other
        );
        assert_eq!(
            classify(Path::new("smolvlm-256m/SmolVLM-256M-Instruct-Q8_0.gguf")),
            ModelKind::Other
        );
        assert_eq!(
            classify(Path::new("ibm-granite/granite-speech-3.3-2b.gguf")),
            ModelKind::Other
        );
    }

    #[test]
    fn discovers_files_with_stable_ids() {
        let dir = tmp("discover");
        fs::create_dir_all(dir.join("nested")).unwrap();
        fs::write(dir.join("a.gguf"), b"a").unwrap();
        fs::write(dir.join("nested/b.onnx"), b"bb").unwrap();
        fs::write(dir.join("notes.txt"), b"x").unwrap();
        fs::create_dir_all(dir.join(".staging")).unwrap();
        fs::write(dir.join(".staging/c.gguf"), b"c").unwrap();
        let found = discover(&dir);
        let ids: Vec<&str> = found.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["a.gguf", "nested/b.onnx"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn voice_models_are_not_offered_for_pictures() {
        for file in [
            "fish-drama-3-small-tts/drama3-2bpw-k192.gguf",
            "fish-drama-3-small-tts/mmproj-drama3-q8_0.gguf",
            "zonos3-mini-tts/ZONOS3-Mini-Q8_0.gguf",
            "kokoro-82m-tts/mmproj-Kokoro-82M-F16.gguf",
        ] {
            assert!(is_voice_model(Path::new(file)));
            assert_eq!(classify(Path::new(file)), ModelKind::Other, "{file}");
        }
        assert!(!is_voice_model(Path::new("qwen3-vl-2b/Qwen3-VL.gguf")));
    }

    #[test]
    fn finds_the_chat_pair_and_prefers_the_chat_mmproj() {
        let dir = tmp("pair");
        fs::write(dir.join("LCO-MiniCPM-35B.gguf"), vec![0u8; 20]).unwrap();
        fs::write(dir.join("mmproj-model-f16-4x.gguf"), vec![0u8; 4]).unwrap();
        fs::write(dir.join("mmproj-model-f16.gguf"), vec![0u8; 6]).unwrap();
        let (model, mmproj) = find_les_pair(&dir).unwrap();
        assert_eq!(model.file_name().unwrap(), "LCO-MiniCPM-35B.gguf");
        assert_eq!(mmproj.file_name().unwrap(), "mmproj-model-f16.gguf");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sd_weights_exclude_mmproj_and_other_kinds() {
        let dir = tmp("sd");
        fs::write(dir.join("sd15.gguf"), b"x").unwrap();
        fs::write(dir.join("mmproj.gguf"), b"x").unwrap();
        fs::write(dir.join("whisper.bin"), b"x").unwrap();
        let weights = find_sd_weights(&dir);
        assert_eq!(weights.len(), 1);
        assert_eq!(weights[0].file_name().unwrap(), "sd15.gguf");
        fs::remove_dir_all(dir).unwrap();
    }
}
