//! Declared PC/Android API differences.
//!
//! The shared allowlist lists routes that only exist on one platform. A route
//! declared with `"action": "503"` is answered here with an honest 503 and the
//! documented reason instead of a bare 404, so clients can tell "not on this
//! platform" from "typo".

use axum::http::{StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

const ALLOWLIST: &str = include_str!("../../../../shared/parity/allowlist.json");

fn segments(path: &str) -> Vec<&str> {
    path.trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect()
}

/// Segment-wise match supporting `{}` (one segment) and `{...}` (tail).
fn pattern_matches(pattern: &str, path: &str) -> bool {
    let pat = segments(pattern);
    let parts = segments(path);
    for (i, seg) in pat.iter().enumerate() {
        if *seg == "{...}" {
            return parts.len() > i;
        }
        if i >= parts.len() {
            return false;
        }
        let wildcard = seg.starts_with('{') && seg.ends_with('}');
        if !wildcard && *seg != parts[i] {
            return false;
        }
    }
    pat.len() == parts.len()
}

fn unsupported_reason(path: &str) -> Option<String> {
    let value: Value = serde_json::from_str(ALLOWLIST).ok()?;
    let entries = value.get("android_only")?.as_object()?;
    for (pattern, entry) in entries {
        if entry.get("action").and_then(Value::as_str) != Some("503") {
            continue;
        }
        if pattern_matches(pattern, path) {
            return Some(
                entry
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("not supported on this platform")
                    .to_string(),
            );
        }
    }
    None
}

pub async fn fallback(uri: Uri) -> Response {
    let path = uri.path();
    if let Some(reason) = unsupported_reason(path) {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({"error": reason, "platform": "pc"})),
        )
            .into_response();
    }
    (
        StatusCode::NOT_FOUND,
        Json(json!({"error": format!("not found: {path}")})),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_is_pinned_json() {
        let value: Value = serde_json::from_str(ALLOWLIST).expect("allowlist parses");
        assert_eq!(value["version"], 1);
    }

    #[test]
    fn exact_and_parameter_patterns_match() {
        assert!(pattern_matches("/v1/ffmpeg/{op}", "/v1/ffmpeg/compress"));
        assert!(pattern_matches("/v1/outputs/{...}", "/v1/outputs/a/b/c"));
        assert!(pattern_matches("/v1/mcp/servers/{}", "/v1/mcp/servers/7"));
        assert!(!pattern_matches("/v1/ffmpeg/{op}", "/v1/ffmpeg"));
        assert!(!pattern_matches("/v1/mcp/servers", "/v1/mcp/servers/7"));
    }

    #[test]
    fn declared_android_only_route_explains_itself() {
        let reason = unsupported_reason("/v1/audio/voices/clone").expect("declared route");
        assert!(!reason.is_empty());
    }
}
