//! Small client of the server that runs inside this process.

use serde_json::Value;
use std::path::Path;
use std::time::Duration;

pub type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Why something did not work, in words for the user.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Problem {
    /// 0 when the server was not reached at all.
    pub status: u16,
    pub text: String,
    /// What has to be downloaded first: ("engine" or "model", its id).
    pub missing: Option<(String, String)>,
}

impl Problem {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    fn from_answer(status: u16, body: &str) -> Self {
        let value: Value = serde_json::from_str(body).unwrap_or_default();
        let text = ["error", "detail", "message", "reason"]
            .iter()
            .find_map(|key| value[*key].as_str().filter(|text| !text.is_empty()))
            .map(str::to_string)
            .unwrap_or_else(|| match status {
                401 => "The API token is not accepted.".to_string(),
                413 => "The file is too large.".to_string(),
                _ => format!(
                    "The server answered with an error ({status}). {}",
                    body.chars().take(200).collect::<String>()
                ),
            });
        let part = |key: &str| value["missing"][key].as_str().map(str::to_string);
        Self {
            status,
            text,
            missing: part("kind").zip(part("id")),
        }
    }
}

impl From<reqwest::Error> for Problem {
    fn from(error: reqwest::Error) -> Self {
        tracing::warn!("server not reached: {error}");
        Self::new("The built-in server does not answer. Close Lenswright and open it again.")
    }
}

pub type Answer<T> = Result<T, Problem>;

#[derive(Clone)]
pub struct Api {
    client: reqwest::Client,
    base: String,
    /// Source of the server's own API token, needed in LAN mode.
    auth: lw_server::auth::AuthConfig,
}

impl Api {
    pub fn new(base: String, auth: lw_server::auth::AuthConfig) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            // The server is this process: never send its token to a proxy.
            // There is no overall limit, the server limits each job itself.
            .no_proxy()
            .build()
            .expect("http client");
        Self { client, base, auth }
    }

    /// Send with the current token (read each time, so a changed one applies
    /// at once) and return the body of a successful answer.
    async fn send(&self, request: reqwest::RequestBuilder) -> Answer<Vec<u8>> {
        let request = match self.auth.effective_token() {
            Some(token) => request.bearer_auth(token),
            None => request,
        };
        let response = request.send().await?;
        let status = response.status();
        let body = response.bytes().await?;
        if status.is_success() {
            Ok(body.to_vec())
        } else {
            Err(Problem::from_answer(
                status.as_u16(),
                &String::from_utf8_lossy(&body),
            ))
        }
    }

    async fn send_json(&self, request: reqwest::RequestBuilder) -> Answer<Value> {
        let body = self.send(request).await?;
        if body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&body)
            .map_err(|_| Problem::new("The server returned an unexpected answer."))
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    pub async fn get(&self, path: &str) -> Answer<Value> {
        let request = self.client.get(self.url(path));
        self.send_json(request.timeout(Duration::from_secs(90)))
            .await
    }

    pub async fn get_bytes(&self, path: &str) -> Answer<Vec<u8>> {
        self.send(self.client.get(self.url(path))).await
    }

    pub async fn post(&self, path: &str, body: &Value) -> Answer<Value> {
        self.send_json(self.client.post(self.url(path)).json(body))
            .await
    }

    /// For answers that are a file (speech).
    pub async fn post_for_bytes(&self, path: &str, body: &Value) -> Answer<Vec<u8>> {
        self.send(self.client.post(self.url(path)).json(body)).await
    }

    /// Connection for a live transcript.
    pub async fn realtime(&self) -> Answer<Socket> {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let failed = |error: &dyn std::fmt::Display| {
            tracing::warn!("live transcript: {error}");
            Problem::new("The live transcript did not start. The recording goes on; write it down afterwards.")
        };
        let address = self.url("/v1/realtime").replacen("http", "ws", 1);
        let mut request = address.into_client_request().map_err(|e| failed(&e))?;
        if let Some(token) = self.auth.effective_token() {
            let value = format!("Bearer {token}")
                .parse()
                .map_err(|_| failed(&"token"))?;
            request.headers_mut().insert("Authorization", value);
        }
        let (socket, _) = tokio_tungstenite::connect_async(request)
            .await
            .map_err(|e| failed(&e))?;
        Ok(socket)
    }

    pub async fn put(&self, path: &str, body: &Value) -> Answer<Value> {
        self.send_json(self.client.put(self.url(path)).json(body))
            .await
    }

    pub async fn delete(&self, path: &str) -> Answer<Value> {
        self.send_json(self.client.delete(self.url(path))).await
    }

    pub async fn upload(
        &self,
        path: &str,
        file: &Path,
        fields: &[(&'static str, &str)],
    ) -> Answer<Value> {
        let bytes = tokio::fs::read(file)
            .await
            .map_err(|e| Problem::new(format!("{}: {e}", file.display())))?;
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".into());
        let part = reqwest::multipart::Part::bytes(bytes).file_name(name);
        let mut form = reqwest::multipart::Form::new().part("file", part);
        for (key, value) in fields {
            form = form.text(*key, (*value).to_string());
        }
        self.send_json(self.client.post(self.url(path)).multipart(form))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_engine_is_recognised() {
        let body =
            r#"{"error":"Needs whisper.cpp.","missing":{"kind":"engine","id":"whisper-cpp"}}"#;
        let problem = Problem::from_answer(503, body);
        assert_eq!(problem.text, "Needs whisper.cpp.");
        assert_eq!(
            problem.missing,
            Some(("engine".into(), "whisper-cpp".into()))
        );
        let plain = Problem::from_answer(500, "<html>");
        assert!(plain.text.contains("500") && plain.missing.is_none());
    }
}
