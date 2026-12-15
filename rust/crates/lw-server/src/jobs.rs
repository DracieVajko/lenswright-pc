use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

const MAX_JOBS: usize = 500;

#[derive(Clone, Debug)]
pub struct Job {
    pub id: String,
    pub kind: String,
    /// queued | running | done | error | cancelled
    pub state: String,
    pub created: u64,
    pub updated: u64,
    pub error: String,
}

impl Job {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id, "kind": self.kind, "state": self.state,
            "created": self.created, "updated": self.updated,
            "error": self.error,
        })
    }
}

#[derive(Debug)]
struct Inner {
    jobs: VecDeque<Job>,
    file: Option<PathBuf>,
}

/// Bounded, persisted job history. One JSONL line per state change, like the
/// Python server, so a restart still shows what was running.
#[derive(Clone, Debug)]
pub struct JobRegistry {
    inner: Arc<Mutex<Inner>>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl JobRegistry {
    pub fn in_memory() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                jobs: VecDeque::new(),
                file: None,
            })),
        }
    }

    pub fn with_file(path: PathBuf) -> Self {
        let registry = Self {
            inner: Arc::new(Mutex::new(Inner {
                jobs: VecDeque::new(),
                file: Some(path.clone()),
            })),
        };
        registry.load(&path);
        registry
    }

    fn load(&self, path: &PathBuf) {
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        // Later lines are later states of the same job: keep the last one.
        let mut inner = self.inner.lock().unwrap();
        for line in text.lines() {
            let Ok(v) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(id) = v["id"].as_str() else { continue };
            let job = Job {
                id: id.to_string(),
                kind: v["kind"].as_str().unwrap_or("").to_string(),
                state: v["state"].as_str().unwrap_or("done").to_string(),
                created: v["created"].as_u64().unwrap_or(0),
                updated: v["updated"].as_u64().unwrap_or(0),
                error: v["error"].as_str().unwrap_or("").to_string(),
            };
            if let Some(existing) = inner.jobs.iter_mut().find(|j| j.id == id) {
                *existing = job;
            } else {
                inner.jobs.push_back(job);
            }
        }
        while inner.jobs.len() > MAX_JOBS {
            inner.jobs.pop_front();
        }
    }

    fn persist(&self, inner: &Inner, job: &Job) {
        let Some(path) = &inner.file else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{}", job.to_json());
        }
    }

    pub fn start(&self, kind: &str) -> String {
        static IDS: AtomicU64 = AtomicU64::new(0);
        let id = format!("job-{}-{}", now(), IDS.fetch_add(1, Ordering::Relaxed));
        let stamp = now();
        let job = Job {
            id: id.clone(),
            kind: kind.to_string(),
            state: "running".into(),
            created: stamp,
            updated: stamp,
            error: String::new(),
        };
        let mut inner = self.inner.lock().unwrap();
        inner.jobs.push_back(job.clone());
        while inner.jobs.len() > MAX_JOBS {
            inner.jobs.pop_front();
        }
        self.persist(&inner, &job);
        id
    }

    pub fn finish(&self, id: &str, state: &str, error: &str) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(job) = inner.jobs.iter_mut().find(|j| j.id == id) {
            job.state = state.to_string();
            job.updated = now();
            job.error = error.chars().take(500).collect();
            let snapshot = job.clone();
            self.persist(&inner, &snapshot);
        }
    }

    /// Mark a job cancelled. A running engine process is not killed here; the
    /// handler checks the state between steps.
    pub fn cancel(&self, id: &str) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if let Some(job) = inner.jobs.iter_mut().find(|j| j.id == id) {
            if job.state == "running" || job.state == "queued" {
                job.state = "cancelled".into();
                job.updated = now();
                let snapshot = job.clone();
                self.persist(&inner, &snapshot);
                return true;
            }
        }
        false
    }

    pub fn is_cancelled(&self, id: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .jobs
            .iter()
            .any(|j| j.id == id && j.state == "cancelled")
    }

    pub fn list(&self, limit: usize) -> Vec<Job> {
        let inner = self.inner.lock().unwrap();
        inner.jobs.iter().rev().take(limit).cloned().collect()
    }

    pub fn get(&self, id: &str) -> Option<Job> {
        self.inner
            .lock()
            .unwrap()
            .jobs
            .iter()
            .find(|j| j.id == id)
            .cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nanos() -> u128 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    }

    #[test]
    fn lifecycle_and_cancel() {
        let reg = JobRegistry::in_memory();
        let id = reg.start("les");
        assert_eq!(reg.get(&id).unwrap().state, "running");
        assert!(reg.cancel(&id));
        assert!(reg.is_cancelled(&id));
        reg.finish(&id, "done", "");
        assert_eq!(reg.get(&id).unwrap().state, "done");
        assert_eq!(reg.list(10).len(), 1);
    }

    #[test]
    fn persists_and_reloads() {
        let path = std::env::temp_dir().join(format!("lw-jobs-{}.jsonl", nanos()));
        {
            let reg = JobRegistry::with_file(path.clone());
            let id = reg.start("image");
            reg.finish(&id, "error", "boom");
        }
        let reg = JobRegistry::with_file(path.clone());
        let jobs = reg.list(10);
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].state, "error");
        assert_eq!(jobs[0].error, "boom");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn history_is_bounded() {
        let reg = JobRegistry::in_memory();
        let mut ids = Vec::new();
        for _ in 0..(MAX_JOBS + 20) {
            ids.push(reg.start("x"));
        }
        assert_eq!(reg.list(MAX_JOBS + 50).len(), MAX_JOBS);
        assert!(reg.get(&ids[0]).is_none());
    }
}
