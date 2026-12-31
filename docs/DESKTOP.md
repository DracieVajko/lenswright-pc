# Lenswright desktop app (`lw-gui`, program `lenswright`)

A native window (egui, OpenGL) with the server inside the same process. No
WebView and no browser.

- **Pages:** Overview, Generate, Edit, Upscale, Describe, Transcribe, Voice,
  Chat, Outputs, Models (on this computer, catalogue, engines, another model),
  Tasks, Settings.
- **Look:** system, light or dark theme, five accent colours, text size, less
  motion, and ten languages: English (default), Czech, German, Spanish, French,
  Hungarian, Italian, Polish, Slovak and Ukrainian (`lw-gui/src/lang`). A test keeps the contrast of all colours at 4.5:1
  or better and fails when a text is missing in any language.
- **Settings** are in `native.json` in the data folder; keys and tokens are in a
  separate file that only the user can read.
- **Closing the window** hides it in the tray (without a tray it is minimized).
  Settings can change that; *Quit* in the tray always ends the app.
- **Updates:** Settings > Updates. The setup version downloads and starts the new
  installer, portable and Linux copies replace their own files, macOS opens the
  download page, a source checkout pulls from Git.

Data folder: `%APPDATA%\Lenswright` (Windows), `~/Library/Application
Support/Lenswright` (macOS), `~/.local/share/Lenswright` (Linux).

Flags: `--models`, `--data-dir`, `--port`, `--minimized`, `--headless`.

## Build

```bash
cd rust
cargo build --release -p lw-gui
```

Linux needs `libxkbcommon-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev
libgl1-mesa-dev libegl1-mesa-dev libwayland-dev libgtk-3-dev
libayatana-appindicator3-dev libxdo-dev libasound2-dev`; macOS needs the Xcode command line
tools.

To look at every page without opening a window:
`LW_PICTURES=folder cargo test -p lw-gui pictures -- --ignored`.
