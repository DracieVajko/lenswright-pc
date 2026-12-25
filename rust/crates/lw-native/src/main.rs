//! Lenswright PC Native - Main entry point.
//!
//! A native Rust application for the Lenswright local AI workbench,
//! featuring an embedded server, Windows service support,
//! and optimized for 24/7 operation with minimal resource usage.

use clap::Parser;
use tracing::info;

use lw_native::settings::Settings;
use lw_native::{run_headless, NativeConfig};
use std::collections::HashMap;

/// Command line arguments.
#[derive(Parser, Debug)]
#[command(version, about = "Lenswright PC Native - Local AI Workbench")]
struct Args {
    /// Run as Windows service.
    #[arg(long)]
    service: bool,

    /// Models directory.
    #[arg(long, default_value = "models")]
    models: std::path::PathBuf,

    /// Data directory.
    #[arg(long)]
    data_dir: Option<std::path::PathBuf>,

    /// HTTP server port.
    #[arg(long, default_value = "8101")]
    port: u16,

    /// Bind address.
    #[arg(long, default_value = "127.0.0.1")]
    bind: String,

    /// Maximum concurrent engines.
    #[arg(long, default_value = "1")]
    max_engines: usize,

    /// Request timeout in seconds.
    #[arg(long, default_value = "300")]
    timeout: u64,

    /// Log level.
    #[arg(long, default_value = "info")]
    log_level: String,

    /// Path to stable-diffusion.cpp binary.
    #[arg(long)]
    sd_cli: Option<std::path::PathBuf>,

    /// Path to llama.cpp-omni binary.
    #[arg(long)]
    les_cli: Option<std::path::PathBuf>,

    /// Path to whisper.cpp binary.
    #[arg(long)]
    whisper_cli: Option<std::path::PathBuf>,

    /// Path to ffmpeg binary.
    #[arg(long)]
    ffmpeg: Option<std::path::PathBuf>,

    /// Path to ffprobe binary.
    #[arg(long)]
    ffprobe: Option<std::path::PathBuf>,

    /// Accepted for compatibility; lw-native is always headless (the desktop
    /// app is lw-gui / lenswright).
    #[arg(long)]
    headless: bool,

    /// Disable lazy model loading.
    #[arg(long)]
    no_lazy_load: bool,

    /// Lazy load idle timeout (seconds).
    #[arg(long)]
    lazy_load_timeout: Option<u64>,

    /// Install as a Windows service (auto-start, restart on failure). Needs an elevated shell.
    #[arg(long)]
    install_service: bool,

    /// Remove the Windows service.
    #[arg(long)]
    uninstall_service: bool,

    /// Start automatically when this user logs in.
    #[arg(long)]
    enable_autostart: bool,

    /// Stop starting automatically at login.
    #[arg(long)]
    disable_autostart: bool,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();

    // Initialize logging early (a service has no console, so it logs to a file)
    init_logging(&args.log_level, args.service);

    info!("Starting Lenswright Native v{}", env!("CARGO_PKG_VERSION"));
    info!("Args: {:?}", args);

    // Service / autostart management exits after changing the system state.
    if args.install_service {
        return install_service();
    }
    if args.uninstall_service {
        return uninstall_service();
    }
    if args.enable_autostart {
        return set_autostart(true, &args);
    }
    if args.disable_autostart {
        return set_autostart(false, &args);
    }

    // Load persistent settings
    let settings = Settings::load().unwrap_or_default();

    // Build config from args, with settings as fallback
    let config = NativeConfig {
        models_dir: args.models,
        bind: args.bind,
        data_dir: args.data_dir.unwrap_or_else(|| {
            dirs_next::data_dir()
                .unwrap_or_else(|| std::path::PathBuf::from("."))
                .join("Lenswright")
        }),
        port: args.port,
        run_as_service: args.service,
        max_engines: args.max_engines,
        timeout_secs: args.timeout,
        sd_cli: args
            .sd_cli
            .or(settings.advanced.engine_overrides.sd_cli.clone()),
        les_cli: args
            .les_cli
            .or(settings.advanced.engine_overrides.les_cli.clone()),
        whisper_cli: args
            .whisper_cli
            .or(settings.advanced.engine_overrides.whisper_cli.clone()),
        ffmpeg: args
            .ffmpeg
            .or(settings.advanced.engine_overrides.ffmpeg.clone()),
        ffprobe: args
            .ffprobe
            .or(settings.advanced.engine_overrides.ffprobe.clone()),
        log_level: args.log_level,
        lazy_load: lw_native::lazy_loader::LazyModelConfig {
            enabled: settings.performance.lazy_load_enabled && !args.no_lazy_load,
            idle_timeout_secs: args
                .lazy_load_timeout
                .unwrap_or(settings.performance.lazy_load_idle_timeout_secs),
            check_interval_secs: settings.performance.lazy_load_check_interval_secs,
            unload_on_pressure: settings.performance.lazy_load_unload_on_pressure,
            pressure_threshold_mb: settings.performance.lazy_load_pressure_threshold_mb,
            preload_on_startup: false,
            model_timeouts: HashMap::new(),
        },
    };

