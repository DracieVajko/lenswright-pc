//! Lenswright PC Native - Main entry point.
//! 
//! A native Rust application for the Lenswright local AI workbench,
//! featuring an embedded server, Windows service support,
//! and optimized for 24/7 operation with minimal resource usage.

use clap::Parser;
use tracing::{info, warn, error};

use lw_native::{NativeConfig, run, run_headless};
use lw_native::settings::Settings;
use std::collections::HashMap;

/// Command line arguments.
#[derive(Parser, Debug)]
#[command(version, about = "Lenswright PC Native - Local AI Workbench")]
struct Args {
    /// Run as Windows service.
    #[arg(long)]
    service: bool,
    
    /// Start minimized to system tray.
    #[arg(long)]
    minimized: bool,
    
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
    
    /// Run in headless mode (no UI, just server).
    #[arg(long)]
    headless: bool,
    
    /// Disable lazy model loading.
    #[arg(long)]
    no_lazy_load: bool,
    
    /// Lazy load idle timeout (seconds).
    #[arg(long)]
    lazy_load_timeout: Option<u64>,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    
    // Initialize logging early
    init_logging(&args.log_level);
    
    info!("Starting Lenswright Native v{}", env!("CARGO_PKG_VERSION"));
    info!("Args: {:?}", args);
    
    // Load persistent settings
    let settings = Settings::load().unwrap_or_default();
    
    // Build config from args, with settings as fallback
    let config = NativeConfig {
        models_dir: args.models,
        data_dir: args.data_dir.unwrap_or_else(|| dirs_next::data_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("Lenswright")),
        port: args.port,
        run_as_service: args.service,
        minimize_to_tray: args.minimized || args.service,
        start_at_login: settings.general.start_at_login,
        max_engines: args.max_engines,
        timeout_secs: args.timeout,
        sd_cli: args.sd_cli.or(settings.advanced.engine_overrides.sd_cli.clone()),
        les_cli: args.les_cli.or(settings.advanced.engine_overrides.les_cli.clone()),
        whisper_cli: args.whisper_cli.or(settings.advanced.engine_overrides.whisper_cli.clone()),
        ffmpeg: args.ffmpeg.or(settings.advanced.engine_overrides.ffmpeg.clone()),
        ffprobe: args.ffprobe.or(settings.advanced.engine_overrides.ffprobe.clone()),
        log_level: args.log_level,
        lazy_load: lw_native::lazy_loader::LazyModelConfig {
            enabled: settings.performance.lazy_load_enabled && !args.no_lazy_load,
            idle_timeout_secs: args.lazy_load_timeout
                .unwrap_or(settings.performance.lazy_load_idle_timeout_secs),
            check_interval_secs: settings.performance.lazy_load_check_interval_secs,
            unload_on_pressure: settings.performance.lazy_load_unload_on_pressure,
            pressure_threshold_mb: settings.performance.lazy_load_pressure_threshold_mb,
            preload_on_startup: false,
            model_timeouts: HashMap::new(),
        },
    };
    
    // Run headless if requested or if service mode
    if args.headless || args.service {
        let rt = tokio::runtime::Runtime::new()?;
        return rt.block_on(run_headless(config));
    }
    
    // Run with full application (headless for now due to egui version conflicts)
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(run(config))
}

/// Initialize logging.
fn init_logging(level: &str) {
    use tracing_subscriber::{fmt, EnvFilter};
    
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| level.parse().unwrap());
    
    fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_thread_ids(true)
        .with_file(true)
        .with_line_number(true)
        .try_init().ok();
}