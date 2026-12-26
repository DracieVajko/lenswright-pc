# Lenswright PC Native - Complete Implementation

## Overview

This document describes the complete implementation of **Lenswright PC Native** - a native Rust application for the Lenswright local AI workbench, featuring:

- **Embedded lw-server** - Runs the OpenAI-compatible API server in-process for zero-overhead communication
- **Native egui UI** - Functionally identical to the WebUI served by lw-server
- **Windows Service Support** - 24/7 operation with auto-start, auto-restart, and health monitoring
- **Comprehensive Settings** - Persistent configuration with UI for all parameters
- **Health Monitoring** - Continuous health checks, resource tracking, and auto-recovery
- **System Tray Integration** - Minimize to tray, notifications, quick actions
- **Auto-Update** - Check, download, verify, and apply updates

## Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                    Lenswright Native                        │
├─────────────────────────────────────────────────────────────┤
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────────────┐  │
│  │   egui UI   │  │  Settings   │  │  Health Monitor     │  │
│  │  (Native)   │◄─┤  Manager    │  │  (Background Task)  │  │
│  └──────┬──────┘  └──────┬──────┘  └──────────┬──────────┘  │
│         │                │                     │             │
│         ▼                ▼                     ▼             │
│  ┌─────────────────────────────────────────────────────┐    │
│  │              Application Core                        │    │
│  │  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐  │    │
│  │  │  Embedded   │  │  System     │  │   Windows   │  │    │
│  │  │   Server    │  │   Tray      │  │   Service   │  │    │
│  │  │ (lw-server) │  │             │  │   Manager   │  │    │
│  │  └──────┬──────┘  └──────┬──────┘  └──────┬──────┘  │    │
│  └─────────┼────────────────┼─────────────────┼──────────┘    │
│            │                │                 │               │
│            ▼                ▼                 ▼               │
│  ┌─────────────────────────────────────────────────────┐    │
│  │              lw-engine (External Processes)         │    │
│  │  llama.cpp-omni  │  stable-diffusion.cpp  │  whisper.cpp  │
│  └─────────────────────────────────────────────────────┘    │
└─────────────────────────────────────────────────────────────┘
```

## Project Structure

```
rust/crates/lw-native/
├── Cargo.toml
├── src/
│   ├── lib.rs          # Main library entry point
│   ├── main.rs         # Binary entry point
│   ├── settings.rs     # Settings management (persistent, validated)
│   ├── app.rs          # Application core (egui app, server lifecycle)
│   ├── ui.rs           # Native UI (egui, identical to WebUI)
│   ├── health.rs       # Health monitoring & resource tracking
│   ├── windows_service.rs  # Windows service integration
│   ├── system_tray.rs  # System tray integration
│   └── updater.rs      # Auto-update functionality
├── assets/
│   ├── icon.png        # Main application icon (64x64)
│   └── tray_icon.png   # System tray icon (16x16)
```

## Key Components

### 1. Settings System (`settings.rs`)

Comprehensive settings with categories:
- **General** - Auto-start, minimize to tray, splash screen, updates, telemetry
- **Models** - Model directories, auto-discover, checksums, download limits
- **Server** - Port, bind address, CORS, API token, timeouts, rate limits
- **UI** - Theme (light/dark/system), accent color, font scale, compact mode, animations
- **Performance** - Max engines, RAM limits, CPU threads, GPU settings, quantization, caching
- **Advanced** - Log levels, engine binary overrides, health check interval, auto-restart

Features:
- Persistent storage in `%APPDATA%\Lenswright\`
- Secrets stored separately with encryption (DPAPI on Windows)
- Validation with descriptive error messages
- Reset to defaults

### 2. Native UI (`ui.rs`)

Functionally identical to WebUI with tabs:
- **Home** - Dashboard with quick actions and capability cards
- **Chat** - OpenAI-compatible chat interface with model selection, parameters
- **Images** - Stable Diffusion generation with prompt, negative prompt, parameters
- **Audio** - Whisper transcription API endpoints
- **Models** - Model management (list, download, delete)
- **Jobs** - Job queue with status, cancellation
- **Outputs** - Generated outputs browser
- **Settings** - Full settings UI with collapsible sections
- **Diagnostics** - Health status, resource usage, system info

Design system matching WebUI:
- Together AI inspired tokens (colors, typography, spacing)
- Dark/light/system theme support
- Responsive layout with sidebar navigation
- Toasts for notifications
- Consistent spacing, rounding, elevation

### 3. Health Monitoring (`health.rs`)

Continuous background monitoring:
- HTTP server reachability + latency
- Memory usage (process + system)
- CPU usage (process)
- Disk usage (data directory)
- Active engine processes
- Uptime tracking

Auto-restart logic:
- Configurable health check interval (default 30s)
- Rate-limited restarts (default 3/hour)
- Graceful shutdown on critical health
- Callback for restart trigger

Resource monitoring:
- Real-time memory, CPU, disk, network
- GPU info placeholder (NVML/ADL/DXGI)
- History for charts (300 samples)

### 4. Windows Service (`windows_service.rs`)

Full service integration:
- Install/uninstall via `sc.exe`
- Auto-start configuration
- Failure recovery actions (restart with delay)
- Service control handler (stop, shutdown, interrogate)
- Status reporting (running, stopped, pending)

Auto-start for current user:
- Registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
- Minimized launch option

### 5. System Tray (`system_tray.rs`)

System tray integration:
- Icon with tooltip
- Context menu (Open, Restart Server, Quit)
- Notifications (Windows toast)
- State indicators (Normal, Busy, Error, Offline)

### 6. Auto-Update (`updater.rs`)

Update management:
- Channel support (stable, beta, nightly)
- GitHub releases API integration
- SHA256 verification
- Silent installer launch
- Periodic background checks (6 hours)

## Build Requirements

### Windows (GNU Toolchain)
```bash
# Install mingw-w64 (provides dlltool)
# Option 1: Chocolatey
choco install mingw

