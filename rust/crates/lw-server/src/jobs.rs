use std::collections::{HashMap, VecDeque};
use std::fs::OpenOptions;
use std::future::Future;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tokio::sync::Notify;

const MAX_JOBS: usize = 500;

#[derive(Clone, Debug, Default)]
pub struct Job {
    pub id: String,
    pub kind: String,
    /// queued | running | done | error | cancelled
    pub state: String,
    pub created: u64,
    pub updated: u64,
    pub error: String,
    pub percent: u64,
    /// What it is doing now.
    pub message: String,
    /// Name of the file it works on.
    pub source: String,
    /// The part of the text that is ready.
    pub text: String,
    pub outputs: Vec<Value>,
    /// The whole answer of a job that nobody waits for.
    pub result: Value,
}

impl Job {
    /// The fields both platforms use, and the times in seconds as before.
    pub fn to_json(&self) -> Value {
        let ended = !matches!(self.state.as_str(), "running" | "queued");
        json!({
            "id": self.id, "kind": self.kind, "state": self.state,
            "created": self.created, "updated": self.updated,
            "error": self.error, "percent": self.percent, "message": self.message,
            "started": self.created * 1000,
            "finished": if ended { self.updated * 1000 } else { 0 },
        })
    }

    /// One job with its text and files; the list leaves them out.
    pub fn detail(&self) -> Value {
        let mut value = self.to_json();
        value["source"] = json!(self.source);
        value["text"] = json!(self.text);
        value["outputs"] = json!(self.outputs);
        value["result"] = self.result.clone();
        value
    }
}

