//! Custom model registry and resumable installer.
//!
//! The registry is `<data>/custom_models.json`; each installed model lives in
//! `<models>/<id>/` with a `.READY` manifest carrying size and SHA-256. The
//! downloader is `curl` (present on Windows 10+ and most Linux systems), so the
//! bytes are resumed with `-C -` instead of being held in memory.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::process::Command;

pub const READY_FILE: &str = ".READY";

#[derive(Clone, Debug, Default)]
pub struct InstallState {
    pub state: String,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub percent: u32,
    pub error: String,
}

impl InstallState {
    pub fn to_json(&self) -> Value {
        json!({
            "state": self.state, "bytes_done": self.bytes_done,
            "bytes_total": self.bytes_total, "percent": self.percent,
            "error": self.error,
        })
    }
}

#[derive(Clone, Debug)]
pub struct ModelManager {
    root: PathBuf,
    registry: PathBuf,
    state: Arc<Mutex<HashMap<String, InstallState>>>,
    cancel: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
}

pub fn sanitize_id(name: &str) -> String {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    clean
        .trim_start_matches(['.', '_'])
        .chars()
        .take(64)
        .collect()
}

fn file_name_of(url: &str) -> String {
    let raw = url.split(['?', '#']).next().unwrap_or(url);
    let last = raw.rsplit('/').next().unwrap_or("");
    let clean = sanitize_id(last);
    if clean.is_empty() {
        "model.bin".into()
    } else {
        clean
    }
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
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

/// Reject model download URLs that point at this machine or the local
/// network: the server fetches the URL itself, so loopback / private /
/// link-local targets would turn `/v1/models/add` into an SSRF (internal
/// services, cloud metadata at 169.254.169.254, the server's own API).
///
/// Hostnames are checked as literals; a public name that resolves to a
/// private address (DNS rebinding) is out of scope here and noted in the
/// security report.
pub fn validate_download_url(url: &str) -> Result<(), String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or("url must be http(s)")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    // Drop userinfo (user@host) so "localhost@evil" cannot slip through.
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(stripped) = host_port.strip_prefix('[') {
        // IPv6 literal: [::1]:8101
        stripped.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return Err("url has no host".into());
    }
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return Err(format!("refusing to download from a local host: {host}"));
    }
    let blocked_ip: Option<std::net::IpAddr> = host.parse().ok().filter(|ip| match ip {
        std::net::IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
        }
        std::net::IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
        }
    });
    if blocked_ip.is_some() {
        return Err(format!("refusing to download from a local address: {host}"));
    }
    Ok(())
}

impl ModelManager {
    pub fn new(root: impl Into<PathBuf>, registry: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            registry: registry.into(),
            state: Arc::new(Mutex::new(HashMap::new())),
            cancel: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn load(&self) -> Vec<Value> {
        let Ok(text) = std::fs::read_to_string(&self.registry) else {
            return Vec::new();
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Array(items)) => items,
            Ok(_) => {
                let backup = crate::quarantine_corrupt(&self.registry);
                tracing::warn!(
                    "custom model registry {} is not a JSON array; moved to {backup}",
                    self.registry.display()
                );
                Vec::new()
            }
            Err(e) => {
                let backup = crate::quarantine_corrupt(&self.registry);
                tracing::warn!(
                    "custom model registry {} is invalid JSON ({e}); moved to {backup}",
                    self.registry.display()
                );
                Vec::new()
            }
        }
    }

    fn save(&self, items: &[Value]) -> Result<(), String> {
        if let Some(parent) = self.registry.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(
            &self.registry,
            serde_json::to_string_pretty(&Value::Array(items.to_vec()))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())
    }

    pub fn list_custom(&self) -> Vec<Value> {
        self.load()
            .into_iter()
            .map(|mut item| {
                let id = item["id"].as_str().unwrap_or("").to_string();
                let status = self.status(&id);
                let progress = self.progress(&id);
                let state = progress
                    .as_ref()
                    .map(|p| p.state.clone())
                    .unwrap_or_else(|| "idle".into());
                let percent = progress.as_ref().map(|p| p.percent).unwrap_or(0);
                let error = progress
                    .as_ref()
                    .map(|p| p.error.clone())
                    .unwrap_or_default();
                let size_mb = status["size_mb"].as_u64().unwrap_or(0);
                if let Some(obj) = item.as_object_mut() {
                    obj.insert("name".into(), json!(id));
                    obj.insert("installed".into(), status["installed"].clone());
                    obj.insert("size_mb".into(), status["size_mb"].clone());
                    obj.insert("size_gb".into(), json!(size_mb as f64 / 1024.0));
                    obj.insert("state".into(), json!(state));
                    obj.insert("progress".into(), json!(percent));
                    obj.insert("error".into(), json!(error));
                }
                item
            })
            .collect()
    }

