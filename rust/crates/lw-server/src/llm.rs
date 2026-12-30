//! The text model of another program or service.
//!
//! Lenswright writes no text itself. LM Studio, Ollama, Unsloth and the others
//! all speak the OpenAI chat format, so one client covers them. It is off by
//! default. The address comes from Settings, where the user may point it at
//! this PC or the home network on purpose, so the download rules of
//! [`crate::net`] do not apply; a key is never sent over plain http outside
//! this PC.

use std::process::Stdio;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

use crate::settings::SecretsStore;

/// Provider id and its usual address. The first [`LOCAL`] run on this PC.
pub const PROVIDERS: &[(&str, &str)] = &[
    ("unsloth", "http://127.0.0.1:8888/v1"),
    ("lmstudio", "http://127.0.0.1:1234/v1"),
    ("ollama", "http://127.0.0.1:11434/v1"),
    ("llamacpp", "http://127.0.0.1:8080/v1"),
    ("colibri", "http://127.0.0.1:8000/v1"),
    ("strata", "http://127.0.0.1:47831/v1"),
    ("openai", "https://api.openai.com/v1"),
    ("anthropic", "https://api.anthropic.com/v1"),
    ("mistral", "https://api.mistral.ai/v1"),
    (
        "gemini",
        "https://generativelanguage.googleapis.com/v1beta/openai",
    ),
    ("custom", ""),
];
const LOCAL: usize = 6;

/// A busy PC can take seconds to answer even this.
const LIST_TIMEOUT: Duration = Duration::from_secs(8);

/// Every program of this PC that answers, with its models, and the choice.
pub async fn connections(secrets: &SecretsStore) -> Value {
    let (chosen, base_url, model, _) = secrets.llm();
    let current = Provider::configured(secrets, LIST_TIMEOUT);
    let mut asked = Vec::new();
    for (at, (id, usual)) in PROVIDERS.iter().enumerate() {
        let provider = match &current {
            Some(provider) if *id == chosen => provider.clone(),
            // Nothing is sent to an online service that was not chosen.
            _ if at < LOCAL => Provider {
                base_url: usual.to_string(),
                model: String::new(),
                api_key: String::new(),
                timeout: LIST_TIMEOUT,
            },
            _ => continue,
        };
        asked.push(tokio::spawn(async move {
            let models = provider.models().await;
            json!({
                "id": id,
                "address": provider.base_url,
                "running": models.is_ok(),
                "models": models.as_deref().unwrap_or_default(),
                "error": models.err(),
            })
        }));
    }
    let mut programs = Vec::new();
    for row in asked {
        programs.extend(row.await.ok());
    }
    json!({
        "programs": programs,
        "chosen": if current.is_some() { chosen } else { "none".into() },
        "base_url": base_url,
        "model": model,
    })
}

#[derive(Clone)]
pub struct Provider {
    pub base_url: String,
    pub model: String,
    api_key: String,
    timeout: Duration,
}

impl Provider {
    /// The configured provider, or `None` when it is switched off.
    pub fn configured(secrets: &SecretsStore, timeout: Duration) -> Option<Self> {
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
            timeout,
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
        self.ask_with(system, user, json!({})).await
    }

    /// Like [`Self::ask`] with more settings, such as `temperature`.
    pub async fn ask_with(
        &self,
        system: &str,
        user: &str,
        mut body: Value,
    ) -> Result<String, String> {
        body["messages"] = json!([
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ]);
        body["stream"] = json!(false);
        let answer = self.complete(body).await?;
        let choice = &answer["choices"][0];
        if choice["finish_reason"] == "length" {
            return Err("The answer of the text model was cut off because it is too long.".into());
        }
        choice["message"]["content"]
            .as_str()
            .map(|text| text.trim().to_string())
            .ok_or_else(|| "The text model returned no text.".into())
    }

