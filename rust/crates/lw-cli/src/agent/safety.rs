//! Safety helpers shared by the agent commands: secret redaction, the audit
//! log, file-root checks, the MCP HTTP token and base64 stripping.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

/// Keys whose values are never logged or returned.
fn is_secret_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "key",
        "token",
        "secret",
        "password",
        "authorization",
        "bearer",
    ]
    .iter()
    .any(|word| key.contains(word))
}

/// A copy of `value` with every secret-looking field replaced.
pub fn redact(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| {
                    let v = if is_secret_key(k) && !v.is_null() && !v.is_boolean() {
                        json!("***")
                    } else {
                        redact(v)
                    };
                    (k.clone(), v)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(redact).collect()),
        other => other.clone(),
    }
}

/// Append one line to `<data>/agent-audit.log`: time, tool, redacted
/// arguments and a short result.
pub fn audit(data_dir: &Path, tool: &str, args: &Value, result: &str) {
    let line = json!({
        "time": chrono::Local::now().to_rfc3339(),
        "tool": tool,
        "arguments": redact(args),
        "result": result.chars().take(300).collect::<String>(),
    });
    let _ = std::fs::create_dir_all(data_dir);
    let file = data_dir.join("agent-audit.log");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
    {
        let _ = writeln!(f, "{line}");
    }
    lw_server::agent_discovery::restrict(&file);
}

/// Folders agent file arguments must stay inside. `LENSWRIGHT_MCP_ROOTS`
/// (OS path list) replaces the default: home, the data folder and temp.
pub fn roots(data_dir: &Path) -> Vec<PathBuf> {
    if let Some(list) = std::env::var_os("LENSWRIGHT_MCP_ROOTS").filter(|v| !v.is_empty()) {
        return std::env::split_paths(&list)
            .filter_map(|p| canon(&p))
            .collect();
    }
    [
        dirs_next::home_dir(),
        Some(data_dir.to_path_buf()),
        Some(std::env::temp_dir()),
    ]
    .into_iter()
    .flatten()
    .filter_map(|p| canon(&p))
    .collect()
}

fn canon(path: &Path) -> Option<PathBuf> {
    dunce(std::fs::canonicalize(path).ok()?).into()
}

/// Drop Windows' `\\?\` prefix so paths compare and print normally.
fn dunce(path: PathBuf) -> PathBuf {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path,
    }
}

/// An existing file inside the allowed roots, or the reason it is refused.
pub fn input_file(data_dir: &Path, raw: &str) -> Result<PathBuf, String> {
    let path = canon(Path::new(raw)).ok_or_else(|| format!("file not found: {raw}"))?;
    if !path.is_file() {
        return Err(format!("not a file: {raw}"));
    }
    let roots = roots(data_dir);
    if roots.iter().any(|root| path.starts_with(root)) {
        Ok(path)
    } else {
        Err(format!(
            "{} is outside the allowed folders ({}); set LENSWRIGHT_MCP_ROOTS to allow it",
            path.display(),
            roots
                .iter()
                .map(|r| r.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }
}

/// Compare two secrets without an early exit on the first different byte.
pub fn same_secret(a: &str, b: &str) -> bool {
    use subtle::ConstantTimeEq;
    a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

/// The MCP HTTP token: `LENSWRIGHT_MCP_TOKEN`, else `<data>/agent-token`
/// (created with 32 random bytes, readable only by this user).
pub fn mcp_token(data_dir: &Path) -> std::io::Result<(String, PathBuf)> {
    let file = data_dir.join("agent-token");
    if let Ok(token) = std::env::var("LENSWRIGHT_MCP_TOKEN") {
        if !token.trim().is_empty() {
            return Ok((token.trim().to_string(), file));
        }
    }
    if let Ok(text) = std::fs::read_to_string(&file) {
        if text.trim().len() >= 32 {
            return Ok((text.trim().to_string(), file));
        }
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    std::fs::create_dir_all(data_dir)?;
    std::fs::write(&file, &token)?;
    lw_server::agent_discovery::restrict(&file);
    Ok((token, file))
}

/// Fields that carry whole files as base64 in REST answers.
const BLOB_KEYS: &[&str] = &[
    "file", "image", "images", "b64_json", "audio", "data", "mask",
];

/// Replace base64 blobs with a note, and add an absolute `path` to every
/// stored output (`{name, kind}` under `outputs`/`output`).
pub fn strip_blobs(value: &mut Value, outputs_root: &Path) {
    match value {
        Value::Object(map) => {
            add_path(map, outputs_root);
            for (key, item) in map.iter_mut() {
                match item {
                    Value::String(text)
                        if BLOB_KEYS.contains(&key.as_str()) && text.len() > 512 =>
                    {
                        *item = json!(format!(
                            "<{} bytes of base64 omitted: use the output path>",
                            text.len()
                        ));
                    }
                    _ => strip_blobs(item, outputs_root),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| strip_blobs(v, outputs_root)),
        Value::String(text) if text.len() > 200_000 => {
            let cut: String = text.chars().take(200_000).collect();
            *text = format!("{cut}… [truncated]");
        }
        _ => {}
    }
}

fn add_path(map: &mut Map<String, Value>, outputs_root: &Path) {
    let (Some(name), Some(kind)) = (
        map.get("name").and_then(Value::as_str),
        map.get("kind").and_then(Value::as_str),
    ) else {
        return;
    };
    if map.contains_key("path") || name.contains(['/', '\\']) || kind.contains(['/', '\\', '.']) {
        return;
    }
    let path = outputs_root.join(kind).join(name);
    if path.is_file() {
        map.insert("path".into(), json!(path.display().to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_nested_secrets() {
        let v = redact(
            &json!({"api_key": "sk-123", "llm": {"token": "x", "model": "m"}, "confirm": true}),
        );
        assert_eq!(v["api_key"], "***");
        assert_eq!(v["llm"]["token"], "***");
        assert_eq!(v["llm"]["model"], "m");
        assert_eq!(v["confirm"], true);
    }

    #[test]
    fn compares_secrets() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd"));
        assert!(!same_secret("abc", "abcd"));
    }

    #[test]
    fn strips_base64_and_adds_paths() {
        let root = std::env::temp_dir().join(format!("lw-strip-{}", std::process::id()));
        std::fs::create_dir_all(root.join("image")).unwrap();
        std::fs::write(root.join("image").join("a.png"), b"x").unwrap();
        let mut v =
            json!({"image": "A".repeat(2000), "outputs": [{"name": "a.png", "kind": "image"}]});
        strip_blobs(&mut v, &root);
        assert!(v["image"].as_str().unwrap().starts_with("<2000 bytes"));
        assert!(v["outputs"][0]["path"].as_str().unwrap().ends_with("a.png"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn refuses_files_outside_roots() {
        let dir = std::env::temp_dir().join(format!("lw-roots-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let inside = dir.join("in.txt");
        std::fs::write(&inside, b"x").unwrap();
        // Data folder is a root by default; a missing file is refused.
        assert!(input_file(&dir, &inside.display().to_string()).is_ok());
        assert!(input_file(&dir, "Z:/definitely/missing.png").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
