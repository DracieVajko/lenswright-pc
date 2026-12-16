//! Lazy model loading for lw-server.
//!
//! Provides model lifecycle management to minimize RAM usage.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tracing::{debug, info, warn};

/// Configuration for lazy model loading.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LazyModelConfig {
    /// Enable lazy loading (default: true).
    pub enabled: bool,
    /// Idle timeout in seconds before unloading model (default: 900 = 15 min).
    pub idle_timeout_secs: u64,
    /// Check interval for idle monitor in seconds (default: 60).
    pub check_interval_secs: u64,
    /// Force unload on memory pressure (default: true).
    pub unload_on_pressure: bool,
    /// Memory pressure threshold in MB (default: 8192 = 8GB).
    pub pressure_threshold_mb: u64,
    /// Preload models on startup (default: false).
    pub preload_on_startup: bool,
    /// Model-specific idle timeouts (model_id -> seconds).
    pub model_timeouts: HashMap<String, u64>,
}

impl Default for LazyModelConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            idle_timeout_secs: 900, // 15 minutes
            check_interval_secs: 60,
            unload_on_pressure: true,
            pressure_threshold_mb: 8192,
            preload_on_startup: false,
            model_timeouts: HashMap::new(),
        }
    }
}

/// Information about a loaded model.
#[derive(Debug, Clone)]
struct LoadedModel {
    model_id: String,
    model_path: PathBuf,
    loaded_at: Instant,
    last_accessed: Instant,
    /// Memory usage estimate in MB.
    memory_mb: u64,
}

/// Public snapshot of one resident model, for `/v1/models/resident`.
#[derive(Debug, Clone, Serialize)]
pub struct LoadedEntry {
    pub id: String,
    pub model: String,
    pub memory_mb: u64,
    pub loaded_secs: u64,
    pub idle_secs: u64,
}

/// Lazy model manager.
#[derive(Debug)]
pub struct LazyModelManager {
    config: RwLock<LazyModelConfig>,
    /// Currently loaded models.
    loaded: RwLock<HashMap<String, LoadedModel>>,
    /// Semaphore to ensure only one model loaded at a time.
    load_gate: Arc<Semaphore>,
    /// Access tracker for idle detection.
    access_times: RwLock<HashMap<String, Instant>>,
}

impl LazyModelManager {
    /// Create a new lazy model manager.
    pub fn new(config: LazyModelConfig) -> Self {
        Self {
            config: RwLock::new(config),
            loaded: RwLock::new(HashMap::new()),
            load_gate: Arc::new(Semaphore::new(1)), // Only one model at a time
            access_times: RwLock::new(HashMap::new()),
        }
    }

    /// Get or load a model, returning its path.
    /// This will unload other models if necessary.
    pub async fn get_model(&self, model_id: &str, model_path: PathBuf) -> anyhow::Result<PathBuf> {
        let config = self.config.read().clone();

        if !config.enabled {
            return Ok(model_path);
        }

        // Acquire load gate (ensures only one model at a time)
        let _permit = self
            .load_gate
            .acquire()
            .await
            .map_err(|_| anyhow::anyhow!("Load gate closed"))?;

        // Check if already loaded
        {
            let mut loaded = self.loaded.write();
            if let Some(model) = loaded.get_mut(model_id) {
                model.last_accessed = Instant::now();
                self.access_times
                    .write()
                    .insert(model_id.to_string(), Instant::now());
                debug!("Model '{}' already loaded, updated access time", model_id);
                return Ok(model.model_path.clone());
            }
        }

        // Unload all other models first
        self.unload_all_except(model_id).await;

        // Load the requested model
        info!("Loading model '{}' from {:?}", model_id, model_path);
        let loaded_model = LoadedModel {
            model_id: model_id.to_string(),
            model_path: model_path.clone(),
            loaded_at: Instant::now(),
            last_accessed: Instant::now(),
            memory_mb: self.estimate_model_memory(&model_path).await,
        };

        self.loaded
            .write()
            .insert(model_id.to_string(), loaded_model);
        self.access_times
            .write()
            .insert(model_id.to_string(), Instant::now());

        info!(
            "Model '{}' loaded (~{} MB)",
            model_id,
            self.estimate_model_memory(&model_path).await
        );

        Ok(model_path)
    }

    /// Record model access (call on each request).
    pub fn record_access(&self, model_id: &str) {
        if !self.config.read().enabled {
            return;
        }
        self.access_times
            .write()
            .insert(model_id.to_string(), Instant::now());
        if let Some(model) = self.loaded.write().get_mut(model_id) {
            model.last_accessed = Instant::now();
        }
    }

    /// Unload a specific model.
    pub async fn unload_model(&self, model_id: &str) -> bool {
        let mut loaded = self.loaded.write();
        if let Some(model) = loaded.remove(model_id) {
            info!(
                "Unloading model '{}' (was using ~{} MB)",
                model_id, model.memory_mb
            );
            self.access_times.write().remove(model_id);
            true
        } else {
            false
        }
    }

