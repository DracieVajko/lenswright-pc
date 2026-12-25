//! Small async client for the embedded local server.

use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum Msg {
    Overview(Value),
    Models(Vec<Value>),
    Catalogue(Vec<Value>),
    Outputs(Vec<Value>),
    /// `/v1/models/resident` payload (currently loaded model, or none).
    Resident(Value),
    /// `/v1/autostart` state (login autostart enabled or not).
    Autostart(Value),
    Tasks(Vec<Value>),
    /// Image result for a screen tag ("generate", "upscale", "edit").
    Image {
        tag: &'static str,
        image: String,
        info: String,
    },
    ImageErr {
        tag: &'static str,
        error: String,
    },
    /// Text result for a screen tag ("chat", "transcribe", "caption").
    Text {
        tag: &'static str,
        text: String,
    },
    TextErr {
        tag: &'static str,
        error: String,
    },
    Progress {
        id: String,
        value: Value,
    },
    /// Catalogue download started (server model id known).
    CatStarted {
        cat_id: String,
        model_id: String,
    },
    /// Catalogue download could not start.
    CatFailed {
        cat_id: String,
        error: String,
    },
    HfResults(Vec<Value>),
    /// Raw thumbnail bytes for an image output (path is the outputs rel path).
    OutputThumb {
        path: String,
        bytes: Vec<u8>,
    },
    /// Voice ids from /v1/audio/voices.
    Voices(Vec<String>),
    /// `/v1/settings/secrets` masked view.
    Secrets(Value),
    Toast(String),
}

pub fn format_error(code: u16, body: &str) -> String {
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        for key in ["error", "detail", "reason"] {
            if let Some(s) = v.get(key).and_then(|x| x.as_str()) {
                if !s.is_empty() {
                    return format!("{code}: {s}");
                }
            }
        }
    }
    let trimmed: String = body.chars().take(300).collect();
    format!("{code}: {trimmed}")
}

fn base_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(900))
        // The server is this process: never send its token to a proxy.
        .no_proxy()
        .build()
        .expect("http client")
}

#[derive(Clone)]
pub struct Api {
    pub client: reqwest::Client,
    pub base: String,
    /// Source of the server's own API token, needed in LAN mode.
    auth: lw_server::auth::AuthConfig,
}

impl Api {
    pub fn new(base: String, auth: lw_server::auth::AuthConfig) -> Self {
        Self {
            client: base_client(),
            base,
            auth,
        }
    }

    /// A request to the embedded server, authenticated with the current
    /// token (read per request, so a changed token applies at once).
    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let request = self.client.request(method, self.url(path));
        match self.auth.effective_token() {
            Some(token) => request.bearer_auth(token),
            None => request,
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{}", self.base, path)
    }

    pub async fn get_json(&self, path: &str) -> Result<Value, String> {
        let r = self
            .request(reqwest::Method::GET, path)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = r.status();
        let text = r.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format_error(status.as_u16(), &text));
        }
        serde_json::from_str(&text).map_err(|e| format!("bad JSON from {path}: {e}"))
    }

    /// Fetch raw bytes (used for output thumbnails).
    pub async fn get_bytes(&self, path: &str) -> Result<Vec<u8>, String> {
        let r = self
            .request(reqwest::Method::GET, path)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = r.status();
        if !status.is_success() {
            return Err(format!("HTTP {}", status.as_u16()));
        }
        let bytes = r.bytes().await.map_err(|e| e.to_string())?;
        Ok(bytes.to_vec())
    }

    /// POST JSON and return the raw response bytes (audio, images).
    pub async fn post_bytes(&self, path: &str, body: &Value) -> Result<Vec<u8>, String> {
        let r = self
            .request(reqwest::Method::POST, path)
            .json(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = r.status();
        let bytes = r.bytes().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            let body = String::from_utf8_lossy(&bytes);
            return Err(format_error(status.as_u16(), &body));
        }
        Ok(bytes.to_vec())
    }

    pub async fn put_json(&self, path: &str, body: &Value) -> Result<Value, String> {
        let r = self
            .request(reqwest::Method::PUT, path)
            .json(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = r.status();
        let text = r.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format_error(status.as_u16(), &text));
        }
        serde_json::from_str(&text).map_err(|e| format!("bad JSON from {path}: {e}"))
    }

    pub async fn post_json(&self, path: &str, body: &Value) -> Result<Value, String> {
        let r = self
            .request(reqwest::Method::POST, path)
            .json(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = r.status();
        let text = r.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format_error(status.as_u16(), &text));
        }
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(&text).map_err(|e| format!("bad JSON from {path}: {e}"))
    }

    pub async fn post_empty(&self, path: &str) -> Result<Value, String> {
        let r = self
            .request(reqwest::Method::POST, path)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = r.status();
        let text = r.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format_error(status.as_u16(), &text));
        }
        if text.trim().is_empty() {
            Ok(Value::Null)
        } else {
            serde_json::from_str(&text).map_err(|e| format!("bad JSON from {path}: {e}"))
        }
    }

    pub async fn delete(&self, path: &str) -> Result<Value, String> {
        let r = self
            .request(reqwest::Method::DELETE, path)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = r.status();
        let text = r.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format_error(status.as_u16(), &text));
        }
        if text.trim().is_empty() {
            Ok(Value::Null)
        } else {
            Ok(serde_json::from_str(&text).unwrap_or(Value::Null))
        }
    }

    /// Multipart transcription upload.
    pub async fn transcribe(
        &self,
        file: &std::path::Path,
        model: &str,
        language: &str,
    ) -> Result<Value, String> {
        let bytes = tokio::fs::read(file)
            .await
            .map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("audio.wav")
            .to_string();
        let part = reqwest::multipart::Part::bytes(bytes).file_name(name);
        let form = reqwest::multipart::Form::new()
            .part("file", part)
            .text("model", model.to_string())
            .text("language", language.to_string());
        let r = self
            .request(reqwest::Method::POST, "/v1/audio/transcriptions")
            .multipart(form)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = r.status();
        let text = r.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(format_error(status.as_u16(), &text));
        }
        serde_json::from_str(&text).map_err(|e| format!("bad JSON: {e}"))
    }
}