    // lw-native is the headless server/service binary; the desktop UI lives
    // in lw-gui (`lenswright`).
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(run_headless(config))
}

/// Initialize logging.
///
/// Interactive runs log to the console. A Windows service has no console, so
/// its output is appended to `<data>/Lenswright/logs/service.log` instead.
fn init_logging(level: &str, service: bool) {
    use tracing_subscriber::{fmt, EnvFilter};

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| level.parse().unwrap());

    if service {
        let dir = dirs_next::data_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("Lenswright")
            .join("logs");
        std::fs::create_dir_all(&dir).ok();
        if let Ok(file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("service.log"))
        {
            fmt()
                .with_env_filter(filter)
                .with_target(false)
                .with_ansi(false)
                .with_writer(file)
                .try_init()
                .ok();
            return;
        }
    }

    fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_thread_ids(true)
        .with_file(true)
        .with_line_number(true)
        .try_init()
        .ok();
}

/// Install the Windows service: auto-start at boot, restart on failure.
#[cfg(windows)]
fn install_service() -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let run = |args: &[&str]| -> anyhow::Result<std::process::Output> {
        let out = std::process::Command::new("sc").args(args).output()?;
        if !out.status.success() {
            anyhow::bail!(
                "sc {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(out)
    };
    run(&[
        "create",
        "Lenswright",
        &format!("binPath= \"{}\" --service", exe.display()),
        "DisplayName= Lenswright Local AI Workbench",
        "start= auto",
        "obj= LocalSystem",
    ])?;
    let _ = run(&[
        "description",
        "Lenswright",
        "Local AI inference server (OpenAI-compatible) running in the background.",
    ]);
    // Restart 30 s after a crash, reset the counter hourly.
    let _ = run(&[
        "failure",
        "Lenswright",
        "reset= 3600",
        "actions= restart/30000/restart/30000/restart/30000",
    ]);
    // Start it now as well as at boot, so the installer flow leaves a
    // running server behind instead of a service that only starts on the
    // next reboot. Best effort: an already-running service is fine.
    match run(&["start", "Lenswright"]) {
        Ok(_) => println!("Service 'Lenswright' installed and started."),
        Err(e) => {
            println!("Service 'Lenswright' installed. Start it with:  sc start Lenswright ({e})")
        }
    }
    Ok(())
}

/// Remove the Windows service.
#[cfg(windows)]
fn uninstall_service() -> anyhow::Result<()> {
    let _ = std::process::Command::new("sc")
        .args(["stop", "Lenswright"])
        .output();
    let out = std::process::Command::new("sc")
        .args(["delete", "Lenswright"])
        .output()?;
    if !out.status.success() {
        anyhow::bail!(
            "sc delete failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    println!("Service 'Lenswright' removed.");
    Ok(())
}

/// Add or remove the per-user login autostart entry (Windows Run key, macOS
/// LaunchAgent, Linux XDG autostart). Runs `--headless` at login with the
/// same absolute models/data paths this invocation uses.
fn set_autostart(enable: bool, args: &Args) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    if enable {
        let data_dir = args.data_dir.clone().unwrap_or_else(|| {
            dirs_next::data_dir()
                .unwrap_or_else(|| std::path::PathBuf::from("."))
                .join("Lenswright")
        });
        let owned = lw_native::autostart_args(&args.models, &data_dir);
        let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
        lw_server::autostart::enable_with(&exe, &refs).map_err(|e| anyhow::anyhow!(e))?;
        let location = lw_server::autostart::info()["location"]
            .as_str()
            .unwrap_or("")
            .to_string();
        println!("Autostart enabled (runs --headless at login): {location}");
    } else {
        lw_server::autostart::disable().map_err(|e| anyhow::anyhow!(e))?;
        println!("Autostart disabled.");
    }
    Ok(())
}

/// Non-Windows builds keep the same flags but explain what to use instead.
#[cfg(not(windows))]
fn install_service() -> anyhow::Result<()> {
    anyhow::bail!(
        "Windows services only exist on Windows. On Linux use a systemd unit \
         (see docs/DEPLOY.md); on macOS use a launchd agent."
    )
}

#[cfg(not(windows))]
fn uninstall_service() -> anyhow::Result<()> {
    anyhow::bail!("Windows services only exist on Windows.")
}