    pub fn add(&self, name: &str, kind: &str, url: &str, label: &str) -> Result<Value, String> {
        let id = sanitize_id(name);
        if id.is_empty() {
            return Err("invalid model name".into());
        }
        validate_download_url(url)?;
        let mut items = self.load();
        if items.iter().any(|i| i["id"].as_str() == Some(&id)) {
            return Err(format!("model '{id}' already exists"));
        }
        let entry = json!({
            "id": id,
            "kind": if kind.is_empty() { "custom" } else { kind },
            "engine": "custom",
            "label": if label.is_empty() { &id } else { label },
            "url": url,
            "file": file_name_of(url),
            "added": unix_now(),
        });
        items.push(entry.clone());
        self.save(&items)?;
        Ok(entry)
    }

    /// Remove a model: its folder, its manifest and its registry entry.
    pub fn remove(&self, id: &str) -> bool {
        let safe = sanitize_id(id);
        if safe.is_empty() {
            return false;
        }
        let mut items = self.load();
        let before = items.len();
        items.retain(|i| i["id"].as_str() != Some(&safe));
        if items.len() == before {
            return false;
        }
        let _ = self.save(&items);
        let _ = std::fs::remove_dir_all(self.root.join(&safe));
        let _ = std::fs::remove_file(self.root.join(format!("{safe}{READY_FILE}")));
        self.state.lock().unwrap().remove(&safe);
        true
    }

    fn manifest_path(&self, id: &str) -> PathBuf {
        self.root.join(id).join(READY_FILE)
    }

