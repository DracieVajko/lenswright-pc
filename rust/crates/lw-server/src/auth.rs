//! Bearer-token authentication for `/v1/*` routes.
//!
//! The token can be set via the `LENSWRIGHT_API_TOKEN` environment variable
//! or stored in the settings. When a token is configured, all `/v1/*` routes
//! require the `Authorization: Bearer <token>` header (except `/v1/health`,
//! `/v1/healthz`, `/v1/webui` which remain open).

use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use std::sync::Arc;

use crate::settings::SecretsStore;

#[derive(Clone, Debug)]
pub struct AuthConfig {
    /// Token from env var (highest priority)
    pub env_token: Option<String>,
    /// Token from settings store
    pub settings: Arc<SecretsStore>,
    /// Whether to enforce auth (set when listening on LAN)
    pub enforce: bool,
}

impl AuthConfig {
    /// Load token from env; returns None if empty/unset.
    fn token_from_env() -> Option<String> {
        std::env::var("LENSWRIGHT_API_TOKEN")
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    }

    /// Load token from settings (secrets store).
    fn token_from_settings(settings: &SecretsStore) -> Option<String> {
        let view = settings.public_view();
        view["llm"]["api_key"]
            .as_str()
            .filter(|s| !s.is_empty() && !s.starts_with("****"))
            .map(|s| s.to_string())
    }

    pub fn new(settings: Arc<SecretsStore>, enforce: bool) -> Self {
        Self {
            env_token: Self::token_from_env(),
            settings,
            enforce,
        }
    }

    /// Get the effective token (env takes priority over settings).
    pub fn effective_token(&self) -> Option<String> {
        self.env_token
            .clone()
            .or_else(|| Self::token_from_settings(&self.settings))
    }

    /// Check if auth is required for the given path.
    pub fn required_for(&self, path: &str) -> bool {
        if !self.enforce {
            return false;
        }
        let token = self.effective_token();
        if token.is_none() {
            return false;
        }
        // Health and WebUI are always open
        if path == "/health" || path == "/healthz" || path == "/" || path == "/webui" {
            return false;
        }
        // All /v1/* routes require auth
        path.starts_with("/v1/")
    }
}

pub async fn auth_middleware(State(auth): State<AuthConfig>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if !auth.required_for(path) {
        return next.run(req).await;
    }

    let Some(expected) = auth.effective_token() else {
        return next.run(req).await;
    };

    let auth_header = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let provided = auth_header
        .strip_prefix("Bearer ")
        .or_else(|| auth_header.strip_prefix("bearer "))
        .unwrap_or("");

    if provided != expected {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": "unauthorized",
                "detail": "invalid or missing bearer token",
            })),
        )
            .into_response();
    }

    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;
    use std::sync::Arc;

    fn auth_config(token: Option<String>, enforce: bool) -> AuthConfig {
        AuthConfig {
            env_token: token,
            settings: Arc::new(SecretsStore::new(
                std::env::temp_dir().join("test-secrets.json"),
            )),
            enforce,
        }
    }

    #[tokio::test]
    async fn no_enforce_allows_all() {
        let cfg = auth_config(Some("secret".into()), false);
        assert!(!cfg.required_for("/v1/models"));
        assert!(!cfg.required_for("/health"));
    }

    #[tokio::test]
    async fn no_token_allows_all_when_enforced() {
        let cfg = auth_config(None, true);
        assert!(!cfg.required_for("/v1/models"));
    }

    #[tokio::test]
    async fn health_always_open() {
        let cfg = auth_config(Some("secret".into()), true);
        assert!(!cfg.required_for("/health"));
        assert!(!cfg.required_for("/healthz"));
        assert!(!cfg.required_for("/"));
        assert!(!cfg.required_for("/webui"));
    }

    #[tokio::test]
    async fn v1_routes_require_auth_when_enforced() {
        let cfg = auth_config(Some("secret".into()), true);
        assert!(cfg.required_for("/v1/models"));
        assert!(cfg.required_for("/v1/images/generations"));
        assert!(cfg.required_for("/v1/settings"));
    }
}
