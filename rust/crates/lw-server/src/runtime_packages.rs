//! Runtime package installation with staged activation and pinned hashes.
//!
//! An artifact is refused unless it has an HTTPS URL and a pinned SHA-256.
//! Bytes land in `.staging/<id>/`, are verified, then moved into place; a
//! failed install leaves the previous version untouched.

use std::io::Read;
use std::path::Path;

use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn valid_id(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn file_name_of(url: &str) -> String {
    let raw = url.split(['?', '#']).next().unwrap_or(url);
    let last = raw.rsplit('/').next().unwrap_or("");
    let clean: String = last
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "artifact.bin".into()
    } else {
        clean
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct Artifact {
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub label: String,
}

pub fn installed(root: &Path) -> Vec<Value> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let record = e.path().join("record.json");
            let text = std::fs::read_to_string(record).ok()?;
            let mut value: Value = serde_json::from_str(&text).ok()?;
            if let Some(obj) = value.as_object_mut() {
                obj.insert("runtime_id".into(), json!(e.file_name().to_string_lossy()));
                obj.insert("installed".into(), json!(true));
            }
            Some(value)
        })
        .collect()
}

pub async fn install(root: &Path, id: &str, artifact: &Artifact) -> Result<Value, String> {
    if !valid_id(id) {
        return Err(format!("invalid runtime id: {id}"));
    }
    if !artifact.url.starts_with("https://") {
        return Err("runtime artifacts must use HTTPS".into());
    }
    let sha = artifact.sha256.trim().to_ascii_lowercase();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("artifact has no pinned SHA-256".into());
    }
    let staging = root.join(".staging").join(id);
    let target = root.join(id);
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let name = file_name_of(&artifact.url);
    let temp = staging.join(&name);
    let status = tokio::process::Command::new("curl")
        .args(["-L", "--fail", "--retry", "3", "-o"])
        .arg(&temp)
        .arg(&artifact.url)
        .status()
        .await
        .map_err(|e| format!("cannot start curl: {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("download failed with {status}"));
    }
    let actual = sha256_file(&temp).map_err(|e| e.to_string())?;
    let size = std::fs::metadata(&temp).map(|m| m.len()).unwrap_or(0);
    if actual != sha {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("sha256 mismatch: expected {sha}, got {actual}"));
    }
    if artifact.size_bytes > 0 && size != artifact.size_bytes {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!(
            "size mismatch: expected {}, got {size}",
            artifact.size_bytes
        ));
    }
    if target.exists() {
        std::fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&staging, &target).map_err(|e| e.to_string())?;
    let record = json!({
        "runtime_id": id,
        "label": artifact.label,
        "artifact": {"url": artifact.url, "sha256": actual, "size_bytes": size},
        "installed_at": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs()).unwrap_or(0),
    });
    std::fs::write(
        target.join("record.json"),
        serde_json::to_string_pretty(&record).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(record)
}

pub fn delete(root: &Path, id: &str) -> bool {
    if !valid_id(id) {
        return false;
    }
    let target = root.join(id);
    if !target.is_dir() {
        return false;
    }
    std::fs::remove_dir_all(target).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn root() -> PathBuf {
        // A timestamp alone is not unique: parallel tests can land on the
        // same nanosecond and then delete each other's directory (macOS CI).
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lw-pkg-{}-{stamp}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn rejects_non_https_and_missing_hash() {
        let dir = root();
        let bad_url = Artifact {
            url: "http://example.invalid/a.zip".into(),
            sha256: "a".repeat(64),
            size_bytes: 0,
            label: String::new(),
        };
        assert!(install(&dir, "rt", &bad_url).await.is_err());
        let no_hash = Artifact {
            url: "https://example.invalid/a.zip".into(),
            sha256: String::new(),
            size_bytes: 0,
            label: String::new(),
        };
        assert!(install(&dir, "rt", &no_hash).await.is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn delete_only_removes_a_real_package() {
        let dir = root();
        assert!(!delete(&dir, "missing"));
        assert!(!delete(&dir, "../escape"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn sha256_is_read_correctly() {
        let dir = root();
        let file = dir.join("a.bin");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
