//! CSRF guard for the Rust API.
//!
//! CORS stops a web page from *reading* responses, not from sending a form
//! POST to `127.0.0.1`. Browsers attach `Origin` to those requests; native
//! clients (curl, the OpenAI SDK, Android) do not. Unsafe methods are therefore
//! rejected when a browser Origin is present and does not match the request
//! Host.

use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

/// A write is same-origin when the Origin's authority equals the Host.
///
/// An empty Origin (non-browser client) is allowed. The literal `null` origin
/// (sandboxed iframe, `file://` page) is never allowed to write.
pub fn origin_allowed(origin: &str, host: &str) -> bool {
    let origin = origin.trim();
    if origin.is_empty() {
        return true;
    }
    if origin.eq_ignore_ascii_case("null") {
        return false;
    }
    let Some((scheme, rest)) = origin.split_once("://") else {
        return false;
    };
    if !matches!(scheme, "http" | "https") {
        return false;
    }
    let authority = rest.split('/').next().unwrap_or("");
    !authority.is_empty() && authority.eq_ignore_ascii_case(host.trim())
}

/// Origin check for a WebSocket handshake (CORS does not cover WebSockets).
pub fn handshake_allowed(headers: &HeaderMap) -> bool {
    origin_allowed(
        headers
            .get(header::ORIGIN)
            .and_then(|value| value.to_str().ok())
            .unwrap_or(""),
        headers
            .get(header::HOST)
            .and_then(|value| value.to_str().ok())
            .unwrap_or(""),
    )
}

pub async fn reject_cross_origin_writes(req: Request<axum::body::Body>, next: Next) -> Response {
    let is_write = matches!(
        *req.method(),
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    );
    if is_write && !handshake_allowed(req.headers()) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "cross-origin request rejected",
                "detail": "Origin is not this server",
            })),
        )
            .into_response();
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_origin_and_native_clients_are_allowed() {
        assert!(origin_allowed("", "127.0.0.1:8102"));
        assert!(origin_allowed("http://127.0.0.1:8102", "127.0.0.1:8102"));
        assert!(origin_allowed("https://pc.local:8102", "PC.LOCAL:8102"));
    }

    #[test]
    fn foreign_and_null_origins_are_rejected() {
        assert!(!origin_allowed("https://evil.example", "127.0.0.1:8102"));
        assert!(!origin_allowed("null", "127.0.0.1:8102"));
        assert!(!origin_allowed("http://127.0.0.1:9999", "127.0.0.1:8102"));
        assert!(!origin_allowed("file://x", "127.0.0.1:8102"));
    }

    #[test]
    fn websocket_handshake_checks_origin() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "127.0.0.1:8102".parse().unwrap());
        assert!(handshake_allowed(&headers));
        headers.insert(header::ORIGIN, "https://evil.example".parse().unwrap());
        assert!(!handshake_allowed(&headers));
        headers.insert(header::ORIGIN, "http://127.0.0.1:8102".parse().unwrap());
        assert!(handshake_allowed(&headers));
    }
}
