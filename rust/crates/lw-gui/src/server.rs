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

/// How the embedded server is running, for the window.
#[derive(Clone)]
pub struct ServerInfo {
    /// Address the window itself connects to (always loopback).
    pub base: String,
    /// Address to show for other devices (the LAN address when open to it).
    pub address: String,
    pub auth: lw_server::auth::AuthConfig,
    /// Whether other devices can connect right now. False without an API
    /// token, even when "Local network" is saved.
    pub open_to_lan: bool,
}

/// This PC's LAN address. Connecting a UDP socket only picks the route; no
/// packet is sent (192.0.2.1 is a documentation address).
fn lan_ip() -> Option<std::net::IpAddr> {
    let socket = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

pub fn start(
    models_dir: PathBuf,
    data_dir: PathBuf,
    port: u16,
    listen_lan: bool,
    device_role: String,
) -> anyhow::Result<(ServerInfo, tokio::runtime::Runtime)> {
    // AppState::new() reads LW_DATA_DIR to place outputs/jobs/tasks, so set it
    // before constructing the state.
    std::env::set_var("LW_DATA_DIR", &data_dir);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let (addr, open_to_lan, auth) = rt.block_on(async move {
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
        // The server refuses the LAN without a token. Stay reachable on this
        // PC instead of leaving the window without any server.
        let open_to_lan = listen_lan && lw_server::lan_ready(&state);
        if listen_lan && !open_to_lan {
            tracing::warn!("no API token is set: listening on this PC only");
        }
        let auth =
            lw_server::auth::AuthConfig::new(std::sync::Arc::new(state.secrets.clone()), false);
        // Tests exercise the LAN rules without opening a real port to it.
        let ip = if open_to_lan && !cfg!(test) {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        };
        let listener = match tokio::net::TcpListener::bind((ip, port)).await {
            Ok(l) => l,
            // A taken port must not keep the app from opening.
            Err(_) => tokio::net::TcpListener::bind((ip, 0)).await?,
        };
        let addr = listener.local_addr()?;
        tokio::spawn(async move {
            if let Err(e) =
                lw_server::serve_listener(state, listener, open_to_lan, device_role).await
            {
                tracing::error!("embedded server stopped: {e}");
            }
        });
        Ok::<_, anyhow::Error>((addr, open_to_lan, auth))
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
    let shown = lan_ip()
        .filter(|_| open_to_lan)
        .map_or(probe, |ip| SocketAddr::new(ip, addr.port()));
    let info = ServerInfo {
        base: format!("http://{probe}"),
        address: shown.to_string(),
        auth,
        open_to_lan,
    };
    Ok((info, rt))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Local network" without a token used to stop the server silently; a
    /// token saved in Settings must open it, protected, and work for the
    /// window's own client.
    #[test]
    fn local_network_needs_a_token_and_falls_back_to_this_pc() {
        if std::env::var_os("LENSWRIGHT_API_TOKEN").is_some()
            || std::env::var_os("LENSWRIGHT_ALLOW_INSECURE_LAN").is_some()
        {
            return;
        }
        let data = std::env::temp_dir().join(format!("lw-gui-lan-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let launch = || start(data.join("models"), data.clone(), 0, true, "server".into()).unwrap();

        let (info, rt) = launch();
        assert!(!info.open_to_lan);
        assert!(info.address.starts_with("127.0.0.1:"));
        let api = crate::api::Api::new(info.base.clone(), info.auth.clone());
        rt.block_on(async {
            assert!(api.get_json("/v1/models").await.is_ok());
            let token = serde_json::json!({"api_token": "test-token-7777"}); // gitleaks:allow
            api.put_json("/v1/settings/secrets", &token).await.unwrap();
        });
        drop(rt);

        let (info, rt) = launch();
        assert!(info.open_to_lan);
        let api = crate::api::Api::new(info.base.clone(), info.auth.clone());
        let store = lw_server::settings::SecretsStore::new(data.join("no-secrets.json"));
        let stranger = crate::api::Api::new(
            info.base.clone(),
            lw_server::auth::AuthConfig::new(std::sync::Arc::new(store), false),
        );
        rt.block_on(async {
            assert!(api.get_json("/v1/models").await.is_ok());
            let refused = stranger.get_json("/v1/models").await.unwrap_err();
            assert!(refused.starts_with("401"), "{refused}");
            let clear = serde_json::json!({"api_token": ""});
            let refused = api.put_json("/v1/settings/secrets", &clear).await;
            assert!(refused.unwrap_err().contains("This PC only"));
            assert!(api.get_json("/v1/models").await.is_ok());
        });
        drop(rt);
        let _ = std::fs::remove_dir_all(data);
    }
}