# Option 2: Scoop
scoop install mingw

# Option 3: Manual - download from https://www.mingw-w64.org/
```

### Windows (MSVC Toolchain) - Recommended
```bash
# Install Visual Studio Build Tools
# https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022

# Add MSVC target
rustup target add x86_64-pc-windows-msvc

# Build with MSVC
cargo build --release --target x86_64-pc-windows-msvc
```

### Common Dependencies
```bash
# Rust toolchain
rustup update stable

# Required for native dialogs, notifications
# (handled by cargo automatically)
```

## Build Commands

```bash
# Navigate to workspace
cd D:/AI/LensWright/LenswrightPC/rust

# Check compilation
cargo check -p lw-native

# Build release (GNU toolchain - requires mingw-w64)
cargo build --release -p lw-native

# Build release (MSVC toolchain - recommended)
cargo build --release -p lw-native --target x86_64-pc-windows-msvc

# Run
./target/release/lw-native.exe

# Run headless (server only)
./target/release/lw-native.exe --headless

# Run as service
./target/release/lw-native.exe --service

# Install service
./target/release/lw-native.exe --install-service

# Enable auto-start
./target/release/lw-native.exe --enable-autostart
```

## Configuration

### Command Line Options
```
--service              Run as Windows service
--minimized            Start minimized to system tray
--models <PATH>        Models directory (default: models)
--data-dir <PATH>      Data directory (default: %APPDATA%\Lenswright)
--port <PORT>          HTTP server port (default: 8101)
--bind <ADDR>          Bind address (default: 127.0.0.1)
--max-engines <N>      Max concurrent engines (default: 1)
--timeout <SEC>        Request timeout (default: 300)
--log-level <LEVEL>    Log level: trace/debug/info/warn/error (default: info)
--sd-cli <PATH>        Path to stable-diffusion.cpp binary
--les-cli <PATH>       Path to llama.cpp-omni binary
--whisper-cli <PATH>   Path to whisper.cpp binary
--ffmpeg <PATH>        Path to ffmpeg binary
--ffprobe <PATH>       Path to ffprobe binary
--headless             Run headless (no UI)
--install-service      Install Windows service
--uninstall-service    Uninstall Windows service
--enable-autostart     Enable auto-start at login
--disable-autostart    Disable auto-start at login
```

### Settings File Location
```
%APPDATA%\Lenswright\native_config.json
%APPDATA%\Lenswright\settings.json
%APPDATA%\Lenswright\secrets.json (encrypted)
```

### Data Directory
```
%APPDATA%\Lenswright\models\
%APPDATA%\Lenswright\outputs\
%APPDATA%\Lenswright\jobs.jsonl
%APPDATA%\Lenswright\custom_models.json
%APPDATA%\Lenswright\benchmarks.jsonl
```

## Deployment for 24/7 Operation

### 1. Install as Windows Service
```cmd
# Install
lw-native.exe --install-service

