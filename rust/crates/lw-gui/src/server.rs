//! Start the embedded lw-server on loopback in a background runtime.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn default_data_dir() -> PathBuf {
    dirs_next::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Lenswright")
}

pub fn start(
    models_dir: PathBuf,
    data_dir: PathBuf,
    port: u16,
) -> anyhow::Result<(SocketAddr, tokio::runtime::Runtime)> {
    // AppState::new() reads LW_DATA_DIR to place outputs/jobs/tasks, so set it
    // before constructing the state.
    std::env::set_var("LW_DATA_DIR", &data_dir);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let addr = rt.block_on(async move {
        let mut state = lw_server::AppState::new(&models_dir);
        state.data_dir = data_dir.clone();
        // Track which model is loaded (one at a time, off after the idle
        // timeout) so the Overview "Loaded now" card and /v1/models/resident
        // are live, matching the headless lw-native service.
        let lazy_cfg = lw_server::lazy_loader::LazyModelConfig::default();
        let lazy = std::sync::Arc::new(lw_server::lazy_loader::LazyModelManager::new(
            lazy_cfg.clone(),
        ));
        state.lazy_models = Some(lazy.clone());
        if lazy_cfg.enabled {
            tokio::spawn(async move {
                lazy.idle_monitor().await;
            });
        }
        let listener = match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
            Ok(l) => l,
            Err(_) => tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?,
        };
        let addr = listener.local_addr()?;
        tokio::spawn(async move {
            if let Err(e) = lw_server::serve_listener(state, listener).await {
                tracing::error!("embedded server stopped: {e}");
            }
        });
        Ok::<_, anyhow::Error>(addr)
    })?;

    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok((addr, rt))
}
