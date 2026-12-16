//! Live transcription sessions: append-only text files per source.
//!
//! Only transcript text is persisted; captured audio stays in the client's
//! memory. Each utterance is one timestamped line, and repeated `item_id`s are
//! ignored so a retrying client cannot duplicate a line.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::{json, Value};

pub const SOURCES: &[&str] = &["mic", "device"];

/// Typed live-session failures; the router maps each variant to its HTTP
/// status (404 unknown, 409 closed, 400 bad input, 500 I/O).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveError {
    UnknownSession(String),
    Closed(String),
    BadSource(String),
    Io(String),
}

impl std::fmt::Display for LiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LiveError::UnknownSession(m)
            | LiveError::Closed(m)
            | LiveError::BadSource(m)
            | LiveError::Io(m) => f.write_str(m),
        }
    }
}

impl std::error::Error for LiveError {}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn stamp() -> String {
    let secs = now_ms() / 1000;
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    let rem = secs % 86_400;
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn clock_prefix(elapsed_ms: i64) -> String {
    let total = elapsed_ms.max(0) / 1000;
    format!("[{:02}:{:02}]", total / 60, total % 60)
}

fn sanitize(value: &str) -> String {
    value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect()
}

#[derive(Clone, Debug)]
struct Session {
    id: String,
    language: String,
    model: String,
    label: String,
    created_ms: u128,
    closed: bool,
    paths: HashMap<String, PathBuf>,
    lines: HashMap<String, u64>,
    seen: HashMap<String, HashSet<String>>,
}

#[derive(Clone, Debug, Default)]
pub struct LiveSessions {
    output_dir: PathBuf,
    sessions: Arc<Mutex<HashMap<String, Session>>>,
}

impl LiveSessions {
    pub fn new(output_dir: PathBuf) -> Self {
        Self {
            output_dir,
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn descriptor(&self, session: &Session, source: &str) -> Value {
        let path = &session.paths[source];
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        json!({
            "name": name, "kind": "text", "size": size,
            "path": format!("text/{name}"),
            "url": format!("/v1/outputs/text/{name}"),
        })
    }

    fn summary(&self, session: &Session) -> Value {
        let descriptors: Value = SOURCES
            .iter()
            .map(|s| (s.to_string(), self.descriptor(session, s)))
            .collect::<serde_json::Map<_, _>>()
            .into();
        json!({
            "id": session.id,
            "language": session.language,
            "model": session.model,
            "label": session.label,
            "created": session.created_ms as f64 / 1000.0,
            "closed": session.closed,
            "descriptors": descriptors,
            "lines": session.lines,
        })
    }

    pub fn create(&self, language: &str, model: &str, label: &str) -> Value {
        let mut sessions = self.sessions.lock().unwrap();
        let base_stamp = stamp();
        let sid = format!("live_{}_{}", base_stamp, sessions.len() + 1);
        let dir = self.output_dir.join("text");
        let _ = std::fs::create_dir_all(&dir);
        let mut paths = HashMap::new();
        let mut lines = HashMap::new();
        let mut seen = HashMap::new();
        for source in SOURCES {
            let name = format!("{}-{}-{}.txt", base_stamp, sanitize(&sid), source);
            let path = dir.join(name);
            let header = format!(
                "# Lenswright live session {sid} source={source} language={}\n",
                language.replace(['\r', '\n'], " ")
            );
            let _ = std::fs::write(&path, header);
            paths.insert(source.to_string(), path);
            lines.insert(source.to_string(), 0u64);
            seen.insert(source.to_string(), HashSet::new());
        }
        let session = Session {
            id: sid.clone(),
            language: language.to_string(),
            model: model.to_string(),
            label: label.to_string(),
            created_ms: now_ms(),
            closed: false,
            paths,
            lines,
            seen,
        };
        let summary = self.summary(&session);
        sessions.insert(sid, session);
        summary
    }

    pub fn append(
        &self,
        id: &str,
        source: &str,
        text: &str,
        item_id: &str,
        elapsed_ms: i64,
    ) -> Result<Value, LiveError> {
        if !SOURCES.contains(&source) {
            return Err(LiveError::BadSource(format!(
                "unknown live source: {source}"
            )));
        }
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions
            .get_mut(id)
            .ok_or_else(|| LiveError::UnknownSession(format!("unknown live session: {id}")))?;
        if session.closed {
            return Err(LiveError::Closed(format!("live session is closed: {id}")));
        }
        if !item_id.is_empty() && session.seen[source].contains(item_id) {
            return Ok(json!({
                "ok": true, "duplicate": true, "bytes": 0,
                "line": session.lines[source],
            }));
        }
        let fragment = text
            .replace("\r\n", " ")
            .replace(['\r', '\n'], " ")
            .trim()
            .to_string();
        if fragment.is_empty() {
            return Ok(json!({
                "ok": true, "duplicate": false, "bytes": 0,
                "line": session.lines[source],
            }));
        }
        let line = format!("{} {}\n", clock_prefix(elapsed_ms), fragment);
        let path = session.paths[source].clone();
        let result = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .and_then(|mut file| file.write_all(line.as_bytes()));
        if let Err(e) = result {
            return Err(LiveError::Io(format!("cannot append: {e}")));
        }
        if !item_id.is_empty() {
            session
                .seen
                .get_mut(source)
                .unwrap()
                .insert(item_id.to_string());
        }
        *session.lines.get_mut(source).unwrap() += 1;
        Ok(json!({
            "ok": true, "duplicate": false, "bytes": line.len(),
            "line": session.lines[source],
        }))
    }

    pub fn close(&self, id: &str) -> Result<Value, LiveError> {
        let mut sessions = self.sessions.lock().unwrap();
        let session = sessions
            .get_mut(id)
            .ok_or_else(|| LiveError::UnknownSession(format!("unknown live session: {id}")))?;
        session.closed = true;
        let descriptors: Value = SOURCES
            .iter()
            .map(|s| (s.to_string(), self.descriptor(session, s)))
            .collect::<serde_json::Map<_, _>>()
            .into();
        Ok(json!({
            "ok": true, "closed": true,
            "descriptors": descriptors, "lines": session.lines,
        }))
    }

    pub fn status(&self, id: &str) -> Option<Value> {
        self.sessions
            .lock()
            .unwrap()
            .get(id)
            .map(|s| self.summary(s))
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateBody {
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Deserialize)]
pub struct AppendBody {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub item_id: String,
    #[serde(default)]
    pub elapsed_ms: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (LiveSessions, PathBuf) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("lw-live-{stamp}"));
        std::fs::create_dir_all(&dir).unwrap();
        (LiveSessions::new(dir.clone()), dir)
    }

    #[test]
    fn create_append_dedupe_close() {
        let (store, dir) = store();
        let created = store.create("sk", "turbo", "test");
        let id = created["id"].as_str().unwrap().to_string();
        assert_eq!(created["lines"]["mic"], 0);
        let first = store.append(&id, "mic", "hello", "u1", 1500).unwrap();
        assert_eq!(first["line"], 1);
        let dup = store.append(&id, "mic", "hello", "u1", 1500).unwrap();
        assert_eq!(dup["duplicate"], true);
        let empty = store.append(&id, "mic", "  ", "u2", 2000).unwrap();
        assert_eq!(empty["bytes"], 0);
        assert!(store.append(&id, "bad", "x", "", 0).is_err());
        let closed = store.close(&id).unwrap();
        assert_eq!(closed["closed"], true);
        assert!(store.append(&id, "mic", "after", "", 0).is_err());
        let text = std::fs::read_to_string(
            &dir.join("text")
                .join(closed["descriptors"]["mic"]["name"].as_str().unwrap()),
        )
        .unwrap();
        assert!(text.contains("[00:01] hello"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unknown_session_is_an_error() {
        let (store, dir) = store();
        assert!(store.status("nope").is_none());
        assert!(store.append("nope", "mic", "x", "", 0).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
