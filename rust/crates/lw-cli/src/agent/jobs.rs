//! Jobs of the MCP server: long tool calls run in the background and return a
//! `job_id` at once; `job_status`, `job_wait` and `job_cancel` follow them.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

#[derive(Clone)]
struct Job {
    tool: String,
    started: Instant,
    state: &'static str,
    result: Option<Value>,
    error: Option<String>,
    progress: Option<Value>,
    handle: Option<tokio::task::AbortHandle>,
}

#[derive(Clone, Default)]
pub struct Jobs {
    inner: Arc<Mutex<HashMap<String, Job>>>,
    next: Arc<Mutex<u64>>,
}

/// Lets a job report progress while it runs.
#[derive(Clone)]
pub struct Progress {
    jobs: Jobs,
    id: String,
}

impl Progress {
    pub fn set(&self, value: Value) {
        if let Some(job) = self.jobs.inner.lock().unwrap().get_mut(&self.id) {
            job.progress = Some(value);
        }
    }
}

impl Jobs {
    /// Start `work` in the background and return its id.
    pub fn spawn<F, Fut>(&self, tool: &str, work: F) -> String
    where
        F: FnOnce(Progress) -> Fut,
        Fut: Future<Output = Result<Value, String>> + Send + 'static,
    {
        let id = {
            let mut n = self.next.lock().unwrap();
            *n += 1;
            format!("job-{}-{}", std::process::id(), *n)
        };
        self.inner.lock().unwrap().insert(
            id.clone(),
            Job {
                tool: tool.to_string(),
                started: Instant::now(),
                state: "running",
                result: None,
                error: None,
                progress: None,
                handle: None,
            },
        );
        let fut = work(Progress {
            jobs: self.clone(),
            id: id.clone(),
        });
        let jobs = self.clone();
        let job_id = id.clone();
        let task = tokio::spawn(async move {
            let outcome = fut.await;
            if let Some(job) = jobs.inner.lock().unwrap().get_mut(&job_id) {
                if job.state == "running" {
                    match outcome {
                        Ok(value) => {
                            job.state = "done";
                            job.result = Some(value);
                        }
                        Err(e) => {
                            job.state = "error";
                            job.error = Some(e);
                        }
                    }
                }
            }
        });
        if let Some(job) = self.inner.lock().unwrap().get_mut(&id) {
            job.handle = Some(task.abort_handle());
        }
        id
    }

    fn view(id: &str, job: &Job) -> Value {
        json!({
            "job_id": id,
            "tool": job.tool,
            "state": job.state,
            "elapsed_s": job.started.elapsed().as_secs_f64(),
            "progress": job.progress,
            "result": job.result,
            "error": job.error,
        })
    }

    pub fn status(&self, id: &str) -> Result<Value, String> {
        let map = self.inner.lock().unwrap();
        map.get(id)
            .map(|job| Self::view(id, job))
            .ok_or_else(|| format!("unknown job_id: {id}"))
    }

    pub fn list(&self) -> Value {
        let map = self.inner.lock().unwrap();
        let mut items: Vec<Value> = map
            .iter()
            .map(|(id, job)| {
                let mut v = Self::view(id, job);
                v["result"] = Value::Null;
                v
            })
            .collect();
        items.sort_by(|a, b| a["job_id"].as_str().cmp(&b["job_id"].as_str()));
        json!({"jobs": items})
    }

    /// Wait until the job ends or `timeout` passes; returns its status.
    pub async fn wait(&self, id: &str, timeout: Duration) -> Result<Value, String> {
        let until = Instant::now() + timeout;
        loop {
            let status = self.status(id)?;
            if status["state"] != "running" || Instant::now() >= until {
                return Ok(status);
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    pub fn cancel(&self, id: &str) -> Result<Value, String> {
        let mut map = self.inner.lock().unwrap();
        let job = map
            .get_mut(id)
            .ok_or_else(|| format!("unknown job_id: {id}"))?;
        if job.state == "running" {
            if let Some(handle) = &job.handle {
                handle.abort();
            }
            job.state = "cancelled";
        }
        Ok(Self::view(id, job))
    }

    /// The tool name of a job, for follow-up cleanup on cancel.
    pub fn tool_of(&self, id: &str) -> Option<(String, Option<Value>)> {
        let map = self.inner.lock().unwrap();
        map.get(id).map(|j| (j.tool.clone(), j.progress.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn runs_waits_and_cancels() {
        let jobs = Jobs::default();
        let id = jobs.spawn("t", |p| async move {
            p.set(json!({"step": 1}));
            Ok(json!({"ok": true}))
        });
        let done = jobs.wait(&id, Duration::from_secs(5)).await.unwrap();
        assert_eq!(done["state"], "done");
        assert_eq!(done["result"]["ok"], true);

        let slow = jobs.spawn("slow", |_| async move {
            tokio::time::sleep(Duration::from_secs(30)).await;
            Ok(json!({}))
        });
        let waited = jobs.wait(&slow, Duration::from_millis(300)).await.unwrap();
        assert_eq!(waited["state"], "running");
        assert_eq!(jobs.cancel(&slow).unwrap()["state"], "cancelled");
        assert!(jobs.status("nope").is_err());
    }
}