#[derive(Debug)]
struct Inner {
    jobs: VecDeque<Job>,
    file: Option<PathBuf>,
    /// How to stop the work of the jobs that run now.
    stops: HashMap<String, Arc<Notify>>,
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
                stops: HashMap::new(),
            })),
        }
    }

    pub fn with_file(path: PathBuf) -> Self {
        let registry = Self {
            inner: Arc::new(Mutex::new(Inner {
                jobs: VecDeque::new(),
                file: Some(path.clone()),
                stops: HashMap::new(),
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
                percent: v["percent"].as_u64().unwrap_or(0),
                ..Job::default()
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
        // Nothing runs right after a start.
        for job in inner.jobs.iter_mut() {
            if job.state == "running" || job.state == "queued" {
                job.state = "error".into();
                job.error = "Lenswright was closed before this was finished.".into();
            }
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
        self.start_as(kind, "")
    }

    /// Start a job under the id the client chose, when it is usable and free.
    pub fn start_as(&self, kind: &str, wanted: &str) -> String {
        static IDS: AtomicU64 = AtomicU64::new(0);
        let stamp = now();
        let wanted: String = wanted
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            .take(64)
            .collect();
        let mut inner = self.inner.lock().unwrap();
        let id = if wanted.is_empty() || inner.jobs.iter().any(|j| j.id == wanted) {
            format!("job-{stamp}-{}", IDS.fetch_add(1, Ordering::Relaxed))
        } else {
            wanted
        };
        let job = Job {
            id: id.clone(),
            kind: kind.to_string(),
            state: "running".into(),
            created: stamp,
            updated: stamp,
            ..Job::default()
        };
        inner.jobs.push_back(job.clone());
        while inner.jobs.len() > MAX_JOBS {
            inner.jobs.pop_front();
        }
        self.persist(&inner, &job);
        id
    }

    /// Do the work of a job until it ends or the job is cancelled; `None`
    /// means cancelled. Dropping the work ends its engine and removes its
    /// temporary files. A client that hangs up drops this too, and then the
    /// job is cancelled as well instead of running forever in the list.
    pub async fn work<T>(&self, id: &str, work: impl Future<Output = T>) -> Option<T> {
        let stop = Arc::new(Notify::new());
        {
            let mut inner = self.inner.lock().unwrap();
            if inner
                .jobs
                .iter()
                .any(|j| j.id == id && j.state == "cancelled")
            {
                return None;
            }
            inner.stops.insert(id.to_string(), stop.clone());
        }
        let mut running = Running {
            jobs: self,
            id,
            ended: false,
        };
        let result = tokio::select! {
            result = work => Some(result),
            _ = stop.notified() => None,
        };
        running.ended = true;
        result
    }

    /// Change what a job tells about itself; not written to the disk.
    pub fn update(&self, id: &str, change: impl FnOnce(&mut Job)) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(job) = inner.jobs.iter_mut().find(|j| j.id == id) {
            change(job);
        }
    }

    /// Write down how a job ended. A cancelled job stays cancelled.
    pub fn finish(&self, id: &str, state: &str, error: &str) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(job) = inner
            .jobs
            .iter_mut()
            .find(|j| j.id == id && j.state != "cancelled")
        {
            job.state = state.to_string();
            job.updated = now();
            if state == "done" {
                job.percent = 100;
            }
            job.error = error.chars().take(500).collect();
            let snapshot = job.clone();
            self.persist(&inner, &snapshot);
        }
    }

    /// Cancel a job and stop its work, see [`JobRegistry::work`].
    pub fn cancel(&self, id: &str) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if let Some(job) = inner.jobs.iter_mut().find(|j| j.id == id) {
            if job.state == "running" || job.state == "queued" {
                job.state = "cancelled".into();
                job.updated = now();
                let snapshot = job.clone();
                self.persist(&inner, &snapshot);
                if let Some(stop) = inner.stops.get(id) {
                    stop.notify_one();
                }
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

/// Work in progress. Dropped before its end, it leaves a cancelled job.
struct Running<'a> {
    jobs: &'a JobRegistry,
    id: &'a str,
    ended: bool,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.jobs.inner.lock().unwrap().stops.remove(self.id);
        if !self.ended {
            self.jobs.cancel(self.id);
        }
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
        assert_eq!(reg.get(&id).unwrap().state, "cancelled");
        assert_eq!(reg.list(10).len(), 1);
    }

    /// Notes when the work is dropped, as an engine process is ended then.
    struct Engine(Arc<std::sync::atomic::AtomicBool>);

    impl Drop for Engine {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    #[tokio::test]
    async fn cancelling_stops_the_work() {
        let reg = JobRegistry::in_memory();
        let id = reg.start("transcribe");
        let stopped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let engine = Engine(stopped.clone());
        let (other, other_id) = (reg.clone(), id.clone());
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            assert!(other.cancel(&other_id));
        });
        let result = reg
            .work(&id, async move {
                let _engine = engine;
                std::future::pending::<()>().await
            })
            .await;
        assert!(result.is_none());
        assert!(stopped.load(Ordering::Relaxed));
        assert!(reg.inner.lock().unwrap().stops.is_empty());
        // Cancelled while it still waited: the work never starts.
        assert!(reg.work(&id, async { 1 }).await.is_none());
        let next = reg.start("transcribe");
        assert_eq!(reg.work(&next, async { 1 }).await, Some(1));
        assert_eq!(reg.get(&next).unwrap().state, "running");
    }

    #[tokio::test]
    async fn a_client_that_hangs_up_leaves_a_cancelled_job() {
        let reg = JobRegistry::in_memory();
        let id = reg.start("chat");
        let work = reg.work(&id, std::future::pending::<()>());
        let late = tokio::time::timeout(std::time::Duration::from_millis(20), work).await;
        assert!(late.is_err());
        assert!(reg.is_cancelled(&id));
        assert!(reg.inner.lock().unwrap().stops.is_empty());
    }

    #[test]
    fn persists_and_reloads() {
        let path = std::env::temp_dir().join(format!("lenswright-jobs-{}.jsonl", nanos()));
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
        // The app was closed in the middle of this one.
        let left = reg.start("transcribe");
        let reg = JobRegistry::with_file(path.clone());
        assert_eq!(reg.get(&left).unwrap().state, "error");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_client_may_name_its_job() {
        let reg = JobRegistry::in_memory();
        let id = reg.start_as("transcribe", "phone-1/../x");
        assert_eq!(id, "phone-1x");
        assert_ne!(reg.start_as("transcribe", "phone-1x"), id);
        reg.update(&id, |job| {
            job.percent = 40;
            job.text = "so far".into();
        });
        let detail = reg.get(&id).unwrap().detail();
        assert_eq!(detail["percent"], 40);
        assert_eq!(detail["text"], "so far");
        assert_eq!(detail["finished"], 0);
        assert!(reg.list(1)[0].to_json().get("text").is_none());
        reg.finish(&id, "done", "");
        let detail = reg.get(&id).unwrap().detail();
        assert_eq!(detail["percent"], 100);
        assert!(detail["finished"].as_u64().unwrap() > detail["created"].as_u64().unwrap());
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
