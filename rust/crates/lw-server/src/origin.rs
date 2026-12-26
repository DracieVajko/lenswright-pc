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

/// Whether a request may use this name for the server.
///
/// DNS rebinding: a web page can point its own name at 127.0.0.1 and then the
/// browser treats this server as part of that page. Such an attack needs a
/// public name, so addresses, single-word names of the home network and
/// `.local` style names stay allowed. Behind a reverse proxy, list the public
/// name in LW_ALLOWED_HOSTS (comma separated).
pub fn host_allowed(host: &str, extra: &str) -> bool {
    let host = host.trim().to_ascii_lowercase();
    let name = if let Some(v6) = host.strip_prefix('[') {
        let Some((address, _)) = v6.split_once(']') else {
            return false;
        };
        return address.parse::<std::net::Ipv6Addr>().is_ok();
    } else {
        host.split(':').next().unwrap_or("").trim_end_matches('.')
    };
    if name.is_empty() {
        return false;
    }
    name.parse::<std::net::Ipv4Addr>().is_ok()
        || !name.contains('.')
        || [".localhost", ".local", ".lan", ".home.arpa", ".internal"]
            .iter()
            .any(|end| name.ends_with(end))
        || extra
            .split(',')
            .any(|allowed| allowed.trim().eq_ignore_ascii_case(name))
}

pub async fn reject_foreign_hosts(req: Request<axum::body::Body>, next: Next) -> Response {
    // Browsers always send Host; a request without it is a local program.
    let host = req
        .headers()
        .get(header::HOST)
        .map(|value| value.to_str().unwrap_or("").to_string())
        .or_else(|| req.uri().authority().map(|a| a.to_string()));
    let extra = std::env::var("LW_ALLOWED_HOSTS").unwrap_or_default();
    if host.is_some_and(|host| !host_allowed(&host, &extra)) {
        return (
            StatusCode::MISDIRECTED_REQUEST,
            Json(json!({
                "error": "unknown server name",
                "detail": "Open this server by its address, or add the name to LW_ALLOWED_HOSTS.",
            })),
        )
            .into_response();
    }
    next.run(req).await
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
    fn a_foreign_name_for_this_pc_is_refused() {
        for good in [
            "127.0.0.1:8101",
            "192.168.1.20:8101",
            "[::1]:8101",
            "localhost:8101",
            "my-pc:8101",
            "my-pc.local:8101",
        ] {
            assert!(host_allowed(good, ""), "{good}");
        }
        for bad in ["evil.example:8101", "127.0.0.1.evil.example", "", "[evil"] {
            assert!(!host_allowed(bad, ""), "{bad}");
        }
        assert!(host_allowed("ai.example.com", "x.com, AI.example.com"));
    }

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
