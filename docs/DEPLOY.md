# Deploying Lenswright PC

Lenswright is a single self-contained Rust server (`lw-native`). It exposes the
OpenAI-compatible API and the WebUI on one HTTP port (default **8101**) and can
run as a desktop app, a background service, or a headless server 24/7.

## Native desktop app (Windows, macOS, Linux)

The native app is `lenswright` (crate `lw-gui`): one Rust process that embeds
`lw-server` on loopback and draws the UI with egui (OpenGL). No WebView, no
browser, ~15 MB binary. It is the same design language as the Android app and
covers Overview, Generate, Chat, Transcribe, Upscale, Caption, Edit & Inpaint,
Models, Tasks, Outputs and Settings (fade/slide tab transitions, drag & drop
files, save image dialogs).

```bash
# Windows / Linux / macOS
cargo build --release -p lw-gui
./target/release/lenswright --models ./models
# Windows: rust\target\release\lenswright.exe
```

Useful flags: `--models <dir>`, `--data-dir <dir>`, `--port 8101` (falls back
to a free port), `--headless` (embedded server only, no window).

Platform build requirements:

- **Windows**: Rust stable + MSVC Build Tools (or run from a VS Developer Prompt).
- **macOS**: Rust stable + Xcode Command Line Tools.
- **Linux**: Rust stable plus the X11/Wayland/GL headers:
  `libxkbcommon-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev
  libgl1-mesa-dev libegl1-mesa-dev libwayland-dev`.

CI (`.github/workflows/rust.yml`) builds `lw-gui` on Windows, macOS and Linux.

## Server (headless)

```
lw-native --headless --models models --port 8101
```

Useful flags:

| Flag | Meaning |
|------|---------|
| `--headless` | no window (server only) |
| `--bind 0.0.0.0` | reachable from the LAN / phone (default 127.0.0.1) |
| `--port N` | fixed port (0 = pick a free one) |
| `--max-engines 1` | one inference at a time (lowest RAM) |
| `--lazy-load-timeout 900` | unload a model after N seconds idle (default 900 = 15 min) |
| `--no-lazy-load` | keep models loaded |
| `--install-service` | install as a Windows service (auto-start, restart on crash) |
| `--enable-autostart` | start `--headless` at login (Windows Run key, macOS LaunchAgent, Linux XDG autostart) |

---

## Windows

### As a service (24/7, starts at boot)

```cmd
:: elevated shell
lw-native.exe --install-service
sc start Lenswright

:: later
sc stop Lenswright
lw-native.exe --uninstall-service
```

Logs: `%APPDATA%\Lenswright\logs\service.log`

### At login (desktop session)

The desktop app has a **Settings → Startup** toggle (and the WebUI has the same
checkbox under Settings → General). It writes the per-user login entry and
starts `lenswright.exe --minimized`. The CLI flag works for the headless server:

```cmd
lw-native.exe --enable-autostart    :: runs lw-native.exe --headless at login
lw-native.exe --disable-autostart
```

| OS | Where the login entry lives |
|----|----------------------------|
| Windows | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` value `Lenswright` |
| macOS | `~/Library/LaunchAgents/eu.lenswright.app.plist` (launchd, RunAtLoad) |
| Linux | `$XDG_CONFIG_HOME/autostart/lenswright.desktop` (or `~/.config/autostart/`) |

API: `GET /v1/autostart` reports `{supported, enabled, method, location}` and
`POST /v1/autostart {"enabled": true|false}` toggles it.

### Firewall (to reach it from a phone)

```cmd
netsh advfirewall firewall add rule name="Lenswright" dir=in action=allow protocol=TCP localport=8101
```

---

## Linux (systemd)

```ini
# /etc/systemd/system/lenswright.service
[Unit]
Description=Lenswright local AI server
After=network.target

[Service]
ExecStart=/opt/lenswright/lw-native --headless --models /opt/lenswright/models --port 8101
Restart=on-failure
RestartSec=30
User=lenswright
WorkingDirectory=/opt/lenswright
Environment=RUST_LOG=info

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now lenswright
journalctl -u lenswright -f
```

For a per-user run without a service:

```bash
lw-native --headless &
# or: nohup lw-native --headless > ~/.local/share/Lenswright/server.log 2>&1 &
```

---

## macOS (launchd)

```xml
<!-- ~/Library/LaunchAgents/com.lenswright.server.plist -->
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>com.lenswright.server</string>
  <key>ProgramArguments</key>
  <array>
    <string>/usr/local/bin/lw-native</string>
    <string>--headless</string>
    <string>--models</string><string>/Users/me/Lenswright/models</string>
    <string>--port</string><string>8101</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardOutPath</key><string>/Users/me/Library/Logs/Lenswright/server.log</string>
  <key>StandardErrorPath</key><string>/Users/me/Library/Logs/Lenswright/server.err</string>
