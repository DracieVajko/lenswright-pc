//! Start the embedded lw-server on loopback in a background runtime.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn default_data_dir() -> PathBuf {
    dirs_next::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Lenswright")
}

/// Arguments of the start entry. At sign-in the current folder is a system
/// folder, so the path is absolute. Everything else comes from the settings
/// in the data folder; a models path here would win over a later change.
/// Shared by the Settings switch and the repair at start, so both agree.
pub fn autostart_args(data_dir: &std::path::Path) -> Vec<String> {
    vec![
        "--minimized".to_string(),
        "--data-dir".to_string(),
        lw_server::paths::absolute(data_dir).display().to_string(),
    ]
}

/// How the embedded server is running, for the window.
#[derive(Clone)]
pub struct ServerInfo {
    /// Address the window itself connects to (always loopback).
    pub base: String,
    /// Addresses to show, each with its network card: all networks of this PC
    /// when it is open to them, otherwise only the PC itself.
    pub addresses: Vec<(String, String)>,
    pub auth: lw_server::auth::AuthConfig,
    /// Whether other devices can connect right now. False without an API
    /// token, even when "Local network" is saved.
    pub open_to_lan: bool,
}

impl ServerInfo {
    /// Networks come and go while the window is open.
    pub fn refresh_addresses(&mut self) {
        let own = self.base.trim_start_matches("http://").to_string();
        let port = own.rsplit(':').next().unwrap_or("").to_string();
        let networks = if self.open_to_lan {
            lw_server::catalogue::network_addresses()
        } else {
            Vec::new()
        };
        self.addresses = shown_addresses(own, &port, networks, lan_ip());
    }

    pub fn shown(&self) -> String {
        let list: Vec<&str> = self.addresses.iter().map(|(a, _)| a.as_str()).collect();
        list.join(", ")
    }
}

/// One address was not enough: with a phone on a USB cable it was the one of
/// the cable, which no device on the Wi-Fi can reach.
fn shown_addresses(
    own: String,
    port: &str,
    mut networks: Vec<(std::net::Ipv4Addr, String)>,
    internet: Option<std::net::IpAddr>,
) -> Vec<(String, String)> {
    networks.sort_by_key(|(ip, _)| Some(std::net::IpAddr::V4(*ip)) != internet);
    if networks.is_empty() {
        return vec![(own, String::new())];
    }
    networks
        .into_iter()
        .map(|(ip, card)| (format!("{ip}:{port}"), card))
        .collect()
}

/// The address of the way to the internet. Connecting a UDP socket only picks
/// the route; no packet is sent (192.0.2.1 is a documentation address).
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
    job_minutes: u32,
) -> anyhow::Result<(ServerInfo, tokio::runtime::Runtime)> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let (addr, open_to_lan, auth) = rt.block_on(async move {
        let mut state = lw_server::AppState::with_data_dir(&models_dir, &data_dir);
        state.autostart_args = autostart_args(&data_dir);
        state.timeout = Duration::from_secs(u64::from(job_minutes.max(1)) * 60);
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
            if let Err(e) = lw_server::serve_listener(state, listener, open_to_lan).await {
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
    let mut info = ServerInfo {
        base: format!("http://{probe}"),
        addresses: Vec::new(),
        auth,
        open_to_lan,
    };
    info.refresh_addresses();
    Ok((info, rt))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_network_of_the_pc_is_shown() {
        let net = |ip: [u8; 4], card: &str| (std::net::Ipv4Addr::from(ip), card.to_string());
        let networks = vec![
            net([192, 168, 1, 20], "Wi-Fi 2"),
            net([192, 168, 42, 10], "Ethernet 5"),
        ];
        let internet = Some(std::net::IpAddr::from([192, 168, 42, 10]));
        let shown = shown_addresses("127.0.0.1:8765".into(), "8765", networks, internet);
        let row = |address: &str, card: &str| (address.to_string(), card.to_string());
        assert_eq!(
            shown,
            [
                row("192.168.42.10:8765", "Ethernet 5"),
                row("192.168.1.20:8765", "Wi-Fi 2"),
            ]
        );
        let alone = shown_addresses("127.0.0.1:8765".into(), "8765", Vec::new(), None);
        assert_eq!(alone, [row("127.0.0.1:8765", "")]);
        for (ip, _) in lw_server::catalogue::network_addresses() {
            assert!(!ip.is_loopback() && !ip.is_link_local());
        }
    }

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
        let data = std::env::temp_dir().join(format!("lenswright-gui-lan-{}", std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let launch = || start(data.join("models"), data.clone(), 0, true, 30).unwrap();

        let (info, rt) = launch();
        assert!(!info.open_to_lan);
        assert_eq!(info.addresses.len(), 1);
        assert!(info.shown().starts_with("127.0.0.1:"));
        let api = crate::api::Api::new(info.base.clone(), info.auth.clone());
        rt.block_on(async {
            assert!(api.get("/v1/models").await.is_ok());
            let token = serde_json::json!({"api_token": "test-token-7777"}); // gitleaks:allow
            api.put("/v1/settings/secrets", &token).await.unwrap();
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
            assert!(api.get("/v1/models").await.is_ok());
            let refused = stranger.get("/v1/models").await.unwrap_err();
            assert_eq!(refused.status, 401, "{refused:?}");
            let clear = serde_json::json!({"api_token": ""});
            let refused = api.put("/v1/settings/secrets", &clear).await;
            assert!(refused.unwrap_err().text.contains("Allow devices"));
            assert!(api.get("/v1/models").await.is_ok());
        });
        drop(rt);
        let _ = std::fs::remove_dir_all(data);
    }
}
