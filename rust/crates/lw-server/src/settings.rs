use std::path::PathBuf;

use serde_json::{json, Map, Value};

/// Mask a secret as `****` + its last four characters ("" stays empty).
/// Matches the WebUI/Python contract: the form shows the mask and never the
/// stored value, and a submitted `****…` placeholder is ignored on save.
fn mask(value: &str) -> String {
    let value = value.trim();
    if value.is_empty() {
        return String::new();
    }
    let tail: String = value
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("****{tail}")
}

fn clean(value: &str) -> String {
    value.replace('\0', "").trim().to_string()
}

/// Write a file only its owner can read. It is created with those rights and
/// then moved into place, so the content is never readable by others and a
/// crash cannot leave half a file.
fn write_private(path: &std::path::Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    let temp = path.with_extension(format!("tmp{}", std::process::id()));
    let _ = std::fs::remove_file(&temp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let result = options
        .open(&temp)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result.map_err(|e| format!("cannot save {}: {e}", path.display()))
}

/// Secrets on disk (`<data>/secrets.json`), never returned in clear text.
#[derive(Clone, Debug)]
pub struct SecretsStore {
    path: PathBuf,
}

impl SecretsStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    fn load(&self) -> Map<String, Value> {
        let Ok(text) = std::fs::read_to_string(&self.path) else {
            return Map::new();
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => map,
            Ok(_) => {
                let backup = crate::quarantine_corrupt(&self.path);
                tracing::warn!(
                    "secrets file {} is not a JSON object; moved to {backup}",
                    self.path.display()
                );
                Map::new()
            }
            Err(e) => {
                let backup = crate::quarantine_corrupt(&self.path);
                tracing::warn!(
                    "secrets file {} is invalid JSON ({e}); moved to {backup}",
                    self.path.display()
                );
                Map::new()
            }
        }
    }

    /// Masked view matching the Python/WebUI contract: masked strings plus a
    /// `_configured` map telling the UI which secrets are set.
    pub fn public_view(&self) -> Value {
        let stored = self.load();
        let hf = stored
            .get("hf_token")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let mut llm = stored
            .get("llm")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let api = llm
            .get("api_key")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        llm.insert("api_key".into(), Value::String(mask(&api)));
        if !llm.contains_key("provider") {
            llm.insert("provider".into(), Value::String("none".into()));
        }
        if !llm.contains_key("base_url") {
            llm.insert("base_url".into(), Value::String(String::new()));
        }
        if !llm.contains_key("model") {
            llm.insert("model".into(), Value::String(String::new()));
        }
        let api_token = stored
            .get("api_token")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        json!({
            "hf_token": mask(&hf),
            "api_token": mask(&api_token),
            "llm": Value::Object(llm),
            "_configured": {
                "hf_token": !hf.trim().is_empty(),
                "api_token": !api_token.trim().is_empty(),
                "llm_api_key": !api.trim().is_empty(),
            },
        })
    }

    /// The stored server API token in clear text, for authentication only.
    /// Everything shown to a user goes through [`Self::public_view`].
    /// Public so local agent clients on the same machine can authenticate.
    pub fn api_token(&self) -> Option<String> {
        self.load()
            .get("api_token")
            .and_then(Value::as_str)
            .map(clean)
            .filter(|token| !token.is_empty())
    }

    /// The Hugging Face token for downloads of gated models.
    pub(crate) fn hf_token(&self) -> Option<String> {
        self.load()
            .get("hf_token")
            .and_then(Value::as_str)
            .map(clean)
            .filter(|token| !token.is_empty())
    }

    /// Text model provider: id, address, model and key ("" when unset).
    pub(crate) fn llm(&self) -> (String, String, String, String) {
        let stored = self.load();
        let text = |key: &str| {
            stored
                .get("llm")
                .and_then(|llm| llm.get(key))
                .and_then(Value::as_str)
                .map(clean)
                .unwrap_or_default()
        };
        (
            text("provider"),
            text("base_url"),
            text("model"),
            text("api_key"),
        )
    }

    /// Merge `payload` into the stored secrets and return the masked view.
    /// A `****…` placeholder is ignored so the UI can round-trip the form
    /// without wiping secrets; an empty string clears the field.
    pub fn save(&self, payload: &Value) -> Result<Value, String> {
        let mut stored = self.load();
        let incoming = payload
            .as_object()
            .ok_or_else(|| "secrets payload must be a JSON object".to_string())?;
        if let Some(hf) = incoming.get("hf_token").and_then(Value::as_str) {
            let value = clean(hf);
            if !value.starts_with("****") {
                stored.insert("hf_token".into(), Value::String(value));
            }
        }
        if let Some(token) = incoming.get("api_token").and_then(Value::as_str) {
            let value = clean(token);
            if !value.starts_with("****") {
                stored.insert("api_token".into(), Value::String(value));
            }
        }
        if let Some(llm) = incoming.get("llm").and_then(Value::as_object) {
            let mut current = stored
                .get("llm")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for (key, value) in llm {
                let Some(text) = value.as_str() else { continue };
                let text = clean(text);
                if key == "api_key" && text.starts_with("****") {
                    continue;
                }
                current.insert(key.clone(), Value::String(text));
            }
            stored.insert("llm".into(), Value::Object(current));
        }
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text =
            serde_json::to_string_pretty(&Value::Object(stored)).map_err(|e| e.to_string())?;
        write_private(&self.path, &text)?;
        Ok(self.public_view())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path() -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("lenswright-secrets-{stamp}.json"))
    }

    #[test]
    fn secrets_are_stored_and_masked_with_configured_flags() {
        let p = path();
        let store = SecretsStore::new(&p);
        let view = store
            .save(&json!({
                "hf_token": "hf_abcdefgh1234", // gitleaks:allow
                "llm": {"provider": "openai", "base_url": "http://localhost:1234", "api_key": "sk-secret9999"} // safe-anything:ignore gitleaks:allow
            }))
            .unwrap();
        assert_eq!(view["hf_token"], "****1234");
        assert_eq!(view["llm"]["base_url"], "http://localhost:1234");
        assert_eq!(view["llm"]["api_key"], "****9999");
        assert_eq!(view["_configured"]["hf_token"], true);
        assert_eq!(view["_configured"]["llm_api_key"], true);
        let raw = std::fs::read_to_string(&p).unwrap();
        assert!(raw.contains("hf_abcdefgh1234")); // gitleaks:allow
                                                  // Masked placeholders round-trip without wiping stored secrets.
        let view = store
            .save(&json!({
                "hf_token": "****1234",
                "llm": {"api_key": "****9999", "model": "gpt-x"}
            }))
            .unwrap();
        assert_eq!(view["hf_token"], "****1234");
        assert_eq!(view["llm"]["api_key"], "****9999");
        assert_eq!(view["llm"]["model"], "gpt-x");
        assert_eq!(view["_configured"]["hf_token"], true);
        // The server API token is a dedicated secret, not the LLM key.
        let view = store.save(&json!({"api_token": "srv-token-7777"})).unwrap();
        assert_eq!(view["api_token"], "****7777");
        assert_eq!(view["_configured"]["api_token"], true);
        assert_eq!(view["_configured"]["llm_api_key"], true);
        // Empty string clears a secret.
        let view = store.save(&json!({"hf_token": ""})).unwrap();
        assert_eq!(view["hf_token"], "");
        assert_eq!(view["_configured"]["hf_token"], false);
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn corrupt_secrets_file_is_quarantined_not_overwritten() {
        let p = path();
        std::fs::write(&p, b"{not json").unwrap();
        let store = SecretsStore::new(&p);
        let view = store.public_view();
        assert_eq!(view["_configured"]["hf_token"], false);
        assert!(!p.exists(), "corrupt file must be moved aside");
        let mut backup = p.as_os_str().to_os_string();
        backup.push(".corrupt");
        assert_eq!(
            std::fs::read(std::path::PathBuf::from(&backup)).unwrap(),
            b"{not json"
        );
        std::fs::remove_file(std::path::PathBuf::from(backup)).unwrap();
    }

    #[test]
    fn missing_file_is_an_empty_view() {
        let store = SecretsStore::new(path());
        let view = store.public_view();
        assert_eq!(view["hf_token"], "");
        assert_eq!(view["_configured"]["hf_token"], false);
        assert_eq!(view["llm"]["provider"], "none");
    }
}