    pub fn status(&self, id: &str) -> Value {
        let safe = sanitize_id(id);
        let dir = self.root.join(&safe);
        let manifest = self.manifest_path(&safe);
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            return json!({"id": safe, "installed": false, "size_mb": 0});
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            return json!({"id": safe, "installed": false, "size_mb": 0, "error": "bad manifest"});
        };
        let files = value["files"].as_array().cloned().unwrap_or_default();
        let mut size = 0u64;
        for file in &files {
            let path = dir.join(file["path"].as_str().unwrap_or(""));
            let meta = std::fs::metadata(&path);
            let is_file = meta.as_ref().map(|m| m.is_file()).unwrap_or(false);
            if is_file {
                size += meta.map(|m| m.len()).unwrap_or(0);
            } else {
                return json!({"id": safe, "installed": false, "size_mb": 0,
                    "error": format!("missing {}", file["path"])});
            }
        }
        json!({
            "id": safe, "installed": true, "size_mb": size / 1_000_000,
            "kind": value["kind"], "engine": value["engine"],
            "files": files.len(),
        })
    }

    /// Re-hash every file in the `.READY` manifest and compare with the
    /// recorded SHA-256. A truncated or replaced file fails.
    pub fn verify(&self, id: &str) -> Value {
        let safe = sanitize_id(id);
        let dir = self.root.join(&safe);
        let manifest = self.manifest_path(&safe);
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            return json!({"id": safe, "ok": false, "error": "no .READY manifest"});
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            return json!({"id": safe, "ok": false, "error": "bad manifest"});
        };
        let mut checked = Vec::new();
        let mut ok = true;
        for file in value["files"].as_array().cloned().unwrap_or_default() {
            let name = file["path"].as_str().unwrap_or("");
            let expected = file["sha256"].as_str().unwrap_or("");
            let path = dir.join(name);
            let actual = sha256_file(&path).ok();
            let matches = !expected.is_empty() && actual.as_deref() == Some(expected);
            ok &= matches;
            checked.push(json!({
                "path": name, "ok": matches,
                "expected": expected, "actual": actual,
            }));
        }
        if checked.is_empty() {
            ok = false;
        }
        json!({"id": safe, "ok": ok, "files": checked})
    }

    pub fn progress(&self, id: &str) -> Option<InstallState> {
        self.state.lock().unwrap().get(&sanitize_id(id)).cloned()
    }

    pub fn cancel(&self, id: &str) -> bool {
        let safe = sanitize_id(id);
        let flags = self.cancel.lock().unwrap();
        if let Some(flag) = flags.get(&safe) {
            flag.store(true, Ordering::Relaxed);
            return true;
        }
        false
    }

    fn set_state(&self, id: &str, state: InstallState) {
        self.state.lock().unwrap().insert(id.to_string(), state);
    }

    /// Pick a single-file artifact from a HuggingFace repo's `siblings` list.
    /// Sharded repos are refused: fetching one shard would produce a model that
    /// cannot load, which is worse than a clear error.
    pub fn pick_repo_file(files: &[String]) -> Result<String, String> {
        let valid = |name: &str| {
            !name.is_empty()
                && !name.contains("..")
                && !name.starts_with('/')
                && !name.contains('\\')
        };
        let ggufs: Vec<&String> = files
            .iter()
            .filter(|f| valid(f))
            .filter(|f| f.to_ascii_lowercase().ends_with(".gguf"))
            .filter(|f| !f.to_ascii_lowercase().contains("mmproj"))
            .collect();
        if ggufs.iter().any(|f| f.contains("-00001-of-")) {
            return Err(
                "this repo ships a sharded GGUF; use a single-file GGUF repo or a direct URL"
                    .into(),
            );
        }
        for tag in ["Q4_K_M", "Q4_K", "Q5_K_M", "Q6_K", "Q8_0", "F16"] {
            if let Some(found) = ggufs
                .iter()
                .copied()
                .find(|f| f.to_ascii_uppercase().contains(tag))
            {
                return Ok(found.clone());
            }
        }
        if let Some(found) = ggufs.first() {
            return Ok((*found).clone());
        }
        let st: Vec<&String> = files
            .iter()
            .filter(|f| valid(f))
            .filter(|f| f.to_ascii_lowercase().ends_with(".safetensors"))
            .filter(|f| !f.contains('/'))
            .filter(|f| !f.contains("-0000"))
            .collect();
        match st.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(
                "no single-file GGUF or safetensors artifact in this repo; use a direct URL".into(),
            ),
            _ => Err("several safetensors artifacts; pick one file and add its direct URL".into()),
        }
    }

    /// Percent-encode a repo path while keeping separators and common filename
    /// characters, so `Repo/Name/file with space.gguf` becomes a valid URL.
    pub fn encode_repo_path(path: &str) -> String {
        let mut out = String::new();
        for byte in path.bytes() {
            let keep = byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte);
            if keep {
                out.push(byte as char);
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        out
    }

    /// Remove an installed model group (a folder directly under the models
    /// root) or a loose model file at the root. Path separators are refused so
    /// this can never escape the models directory.
    pub fn uninstall(root: &Path, id: &str) -> Result<bool, String> {
        let clean = id.trim();
        if clean.is_empty()
            || clean.contains('/')
            || clean.contains('\\')
            || clean == "."
            || clean == ".."
            || sanitize_id(clean) != clean
        {
            return Err(format!("invalid model id: {id}"));
        }
        let target = root.join(clean);
        if target.is_dir() {
            std::fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
            return Ok(true);
        }
        if target.is_file() {
            std::fs::remove_file(&target).map_err(|e| e.to_string())?;
            return Ok(true);
        }
        Ok(false)
    }

    /// Import a local file without a URL. The bytes are written directly into
    /// `models/<id>/`, a `.READY` manifest is written and the entry is added to
    /// the custom registry so every model list sees it.
    pub fn import(
        &self,
        name: &str,
        kind: &str,
        engine: &str,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<Value, String> {
        self.import_with(name, kind, engine, file_name, |target| {
            std::fs::write(target, bytes).map_err(|e| e.to_string())?;
            Ok(bytes.len() as u64)
        })
    }

    /// Import from a file on disk. The bytes are copied by the OS, never held
    /// in memory, so a multi-GB checkpoint is safe.
    pub fn import_file(
        &self,
        name: &str,
        kind: &str,
        engine: &str,
        file_name: &str,
        source: &Path,
    ) -> Result<Value, String> {
        let size = std::fs::metadata(source)
            .map_err(|e| format!("cannot stat upload: {e}"))?
            .len();
        self.import_with(name, kind, engine, file_name, |target| {
            let copied = std::fs::copy(source, target).map_err(|e| e.to_string())?;
            if copied != size {
                return Err(format!("copied {copied} of {size} bytes"));
            }
            Ok(size)
        })
    }

    fn import_with<F>(
        &self,
        name: &str,
        kind: &str,
        engine: &str,
        file_name: &str,
        write: F,
    ) -> Result<Value, String>
    where
        F: FnOnce(&Path) -> Result<u64, String>,
    {
        let id = sanitize_id(name);
        if id.is_empty() {
            return Err("invalid model name".into());
        }
        let mut items = self.load();
        if items.iter().any(|i| i["id"].as_str() == Some(&id)) {
            return Err(format!("model '{id}' already exists"));
        }
        let safe_name: String = file_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || "._-".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .take(128)
            .collect();
        let safe_name = if safe_name.is_empty() {
            "model.bin".to_string()
        } else {
            safe_name
        };
        let dir = self.root.join(&id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let target = dir.join(&safe_name);
        let size = match write(&target) {
            Ok(size) => size,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(e);
            }
        };
        if size == 0 {
            let _ = std::fs::remove_dir_all(&dir);
            return Err("empty file".into());
        }
        let sha = sha256_file(&target).map_err(|e| e.to_string())?;
        let manifest = json!({
            "id": id, "kind": if kind.is_empty() { "custom" } else { kind },
            "engine": if engine.is_empty() { "custom" } else { engine },
            "installed_at": unix_now(),
            "imported": true,
            "files": [{"path": safe_name, "size": size, "sha256": sha}],
        });
        std::fs::write(
            self.manifest_path(&id),
            serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let entry = json!({
            "id": id,
            "kind": manifest["kind"],
            "engine": manifest["engine"],
            "label": if name.is_empty() { &id } else { name },
            "url": format!("local://{safe_name}"),
            "file": safe_name,
            "added": unix_now(),
            "imported": true,
        });
        items.push(entry.clone());
        self.save(&items)?;
        Ok(entry)
    }

    /// Start a background download. Returns immediately; poll `progress`.
    pub fn start_download(self: &Arc<Self>, id: &str) -> Result<Value, String> {
        let safe = sanitize_id(id);
        let item = self
            .load()
            .into_iter()
            .find(|i| i["id"].as_str() == Some(&safe))
            .ok_or_else(|| format!("unknown model: {safe}"))?;
        if self
            .progress(&safe)
            .map(|p| p.state == "downloading")
            .unwrap_or(false)
        {
            return Err("download already running".into());
        }
        if self.status(&safe)["installed"] == true {
            return Err("model is already installed".into());
        }
        let flag = Arc::new(AtomicBool::new(false));
        self.cancel
            .lock()
            .unwrap()
            .insert(safe.clone(), flag.clone());
        self.set_state(
            &safe,
            InstallState {
                state: "queued".into(),
                ..InstallState::default()
            },
        );
        let manager = self.clone();
        let id = safe.clone();
        tokio::spawn(async move {
            if let Err(error) = manager.download(&id, &item, flag).await {
                manager.set_state(
                    &id,
                    InstallState {
                        state: "error".into(),
                        error,
                        ..InstallState::default()
                    },
                );
            }
        });
        Ok(json!({"id": safe, "state": "queued"}))
    }

    async fn download(
        &self,
        id: &str,
        item: &Value,
        cancel: Arc<AtomicBool>,
    ) -> Result<(), String> {
        let url = item["url"].as_str().ok_or("missing url")?;
        let file_name = item["file"].as_str().unwrap_or("model.bin");
        let dir = self.root.join(id);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let target = dir.join(file_name);
        let part = dir.join(format!("{file_name}.part"));

        let total = content_length(url).await.unwrap_or(0);
        let mut child = Command::new("curl")
            .args([
                "-L",
                "--fail",
                "--retry",
                "5",
                "--retry-all-errors",
                "-C",
                "-",
                "-o",
            ])
            .arg(&part)
            .arg(url)
            .spawn()
            .map_err(|e| format!("cannot start curl: {e}"))?;

        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill().await;
                self.set_state(
                    id,
                    InstallState {
                        state: "cancelled".into(),
                        ..InstallState::default()
                    },
                );
                return Ok(());
            }
            let done = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            self.set_state(
                id,
                InstallState {
                    state: "downloading".into(),
                    bytes_done: done,
                    bytes_total: total,
                    percent: done.saturating_mul(100).checked_div(total).unwrap_or(0) as u32,
                    error: String::new(),
                },
            );
            match child.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() {
                        return Err(format!("curl exited with {status}"));
                    }
                    break;
                }
                Ok(None) => continue,
                Err(e) => return Err(e.to_string()),
            }
        }

        let size = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if size == 0 {
            return Err("downloaded file is empty".into());
        }
        std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
        let sha = sha256_file(&target).map_err(|e| e.to_string())?;
        let manifest = json!({
            "id": id,
            "kind": item["kind"],
            "engine": item["engine"],
            "installed_at": unix_now(),
            "files": [{"path": file_name, "size": size, "sha256": sha}],
        });
        std::fs::write(
            self.manifest_path(id),
            serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        self.set_state(
            id,
            InstallState {
                state: "done".into(),
                bytes_done: size,
                bytes_total: size,
                percent: 100,
                error: String::new(),
            },
        );
        self.cancel.lock().unwrap().remove(id);
        Ok(())
    }
}

