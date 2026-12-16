//! Lenswright native desktop app (Windows, macOS, Linux).
//!
//! One Rust process: the embedded `lw-server` runs on loopback in a background
//! runtime and this native egui window is the UI. No WebView, no browser.

mod api;
mod app;
mod screens;
mod server;
mod shell;
mod theme;

use std::path::PathBuf;

use clap::Parser;

#[derive(Parser, Debug)]
#[command(version, about = "Lenswright native desktop app")]
struct Args {
    /// Models root (GGUF / safetensors / onnx checkpoints).
    #[arg(long, default_value = "models")]
    models: PathBuf,
    /// Data directory (outputs, jobs, tasks).
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Preferred HTTP port on 127.0.0.1 (falls back to an ephemeral port).
    #[arg(long, default_value_t = 8101)]
    port: u16,
    /// Run the embedded server only, without opening a window.
    #[arg(long)]
    headless: bool,
    /// Start with the window minimized (used by login autostart).
    #[arg(long)]
    minimized: bool,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".parse().unwrap()),
        )
        .with_target(false)
        .try_init();

    let data_dir = args
        .data_dir
        .clone()
        .unwrap_or_else(server::default_data_dir);
    std::fs::create_dir_all(&data_dir).ok();

    let (addr, rt) = server::start(args.models.clone(), data_dir, args.port)?;
    let base = format!("http://{addr}");
    eprintln!("Lenswright native: server on {base}");

    if args.headless {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 820.0])
            .with_min_inner_size([860.0, 560.0])
            .with_title("Lenswright"),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let handle = rt.handle().clone();
    let start_minimized = args.minimized;
    eframe::run_native(
        "Lenswright",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::App::new(
                cc,
                base.clone(),
                handle.clone(),
                start_minimized,
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("ui error: {e}"))?;
    Ok(())
}
