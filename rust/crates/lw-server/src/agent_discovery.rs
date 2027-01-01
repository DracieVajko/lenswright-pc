//! Discovery file for agent tools: `<data>/agent.json`.
//!
//! A running server writes `{port, pid, version, token_file, token_key}` so
//! `lw agent mcp` (and other local clients) can find it without guessing a
//! port. The file never holds a secret: `token_file` only names the file in
//! which the API token lives (`secrets.json`, key `api_token`) when one is set.

use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "agent.json";

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// Write the discovery file for a server listening on `addr`.
pub fn write(data_dir: &Path, addr: SocketAddr, token_set: bool) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(data_dir)?;
    // A wildcard bind is still reachable on loopback.
    let host = if addr.ip().is_unspecified() {
        "127.0.0.1".to_string()
    } else {
        addr.ip().to_string()
    };
    let secrets = crate::paths::absolute(&data_dir.join("secrets.json"));
    let value = json!({
        "host": host,
        "port": addr.port(),
        "pid": std::process::id(),
        "version": env!("CARGO_PKG_VERSION"),
        "token_file": if token_set { Value::String(secrets.display().to_string()) } else { Value::Null },
        "token_key": if token_set { Value::String("api_token".into()) } else { Value::Null },
    });
    let file = path(data_dir);
    std::fs::write(&file, serde_json::to_vec_pretty(&value).unwrap_or_default())?;
    restrict(&file);
    Ok(file)
}

/// Read the discovery file, if any.
pub fn read(data_dir: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path(data_dir)).ok()?;
    serde_json::from_str(&text).ok()
}

/// Remove the file, but only when it still describes this process.
pub fn remove_own(data_dir: &Path) {
    if let Some(value) = read(data_dir) {
        if value["pid"].as_u64() == Some(u64::from(std::process::id())) {
            let _ = std::fs::remove_file(path(data_dir));
        }
    }
}

/// Make a file readable only by the current user. Windows profile folders
/// (`%APPDATA%`) already are; on Unix the mode is set to 0600.
pub fn restrict(file: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = file;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_removes_own_file_without_secrets() {
        let dir = std::env::temp_dir().join(format!("lw-disc-{}", std::process::id()));
        let addr: SocketAddr = "0.0.0.0:8101".parse().unwrap();
        write(&dir, addr, true).unwrap();
        let value = read(&dir).unwrap();
        assert_eq!(value["host"], "127.0.0.1");
        assert_eq!(value["port"], 8101);
        assert_eq!(value["token_key"], "api_token");
        assert!(value["token_file"]
            .as_str()
            .unwrap()
            .ends_with("secrets.json"));
        remove_own(&dir);
        assert!(read(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
