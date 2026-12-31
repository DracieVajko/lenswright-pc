//! Runtime manifests (loaded from JSON files, never from code) and evidence
//! rules: detection != installation != validation. Benchmarks are append-only
//! records whose measurements can be null, never invented.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

const SCHEMA_VERSION: &str = "1.0";
const SUPPORT_LEVELS: &[&str] = &[
    "DETECTED",
    "API_AVAILABLE",
    "RUNTIME_INSTALLED",
    "INITIALIZED",
    "EXECUTED",
    "VALIDATED",
];
const KINDS: &[&str] = &["image", "llm", "audio"];
const REQUIRED_COMMON: &[&str] = &[
    "kind",
    "model_id",
    "device",
    "runtime",
    "runtime_version",
    "model_sha256",
    "config",
    "started_at",
];

fn is_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    let rest: String = chars.collect();
    !rest.is_empty()
        && rest.len() <= 63
        && rest
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
}

fn strings(value: Option<&Value>, field: &str) -> Result<Vec<String>, String> {
    match value {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) if items.iter().all(|v| v.is_string()) => Ok(items
            .iter()
            .filter_map(|v| v.as_str().map(str::trim))
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()),
        Some(_) => Err(format!("{field} must be a list of strings")),
    }
}

/// Validate a runtime manifest. No engine is loaded or started here.
pub fn validate_manifest(data: &Value) -> Result<Value, String> {
    let obj = data
        .as_object()
        .ok_or("runtime manifest must be a JSON object")?;
    if obj.get("schema_version").and_then(|v| v.as_str()) != Some(SCHEMA_VERSION) {
        return Err(format!(
            "unsupported schema_version: {:?}",
            obj.get("schema_version")
        ));
    }
    let id = obj
        .get("runtime_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if !is_id(id) {
        return Err(format!("invalid runtime_id: {id}"));
    }
    let rtype = obj
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("runtime");
    if !["runtime", "accelerator", "engine"].contains(&rtype) {
        return Err(format!("invalid runtime type: {rtype}"));
    }
    let platforms = strings(obj.get("platforms"), "platforms")?;
    if platforms.is_empty() {
        return Err("platforms must not be empty".into());
    }
    for field in ["probe", "artifact", "install", "license"] {
        if obj.get(field).map(|v| !v.is_object()).unwrap_or(false) {
            return Err(format!("{field} must be an object"));
        }
    }
    if let Some(url) = obj["artifact"].get("url").and_then(|v| v.as_str()) {
        if !url.starts_with("https://") {
            return Err("artifact.url must use https://".into());
        }
    }
    Ok(json!({
        "runtime_id": id,
        "label": obj.get("label").and_then(|v| v.as_str()).unwrap_or(id),
        "version": obj.get("version").and_then(|v| v.as_str()).unwrap_or("unknown"),
        "type": rtype,
        "optional": obj.get("optional").and_then(|v| v.as_bool()).unwrap_or(true),
        "platforms": platforms,
        "support_level": "DETECTED",
        "evidence": ["manifest parsed; no binary or module was loaded"],
    }))
}

fn binary_on_path(name: &str) -> bool {
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path_var)
        .map(|dir| {
            if cfg!(windows) {
                dir.join(format!("{name}.exe"))
            } else {
                dir.join(name)
            }
        })
        .any(|p| p.is_file())
}

pub fn inventory(manifests: &[PathBuf]) -> Value {
    let mut rows = Vec::new();
    for path in manifests {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let Ok(manifest) = validate_manifest(&value) else {
            continue;
        };
        let probe = &value["probe"];
        let command = probe.get("command").and_then(|v| v.as_str()).unwrap_or("");
        let detected = if command.is_empty() {
            false
        } else {
            binary_on_path(command)
        };
        let mut row = manifest;
        if let Some(obj) = row.as_object_mut() {
            obj.insert("detected".into(), json!(detected));
            obj.insert(
                "support_level".into(),
                json!(if detected { "DETECTED" } else { "NOT_DETECTED" }),
            );
        }
        rows.push(row);
    }
    json!({
        "schema_version": SCHEMA_VERSION,
        "support_levels": SUPPORT_LEVELS,
        "runtimes": rows,
        "count": rows.len(),
    })
}