# Configure auto-start
sc config Lenswright start= auto

# Set failure recovery
sc failure Lenswright reset= 3600 actions= restart/30/restart/30/restart/30

# Start service
sc start Lenswright
```

### 2. Configure Auto-Start (Alternative)
```cmd
lw-native.exe --enable-autostart
```

### 3. Health Monitoring
The service includes built-in health monitoring:
- Checks server every 30 seconds
- Auto-restarts on critical failures (max 3/hour)
- Logs health status to Windows Event Log

### 4. Resource Limits
Configure via settings or command line:
- `--max-engines 1` - Limit concurrent model inference
- Settings: Performance → Max RAM, CPU threads, GPU memory fraction
- Low power mode for battery operation

### 5. Logging
Logs written to:
- `%APPDATA%\Lenswright\logs\lenswright-YYYYMMDD-HHMMSS.log`
- Windows Event Log (when running as service)

## API Compatibility

The embedded server provides full OpenAI-compatible API:
- `GET /v1/models` - List models
- `POST /v1/chat/completions` - Chat completions
- `POST /v1/images/generations` - Image generation
- `POST /v1/audio/transcriptions` - Audio transcription
- `POST /v1/audio/translations` - Audio translation
- `GET /healthz` - Health check
- WebSocket `/v1/realtime` - Real-time updates

## Testing

```bash
# Unit tests
cargo test -p lw-native

# Integration test (requires server binaries)
cargo test -p lw-native -- --ignored

# Test specific module
cargo test -p lw-native settings
cargo test -p lw-native health
```

## Troubleshooting

### Build Failures

**"dlltool.exe not found"**
- Install mingw-w64: `choco install mingw` or `scoop install mingw`
- Or use MSVC toolchain: `rustup target add x86_64-pc-windows-msvc`

**"can't find crate for `core`"**
- MSVC target not installed: `rustup target add x86_64-pc-windows-msvc`
- Visual Studio Build Tools required

### Runtime Issues

**Server won't start**
- Check port availability: `netstat -an | findstr :8101`
- Verify model binaries exist: `--sd-cli`, `--les-cli`, `--whisper-cli`
- Check logs in `%APPDATA%\Lenswright\logs\`

**High memory usage**
- Reduce `--max-engines`
- Enable quantization in settings
- Set max RAM limit in Performance settings

**Service won't start**
- Check Windows Event Viewer → Application
- Verify service account has permissions
- Check `sc query Lenswright` status

## Future Enhancements

1. **GPU Monitoring** - NVML (NVIDIA), ADL (AMD), DXGI (Intel)
2. **Model Quantization UI** - Dynamic quantization selection
3. **Distributed Inference** - Multi-node support
4. **Plugin System** - Custom engine backends
5. **Telemetry Dashboard** - Grafana/Prometheus integration
6. **Mobile Companion** - Remote monitoring app

## License

MIT License - See LICENSE file for details.

---

## Summary

This implementation provides a production-ready native Rust application for Lenswright with:

✅ **Embedded server** - Zero-overhead in-process API
✅ **Native UI** - egui-based, identical to WebUI
✅ **Windows Service** - 24/7 operation with auto-recovery
✅ **Settings Management** - Comprehensive, persistent, validated
✅ **Health Monitoring** - Continuous checks with auto-restart
✅ **System Tray** - Minimize to tray with notifications
✅ **Auto-Update** - Channel-based updates with verification
✅ **Resource Optimization** - Configurable limits for 24/7 operation

To build on your machine:
1. Install mingw-w64 or Visual Studio Build Tools
2. Run `cargo build --release -p lw-native`
3. Deploy `target/release/lw-native.exe` with engine binaries
4. Install as service: `lw-native.exe --install-service`
5. Start service: `sc start Lenswright`

The application will run 24/7 with minimal resource usage, automatic health monitoring, and full OpenAI-compatible API access.