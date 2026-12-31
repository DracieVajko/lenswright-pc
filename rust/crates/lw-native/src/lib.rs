//! The Lenswright server without a window, for a computer without a screen or
//! as a background service. The desktop app is `lw-gui` (`lenswright`).

use std::future::Future;
use std::path::PathBuf;
use std::time::Duration;

#[cfg(windows)]
pub mod service;

/// Everything the command line can change.
#[derive(Debug, Clone)]
pub struct Config {
    pub models_dir: PathBuf,
    pub data_dir: PathBuf,
    pub port: u16,
    pub bind: std::net::IpAddr,
    pub max_engines: usize,
    pub timeout_secs: u64,
    pub sd_cli: Option<PathBuf>,
    pub les_cli: Option<PathBuf>,
    pub whisper_cli: Option<PathBuf>,
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    pub is_service: bool,
}

/// The same data folder the desktop app uses.
pub fn default_data_dir() -> PathBuf {
    dirs_next::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Lenswright")
}

/// Arguments that start this server again with the same settings. The paths
/// are absolute: at sign-in and in a service the current folder is a system
/// folder.
pub fn start_arguments(config: &Config) -> Vec<String> {
    let mut args = vec![
        "--headless".to_string(),
        "--models".to_string(),
        lw_server::paths::absolute(&config.models_dir)
            .display()
            .to_string(),
        "--data-dir".to_string(),
        lw_server::paths::absolute(&config.data_dir)
            .display()
            .to_string(),
    ];
    if config.port != DEFAULT_PORT {
        args.extend(["--port".to_string(), config.port.to_string()]);
    }
    if !config.bind.is_loopback() {
        args.extend(["--bind".to_string(), config.bind.to_string()]);
    }
    args
}

pub const DEFAULT_PORT: u16 = 8101;

fn server_state(config: &Config) -> lw_server::AppState {
    let mut state = lw_server::AppState::with_data_dir(&config.models_dir, &config.data_dir);
    state.autostart_args = start_arguments(config);
    state.timeout = Duration::from_secs(config.timeout_secs.max(1));
    state.is_service = config.is_service;
    // A path from the command line wins over the environment.
    let first = |new: &Option<PathBuf>, old: Option<PathBuf>| new.clone().or(old);
    state.sd_cli = first(&config.sd_cli, state.sd_cli);
    state.les_cli = first(&config.les_cli, state.les_cli);
    state.whisper_cli = first(&config.whisper_cli, state.whisper_cli);
    if let Some(path) = &config.ffmpeg {
        state.ffmpeg = path.clone();
    }
    if let Some(path) = &config.ffprobe {
        state.ffprobe = path.clone();
    }
    state.engine_gate =
        std::sync::Arc::new(tokio::sync::Semaphore::new(config.max_engines.clamp(1, 4)));
    state
}

/// Serve until `stop` is ready.
pub async fn run(config: Config, stop: impl Future<Output = ()>) -> anyhow::Result<()> {
    for dir in [&config.data_dir, &config.models_dir] {
        std::fs::create_dir_all(dir)
            .map_err(|e| anyhow::anyhow!("cannot create the folder {}: {e}", dir.display()))?;
    }
    lw_server::update::clean_up(&config.data_dir);
    let address = std::net::SocketAddr::new(config.bind, config.port);
    // Other programs and phones expect the chosen port, so a taken one is an
    // error and not a reason to use a different one silently.
    let listener = tokio::net::TcpListener::bind(address).await.map_err(|e| {
        anyhow::anyhow!("cannot listen on {address}: {e}. Choose another port with --port.")
    })?;
    let address = listener.local_addr()?;
    let state = server_state(&config);
    tracing::info!(
        "Lenswright {} on http://{address}/webui",
        env!("CARGO_PKG_VERSION")
    );
    tracing::info!("models: {}", config.models_dir.display());
    tokio::select! {
        result = lw_server::serve_listener(state, listener, !config.bind.is_loopback()) => result,
        () = stop => {
            tracing::info!("stopping");
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        let root = std::env::temp_dir().join(format!("lenswright-native-{}", std::process::id()));
        Config {
            models_dir: root.join("models"),
            data_dir: root.join("data"),
            port: DEFAULT_PORT,
            bind: "127.0.0.1".parse().unwrap(),
            max_engines: 9,
            timeout_secs: 60,
            sd_cli: Some("sd".into()),
            les_cli: None,
            whisper_cli: None,
            ffmpeg: None,
            ffprobe: None,
            is_service: true,
        }
    }

    #[test]
    fn every_option_reaches_the_server() {
        let state = server_state(&config());
        assert_eq!(state.data_dir, config().data_dir);
        assert!(state.outputs.root().starts_with(&config().data_dir));
        assert!(state.secrets.path().starts_with(&config().data_dir));
        assert_eq!(state.timeout, Duration::from_secs(60));
        assert_eq!(state.engine_gate.available_permits(), 4);
        assert_eq!(state.sd_cli, Some("sd".into()));
        assert!(state.is_service);
    }

    #[test]
    fn a_restart_keeps_port_and_address() {
        assert!(!start_arguments(&config()).contains(&"--port".to_string()));
        let mut other = config();
        other.port = 9000;
        other.bind = "0.0.0.0".parse().unwrap();
        let args = start_arguments(&other).join(" ");
        assert!(args.ends_with("--port 9000 --bind 0.0.0.0"), "{args}");
    }

    #[tokio::test]
    async fn a_taken_port_is_an_error_and_the_lan_needs_a_token() {
        if std::env::var_os("LENSWRIGHT_API_TOKEN").is_some() {
            return;
        }
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut config = config();
        config.port = taken.local_addr().unwrap().port();
        let never = std::future::pending::<()>;
        let error = run(config.clone(), never()).await.unwrap_err();
        assert!(error.to_string().contains("--port"));
        std::fs::remove_dir_all(config.data_dir.parent().unwrap()).unwrap();
    }
}
