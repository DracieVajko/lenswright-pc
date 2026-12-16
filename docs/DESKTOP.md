# Lenswright native desktop app (`lw-gui` / `lenswright`)

The desktop app is a normal native window built with egui/glow — no WebView,
no browser and no Electron. It embeds the same `lw-server` on loopback and
mirrors the WebUI's design and behaviour.

- **Screens** (sidebar): Overview, Generate, Transcribe, Upscale, Caption,
  Edit & Inpaint, Tools (local chat), Outputs, Models (installed +
  catalogue downloads + Hugging Face search), Settings, Tasks.
- **Theme**: light default with a dark toggle (persisted); hero panel, stat
  cards, console panel and recent outputs use the same palette and geometry as
  `pc/webui_unified.html`.
- **Outputs**: thumbnails for images, kind icons for audio/video/text, file
  size + generation time, Open in the default app, Delete.
- **Settings**: theme, login autostart (`--minimized`), engine/runtime info,
  data folder, WebUI link.
- **Server**: starts `lw-server` on `127.0.0.1:8101` (next free port if busy)
  with the lazy model manager + 15-minute idle unload.
- **CLI flags**: `--models <dir>`, `--data-dir <dir>`, `--port <n>`,
  `--headless` (server only, no window), `--minimized` (used by login
  autostart: starts minimised to the taskbar).

## Build and run

```bash
cd rust
cargo build --release -p lw-gui
./target/release/lenswright --models ../models       # lenswright.exe on Windows
```

On Windows `build_lw_native.ps1` builds both `lw-native.exe` and
`lenswright.exe`. Linux needs the X11/Wayland/GL development headers
(`libxkbcommon-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev
libgl1-mesa-dev libegl1-mesa-dev libwayland-dev`); macOS needs the Xcode
command line tools.

The old `lw-desktop` WebView shell crate has been removed: it duplicated the
UI stack and depended on WebView2/WebKitGTK, which the native app does not
need.
