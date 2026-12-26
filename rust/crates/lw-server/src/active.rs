//! Which engine is working right now.
//!
//! Every engine is a child process that loads its model, does one job and
//! exits. So a model is in memory exactly while its job runs, and this list
//! is what "Loaded now" shows.

use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::{json, Value};

#[derive(Debug)]
struct Entry {
    key: u64,
    engine: String,
    model: String,
    started: Instant,
}

#[derive(Clone, Debug, Default)]
pub struct ActiveEngines {
    inner: Arc<Mutex<(u64, Vec<Entry>)>>,
}

/// Removes the engine from the list when the job ends, however it ends.
#[must_use]
pub struct Running {
    list: ActiveEngines,
    key: u64,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.list
            .inner
            .lock()
            .unwrap()
            .1
            .retain(|e| e.key != self.key);
    }
}

impl ActiveEngines {
    pub fn start(&self, engine: &str, model: &std::path::Path) -> Running {
        let mut inner = self.inner.lock().unwrap();
        inner.0 += 1;
        let key = inner.0;
        inner.1.push(Entry {
            key,
            engine: engine.to_string(),
            model: model
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            started: Instant::now(),
        });
        Running {
            list: self.clone(),
            key,
        }
    }

    pub fn list(&self) -> Vec<Value> {
        self.inner
            .lock()
            .unwrap()
            .1
            .iter()
            .map(|e| {
                json!({
                    "id": e.model,
                    "model": e.model,
                    "engine": e.engine,
                    "loaded_secs": e.started.elapsed().as_secs(),
                    "idle_secs": 0,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_listed_only_while_its_job_runs() {
        let engines = ActiveEngines::default();
        assert!(engines.list().is_empty());
        let one = engines.start("sd-cli", std::path::Path::new("/m/a.gguf"));
        let two = engines.start("whisper-cli", std::path::Path::new("/m/b.bin"));
        assert_eq!(engines.list().len(), 2);
        drop(one);
        assert_eq!(engines.list()[0]["model"], "b.bin");
        drop(two);
        assert!(engines.list().is_empty());
    }
}
