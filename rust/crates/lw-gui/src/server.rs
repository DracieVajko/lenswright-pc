//! Start the embedded lw-server on loopback in a background runtime.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn default_data_dir() -> PathBuf {
    dirs_next::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Lenswright")
}

/// Login-autostart arguments for the desktop app. Absolute paths are
/// required: at sign-in the process starts with the system working
/// directory, where a relative `models` would point into e.g. System32.
/// Shared by the embedded server (Settings toggle) and the startup heal in
/// `main`, so both always agree on the registered command.
pub fn autostart_args(models_dir: &std::path::Path, data_dir: &std::path::Path) -> Vec<String> {
    fn absolute(p: &std::path::Path) -> PathBuf {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|d| d.join(p))
                .unwrap_or_else(|_| p.to_path_buf())
        }
    }
    vec![
        "--minimized".to_string(),
        "--models".to_string(),
        absolute(models_dir).display().to_string(),
        "--data-dir".to_string(),
        absolute(data_dir).display().to_string(),
    ]
}

pub fn start(
    models_dir: PathBuf,
    data_dir: PathBuf,
    port: u16,
    listen_lan: bool,
    device_role: String,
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
        // Login autostart runs with the system cwd, so pass absolute paths.
        state.autostart_args = autostart_args(&models_dir, &data_dir);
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
        let ip = if listen_lan { "0.0.0.0" } else { "127.0.0.1" };
        let listener = match tokio::net::TcpListener::bind((ip, port)).await {
            Ok(l) => l,
            // A taken port must not keep the app from opening.
            Err(_) => tokio::net::TcpListener::bind((ip, 0)).await?,
        };
        let addr = listener.local_addr()?;
        tokio::spawn(async move {
            if let Err(e) =
                lw_server::serve_listener(state, listener, listen_lan, device_role).await
            {
                tracing::error!("embedded server stopped: {e}");
            }
        });
        Ok::<_, anyhow::Error>(addr)
    })?;

    // 0.0.0.0 is a bind address, not a connect address: probe loopback.
    let probe = SocketAddr::from(([127, 0, 0, 1], addr.port()));
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if std::net::TcpStream::connect_timeout(&probe, Duration::from_millis(200)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok((addr, rt))
}
