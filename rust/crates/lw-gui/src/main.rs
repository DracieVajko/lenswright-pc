#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

//! Lenswright native desktop app (Windows, macOS, Linux).
//!
//! One Rust process: the embedded `lw-server` runs on loopback in a background
//! runtime and this native egui window is the UI. No WebView, no browser.

mod api;
mod app;
mod desktop;
mod i18n;
mod native_settings;
mod record;
mod screens;
mod server;
mod shell;
mod slovak;
mod theme;
mod tray;
#[cfg(test)]
mod ui_tests;

use std::path::PathBuf;

use clap::Parser;

#[derive(Parser, Debug)]
#[command(version, about = "Lenswright native desktop app")]
struct Args {
    /// Models root (GGUF / safetensors / onnx checkpoints).
    #[arg(long)]
    models: Option<PathBuf>,
    /// Data directory (outputs, jobs, tasks).
    #[arg(long)]
    data_dir: Option<PathBuf>,
    /// Preferred HTTP port (overrides the saved setting; falls back to an
    /// ephemeral port when it is taken).
    #[arg(long)]
    port: Option<u16>,
    /// Run the embedded server only, without opening a window.
    #[arg(long)]
    headless: bool,
    /// Start with the window minimized (used by login autostart).
    #[arg(long)]
    minimized: bool,
    /// Started by the copy that is closing: wait for it instead of showing it.
    #[arg(long, hide = true)]
    restarted: bool,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    // Own temp leftovers older than a day; nothing running uses them.
    lw_server::tempclean::sweep_at_start();

    let exe = std::env::current_exe()?;
    if args.restarted {
        // The closing copy may still own the window and the port.
        std::thread::sleep(std::time::Duration::from_millis(1500));
    }

    // Clicking the Start Menu / launcher entry while Lenswright already runs
    // (minimized to the tray) must bring that window forward, not start a
    // second copy with a second server on an ephemeral port.
    if !args.headless && (desktop::focus_existing_window() || desktop::another_copy_is_starting()) {
        eprintln!("Lenswright is already running; showing its window.");
        return Ok(());
    }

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
    let data_dir = lw_server::paths::absolute(&data_dir);
    std::fs::create_dir_all(&data_dir).ok();
    lw_server::update::clean_up(&data_dir);
    let mut native = native_settings::NativeSettings::load(&data_dir);

    let models = lw_server::paths::models_dir(
        args.models.as_deref(),
        native.models_dir.as_deref(),
        &data_dir,
    );
    std::fs::create_dir_all(&models).ok();
    // A saved folder that is missing now (unplugged disk) stays saved.
    if (args.models.is_some() || native.models_dir.is_none())
        && native.models_dir.as_deref() != Some(models.as_path())
    {
        native.models_dir = Some(models.clone());
        let _ = native.save(&data_dir);
    }
    let start_minimized = args.minimized || native.start_minimized;
    let port = args.port.unwrap_or(native.port);

    let (server_info, rt) = server::start(
        models.clone(),
        data_dir.clone(),
        port,
        native.listen_lan,
        native.job_minutes,
    )?;
    eprintln!("Lenswright native: server on {}", server_info.shown());

    if args.headless {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
        }
    }

    // Load window icon from embedded RGBA bytes (256x256)
    let icon_bytes = include_bytes!("../../../../assets/icon/lenswright.256.rgba");
    let icon = egui::IconData {
        rgba: icon_bytes.to_vec(),
        width: 256,
        height: 256,
    };

    // Ensure the app is findable by name in OS search/launchers (Windows
    // Start Menu, macOS Spotlight, Linux app launcher), opening the window
    // on click. Refreshes a stale entry left by an older build path.
    match desktop::ensure_app_registration(&data_dir) {
        Ok(path) => tracing::info!("app launcher entry: {}", path.display()),
        Err(e) => tracing::warn!("could not register the app launcher entry: {e}"),
    }
    // Self-heal a stale login-autostart entry on every platform (an old
    // build path would start an outdated exe at sign-in). The arguments are
    // the same ones the Settings toggle registers.
    desktop::heal_autostart(&exe, &server::autostart_args(&data_dir));
    desktop::keep_running(native.keep_running);
    i18n::select(&native.language);

    // System tray: close/minimize goes there instead of the taskbar.
    let tray = tray::Tray::create();
    if tray.is_none() {
        tracing::warn!("system tray unavailable; the window minimizes to the taskbar");
    }

    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([1180.0, 820.0])
        .with_min_inner_size([480.0, 480.0])
        .with_title("Lenswright")
        .with_icon(icon)
        // Minimized start: stay invisible until the shell minimizes us, so
        // the window never flashes open first.
        .with_visible(!start_minimized);
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let handle = rt.handle().clone();
    let folder = data_dir.clone();
    eframe::run_native(
        "Lenswright",
        options,
        Box::new(move |cc| {
            #[cfg(windows)]
            if !desktop::native_window::install(tray.is_some()) {
                tracing::warn!("closing a minimized window may not work");
            }
            Ok(Box::new(app::App::new(
                &cc.egui_ctx,
                server_info.clone(),
                handle.clone(),
                start_minimized,
                native.clone(),
                data_dir.clone(),
                tray,
            )))
        }),
    )
    .map_err(|e| anyhow::anyhow!("ui error: {e}"))?;
    // Ends running engines and frees the port.
    rt.shutdown_timeout(std::time::Duration::from_secs(2));
    desktop::restart_if_asked(&exe, &folder);
    Ok(())
}
