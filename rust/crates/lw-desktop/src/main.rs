//! Lenswright PC desktop app: the existing WebUI in a native window, backed by
//! the Rust server embedded in the same process.
//!
//! The window is the operating system's WebView (WebView2 on Windows,
//! WebKitGTK on Linux, WKWebView on macOS), so the interface is exactly the
//! WebUI served by `lw-server` - one UI, no second implementation to drift.
//! All backend work runs in the Rust server next to it.

use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use clap::Parser;
use tao::dpi::LogicalSize;
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

/// Lenswright PC desktop app.
#[derive(Parser, Debug)]
#[command(version, about = "Lenswright PC desktop shell (Rust)")]
struct Args {
    /// Open an already running Lenswright server instead of starting one.
    #[arg(long)]
    url: Option<String>,
    /// Models root for the embedded server.
    #[arg(long, default_value = "models")]
    models: PathBuf,
    /// Start the embedded server without opening a window (test/headless use).
    #[arg(long)]
    serve_only: bool,
}

/// Bind port 0, start the Rust server on that listener in a background thread
/// and return the real address. The socket is bound before the window opens,
/// so the URL is known and cannot race the server.
fn start_server(models: PathBuf) -> anyhow::Result<SocketAddr> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;
    std::thread::Builder::new()
        .name("lw-server".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Runtime::new() {
                Ok(runtime) => runtime,
                Err(e) => {
                    eprintln!("lw-desktop: cannot start tokio runtime: {e}");
                    return;
                }
            };
            runtime.block_on(async move {
                let listener = match tokio::net::TcpListener::from_std(listener) {
                    Ok(listener) => listener,
                    Err(e) => {
                        eprintln!("lw-desktop: listener: {e}");
                        return;
                    }
                };
                if let Err(e) =
                    lw_server::serve_listener(lw_server::AppState::new(models), listener).await
                {
                    eprintln!("lw-desktop: server stopped: {e}");
                }
            });
        })?;
    Ok(addr)
}

fn wait_until_ready(addr: SocketAddr, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    if args.serve_only {
        let addr = start_server(args.models)?;
        if !wait_until_ready(addr, Duration::from_secs(15)) {
            anyhow::bail!("embedded server did not start on {addr}");
        }
        println!("http://{addr}/");
        loop {
            std::thread::park();
        }
    }
    let url = match args.url {
        Some(url) => url,
        None => {
            let addr = start_server(args.models)?;
            if !wait_until_ready(addr, Duration::from_secs(15)) {
                anyhow::bail!("embedded server did not start on {addr}");
            }
            format!("http://{addr}/")
        }
    };
    eprintln!("lw-desktop: opening {url}");

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Lenswright")
        .with_inner_size(LogicalSize::new(1280.0, 860.0))
        .with_min_inner_size(LogicalSize::new(720.0, 480.0))
        .build(&event_loop)?;
    let _webview = WebViewBuilder::new()
        .with_url(&url)
        .with_devtools(cfg!(debug_assertions))
        .build(&window)?;

    event_loop.run(move |_event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
    });
}
