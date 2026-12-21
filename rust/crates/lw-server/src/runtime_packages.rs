//! Runtime package installation with staged activation and pinned hashes.
//!
//! An artifact is refused unless it has an HTTPS URL and a pinned SHA-256.
//! Bytes land in `.staging/<id>/`, are verified, then moved into place; a
//! failed install leaves the previous version untouched.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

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

fn valid_artifact(artifact: &Artifact) -> Result<String, String> {
    if !artifact.url.starts_with("https://") {
        return Err("runtime artifacts must use HTTPS".into());
    }
    let sha = artifact.sha256.trim().to_ascii_lowercase();
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("artifact has no pinned SHA-256".into());
    }
    Ok(sha)
}

fn safe_relative(path: &Path) -> bool {
    !path.is_absolute()
        && !path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
}

fn extract_zip(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("invalid zip: {e}"))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.to_string();
        let rel = Path::new(&name);
        if !safe_relative(rel) {
            return Err(format!("unsafe archive path: {name}"));
        }
        // Symlinks in a runtime archive can escape the package directory.
        if let Some(mode) = entry.unix_mode() {
            if mode & 0o170000 == 0o120000 {
                return Err(format!("archive contains a symlink: {name}"));
            }
        }
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut target = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut target).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn extract_tar(archive: &Path, dest: &Path) -> Result<(), String> {
    // Validate entry names before handing the archive to the system tar.
    let list = Command::new("tar")
        .arg("-tf")
        .arg(archive)
        .output()
        .map_err(|e| format!("cannot run tar: {e}"))?;
    if !list.status.success() {
        return Err(format!(
            "cannot list archive: {}",
            String::from_utf8_lossy(&list.stderr).trim()
        ));
    }
    for line in String::from_utf8_lossy(&list.stdout).lines() {
        let name = line.trim();
        if name.is_empty() {
            continue;
        }
        let rel = Path::new(name);
        if !safe_relative(rel) {
            return Err(format!("unsafe archive path: {name}"));
        }
    }
    let status = Command::new("tar")
        .args(["-xf"])
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .status()
        .map_err(|e| format!("cannot run tar: {e}"))?;
    if !status.success() {
        return Err(format!("tar extraction failed with {status}"));
    }
    Ok(())
}

fn extract_archive(archive: &Path, dest: &Path) -> Result<(), String> {
    let name = archive
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if name.ends_with(".zip") {
        extract_zip(archive, dest)
    } else if name.ends_with(".tar.gz")
        || name.ends_with(".tgz")
        || name.ends_with(".tar.xz")
        || name.ends_with(".tar")
    {
        extract_tar(archive, dest)
    } else {
        // A bare binary is copied as-is.
        let target = dest.join(archive.file_name().unwrap_or_default());
        std::fs::copy(archive, &target)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Download several pinned archives, verify each, extract them into one
/// package directory, and atomically activate it. Used by the hardware-matched
/// runtime catalog.
pub async fn install_bundle(
    root: &Path,
    id: &str,
    variant_id: &str,
    downloads: &[Artifact],
    version: &str,
    label: &str,
) -> Result<Value, String> {
    if !valid_id(id) {
        return Err(format!("invalid runtime id: {id}"));
    }
    if downloads.is_empty() {
        return Err("runtime variant has no downloads".into());
    }
    for artifact in downloads {
        valid_artifact(artifact)?;
    }
    let staging = root.join(".staging").join(id);
    let target = root.join(id);
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let downloads_dir = staging.join(".downloads");
    std::fs::create_dir_all(&downloads_dir).map_err(|e| e.to_string())?;
    let mut verified = Vec::new();
    for (idx, artifact) in downloads.iter().enumerate() {
        let sha = valid_artifact(artifact)?;
        let name = format!("{idx}-{}", file_name_of(&artifact.url));
        let temp = downloads_dir.join(&name);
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
        if let Err(e) = extract_archive(&temp, &staging) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
        verified.push(json!({
            "url": artifact.url,
            "sha256": actual,
            "size_bytes": size,
            "label": artifact.label,
        }));
    }
    let _ = std::fs::remove_dir_all(&downloads_dir);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    if target.exists() {
        std::fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&staging, &target).map_err(|e| e.to_string())?;
    let record = json!({
        "runtime_id": id,
        "variant_id": variant_id,
        "label": label,
        "version": version,
        "downloads": verified,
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

/// Recursively find an executable by stem (e.g. "sd-cli", "ffmpeg") inside
/// any installed runtime package.
pub fn find_binary(root: &Path, names: &[&str]) -> Option<PathBuf> {
    fn walk(dir: &Path, names: &[&str], depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 8 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                walk(&path, names, depth + 1, out);
                continue;
            }
            if !path.is_file() {
                continue;
            }
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if names.iter().any(|n| n.eq_ignore_ascii_case(&stem)) {
                out.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(root, names, 0, &mut found);
    found.sort();
    found.into_iter().next()
}

pub fn is_installed(root: &Path, id: &str) -> bool {
    valid_id(id) && root.join(id).join("record.json").is_file()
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