    /// Unload all models except the specified one.
    async fn unload_all_except(&self, keep_model_id: &str) {
        let mut loaded = self.loaded.write();
        let to_remove: Vec<String> = loaded
            .keys()
            .filter(|k| *k != keep_model_id)
            .cloned()
            .collect();

        for model_id in to_remove {
            if let Some(model) = loaded.remove(&model_id) {
                info!(
                    "Unloading model '{}' to make room (was ~{} MB)",
                    model_id, model.memory_mb
                );
                self.access_times.write().remove(&model_id);
            }
        }
    }

    /// Unload all models.
    pub async fn unload_all(&self) {
        let mut loaded = self.loaded.write();
        for (model_id, model) in loaded.drain() {
            info!(
                "Shutdown: unloading model '{}' (~{} MB)",
                model_id, model.memory_mb
            );
        }
        self.access_times.write().clear();
    }

    /// Snapshot of the models tracked as loaded/resident (sorted by id).
    pub fn loaded_entries(&self) -> Vec<LoadedEntry> {
        let now = Instant::now();
        let mut out: Vec<LoadedEntry> = self
            .loaded
            .read()
            .values()
            .map(|m| LoadedEntry {
                id: m.model_id.clone(),
                model: m
                    .model_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string(),
                memory_mb: m.memory_mb,
                loaded_secs: now.saturating_duration_since(m.loaded_at).as_secs(),
                idle_secs: now.saturating_duration_since(m.last_accessed).as_secs(),
            })
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    /// Get currently loaded model IDs.
    pub fn loaded_models(&self) -> Vec<String> {
        self.loaded.read().keys().cloned().collect()
    }

    /// Get memory usage estimate of loaded models in MB.
    pub fn memory_usage_mb(&self) -> u64 {
        self.loaded.read().values().map(|m| m.memory_mb).sum()
    }

    /// Check if a model is currently loaded.
    pub fn is_loaded(&self, model_id: &str) -> bool {
        self.loaded.read().contains_key(model_id)
    }

    /// Estimate model memory usage from file size.
    async fn estimate_model_memory(&self, path: &PathBuf) -> u64 {
        // Rough estimate: file size * 1.2 for runtime overhead
        if let Ok(metadata) = std::fs::metadata(path) {
            let size_mb = metadata.len() / (1024 * 1024);
            (size_mb as f64 * 1.2) as u64
        } else {
            0
        }
    }

    /// Background idle monitor - unloads models after idle timeout.
    pub async fn idle_monitor(&self) {
        let check_interval = self.config.read().check_interval_secs;
        let mut interval = tokio::time::interval(Duration::from_secs(check_interval));

        info!(
            "Lazy model idle monitor started (check every {}s)",
            check_interval
        );

        loop {
            interval.tick().await;

            let config = self.config.read().clone();
            if !config.enabled {
                continue;
            }

            let now = Instant::now();
            let _idle_timeout = Duration::from_secs(config.idle_timeout_secs);

            // Check each loaded model
            let mut to_unload: Vec<String> = Vec::new();
            {
                let loaded = self.loaded.read();
                let access_times = self.access_times.read();

                for (model_id, model) in loaded.iter() {
                    let last_access = access_times.get(model_id).unwrap_or(&model.last_accessed);

                    // Check model-specific timeout
                    let timeout = config
                        .model_timeouts
                        .get(model_id)
                        .copied()
                        .unwrap_or(config.idle_timeout_secs);
                    let model_timeout = Duration::from_secs(timeout);

                    if now.duration_since(*last_access) > model_timeout {
                        to_unload.push(model_id.clone());
                    }
                }
            }

            // Unload idle models
            for model_id in to_unload {
                info!(
                    "Unloading idle model '{}' after {}s",
                    model_id, config.idle_timeout_secs
                );
                self.unload_model(&model_id).await;
            }

            // Check memory pressure
            if config.unload_on_pressure {
                let mem_mb = self.get_system_memory_mb().await;
                if mem_mb > config.pressure_threshold_mb {
                    warn!(
                        "Memory pressure detected: {} MB > {} MB, unloading all models",
                        mem_mb, config.pressure_threshold_mb
                    );
                    self.unload_all().await;
                }
            }
        }
    }

    /// Get current system memory usage in MB.
    async fn get_system_memory_mb(&self) -> u64 {
        #[cfg(target_os = "windows")]
        {
            use std::process::Command;
            if let Ok(output) = Command::new("wmic")
                .args(["OS", "get", "FreePhysicalMemory", "/value"])
                .output()
            {
                let stdout = String::from_utf8_lossy(&output.stdout);
                for line in stdout.lines() {
                    if line.starts_with("FreePhysicalMemory=") {
                        if let Ok(kb) = line.split('=').nth(1).unwrap_or("0").trim().parse::<u64>()
                        {
                            return (kb / 1024).saturating_sub(500);
                        }
                    }
                }
            }
        }
        0
    }

    /// Update configuration at runtime.
    pub fn update_config(&self, config: LazyModelConfig) {
        *self.config.write() = config;
    }

    /// Get current configuration.
    pub fn get_config(&self) -> LazyModelConfig {
        self.config.read().clone()
    }
}

impl Default for LazyModelManager {
    fn default() -> Self {
        Self::new(LazyModelConfig::default())
    }
}
