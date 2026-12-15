use std::path::PathBuf;

use serde_json::{json, Map, Value};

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
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    }

    /// A value with secrets replaced by `{"set": true, "hint": "…last4"}`.
    fn redact(value: &Value) -> Value {
        match value {
            Value::String(s) => {
                let hint: String = s
                    .chars()
                    .rev()
                    .take(4)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                json!({"set": !s.is_empty(), "hint": if s.is_empty() { String::new() } else { format!("…{hint}") }})
            }
            Value::Object(map) => {
                let mut out = Map::new();
                for (key, inner) in map {
                    let secret_key = ["key", "token", "secret", "password"]
                        .iter()
                        .any(|needle| key.to_ascii_lowercase().contains(needle));
                    if secret_key {
                        out.insert(key.clone(), Self::redact(inner));
                    } else {
                        out.insert(key.clone(), inner.clone());
                    }
                }
                Value::Object(out)
            }
            other => other.clone(),
        }
    }

    pub fn public_view(&self) -> Value {
        let stored = self.load();
        let mut out = Map::new();
        for (key, value) in &stored {
            out.insert(key.clone(), Self::redact(value));
        }
        Value::Object(out)
    }

    /// Merge `payload` into the stored object and return the redacted view.
    pub fn save(&self, payload: &Value) -> Result<Value, String> {
        let mut stored = self.load();
        let incoming = payload
            .as_object()
            .ok_or_else(|| "secrets payload must be a JSON object".to_string())?;
        for (key, value) in incoming {
            stored.insert(key.clone(), value.clone());
        }
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text =
            serde_json::to_string_pretty(&Value::Object(stored)).map_err(|e| e.to_string())?;
        std::fs::write(&self.path, text).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o600));
        }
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
        std::env::temp_dir().join(format!("lw-secrets-{stamp}.json"))
    }

    #[test]
    fn secrets_are_stored_and_redacted() {
        let p = path();
        let store = SecretsStore::new(&p);
        let view = store
            .save(&json!({
                "hf_token": "hf_abcdefgh1234", // gitleaks:allow
                "llm": {"base_url": "http://localhost:1234", "api_key": "sk-secret9999"} // safe-anything:ignore gitleaks:allow
            }))
            .unwrap();
        assert_eq!(view["hf_token"]["set"], true);
        assert_eq!(view["hf_token"]["hint"], "…1234");
        assert_eq!(view["llm"]["base_url"], "http://localhost:1234");
        assert_eq!(view["llm"]["api_key"]["hint"], "…9999");
        let raw = std::fs::read_to_string(&p).unwrap();
        assert!(raw.contains("hf_abcdefgh1234")); // gitleaks:allow
        assert_eq!(store.public_view()["hf_token"]["hint"], "…1234");
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn missing_file_is_an_empty_view() {
        let store = SecretsStore::new(path());
        assert_eq!(store.public_view(), json!({}));
    }
}
