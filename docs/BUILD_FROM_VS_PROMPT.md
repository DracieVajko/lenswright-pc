# Building Lenswright PC Native from Visual Studio Developer Command Prompt

## Prerequisites

1. **Visual Studio 2022** with "Desktop development with C++" workload installed
   - This includes MSVC compiler, Windows SDK, and `lld-link`
2. **Rust toolchain** (stable) with MSVC target
   ```bash
   rustup target add x86_64-pc-windows-msvc
   ```

## Building from Visual Studio Developer Command Prompt

**IMPORTANT**: You must run these commands from the **"x64 Native Tools Command Prompt for VS 2022"** (or "Developer Command Prompt for VS 2022" with `vcvarsall.bat x64`), NOT from a regular cmd/powershell/bash.

### Step 1: Open the correct prompt
- Press `Win` key
- Type "x64 Native Tools Command Prompt for VS 2022"
- Run as Administrator (recommended)

### Step 2: Navigate to the project
```cmd
cd D:\AI\LensWright\LenswrightPC
```

### Step 3: Build with MSVC toolchain
```cmd
# Build the native application (optimized for size, minimal RAM)
cargo build --release -p lw-native --target x86_64-pc-windows-msvc

# Build the server library
cargo build --release -p lw-server --target x86_64-pc-windows-msvc

# Build all workspace packages
cargo build --release --target x86_64-pc-windows-msvc
```

### Step 4: Verify the build
```cmd
# Check the binary
dir rust\target\x86_64-pc-windows-msvc\release\lw-native.exe

# Run headless server test
rust\target\x86_64-pc-windows-msvc\release\lw-native.exe --headless
```

## What the Build Produces

| Binary | Location | Purpose |
|--------|----------|---------|
| `lw-native.exe` | `rust/target/x86_64-pc-windows-msvc/release/` | Main native application (headless server + future UI) |
| `lw-server` | Library | Embedded HTTP server with lazy model loading |

## Configuration

The application uses persistent settings stored in:
```
%APPDATA%\Lenswright\
├── native_config.json    # NativeConfig (port, paths, etc.)
├── settings.json         # Full Settings (lazy load, performance, etc.)
└── secrets.json          # Encrypted API keys (DPAPI)
```

### Lazy Model Loading (Default: Enabled)
- **Idle timeout**: 15 minutes (900 seconds) - configurable in settings
- **Check interval**: 60 seconds
- **Memory pressure threshold**: 8 GB
- **Auto-unload on pressure**: Enabled

Settings are in `settings.json` under `performance`:
```json
{
  "lazy_load_enabled": true,
  "lazy_load_idle_timeout_secs": 900,
  "lazy_load_check_interval_secs": 60,
  "lazy_load_unload_on_pressure": true,
  "lazy_load_pressure_threshold_mb": 8192
}
```

## Running as Windows Service (24/7 Operation)

```cmd
# Install as Windows service
lw-native.exe --install-service

# Start service
sc start Lenswright

# Enable auto-start at boot
sc config Lenswright start= auto

# Check status
sc query Lenswright

# View logs
type %APPDATA%\Lenswright\logs\lenswright-*.log
```

## Running Headless (Server Only)

```cmd
# Run headless server (no UI, minimal RAM)
lw-native.exe --headless

# Custom port
lw-native.exe --headless --port 8102

# Custom models directory
lw-native.exe --headless --models D:\Models

# Disable lazy loading (keep models loaded)
lw-native.exe --headless --no-lazy-load
```

## Engine Binaries

Place engine binaries in the models directory or specify paths:
```
models/
├── sd-cli.exe           # stable-diffusion.cpp
├── les-cli.exe          # llama.cpp-omni
├── whisper-cli.exe      # whisper.cpp
├── ffmpeg.exe
└── ffprobe.exe
```

Or specify via CLI:
```cmd
lw-native.exe --headless --sd-cli models\sd-cli.exe --les-cli models\les-cli.exe
```

## API Access

Once running, the OpenAI-compatible API is available at:
```
http://localhost:8101/
```

Endpoints:
- `GET /v1/models` - List available models
- `POST /v1/chat/completions` - Chat completions
- `POST /v1/images/generations` - Image generation
- `POST /v1/audio/transcriptions` - Audio transcription
- `GET /healthz` - Health check

## Troubleshooting

### "dlltool.exe not found"
- Install mingw-w64: `choco install mingw` (run as Admin)
- Or use MSVC toolchain from VS Developer Prompt

### "lld-link not found"
- Ensure Visual Studio Build Tools are installed
- Run from "x64 Native Tools Command Prompt for VS 2022"

### "MSVC target not installed"
```bash
rustup target add x86_64-pc-windows-msvc
```

### High memory usage
- Enable lazy loading (default)
- Reduce `max_engines` to 1
- Set `max_ram_gb` in settings
- Enable `quantize_models` and `cpu_offload`

## Architecture Summary

```
┌─────────────────────────────────────────────────────────────┐
│                    Lenswright Native                        │
├─────────────────────────────────────────────────────────────┤
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────────────┐  │
│  │  Settings   │  │   Health    │  │  Lazy Model Loader  │  │
│  │  Manager    │  │  Monitor    │  │  (15-min idle TTL)  │  │
│  └──────┬──────┘  └──────┬──────┘  └──────────┬──────────┘  │
│         │                │                     │             │
│         ▼                ▼                     ▼             │
│  ┌─────────────────────────────────────────────────────┐    │
│  │              Embedded lw-server                      │    │
│  │  ┌─────────┐ ┌─────────┐ ┌─────────┐ ┌─────────┐    │    │
│  │  │ /chat   │ │/images  │ │ /audio  │ │ /models │    │    │
│  │  └─────────┘ └─────────┘ └─────────┘ └─────────┘    │    │
│  └─────────────────────┬────────────────────────────────┘    │
│                        │                                     │
│                        ▼                                     │
│  ┌─────────────────────────────────────────────────────┐    │
│  │            lw-engine (External Processes)            │    │
│  │  llama.cpp-omni  │  stable-diffusion.cpp  │whisper. │    │
│  └─────────────────────────────────────────────────────┘    │
└─────────────────────────────────────────────────────────────┘
```

## Files Created

```
D:\AI\LensWright\LenswrightPC\
├── rust\
│   ├── crates\lw-native\          # Native app crate
│   │   ├── src\
│   │   │   ├── lib.rs             # Core: config, server, lazy loading
│   │   │   ├── main.rs            # CLI entry point
│   │   │   ├── settings.rs        # Settings management
│   │   │   └── lazy_loader.rs     # Model lazy loading
│   │   └── Cargo.toml             # MSVC-optimized
│   ├── crates\lw-server\          # Embedded server
│   │   └── src\lazy_loader.rs     # Server-side lazy loading
│   └── .cargo\config.toml         # MSVC linker flags
├── build_lw_native.ps1            # PowerShell build script
├── build_lw_native.bat            # Batch build script
├── LENSWRIGHT_NATIVE_IMPLEMENTATION.md
└── BUILD_FROM_VS_PROMPT.md        # This file
```

## Next Steps

1. **Run from VS Developer Prompt** (as described above)
2. **Test the server**: `lw-native.exe --headless`
3. **Install as service**: `lw-native.exe --install-service && sc start Lenswright`
4. **Configure settings** via `%APPDATA%\Lenswright\settings.json`
5. **Add engine binaries** to `models/` or configure paths