pub fn manifest_catalog() -> Value {
    json!({
        "manifests": [
            {
                "runtime_id": "stable-diffusion.cpp",
                "label": "stable-diffusion.cpp",
                "type": "engine",
                "optional": true,
                "platforms": ["windows", "linux", "macos", "android"],
                "artifact": {"url": "https://github.com/leejet/stable-diffusion.cpp"},
                "license": {"id": "MIT"},
            },
            {
                "runtime_id": "llama.cpp-omni",
                "label": "llama.cpp-omni (LES)",
                "type": "engine",
                "optional": true,
                "platforms": ["linux", "macos", "android"],
                "artifact": {"url": "https://github.com/OpenBMB/llama.cpp-omni"},
                "license": {"id": "MIT"},
            },
            {
                "runtime_id": "whisper.cpp",
                "label": "whisper.cpp",
                "type": "engine",
                "optional": true,
                "platforms": ["windows", "linux", "macos", "android"],
                "artifact": {"url": "https://github.com/ggml-org/whisper.cpp"},
                "license": {"id": "MIT"},
            },
        ]
    })
}

fn sha_ok(sha: &str) -> bool {
    sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()) && sha == sha.to_ascii_lowercase()
}

pub fn validate_benchmark(record: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let obj = match record.as_object() {
        Some(obj) => obj,
        None => return vec!["record must be an object".into()],
    };
    for field in REQUIRED_COMMON {
        let missing = obj
            .get(*field)
            .map(|v| match v {
                Value::Null => true,
                Value::String(s) => s.is_empty(),
                Value::Array(a) => a.is_empty(),
                Value::Object(o) => o.is_empty(),
                _ => false,
            })
            .unwrap_or(true);
        if missing {
            problems.push(format!("missing {field}"));
        }
    }
    let kind = obj.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    if !KINDS.contains(&kind) {
        problems.push(format!("kind must be one of {}", KINDS.join(", ")));
    }
    let sha = obj
        .get("model_sha256")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if !sha_ok(sha) {
        problems.push("model_sha256 must be a full 64-character hex digest".into());
    }
    if obj
        .get("device")
        .map(|v| !v.is_object() || v.get("platform").is_none())
        .unwrap_or(false)
    {
        problems.push("device.platform is required".into());
    }
    match obj.get("measurements") {
        Some(Value::Object(measurements)) => {
            let required: &[&str] = match kind {
                "image" => &[
                    "first_image_ms",
                    "images_per_minute",
                    "resolution",
                    "peak_ram_mb",
                    "valid",
                ],
                "llm" => &[
                    "load_ms",
                    "ttft_ms",
                    "tokens_per_second",
                    "context",
                    "peak_ram_mb",
                    "peak_vram_mb",
                ],
                "audio" => &["rtf", "latency_ms", "peak_ram_mb"],
                _ => &[],
            };
            for key in required {
                if !measurements.contains_key(*key) {
                    problems.push(format!("measurements.{key} is required"));
                }
            }
        }
        _ => problems.push("measurements must be an object".into()),
    }
    if obj
        .get("validated")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        problems.push("records cannot self-declare validated".into());
    }
    problems
}

fn session_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:032x}", nanos)
}

