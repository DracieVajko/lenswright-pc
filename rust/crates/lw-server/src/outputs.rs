use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// Same layout as the Python server: `<root>/<kind>/<stamp>-<rid><ext>`.
pub const KINDS: &[&str] = &["image", "audio", "video", "text", "model"];

/// Files that belong to one 3D model: `name.glb` is the one that is listed.
const MODEL_PARTS: &[&str] = &["blend", "stl", "png", "txt"];

#[derive(Clone, Debug)]
pub struct OutputStore {
    root: PathBuf,
}

impl OutputStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn store(&self, kind: &str, ext: &str, data: &[u8], rid: &str) -> io::Result<Value> {
        self.store_with_meta(kind, ext, data, rid, &Value::Null)
    }

    /// Sidecar metadata path, mirroring the Android store: `.meta/<kind>/<name>.json`.
    fn meta_path(&self, kind: &str, name: &str) -> PathBuf {
        self.root
            .join(".meta")
            .join(kind)
            .join(format!("{name}.json"))
    }

    fn read_meta(&self, kind: &str, name: &str) -> Option<serde_json::Map<String, Value>> {
        let text = fs::read_to_string(self.meta_path(kind, name)).ok()?;
        match serde_json::from_str::<Value>(&text).ok()? {
            Value::Object(map) => Some(map),
            _ => None,
        }
    }

    /// Store an output plus generation metadata (elapsed, prompt, seed, steps,
    /// model, engine...). Metadata is merged into the returned descriptor and
    /// listed with the output; a `size` key in the metadata (image dimensions)
    /// never overrides the byte size.
    pub fn store_with_meta(
        &self,
        kind: &str,
        ext: &str,
        data: &[u8],
        rid: &str,
        extra: &Value,
    ) -> io::Result<Value> {
        let safe_rid: String = rid
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(32)
            .collect();
        self.write(kind, ext, data, &safe_rid, extra)
    }

    /// Like [`Self::store_with_meta`], named after the file the result was made from.
    pub fn store_named(
        &self,
        kind: &str,
        ext: &str,
        data: &[u8],
        source: &str,
        extra: &Value,
    ) -> io::Result<Value> {
        let name: String = source
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("_")
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
            .take(80)
            .collect();
        self.write(kind, ext, data, name.trim_matches('.'), extra)
    }

    fn write(
        &self,
        kind: &str,
        ext: &str,
        data: &[u8],
        name: &str,
        extra: &Value,
    ) -> io::Result<Value> {
        let kind = if KINDS.contains(&kind) { kind } else { "text" };
        let ext = if ext.starts_with('.') {
            ext.to_string()
        } else {
            format!(".{ext}")
        };
        let dir = self.root.join(kind);
        fs::create_dir_all(&dir)?;
        let name = name.trim_matches(|c| c == '-' || c == '_');
        let base = if name.is_empty() {
            format!("{}-{:08x}", local_stamp(), nanos() & 0xffff_ffff)
        } else {
            format!("{}-{name}", local_stamp())
        };
        let mut name = format!("{base}{ext}");
        let mut n = 1;
        while dir.join(&name).exists() {
            name = format!("{base}-{n}{ext}");
            n += 1;
        }
        fs::write(dir.join(&name), data)?;
        let mut out = json!({
            "name": name,
            "kind": kind,
            "size": data.len(),
            "path": format!("{kind}/{name}"),
            "url": format!("/v1/outputs/{kind}/{name}"),
        });
        if let Some(obj) = extra.as_object().filter(|o| !o.is_empty()) {
            let meta_path = self.meta_path(kind, &name);
            if let Some(parent) = meta_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(bytes) = serde_json::to_vec(obj) {
                let _ = fs::write(&meta_path, bytes);
            }
            if let Some(map) = out.as_object_mut() {
                for (key, value) in obj {
                    if key == "size" || map.contains_key(key) {
                        continue;
                    }
                    map.insert(key.clone(), value.clone());
                }
            }
        }
        Ok(out)
    }

    /// Resolve a client-supplied relative path, rejecting `..` and absolute
    /// paths. Returns None when the file does not exist.
    pub fn path_for(&self, rel: &str) -> Option<PathBuf> {
        let rel = rel.trim_start_matches('/').replace('\\', "/");
        let candidate = Path::new(&rel);
        if candidate
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return None;
        }
        let path = self.root.join(candidate);
        if path.is_file() {
            Some(path)
        } else {
            None
        }
    }

    pub fn list(&self, kind: Option<&str>, limit: usize) -> Vec<Value> {
        let kinds: Vec<&str> = match kind {
            Some(k) if KINDS.contains(&k) => vec![k],
            Some(_) => return Vec::new(),
            None => KINDS.to_vec(),
        };
        let mut out = Vec::new();
        for k in kinds {
            let Ok(entries) = fs::read_dir(self.root.join(k)) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() || (k == "model" && path.extension() != Some("glb".as_ref())) {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let modified = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let mut row = json!({
                    "name": name,
                    "kind": k,
                    "size": size,
                    "modified": modified,
                    "mtime": modified,
                    "path": format!("{k}/{name}"),
                    "url": format!("/v1/outputs/{k}/{name}"),
                });
                if let Some(extra) = self.read_meta(k, &name) {
                    if let Some(map) = row.as_object_mut() {
                        for (key, value) in extra {
                            if key == "size" || map.contains_key(&key) {
                                continue;
                            }
                            map.insert(key, value);
                        }
                    }
                }
                out.push(row);
            }
        }
        out.sort_by(|a, b| b["modified"].as_u64().cmp(&a["modified"].as_u64()));
        out.truncate(limit);
        out
    }

    pub fn delete(&self, rel: &str) -> bool {
        let clean = rel.trim_start_matches('/').replace('\\', "/");
        match self.path_for(rel) {
            Some(path) => {
                let ok = fs::remove_file(&path).is_ok();
                if ok && path.extension() == Some("glb".as_ref()) {
                    for part in MODEL_PARTS {
                        let _ = fs::remove_file(path.with_extension(part));
                    }
                }
                if ok {
                    if let Some((kind, name)) = clean.split_once('/') {
                        if !name.contains('/') {
                            let _ = fs::remove_file(self.meta_path(kind, name));
                        }
                    }
                }
                ok
            }
            None => false,
        }
    }
}

