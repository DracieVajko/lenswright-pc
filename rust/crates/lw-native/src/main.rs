//! `lw-native`: the Lenswright server without a window.

use std::path::PathBuf;

use clap::Parser;
use lw_native::{Config, DEFAULT_PORT};

#[derive(Parser, Debug)]
#[command(version, about = "Lenswright server without a window")]
struct Args {
    /// Folder with models. Default: LENS_MODELS_DIR, a "models" folder next
    /// to the program or in the current folder, then <data-dir>/models.
    #[arg(long)]
    models: Option<PathBuf>,

    /// Folder for settings, results and engines.
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Port of the server.
    #[arg(long, default_value_t = DEFAULT_PORT)]
    port: u16,

    /// Address to listen on. Anything but this PC needs an API token
    /// (LENSWRIGHT_API_TOKEN or Settings).
    #[arg(long, default_value = "127.0.0.1")]
    bind: std::net::IpAddr,

    /// Engines running at the same time (1 to 4). Each keeps a model in memory.
    #[arg(long, default_value_t = 1)]
    max_engines: usize,

    /// Longest time for one job in seconds.
    #[arg(long, default_value_t = lw_engine::DEFAULT_TIMEOUT_SECS)]
    timeout: u64,

    /// error, warn, info, debug or trace.
    #[arg(long, default_value = "info")]
    log_level: String,

    /// Path to sd-cli (stable-diffusion.cpp).
    #[arg(long)]
    sd_cli: Option<PathBuf>,

    /// Path to llama-mtmd-cli (llama.cpp).
    #[arg(long)]
    les_cli: Option<PathBuf>,

    /// Path to whisper-cli (whisper.cpp).
    #[arg(long)]
    whisper_cli: Option<PathBuf>,

    /// Path to ffmpeg.
    #[arg(long)]
    ffmpeg: Option<PathBuf>,

    /// Path to ffprobe.
    #[arg(long)]
    ffprobe: Option<PathBuf>,

    /// Start automatically when this user signs in.
    #[arg(long)]
    enable_autostart: bool,

    /// Stop starting automatically at sign-in.
    #[arg(long)]
    disable_autostart: bool,

    /// Windows: run as a service from boot. Needs an administrator.
    #[arg(long)]
    install_service: bool,

    /// Windows: remove the service.
    #[arg(long)]
    uninstall_service: bool,

    /// Used by Windows to start the service.
    #[arg(long, hide = true)]
    service: bool,

    // Accepted so that older start entries keep working; they do nothing.
    #[arg(long, hide = true)]
    headless: bool,
    #[arg(long, hide = true)]
    no_lazy_load: bool,
    #[arg(long, hide = true)]
    lazy_load_timeout: Option<u64>,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    if args.install_service {
        return install_service();
    }
    if args.uninstall_service {
        return uninstall_service();
    }
    let data_dir = lw_server::paths::absolute(
        &args
            .data_dir
            .clone()
            .unwrap_or_else(lw_native::default_data_dir),
    );
    init_logging(&args.log_level, args.service.then_some(data_dir.as_path()));
    let config = Config {
        models_dir: lw_server::paths::models_dir(args.models.as_deref(), None, &data_dir),
        data_dir,
        port: args.port,
        bind: args.bind,
        max_engines: args.max_engines,
        timeout_secs: args.timeout,
        sd_cli: args.sd_cli,
        les_cli: args.les_cli,
        whisper_cli: args.whisper_cli,
        ffmpeg: args.ffmpeg,
        ffprobe: args.ffprobe,
        is_service: args.service,
    };
    if args.enable_autostart || args.disable_autostart {
        return set_autostart(args.enable_autostart, &config);
    }
    #[cfg(windows)]
    if args.service {
        return lw_native::service::dispatch(config);
    }
    tokio::runtime::Runtime::new()?.block_on(lw_native::run(config, async {
        let _ = tokio::signal::ctrl_c().await;
    }))
}

/// Log to the console; a service has none and logs to a file, which starts
/// over when it gets large.
fn init_logging(level: &str, service_data: Option<&std::path::Path>) {
    use tracing_subscriber::{fmt, EnvFilter};
    let filter = EnvFilter::try_from_default_env()
        .or_else(|_| EnvFilter::try_new(level))
        .unwrap_or_else(|_| EnvFilter::new("info"));
    let log = fmt().with_env_filter(filter).with_target(false);
    let file = service_data.and_then(|data| {
        let dir = data.join("logs");
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join("service.log");
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 5_000_000) {
            let _ = std::fs::rename(&path, dir.join("service.old.log"));
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()
    });
    let _ = match file {
        Some(file) => log.with_ansi(false).with_writer(file).try_init(),
        None => log.try_init(),
    };
}

/// The per-user start entry: Windows Run key, macOS LaunchAgent, Linux XDG
/// autostart.
fn set_autostart(enable: bool, config: &Config) -> anyhow::Result<()> {
    let result = if enable {
        let owned = lw_native::start_arguments(config);
        let args: Vec<&str> = owned.iter().map(String::as_str).collect();
        lw_server::autostart::enable_with(&std::env::current_exe()?, &args)
    } else {
        lw_server::autostart::disable()
    };
    result.map_err(|e| anyhow::anyhow!(e))?;
    println!("Start at sign-in is {}.", if enable { "on" } else { "off" });
    Ok(())
}

#[cfg(windows)]
fn install_service() -> anyhow::Result<()> {
    lw_native::service::install()
}

#[cfg(windows)]
fn uninstall_service() -> anyhow::Result<()> {
    lw_native::service::uninstall()
}

#[cfg(not(windows))]
fn install_service() -> anyhow::Result<()> {
    anyhow::bail!(
        "This is for Windows. On Linux use a systemd unit (docs/DEPLOY.md), on macOS --enable-autostart."
    )
}

#[cfg(not(windows))]
fn uninstall_service() -> anyhow::Result<()> {
    anyhow::bail!("This is for Windows.")
}
