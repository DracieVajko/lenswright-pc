//! Bearer-token authentication for `/v1/*` routes.
//!
//! The token can be set via the `LENSWRIGHT_API_TOKEN` environment variable
//! or stored in the settings. When a token is configured, all `/v1/*` routes
//! require the `Authorization: Bearer <token>` header (except `/v1/health`,
//! `/v1/healthz`, `/v1/webui` which remain open).

use axum::{
    extract::{Request, State},
    http::{header, StatusCode},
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

    /// Load the server API token from settings (secrets store).
    ///
    /// This is a dedicated credential: the LLM provider key is NOT a server
    /// password and must never authenticate API requests.
    fn token_from_settings(settings: &SecretsStore) -> Option<String> {
        settings.api_token()
    }

    pub fn new(settings: Arc<SecretsStore>, enforce: bool) -> Self {
        let configured = Self {
            env_token: Self::token_from_env(),
            settings,
            enforce,
        };
        if enforce && configured.effective_token().is_none() {
            tracing::warn!(
                "server listens on the local network but no API token is set: \
                 set LENSWRIGHT_API_TOKEN or the api_token secret to require \
                 Authorization on /v1/*"
            );
        }
        configured
    }

    /// Get the effective token (env takes priority over settings).
    pub fn effective_token(&self) -> Option<String> {
        self.env_token
            .clone()
            .or_else(|| Self::token_from_settings(&self.settings))
    }

    /// Whether saving `payload` would remove the only token protecting a
    /// server that other devices can reach.
    pub fn would_remove_required_token(&self, payload: &serde_json::Value) -> bool {
        let clears = payload["api_token"]
            .as_str()
            .is_some_and(|t| t.replace('\0', "").trim().is_empty());
        clears
            && self.enforce
            && self.env_token.is_none()
            && self.settings.api_token().is_some()
            && !insecure_lan_allowed()
    }

    /// Check if auth is required for the given path.
    ///
    /// A LAN server whose token disappeared (cleared or file removed while
    /// running) stays closed: a missing token must never open the API.
    pub fn required_for(&self, path: &str) -> bool {
        if !self.enforce {
            return false;
        }
        if self.effective_token().is_none() && insecure_lan_allowed() && !changes_this_pc(path) {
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

/// Actions that install programs or change how this PC starts them. A server
/// opened to the network without a token still refuses these.
fn changes_this_pc(path: &str) -> bool {
    [
        "/v1/update/apply",
        "/v1/autostart",
        "/v1/settings/secrets",
        "/v1/runtime-catalog",
        "/v1/runtime-packages",
        "/v1/tasks",
    ]
    .iter()
    .any(|prefix| path.starts_with(prefix))
}

/// Compare two byte strings without early exit, so response timing does not
/// leak how many leading token characters matched.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub async fn auth_middleware(State(auth): State<AuthConfig>, req: Request, next: Next) -> Response {
    let path = req.uri().path();
    if !auth.required_for(path) {
        return next.run(req).await;
    }

    let expected = auth.effective_token();

    let auth_header = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    let provided = auth_header
        .strip_prefix("Bearer ")
        .or_else(|| auth_header.strip_prefix("bearer "))
        .unwrap_or("");

    let authorized = expected
        .as_deref()
        .is_some_and(|token| constant_time_eq(provided.as_bytes(), token.as_bytes()));
    if !authorized {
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
    async fn a_missing_token_keeps_a_lan_server_closed() {
        let cfg = auth_config(None, true);
        assert!(cfg.required_for("/v1/models"));
        assert!(!cfg.required_for("/health"));
    }

    #[test]
    fn a_token_saved_in_settings_is_used_and_cannot_be_cleared_on_the_lan() {
        let path =
            std::env::temp_dir().join(format!("lenswright-auth-{}.json", std::process::id()));
        let store = SecretsStore::new(&path);
        store
            .save(&json!({"api_token": "test-token-7777"}))
            .unwrap(); // gitleaks:allow
        let mut cfg = AuthConfig {
            env_token: None,
            settings: Arc::new(store),
            enforce: true,
        };
        assert_eq!(cfg.effective_token().as_deref(), Some("test-token-7777"));
        assert!(cfg.would_remove_required_token(&json!({"api_token": " "})));
        assert!(!cfg.would_remove_required_token(&json!({"api_token": "****7777"})));
        assert!(!cfg.would_remove_required_token(&json!({"hf_token": ""})));
        cfg.enforce = false;
        assert!(!cfg.would_remove_required_token(&json!({"api_token": ""})));
        std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn health_always_open() {
        let cfg = auth_config(Some("secret".into()), true);
        assert!(!cfg.required_for("/health"));
        assert!(!cfg.required_for("/healthz"));
        assert!(!cfg.required_for("/"));
        assert!(!cfg.required_for("/webui"));
    }

    #[test]
    fn constant_time_eq_matches_normal_equality() {
        assert!(constant_time_eq(b"secret", b"secret"));
        assert!(!constant_time_eq(b"secret", b"secreT"));
        assert!(!constant_time_eq(b"secret", b"secre"));
        assert!(!constant_time_eq(b"", b"x"));
        assert!(constant_time_eq(b"", b""));
    }

    #[tokio::test]
    async fn v1_routes_require_auth_when_enforced() {
        let cfg = auth_config(Some("secret".into()), true);
        assert!(cfg.required_for("/v1/models"));
        assert!(cfg.required_for("/v1/images/generations"));
        assert!(cfg.required_for("/v1/settings"));
    }
}

/// Whether serving on the LAN is acceptable.
///
/// An open API on `0.0.0.0` lets any device on the network run inference,
/// read outputs and execute code surfaces such as the Blender bridge. LAN
/// listening therefore requires a token, unless the operator explicitly
/// opts into an insecure network with `LENSWRIGHT_ALLOW_INSECURE_LAN=1`.
pub fn lan_auth_ok(listen_lan: bool, has_token: bool, allow_insecure: bool) -> bool {
    !listen_lan || has_token || allow_insecure
}

pub fn insecure_lan_allowed() -> bool {
    std::env::var("LENSWRIGHT_ALLOW_INSECURE_LAN")
        .map(|v| v.trim() == "1")
        .unwrap_or(false)
}

#[cfg(test)]
mod lan_tests {
    use super::lan_auth_ok;

    #[test]
    fn loopback_never_needs_a_token() {
        assert!(lan_auth_ok(false, false, false));
    }

    #[test]
    fn lan_requires_a_token_or_an_explicit_opt_in() {
        assert!(!lan_auth_ok(true, false, false));
        assert!(lan_auth_ok(true, true, false));
        assert!(lan_auth_ok(true, false, true));
    }
}