    /// Send a chat request and return the whole answer.
    pub async fn complete(&self, mut body: Value) -> Result<Value, String> {
        if body["model"].as_str().unwrap_or("").is_empty() {
            match self.model.as_str() {
                "" => {
                    if let Some(body) = body.as_object_mut() {
                        body.remove("model");
                    }
                }
                model => body["model"] = json!(model),
            }
        }
        let answer = self.call("/chat/completions", Some(&body)).await?;
        if answer["choices"][0].is_object() {
            return Ok(answer);
        }
        Err(format!(
            "The text model refused the request: {}",
            reason(&answer)
        ))
    }

    /// Names of the models, the loaded ones first.
    pub async fn models(&self) -> Result<Vec<String>, String> {
        let answer = self.call("/models", None).await?;
        let rows = answer["data"]
            .as_array()
            .ok_or_else(|| reason(&answer).to_string())?;
        let mut rows: Vec<(bool, String)> = rows
            .iter()
            .filter_map(|row| Some((row["loaded"] != true, row["id"].as_str()?.to_string())))
            .collect();
        rows.sort_by_key(|(waiting, _)| *waiting);
        Ok(rows.into_iter().map(|(_, id)| id).collect())
    }

    async fn call(&self, path: &str, body: Option<&Value>) -> Result<Value, String> {
        self.check()?;
        let limit = self.timeout.as_secs().max(1).to_string();
        let mut command = tokio::process::Command::from(lw_engine::quiet("curl"));
        command
            .args(["-q", "-sS", "--proto", "=http,https", "--max-time", &limit])
            .args([
                "--connect-timeout",
                "5",
                "--noproxy",
                "127.0.0.1,localhost,::1",
                "-K",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command
            .spawn()
            .map_err(|e| format!("The program curl is missing: {e}"))?;
        // Key and text go through stdin: arguments are visible to every
        // program on this PC.
        let mut config = format!("url = \"{}{path}\"\n", self.base_url);
        if let Some(body) = body {
            let quoted = body.to_string().replace('\\', "\\\\").replace('"', "\\\"");
            config.push_str(&format!(
                "header = \"Content-Type: application/json\"\ndata-raw = \"{quoted}\"\n"
            ));
        }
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
        if done.status.code() == Some(28) {
            return Err(format!(
                "The text model at {} did not finish in time.",
                self.base_url
            ));
        }
        if !done.status.success() {
            return Err(format!(
                "The text model at {} does not answer. Is the program running?",
                self.base_url
            ));
        }
        serde_json::from_slice(&done.stdout)
            .map_err(|_| "The text model returned an unexpected answer.".to_string())
    }
}

fn reason(answer: &Value) -> &str {
    ["/error/message", "/error", "/detail", "/message"]
        .iter()
        .find_map(|at| answer.pointer(at)?.as_str())
        .unwrap_or("it returned no text")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(base_url: &str, api_key: &str) -> Provider {
        Provider {
            base_url: base_url.into(),
            model: "m".into(),
            api_key: api_key.into(),
            timeout: Duration::from_secs(20),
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
            "/v1/models",
            axum::routing::get(|| async {
                Json(json!({"data": [{"id": "a"}, {"id": "b", "loaded": true}]}))
            }),
        ).route(
            "/v1/chat/completions",
            post(|Json(body): Json<Value>| async move {
                if body["max_tokens"] == 1 {
                    return Json(json!({"choices": [{"message": {"content": "x"}, "finish_reason": "length"}]}));
                }
                if body["model"] == "gone" {
                    return Json(json!({"error": {"message": "no such model"}}));
                }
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
        assert_eq!(llm.models().await.unwrap(), ["b", "a"]);
        let short = llm.ask_with("s", "x", json!({"max_tokens": 1})).await;
        assert!(short.unwrap_err().contains("cut off"));
        let gone = llm.complete(json!({"model": "gone"})).await;
        assert!(gone.unwrap_err().contains("no such model"));
        let nobody = provider("http://127.0.0.1:9/v1", "");
        assert!(nobody
            .ask("s", "x")
            .await
            .unwrap_err()
            .contains("does not answer"));
    }
}