fn nanos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
}

/// Local time as `yyyymmdd-HHMMSS`, the start of a file name; the same as on
/// Android and as the clock the user sees.
pub(crate) fn local_stamp() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lenswright-outputs-{}", nanos()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn stores_lists_and_deletes() {
        let dir = tmp();
        let store = OutputStore::new(&dir);
        let meta = store.store("image", ".png", b"png-bytes", "req-1").unwrap();
        let rel = meta["path"].as_str().unwrap();
        assert!(rel.starts_with("image/"));
        assert!(store.path_for(rel).is_some());
        let listed = store.list(Some("image"), 10);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0]["size"], 9);
        assert!(store.delete(rel));
        assert!(store.list(None, 10).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stores_and_lists_generation_metadata() {
        let dir = tmp();
        let store = OutputStore::new(&dir);
        let extra = json!({
            "elapsed": 37.25, "prompt": "a red apple", "seed": 42,
            "steps": 8, "model": "sd15.gguf", "size": "512x512",
        });
        let stored = store
            .store_with_meta("image", ".png", b"img", "req-2", &extra)
            .unwrap();
        assert_eq!(stored["elapsed"], 37.25);
        let rel = stored["path"].as_str().unwrap().to_string();
        let listed = store.list(Some("image"), 10);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0]["elapsed"], 37.25);
        assert_eq!(listed[0]["prompt"], "a red apple");
        assert_eq!(listed[0]["seed"], 42);
        assert_eq!(listed[0]["size"], 3); // bytes size wins over dims meta
        assert_eq!(store.list(None, 50).len(), 1); // .meta is never listed
        let name = listed[0]["name"].as_str().unwrap().to_string();
        assert!(store.meta_path("image", &name).is_file());
        assert!(store.delete(&rel));
        assert!(!store.meta_path("image", &name).exists());
        assert!(store.list(None, 50).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_3d_model_is_one_row_and_is_deleted_whole() {
        let dir = tmp();
        let store = OutputStore::new(&dir);
        let row = store.store("model", ".glb", b"glTF", "stool").unwrap();
        let rel = row["path"].as_str().unwrap();
        let file = store.path_for(rel).unwrap();
        for part in MODEL_PARTS {
            fs::write(file.with_extension(part), b"x").unwrap();
        }
        assert_eq!(store.list(Some("model"), 10).len(), 1);
        assert!(store.delete(rel));
        assert_eq!(fs::read_dir(dir.join("model")).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rejects_traversal_and_absolute_paths() {
        let dir = tmp();
        let store = OutputStore::new(&dir);
        assert!(store.path_for("../secrets.txt").is_none());
        assert!(store.path_for("image/../../secrets.txt").is_none());
        assert!(store.path_for("/etc/passwd").is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unknown_kind_is_stored_as_text() {
        let dir = tmp();
        let store = OutputStore::new(&dir);
        let meta = store.store("weird", "txt", b"x", "").unwrap();
        assert_eq!(meta["kind"], "text");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names_start_with_the_local_time() {
        let before = chrono::Local::now().naive_local();
        let stamp = chrono::NaiveDateTime::parse_from_str(&local_stamp(), "%Y%m%d-%H%M%S").unwrap();
        assert!(
            (stamp - before).num_seconds().abs() <= 2,
            "{stamp} {before}"
        );
    }
}
