//! Small in-memory batch runner for image jobs.
//!
//! Python's batch also accepts `upscale` jobs; this port supports `image` and
//! `upscale` (through the same `run_image_op` helper) and reports every other
//! job type as an explicit per-job error instead of silently skipping it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::image_ops::{run_image_op, ImageOpRequest, Op};
use crate::{generate_image_value, AppState, ImageRequest};

#[derive(Clone, Debug)]
struct BatchState {
    id: String,
    state: String,
    total: usize,
    done: usize,
    results: Vec<Value>,
    errors: Vec<Value>,
    started: u64,
    cancel: bool,
}

impl BatchState {
    fn snapshot(&self) -> Value {
        json!({
            "id": self.id,
            "state": self.state,
            "total": self.total,
            "done": self.done,
            "percent": self.done.saturating_mul(100).checked_div(self.total).unwrap_or(0),
            "results": self.results,
            "errors": self.errors,
            "started": self.started,
            "elapsed": now().saturating_sub(self.started),
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct BatchRegistry {
    inner: Arc<Mutex<HashMap<String, BatchState>>>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn batch_id() -> String {
    format!(
        "batch-{:08x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
            & 0xffff_ffff
    )
}

fn field<'a>(job: &'a Value, key: &str) -> &'a str {
    job.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

fn image_request(job: &Value) -> ImageRequest {
    ImageRequest {
        prompt: field(job, "prompt").to_string(),
        negative_prompt: field(job, "negative_prompt").to_string(),
        size: if field(job, "size").is_empty() {
            "512x512".into()
        } else {
            field(job, "size").to_string()
        },
        steps: job.get("steps").and_then(|v| v.as_u64()).map(|v| v as u32),
        n: 1,
        cfg_scale: job
            .get("cfg_scale")
            .or_else(|| job.get("guidance"))
            .and_then(|v| v.as_f64())
            .map(|v| v as f32),
        seed: job.get("seed").and_then(|v| v.as_i64()),
        request_id: field(job, "request_id").to_string(),
        model: field(job, "model").to_string(),
    }
}

fn op_request(job: &Value) -> ImageOpRequest {
    ImageOpRequest {
        scale: job.get("scale").and_then(|v| v.as_u64()).map(|v| v as u32),
        image: field(job, "image").to_string(),
        mask: field(job, "mask").to_string(),
        prompt: field(job, "prompt").to_string(),
        negative_prompt: field(job, "negative_prompt").to_string(),
        size: if field(job, "size").is_empty() {
            "512x512".into()
        } else {
            field(job, "size").to_string()
        },
        steps: job.get("steps").and_then(|v| v.as_u64()).map(|v| v as u32),
        strength: job.get("strength").and_then(|v| v.as_f64()),
        guidance: job
            .get("guidance")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32),
        seed: job.get("seed").and_then(|v| v.as_i64()),
        model: field(job, "model").to_string(),
        request_id: field(job, "request_id").to_string(),
        ..ImageOpRequest::default()
    }
}

impl BatchRegistry {
    pub fn start(
        &self,
        state: AppState,
        jobs: Vec<Value>,
        stop_on_error: bool,
        request_id: String,
    ) -> Value {
        let id = if request_id.trim().is_empty() {
            batch_id()
        } else {
            request_id
        };
        let total = jobs.len();
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.len() >= 20 {
                inner.retain(|_, b| b.state == "running");
                if inner.len() >= 20 {
                    if let Some(key) = inner.keys().next().cloned() {
                        inner.remove(&key);
                    }
                }
            }
            inner.insert(
                id.clone(),
                BatchState {
                    id: id.clone(),
                    state: "running".into(),
                    total,
                    done: 0,
                    results: Vec::new(),
                    errors: Vec::new(),
                    started: now(),
                    cancel: false,
                },
            );
        }
        let registry = self.clone();
        let bid = id.clone();
        tokio::spawn(async move {
            run_batch(&registry, &bid, &state, jobs, stop_on_error).await;
        });
        json!({"id": id, "state": "running", "total": total, "request_id": id})
    }

    pub fn get(&self, id: &str) -> Option<Value> {
        self.inner.lock().unwrap().get(id).map(|b| b.snapshot())
    }

    pub fn cancel(&self, id: &str) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if let Some(batch) = inner.get_mut(id) {
            // Only a running batch can be cancelled; terminal states (done,
            // cancelled, failed) keep their state and report false.
            if batch.state != "running" {
                return false;
            }
            batch.cancel = true;
            batch.state = "cancelling".into();
            return true;
        }
        false
    }

    fn is_cancelled(&self, id: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .get(id)
            .map(|b| b.cancel)
            .unwrap_or(false)
    }

    fn record(&self, id: &str, result: Option<Value>, error: Option<Value>) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(batch) = inner.get_mut(id) {
            batch.done += 1;
            if let Some(result) = result {
                batch.results.push(result);
            }
            if let Some(error) = error {
                batch.errors.push(error);
            }
        }
    }

    fn finish(&self, id: &str, stopped_on_error: bool) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(batch) = inner.get_mut(id) {
            batch.state = if batch.cancel {
                "cancelled".into()
            } else if stopped_on_error {
                "error".into()
            } else {
                "done".into()
            };
        }
    }
}

async fn run_batch(
    registry: &BatchRegistry,
    id: &str,
    state: &AppState,
    jobs: Vec<Value>,
    stop_on_error: bool,
) {
    let mut stopped = false;
    for (index, job) in jobs.into_iter().enumerate() {
        if registry.is_cancelled(id) {
            break;
        }
        let kind = field(&job, "type");
        let result = match kind {
            "image" | "generate" => generate_image_value(state, image_request(&job)).await,
            "upscale" => run_image_op(state, Op::Upscale, op_request(&job)).await,
            other => Err(crate::ApiError::BadRequest(format!(
                "batch job type '{other}' is not ported; use image or upscale"
            ))),
        };
        match result {
            Ok(value) => registry.record(id, Some(value), None),
            Err(error) => {
                let message = error.message();
                let mut entry = Map::new();
                entry.insert("index".into(), json!(index));
                entry.insert("type".into(), json!(kind));
                entry.insert("error".into(), json!(message));
                registry.record(id, None, Some(Value::Object(entry)));
                if stop_on_error {
                    stopped = true;
                    break;
                }
            }
        }
    }
    registry.finish(id, stopped);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_request_maps_fields_and_defaults() {
        let job = json!({"prompt": "a cube", "size": "512x384", "steps": 6, "seed": 42});
        let req = image_request(&job);
        assert_eq!(req.prompt, "a cube");
        assert_eq!(req.size, "512x384");
        assert_eq!(req.steps, Some(6));
        assert_eq!(req.seed, Some(42));
        assert_eq!(image_request(&json!({"prompt": "x"})).size, "512x512");
    }

    #[test]
    fn registry_starts_and_snapshots() {
        // No tokio runtime here: insert a state directly through start's
        // bookkeeping is not possible, so test cancel/unknown only.
        let registry = BatchRegistry::default();
        assert!(registry.get("nope").is_none());
        assert!(!registry.cancel("nope"));
    }
}