</dict>
</plist>
```

```bash
launchctl load ~/Library/LaunchAgents/com.lenswright.server.plist
```

---

## Android app ⇄ PC

The Android app talks to the same OpenAI-compatible API, so the PC is the
backend and the phone is a client.

### Over USB with adb (no network needed)

`adb reverse` makes the phone's `127.0.0.1:8101` reach the PC's `127.0.0.1:8101`:

```cmd
adb devices
adb reverse tcp:8101 tcp:8101
```

Then point the Android app's server URL at `http://127.0.0.1:8101`.

Helper script (Windows PowerShell):

```powershell
.\tools\adb-connect.ps1            # reverse + show status
.\tools\adb-connect.ps1 -Install   # also install an APK (prompts for the file)
```

### Over Wi-Fi / LAN

1. Start the PC server with `--bind 0.0.0.0 --port 8101`.
2. Allow the port in the firewall (see above).
3. In the Android app use `http://<PC IPv4>:8101` (find it with `ipconfig`).

### Shared API surface

| Endpoint | Use |
|----------|-----|
| `GET /v1/models` | list models the phone can use |
| `POST /v1/chat/completions` | chat (OpenAI shape, `stream` supported) |
| `POST /v1/images/generations` | image generation |
| `POST /v1/audio/transcriptions` | speech-to-text (multipart) |
| `POST /v1/audio/translations` | translate to English (multipart) |
| `GET /healthz` | connectivity check |
| `GET /v1/settings` | engine/capability info |
| `GET /webui` | full browser UI |

### Optional API token

Set a token to keep the LAN-exposed server private:

```json
// %APPDATA%\Lenswright\settings.json -> server.api_token
{"server": {"api_token": "change-me"}}
```

Clients then send `Authorization: Bearer change-me`.

---

## Building the Android app (verified 2026-12-15)

The Android app source is the separate `Lenswright` repository. On this PC the
toolchain is installed and `assembleDebug` succeeds:

- JDK 17: `%USERPROFILE%\.jdks\jdk17\jdk-17.0.21.1+2`
- Android SDK: `%LOCALAPPDATA%\Android\Sdk` (platform-tools,
  platforms;android-34, build-tools;34.0.0, **ndk;27.3.13750724**, cmake;3.22.1)
- Gradle 8.10.2 through the project's `gradlew`

Install the NDK and CMake once (without them Gradle logs
`NDK not found -> Kotlin-only build` and the APK ships without
`libwhisper_jni.so`, so audio fails with "[stub] libwhisper_jni.so is not in
the APK"):

```cmd
sdkmanager "ndk;27.3.13750724" "cmake;3.22.1"
```

Check `android\local.properties`: `sdk.dir` must point at **this** machine's
SDK (`C:\\Users\\<you>\\AppData\\Local\\Android\\Sdk`). If it still names another
user's path, `findNdkDir()` falls back to `null` and native code is skipped
even when the NDK is installed.

```cmd
set JAVA_HOME=%USERPROFILE%\.jdks\jdk17\jdk-17.0.21.1+2
set ANDROID_HOME=%LOCALAPPDATA%\Android\Sdk
set PATH=%JAVA_HOME%\bin;%ANDROID_HOME%\platform-tools;%PATH%
cd /d D:\AI\LensWright\Lenswright\android
.\gradlew.bat assembleDebug --no-daemon
:: output: app\build\outputs\apk\debug\app-debug.apk
```

The debug APK includes `libwhisper_jni.so`, `libwhisper.so`, `libggml*.so`,
`librealesrgan_jni.so`, `libncnn.so`, `libsd.so`, `libllamomni.so`,
`liblw_native.so` under `lib/arm64-v8a/`.

With the phone attached, install and debug it:

```powershell
.\tools\adb-connect.ps1 -Install   # adb reverse + install the APK
.\tools\adb-connect.ps1 -Logs      # logcat
```

The Android app also exposes its own API on the phone (`http://<phone>:8101`,
see its `contract-compat.md`), so PC and phone can be server or client of the
same contract. Verified on a vivo V2415: whisper-tiny-q8_0 transcribed
`jfk.wav` in ~1 s and realesrgan-x4plus-ncnn upscaled 128x128 to 256x256 in
~1.7 s, both through `/v1/audio/transcriptions` and `/v1/images/upscale`.

## System requirements

- Windows 10/11, Linux or macOS, x86-64
- No Python, no runtime, no WebView required for the server
- RAM: baseline is a few tens of MB; a model is loaded only while in use and
  unloaded after the idle timeout (default 15 minutes)