async fn content_length(url: &str) -> Option<u64> {
    let out = Command::new("curl")
        .args(["-sIL", "--max-time", "20", url])
        .output()
        .await
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .filter_map(|line| {
            let (key, value) = line.split_once(':')?;
            if key.trim().eq_ignore_ascii_case("content-length") {
                value.trim().parse::<u64>().ok()
            } else {
                None
            }
        })
        .next_back()
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Module-level aliases for the repo helpers, which live on `ModelManager`
/// because they were added next to the downloader.
pub fn pick_repo_file(files: &[String]) -> Result<String, String> {
    ModelManager::pick_repo_file(files)
}

pub fn encode_repo_path(path: &str) -> String {
    ModelManager::encode_repo_path(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manager() -> (ModelManager, PathBuf) {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("lw-models-{stamp}"));
        std::fs::create_dir_all(&root).unwrap();
        (
            ModelManager::new(&root, root.join("custom_models.json")),
            root,
        )
    }

    #[test]
    fn sanitize_rejects_traversal_and_leading_dots() {
        assert_eq!(sanitize_id("sd 15/v2"), "sd_15_v2");
        assert_eq!(sanitize_id("../evil"), "evil");
        assert_eq!(sanitize_id("...hidden"), "hidden");
        assert!(sanitize_id("!!!").is_empty());
    }

    #[test]
    fn add_list_remove_roundtrip() {
        let (m, root) = manager();
        m.add(
            "my-model",
            "image",
            "https://example.invalid/a.gguf",
            "Mine",
        )
        .unwrap();
        assert_eq!(m.list_custom().len(), 1);
        assert_eq!(m.list_custom()[0]["file"], "a.gguf");
        assert!(m
            .add("my-model", "image", "https://example.invalid/a.gguf", "")
            .is_err());
        assert!(m.add("other", "image", "ftp://nope", "").is_err());
        assert!(m.remove("my-model"));
        assert!(m.list_custom().is_empty());
        assert!(!m.remove("my-model"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn status_requires_a_valid_manifest_and_files() {
        let (m, root) = manager();
        assert_eq!(m.status("x")["installed"], false);
        let dir = root.join("x");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("w.gguf"), b"12345").unwrap();
        std::fs::write(
            dir.join(READY_FILE),
            json!({"id": "x", "kind": "image", "engine": "sd.cpp",
                "files": [{"path": "w.gguf", "size": 5, "sha256": "abc"}]})
            .to_string(),
        )
        .unwrap();
        let status = m.status("x");
        assert_eq!(status["installed"], true);
        assert_eq!(status["files"], 1);
        std::fs::remove_file(dir.join("w.gguf")).unwrap();
        assert_eq!(m.status("x")["installed"], false);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn import_writes_a_ready_manifest() {
        let (m, root) = manager();
        let entry = m
            .import(
                "imported",
                "image",
                "stable-diffusion.cpp",
                "w.gguf",
                b"weights",
            )
            .unwrap();
        assert_eq!(entry["id"], "imported");
        assert_eq!(m.status("imported")["installed"], true);
        assert_eq!(m.list_custom().len(), 1);
        assert!(m.import("imported", "image", "", "w.gguf", b"x").is_err());
        assert!(m.import("empty", "image", "", "w.gguf", b"").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn import_file_copies_from_disk() {
        let (m, root) = manager();
        let source = root.join("source.gguf");
        std::fs::write(&source, b"weights from disk").unwrap();
        let entry = m
            .import_file(
                "streamed",
                "image",
                "stable-diffusion.cpp",
                "s.gguf",
                &source,
            )
            .unwrap();
        assert_eq!(entry["id"], "streamed");
        let status = m.status("streamed");
        assert_eq!(status["installed"], true);
        let target = root.join("streamed").join("s.gguf");
        assert_eq!(std::fs::read(&target).unwrap(), b"weights from disk");
        assert!(m
            .import_file("x", "image", "", "e.gguf", &root.join("missing"))
            .is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn repo_picker_prefers_q4_k_and_refuses_shards() {
        let files = vec![
            "README.md".to_string(),
            "model-f16.gguf".to_string(),
            "model-Q4_K_M.gguf".to_string(),
            "mmproj-model-f16.gguf".to_string(),
        ];
        assert_eq!(pick_repo_file(&files).unwrap(), "model-Q4_K_M.gguf");
        assert!(pick_repo_file(&["a-00001-of-00002.gguf".to_string()]).is_err());
        assert!(
            pick_repo_file(&["a.safetensors".to_string(), "b.safetensors".to_string()]).is_err()
        );
        assert_eq!(
            pick_repo_file(&["weights.safetensors".to_string()]).unwrap(),
            "weights.safetensors"
        );
        assert!(pick_repo_file(&["../escape.gguf".to_string()]).is_err());
    }

    #[test]
    fn repo_path_encoding_keeps_slashes() {
        assert_eq!(encode_repo_path("a/b c.gguf"), "a/b%20c.gguf");
        assert_eq!(encode_repo_path("a/b.gguf"), "a/b.gguf");
    }

    #[test]
    fn uninstall_stays_inside_the_models_root() {
        let (_m, root) = manager();
        std::fs::create_dir_all(root.join("keep")).unwrap();
        std::fs::write(root.join("keep").join("a.bin"), b"x").unwrap();
        assert!(ModelManager::uninstall(&root, "keep").unwrap());
        assert!(!root.join("keep").exists());
        std::fs::write(root.join("loose.gguf"), b"x").unwrap();
        assert!(ModelManager::uninstall(&root, "loose.gguf").unwrap());
        assert!(!root.join("loose.gguf").exists());
        assert!(ModelManager::uninstall(&root, "../escape").is_err());
        assert!(ModelManager::uninstall(&root, "a/b").is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn verify_detects_a_changed_file() {
        let (m, root) = manager();
        let dir = root.join("v");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("w.bin"), b"abc").unwrap();
        let sha = sha256_file(&dir.join("w.bin")).unwrap();
        std::fs::write(
            dir.join(READY_FILE),
            json!({"id": "v", "files": [{"path": "w.bin", "sha256": sha}]}).to_string(),
        )
        .unwrap();
        assert_eq!(m.verify("v")["ok"], true);
        std::fs::write(dir.join("w.bin"), b"abcd").unwrap();
        assert_eq!(m.verify("v")["ok"], false);
        assert_eq!(m.verify("missing")["ok"], false);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn download_url_rejects_local_targets() {
        for bad in [
            "http://127.0.0.1:8101/v1/settings",
            "http://10.0.0.5/model.gguf",
            "http://192.168.1.10/x.gguf",
            "http://172.20.0.1/x.gguf",
            "http://169.254.169.254/latest/meta-data/",
            "http://localhost:9000/x",
            "http://LOCALHOST./x",
            "http://[::1]:8101/x",
            "http://0.0.0.0/x",
            "http://evil@localhost/x",
            "ftp://example.com/x.gguf",
            "file:///C:/Windows/win.ini",
        ] {
            assert!(validate_download_url(bad).is_err(), "should reject {bad}");
        }
        for good in [
            "https://huggingface.co/org/model/resolve/main/model.gguf",
            "http://example.com/x.gguf",
            "https://1.1.1.1/x.gguf",
        ] {
            assert!(validate_download_url(good).is_ok(), "should accept {good}");
        }
    }

    #[test]
    fn sha256_matches_known_value() {
        let path = std::env::temp_dir().join("lw-sha-test.bin");
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_file(path).unwrap();
    }
}
