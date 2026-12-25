//! Lenswright PC native Rust application.
//!
//! This crate provides a native Rust application for the Lenswright local AI workbench,
//! featuring an embedded server, Windows service support for 24/7 operation,
//! comprehensive settings management, health monitoring, and lazy model loading
//! for minimal RAM usage.

pub mod settings;
pub use lw_server::lazy_loader;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use lazy_loader::{LazyModelConfig, LazyModelManager};

/// Configuration for the native application.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NativeConfig {
    /// Models directory path.
    pub models_dir: PathBuf,
    /// Data directory path.
    pub data_dir: PathBuf,
    /// Port for the embedded HTTP server (0 = auto-assign).
    pub port: u16,
    /// Bind address for the embedded HTTP server (127.0.0.1 = local only, 0.0.0.0 = LAN).
    pub bind: String,
    /// Whether to run as a Windows service.
    pub run_as_service: bool,
    /// Maximum concurrent engine processes (1 = minimum RAM).
    pub max_engines: usize,
    /// Request timeout in seconds.
    pub timeout_secs: u64,
    /// Optional path to stable-diffusion.cpp binary.
    pub sd_cli: Option<PathBuf>,
    /// Optional path to llama.cpp-omni binary.
    pub les_cli: Option<PathBuf>,
    /// Optional path to whisper.cpp binary.
    pub whisper_cli: Option<PathBuf>,
    /// Optional path to ffmpeg binary.
    pub ffmpeg: Option<PathBuf>,
    /// Optional path to ffprobe binary.
    pub ffprobe: Option<PathBuf>,
    /// Log level.
    pub log_level: String,
    /// Lazy loading configuration.
    pub lazy_load: LazyModelConfig,
}

impl Default for NativeConfig {
    fn default() -> Self {
        let data_dir = dirs_next::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Lenswright");

        Self {
            models_dir: std::env::var_os("LENS_MODELS_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("models")),
            data_dir: data_dir.clone(),
            port: 8101,
            bind: "127.0.0.1".to_string(),
            run_as_service: false,
            max_engines: 1,
            timeout_secs: 300,
            sd_cli: None,
            les_cli: None,
            whisper_cli: None,
            ffmpeg: None,
            ffprobe: None,
            log_level: "info".to_string(),
            lazy_load: LazyModelConfig::default(),
        }
    }
}

impl NativeConfig {
    /// Load configuration from disk, or create default.
    pub fn load_or_default() -> Self {
        let config_path = Self::config_path();
        if config_path.exists() {
            if let Ok(content) = std::fs::read_to_string(&config_path) {
                if let Ok(config) = serde_json::from_str::<Self>(&content) {
                    return config;
                }
            }
        }
        Self::default()
    }

    /// Save configuration to disk.
    pub fn save(&self) -> anyhow::Result<()> {
        let config_path = Self::config_path();
        if let Some(parent) = config_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = serde_json::to_string_pretty(self)?;
        std::fs::write(config_path, content)?;
        Ok(())
    }

    /// Get the configuration file path.
    fn config_path() -> PathBuf {
        let data_dir = dirs_next::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Lenswright");
        data_dir.join("native_config.json")
    }
}

/// Application state with lazy model loading.
// The fields are held to keep the server, its socket and the shutdown channel
// alive for the whole process lifetime; they are deliberately not read.
#[allow(dead_code)]
pub struct AppState {
    /// Server state.
    server_state: lw_server::AppState,
    /// Lazy model manager.
    lazy_models: Arc<LazyModelManager>,
    /// Server address.
    server_addr: std::net::SocketAddr,
    /// Shutdown signal.
    shutdown_tx: tokio::sync::broadcast::Sender<()>,
}

/// Run in headless mode (server only, no UI, no service).
pub async fn run_headless(config: NativeConfig) -> anyhow::Result<()> {
    // Initialize tracing with minimal overhead
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| config.log_level.parse().unwrap()),
        )
        .with_target(false)
        .with_thread_ids(false)
        .with_file(false)
        .with_line_number(false)
        .try_init()
        .ok();

    tracing::info!("Starting Lenswright Native v{}", env!("CARGO_PKG_VERSION"));
    tracing::info!(
        "Lazy load: enabled={}, idle_timeout={}s",
        config.lazy_load.enabled,
        config.lazy_load.idle_timeout_secs
    );

    // Create lazy model manager
    let lazy_models = Arc::new(LazyModelManager::new(config.lazy_load.clone()));

    // Start idle monitor if enabled
    if config.lazy_load.enabled {
        let models_clone = lazy_models.clone();
        tokio::spawn(async move {
            models_clone.idle_monitor().await;
        });
    }

    // Create server state with lazy model integration
    let mut server_state = create_server_state(&config).await?;
    server_state.lazy_models = Some(lazy_models.clone());

    // Start embedded server on the configured address
    let (server_addr, server_shutdown) =
        start_embedded_server(server_state, &config.bind, config.port).await?;

    tracing::info!("Lenswright Native server running on http://{}", server_addr);
    tracing::info!("Press Ctrl+C to stop");

    // Wait for shutdown signal
    let (tx, rx) = tokio::sync::oneshot::channel();

    // Handle Ctrl+C
    tokio::spawn(async move {
        tokio::signal::ctrl_c().await.ok();
        let _ = tx.send(());
    });

    rx.await.ok();
    tracing::info!("Shutdown signal received");

    // Shutdown embedded server
    let _ = server_shutdown.send(());

    // Unload all models on shutdown
    lazy_models.unload_all().await;

    Ok(())
}

