# Lenswright desktop app (Rust)

`lw-desktop` is the native desktop shell: one Rust binary that starts the
`lw-server` API in-process and shows the existing WebUI in the operating
system's WebView (WebView2 on Windows, WebKitGTK on Linux, WKWebView on macOS).

There is deliberately no second UI implementation. The window renders the same
`pc/webui_unified.html` that the browser WebUI serves, so the two cannot drift
apart, and every button talks to the same Rust endpoints.

## Run

```bash
cd rust
cargo run --release -p lw-desktop -- --models /path/to/models
```

Windows:

```powershell
cd rust
cargo run --release -p lw-desktop -- --models D:\AI\LensWright\LenswrightPC\pc\models
```

Options:

| Flag | Meaning |
|---|---|
| `--models <dir>` | Models root for the embedded server (default `models`) |
| `--url <url>` | Open an already running Lenswright server instead of starting one |

The embedded server binds `127.0.0.1:0` (a free port) and prints the URL it
opened.

## Updates

Settings -> About -> Updates calls the Rust `/v1/update/check` and
`/v1/update/apply` endpoints. The server finds the repository root from
`LW_REPO_DIR` or by walking up from the current directory, so start the app
from the checkout (or set `LW_REPO_DIR`) for updates to work. A copy without
`.git` reports that honestly instead of pretending to update.

After an update, restart the app: the WebUI HTML is compiled into the binary.

## Platform packages

- Windows: WebView2 runtime (present on Windows 11). `WebView2Loader.dll` is
  copied next to the executable by `build.rs`, so `cargo run -p lw-desktop`
  works without editing PATH.
- Linux: `libwebkit2gtk-4.1-dev` (or the runtime package) and `libgtk-3`.
- macOS: nothing extra.

## What it is not

It is not an egui-style custom-drawn UI. The "native" part is the Rust process,
the Rust server and the OS WebView; the layout is the WebUI by design, because
the requirement was that it looks the same.
