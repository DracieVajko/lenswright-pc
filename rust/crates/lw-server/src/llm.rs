//! Optional text model from another program or service.
//!
//! LM Studio, Ollama, llama.cpp and the known cloud services all speak the
//! OpenAI chat format, so one client covers them. It is off by default. The
//! address comes from Settings, where the user may point it at this PC or the
//! home network on purpose, so the download rules of [`crate::net`] do not
//! apply; a key is never sent over plain http outside this PC.

use std::process::Stdio;

use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use crate::settings::SecretsStore;

/// Provider id and its usual address.
pub const PROVIDERS: &[(&str, &str)] = &[
    ("lmstudio", "http://127.0.0.1:1234/v1"),
    ("ollama", "http://127.0.0.1:11434/v1"),
    ("llamacpp", "http://127.0.0.1:8080/v1"),
    ("openai", "https://api.openai.com/v1"),
    ("anthropic", "https://api.anthropic.com/v1"),
    ("mistral", "https://api.mistral.ai/v1"),
    (
        "gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai",
    ),
    ("custom", ""),
];

#[derive(Clone)]
pub struct Provider {
    pub base_url: String,
    pub model: String,
    api_key: String,
}

impl Provider {
    /// The configured provider, or `None` when it is switched off.
    pub fn configured(secrets: &SecretsStore) -> Option<Self> {
        let (provider, base_url, model, api_key) = secrets.llm();
        let default = PROVIDERS.iter().find(|(id, _)| *id == provider)?.1;
        let base_url = if base_url.is_empty() {
            default.to_string()
        } else {
            base_url
        };
        (!base_url.is_empty()).then(|| Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            model,
            api_key,
        })
    }

    fn check(&self) -> Result<(), String> {
        let clean = |s: &str| s.chars().all(|c| !c.is_control() && c != '"' && c != '\\');
        if !clean(&self.base_url) || !clean(&self.api_key) {
            return Err(
                "The text model address or key contains characters that are not allowed.".into(),
            );
        }
        if self.base_url.starts_with("https://") {
            return Ok(());
        }
        let Some(rest) = self.base_url.strip_prefix("http://") else {
            return Err("The text model address must start with http:// or https://.".into());
        };
        let host = rest.split('/').next().unwrap_or("");
        let this_pc = ["localhost", "127.0.0.1", "[::1]"]
            .iter()
            .any(|name| host == *name || host.starts_with(&format!("{name}:")));
        if !this_pc && !self.api_key.is_empty() {
            return Err("A key is only sent over https:// or to a program on this PC.".into());
        }
        Ok(())
    }

    /// Ask the model once and return its text.
    pub async fn ask(&self, system: &str, user: &str) -> Result<String, String> {
        self.check()?;
        let mut body = json!({
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user},
            ],
            "stream": false,
        });
        if !self.model.is_empty() {
            body["model"] = json!(self.model);
        }
        let mut command = tokio::process::Command::from(lw_engine::quiet("curl"));
        command
            .args(["-q", "-sS", "--proto", "=http,https", "--max-time", "600"])
            .args(["--connect-timeout", "10", "-K", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command
            .spawn()
            .map_err(|e| format!("The program curl is missing: {e}"))?;
        // Key and text go through stdin: arguments are visible to every
        // program on this PC.
        let quote = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
        let mut config = format!(
            "url = \"{}/chat/completions\"\nheader = \"Content-Type: application/json\"\ndata-raw = \"{}\"\n",
            self.base_url,
            quote(&body.to_string())
        );
        if !self.api_key.is_empty() {
            config.push_str(&format!(
                "header = \"Authorization: Bearer {}\"\n",
                self.api_key
            ));
        }
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(config.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
        }
        let done = child.wait_with_output().await.map_err(|e| e.to_string())?;
        if !done.status.success() {
            return Err(format!(
                "The text model at {} does not answer. Is the program running?",
                self.base_url
            ));
        }
        let answer: Value = serde_json::from_slice(&done.stdout)
            .map_err(|_| "The text model returned an unexpected answer.".to_string())?;
        if let Some(text) = answer["choices"][0]["message"]["content"].as_str() {
            return Ok(text.trim().to_string());
        }
        let reason = answer["error"]["message"]
            .as_str()
            .or_else(|| answer["error"].as_str())
            .unwrap_or("it returned no text");
        Err(format!("The text model refused the request: {reason}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(base_url: &str, api_key: &str) -> Provider {
        Provider {
            base_url: base_url.into(),
            model: "m".into(),
            api_key: api_key.into(),
        }
    }

    #[test]
    fn a_key_never_travels_unencrypted() {
        assert!(provider("http://127.0.0.1:1234/v1", "k").check().is_ok());
        assert!(provider("https://api.openai.com/v1", "k").check().is_ok());
        assert!(provider("http://192.168.1.5:1234/v1", "").check().is_ok());
        assert!(provider("http://192.168.1.5:1234/v1", "k").check().is_err());
        assert!(provider("http://localhost.example.com/v1", "k")
            .check()
            .is_err());
        assert!(provider("file:///etc", "").check().is_err());
        assert!(provider("https://a/\"\nurl = \"b", "").check().is_err());
    }

    #[tokio::test]
    async fn asks_an_openai_compatible_server() {
        use axum::{routing::post, Json, Router};
        let app = Router::new().route(
            "/v1/chat/completions",
            post(|Json(body): Json<Value>| async move {
                let text = body["messages"][1]["content"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                Json(json!({"choices": [{"message": {"content": format!("<{text}>")}}]}))
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await });
        let llm = provider(&format!("http://{address}/v1"), "test-key");
        let tricky = "riadok \"1\"\nriadok \\2 č";
        assert_eq!(llm.ask("s", tricky).await.unwrap(), format!("<{tricky}>"));
        let nobody = provider("http://127.0.0.1:9/v1", "");
        assert!(nobody
            .ask("s", "x")
            .await
            .unwrap_err()
            .contains("does not answer"));
    }
}