/// Login-autostart arguments for the headless server. Absolute paths are
/// required: at sign-in the process starts with the system working
/// directory, where a relative `models` would point into e.g. System32.
pub fn autostart_args(models_dir: &std::path::Path, data_dir: &std::path::Path) -> Vec<String> {
    fn absolute(p: &std::path::Path) -> std::path::PathBuf {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|d| d.join(p))
                .unwrap_or_else(|_| p.to_path_buf())
        }
    }
    vec![
        "--headless".to_string(),
        "--models".to_string(),
        absolute(models_dir).display().to_string(),
        "--data-dir".to_string(),
        absolute(data_dir).display().to_string(),
    ]
}

/// Create the lw-server AppState from config.
async fn create_server_state(config: &NativeConfig) -> anyhow::Result<lw_server::AppState> {
    let mut state = lw_server::AppState::new(&config.models_dir);
    state.data_dir = config.data_dir.clone();
    state.autostart_args = autostart_args(&config.models_dir, &config.data_dir);
    state.timeout = Duration::from_secs(config.timeout_secs);

    // Apply engine overrides
    state.sd_cli = config.sd_cli.clone();
    state.les_cli = config.les_cli.clone();
    state.whisper_cli = config.whisper_cli.clone();
    state.ffmpeg = config
        .ffmpeg
        .clone()
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    state.ffprobe = config
        .ffprobe
        .clone()
        .unwrap_or_else(|| PathBuf::from("ffprobe"));

    // Set max engines to 1 for minimum RAM
    state.engine_gate = std::sync::Arc::new(tokio::sync::Semaphore::new(
        config.max_engines.clamp(1, 1), // Force 1 for minimum RAM
    ));

    Ok(state)
}

/// Start the embedded HTTP server on the configured address.
///
async fn start_embedded_server(
    state: lw_server::AppState,
    bind: &str,
    port: u16,
) -> anyhow::Result<(std::net::SocketAddr, tokio::sync::broadcast::Sender<()>)> {
    // Honor --bind/--port (the Android app and the WebUI need a known port).
    // Fall back to an ephemeral port when the requested one is taken.
    let addr_str = format!("{bind}:{port}");
    let listener = match tokio::net::TcpListener::bind(&addr_str).await {
        Ok(listener) => listener,
        Err(e) if port != 0 => {
            tracing::warn!("cannot bind {addr_str} ({e}); using an ephemeral port");
            tokio::net::TcpListener::bind(format!("{bind}:0")).await?
        }
        Err(e) => return Err(e.into()),
    };
    let addr = listener.local_addr()?;

    tracing::info!("Embedded server listening on http://{}", addr);

    // Create shutdown channel
    let (shutdown_tx, mut shutdown_rx) = tokio::sync::broadcast::channel(1);

    // Spawn server task
    let listen_lan = bind == "0.0.0.0";
    tokio::spawn(async move {
        let server_future =
            lw_server::serve_listener(state, listener, listen_lan, "server".to_string());
        tokio::select! {
            result = server_future => {
                if let Err(e) = result {
                    tracing::error!("Server error: {}", e);
                }
            }
            _ = shutdown_rx.recv() => {
                tracing::info!("Server shutdown requested");
            }
        }
    });

    // Wait for server to be ready
    for _ in 0..50 {
        if tokio::net::TcpStream::connect(addr).await.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    Ok((addr, shutdown_tx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_are_sensible() {
        let config = NativeConfig::default();
        assert_eq!(config.port, 8101);
        assert_eq!(config.max_engines, 1);
        assert!(config.lazy_load.enabled);
        assert_eq!(config.lazy_load.idle_timeout_secs, 900); // 15 minutes
    }
}
