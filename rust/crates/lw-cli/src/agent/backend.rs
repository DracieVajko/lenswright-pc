//! How agent commands reach the Lenswright server.
//!
//! Order: `LENSWRIGHT_URL`, then the discovery file `<data>/agent.json`
//! written by a running server, then an embedded server started in this
//! process on a free loopback port (same code as the desktop app's server).

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use super::Ctx;

#[derive(Clone)]
pub struct Backend {
    pub base: String,
    token: Option<String>,
    client: reqwest::Client,
    /// "env", "discovered" or "embedded".
    pub source: &'static str,
}

/// An HTTP answer from the server: status code and JSON body.
#[derive(Debug, Clone)]
pub struct Answer {
    pub status: u16,
    pub body: Value,
}

impl Answer {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The body, or an error text that keeps the server's reason and hint.
    pub fn into_result(self) -> Result<Value, String> {
        if self.ok() {
            return Ok(self.body);
        }
        let reason = self.body["error"]
            .as_str()
            .or_else(|| self.body["detail"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| self.body.to_string());
        let mut text = format!("HTTP {}: {reason}", self.status);
        if let Some(hint) = self.body["hint"]
            .as_str()
            .or_else(|| self.body["reason"].as_str())
        {
            if hint != reason {
                text.push_str(&format!(" (hint: {hint})"));
            }
        }
        Err(text)
    }
}

/// A file part of a multipart request.
pub struct FilePart {
    pub field: String,
    pub path: PathBuf,
}

fn client(timeout: Duration) -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(timeout)
        .no_proxy()
        .build()
        .unwrap_or_default()
}

/// The token for `/v1/*` on this machine: env first, then the secrets file.
fn local_token(data_dir: &Path) -> Option<String> {
    std::env::var("LENSWRIGHT_API_TOKEN")
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .or_else(|| {
            lw_server::settings::SecretsStore::new(data_dir.join("secrets.json")).api_token()
        })
}

impl Backend {
    pub fn at(base: &str, token: Option<String>, source: &'static str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
            token,
            // Image generation and transcription can run for minutes.
            client: client(Duration::from_secs(60 * 60)),
            source,
        }
    }

    /// A running server, if one answers. Never starts anything.
    pub async fn find_running(ctx: &Ctx) -> Option<Self> {
        if let Ok(url) = std::env::var("LENSWRIGHT_URL") {
            if !url.trim().is_empty() {
                let backend = Self::at(&url, local_token(&ctx.data_dir), "env");
                return backend.alive().await.then_some(backend);
            }
        }
        let disc = lw_server::agent_discovery::read(&ctx.data_dir)?;
        let host = disc["host"].as_str().unwrap_or("127.0.0.1");
        let port = disc["port"].as_u64()?;
        let backend = Self::at(
            &format!("http://{host}:{port}"),
            local_token(&ctx.data_dir),
            "discovered",
        );
        backend.alive().await.then_some(backend)
    }

    /// A running server, or an embedded one started in this process.
    pub async fn connect(ctx: &Ctx) -> anyhow::Result<Self> {
        if let Some(found) = Self::find_running(ctx).await {
            return Ok(found);
        }
        Self::embedded(ctx).await
    }

    /// Start the Lenswright server inside this process on 127.0.0.1:<free>.
    pub async fn embedded(ctx: &Ctx) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&ctx.data_dir)?;
        let state = lw_server::AppState::with_data_dir(&ctx.models_dir, &ctx.data_dir);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        tokio::spawn(async move {
            if let Err(e) = lw_server::serve_listener(state, listener, false).await {
                eprintln!("lw agent: embedded server stopped: {e}");
            }
        });
        let backend = Self::at(
            &format!("http://{addr}"),
            local_token(&ctx.data_dir),
            "embedded",
        );
        for _ in 0..50 {
            if backend.alive().await {
                return Ok(backend);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        anyhow::bail!("the embedded server did not start on {addr}")
    }

    pub async fn alive(&self) -> bool {
        client(Duration::from_secs(2))
            .get(format!("{}/health", self.base))
            .send()
            .await
            .is_ok_and(|r| r.status().is_success())
    }

    fn auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match &self.token {
            Some(token) => req.bearer_auth(token),
            None => req,
        }
    }

    async fn finish(&self, req: reqwest::RequestBuilder) -> Result<Answer, String> {
        let res = self
            .auth(req)
            .send()
            .await
            .map_err(|e| format!("Lenswright server unreachable at {}: {e}", self.base))?;
        let status = res.status().as_u16();
        let text = res.text().await.unwrap_or_default();
        let body = serde_json::from_str(&text).unwrap_or_else(|_| json!({"text": text}));
        Ok(Answer { status, body })
    }

    pub async fn get(&self, path: &str) -> Result<Answer, String> {
        self.finish(self.client.get(format!("{}{path}", self.base)))
            .await
    }

    pub async fn post(&self, path: &str, body: &Value) -> Result<Answer, String> {
        self.finish(self.client.post(format!("{}{path}", self.base)).json(body))
            .await
    }

    pub async fn delete(&self, path: &str) -> Result<Answer, String> {
        self.finish(self.client.delete(format!("{}{path}", self.base)))
            .await
    }

    /// Multipart POST: one file part plus text fields (arrays repeat the field).
    pub async fn post_form(
        &self,
        path: &str,
        file: &FilePart,
        fields: &serde_json::Map<String, Value>,
    ) -> Result<Answer, String> {
        let bytes = tokio::fs::read(&file.path)
            .await
            .map_err(|e| format!("cannot read {}: {e}", file.path.display()))?;
        let name = file
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file.bin".into());
        let mut form = reqwest::multipart::Form::new().part(
            file.field.clone(),
            reqwest::multipart::Part::bytes(bytes).file_name(name),
        );
        for (key, value) in fields {
            let values = match value {
                Value::Array(items) => items.clone(),
                other => vec![other.clone()],
            };
            for value in values {
                let text = match value {
                    Value::String(s) => s,
                    Value::Null => continue,
                    other => other.to_string(),
                };
                form = form.text(key.clone(), text);
            }
        }
        self.finish(
            self.client
                .post(format!("{}{path}", self.base))
                .multipart(form),
        )
        .await
    }
}

impl Backend {
    /// POST JSON and keep a non-JSON answer (audio) as bytes.
    pub async fn post_raw(
        &self,
        path: &str,
        body: &Value,
    ) -> Result<(u16, String, Vec<u8>), String> {
        let res = self
            .auth(self.client.post(format!("{}{path}", self.base)).json(body))
            .send()
            .await
            .map_err(|e| format!("Lenswright server unreachable at {}: {e}", self.base))?;
        let status = res.status().as_u16();
        let kind = res
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let bytes = res.bytes().await.map_err(|e| e.to_string())?.to_vec();
        Ok((status, kind, bytes))
    }
}