pub fn record_benchmark(record: &Value, store: &PathBuf) -> Result<Value, String> {
    let problems = validate_benchmark(record);
    if !problems.is_empty() {
        return Err(problems.join("; "));
    }
    let mut stored = record.clone();
    if let Some(obj) = stored.as_object_mut() {
        obj.insert("benchmark_id".into(), json!(session_id()));
        obj.insert("validated".into(), json!(false));
    }
    if let Some(parent) = store.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(store)
        .map_err(|e| e.to_string())?;
    writeln!(
        file,
        "{}",
        serde_json::to_string(&stored).map_err(|e| e.to_string())?
    )
    .map_err(|e| e.to_string())?;
    Ok(stored)
}

pub fn list_benchmarks(store: &PathBuf, kind: Option<&str>, limit: usize) -> Vec<Value> {
    let Ok(file) = File::open(store) else {
        return Vec::new();
    };
    let mut records: Vec<Value> = BufReader::new(file)
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(&line.ok()?).ok())
        .filter(|v| kind.map(|k| v["kind"].as_str() == Some(k)).unwrap_or(true))
        .collect();
    records.reverse();
    records.truncate(limit);
    records
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> Value {
        json!({
            "schema_version": "1.0",
            "runtime_id": "sd_cpp",
            "label": "sd.cpp",
            "type": "engine",
            "platforms": ["windows", "linux"],
            "probe": {"command": "definitely-not-a-real-binary"},
            "artifact": {"url": "https://example.invalid/a.zip"},
            "install": {},
            "license": {"id": "MIT"},
        })
    }

    fn benchmark() -> Value {
        json!({
            "kind": "image",
            "model_id": "sd15",
            "device": {"platform": "linux", "gpu": "none"},
            "runtime": "sd_cpp",
            "runtime_version": "1.0",
            "model_sha256": "a".repeat(64),
            "config": {"steps": 6},
            "started_at": "2026-12-09T12:00:00Z",
            "measurements": {
                "first_image_ms": 1000, "images_per_minute": 60.0,
                "resolution": "512x512", "peak_ram_mb": 2048, "valid": true
            }
        })
    }

    #[test]
    fn validates_manifest_without_loading_engines() {
        let parsed = validate_manifest(&manifest()).unwrap();
        assert_eq!(parsed["runtime_id"], "sd_cpp");
        let mut bad = manifest();
        bad["schema_version"] = json!("2.0");
        assert!(validate_manifest(&bad).is_err());
        bad = manifest();
        bad["artifact"]["url"] = json!("http://insecure");
        assert!(validate_manifest(&bad).is_err());
    }

    #[test]
    fn inventory_marks_missing_but_never_invents() {
        let dir = std::env::temp_dir().join(format!("lenswright-runtime-{}", session_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sd.json");
        std::fs::write(&path, manifest().to_string()).unwrap();
        let value = inventory(&[path]);
        assert_eq!(value["count"], 1);
        assert_eq!(value["runtimes"][0]["detected"], false);
        assert_eq!(value["runtimes"][0]["support_level"], "NOT_DETECTED");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn benchmark_records_are_verified_and_append_only() {
        assert!(validate_benchmark(&benchmark()).is_empty());
        let mut bad = benchmark();
        bad["validated"] = json!(true);
        assert!(validate_benchmark(&bad)
            .iter()
            .any(|p| p.contains("self-declare")));
        bad = benchmark();
        bad["model_sha256"] = json!("short");
        assert!(validate_benchmark(&bad)
            .iter()
            .any(|p| p.contains("hex digest")));
        let store = std::env::temp_dir().join(format!("lenswright-bench-{}.jsonl", session_id()));
        let saved = record_benchmark(&benchmark(), &store).unwrap();
        assert_eq!(saved["validated"], false);
        assert_eq!(list_benchmarks(&store, Some("image"), 10).len(), 1);
        assert!(list_benchmarks(&store, Some("llm"), 10).is_empty());
        std::fs::remove_file(store).unwrap();
    }

    #[test]
    fn benchmark_measurements_can_be_null() {
        let mut record = benchmark();
        record["measurements"]["images_per_minute"] = Value::Null;
        assert!(validate_benchmark(&record).is_empty());
    }
}
