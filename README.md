# Lenswright PC

Local-first AI workbench for the PC (Windows, macOS, Linux). One
OpenAI-compatible server, one model catalogue, one WebUI - everything runs on
your own hardware. Version **0.9.2**.

**Repository:** `DracieVajko/lenswright-pc` · **Android app:**
[DracieVajko/lenswright-android](https://github.com/DracieVajko/lenswright-android).

- **Chat & completions** with local GGUF models (llama.cpp)
- **Image generation & editing** (stable-diffusion.cpp)
- **Audio transcription & translation** (whisper.cpp)
- **Vision, OCR, upscaling, restoration, FFmpeg media tools** and a live
  transcription WebSocket
- **One unified model catalogue** shared with the Android app over the LAN API
- Runs as a normal app, a 24/7 Windows service, a systemd unit or a launchd
  agent - with lazy model loading to keep RAM low

## Installation

### Prebuilt (recommended)

Download the latest release from
[GitHub Releases](https://github.com/DracieVajko/lenswright-pc/releases):

| Platform | File | Notes |
|---|---|---|
| Windows | `Lenswright-0.9.2-windows-x64-setup.exe` | System installer: Program Files, all-users Start Menu (Windows search finds it), uninstall entry in Settings > Apps, optional login autostart + 24/7 background service; or `-portable.zip` without installing (first launch registers itself in search) |
| macOS | `Lenswright-0.9.2-macos-<arch>.dmg` (or `.zip`) | Open the `.dmg` and drag `Lenswright.app` onto Applications (or unzip and move it there); typing “Lenswright” in Spotlight then opens it |
| Linux | `Lenswright-0.9.2-linux-x64.tar.gz` | Extract, run `./install-desktop.sh` once (add `--system` with sudo for all users; registers it in the app launcher search), then launch `Lenswright/lenswright`; `./uninstall-desktop.sh` removes the registration |

All three: after the first launch the app registers itself in the OS
search/launcher (and keeps that entry pointing at the current exe), so
typing **Lenswright** opens the app window directly. Login autostart
(Settings → Startup) is the separate, minimized entry — see
`docs/DEPLOY.md`.

The Windows installer asks for admin rights because it installs for all users;
the portable zip needs none. The base app
ships **no inference engines or model weights**; nothing from the build
machine's local `.tools`, `models/`, or runtime packages is packaged. On
demand, the engine catalog detects the CPU/GPU/NPU and downloads only the
matching pinned engine package (`llama-cpp`, `whisper-cpp`, `sd-cpp`,
`ffmpeg`) from upstream releases with SHA-256 verification; model weights are
downloaded separately when selected. See `docs/RUNTIME-PACKAGES.md` and
`GET /v1/runtime-catalog`.

### From source

#### Windows

```powershell
git clone https://github.com/DracieVajko/lenswright-pc.git
cd lenswright-pc
.\build_lw_native.ps1          # builds lw-native.exe and the native app lenswright.exe
# optional: the full system installer (Program Files + all-users Start
# Menu + Settings > Apps entry), needs Inno Setup 6:
iscc /DAppVersion=0.9.2 windows\lenswright.iss   # -> dist\Lenswright-0.9.2-windows-x64-setup.exe
```

### Linux / macOS

```bash
git clone https://github.com/DracieVajko/lenswright-pc.git
cd lenswright-pc
cd rust && cargo build --release -p lw-native -p lw-gui && cd ..
```

Then run the **native desktop app** (one Rust binary `lenswright`, no WebView,
no browser):

```bash
./rust/target/release/lenswright --models ./models
```

Or run the server headless (WebUI at http://127.0.0.1:8101/webui, for the
Android app, other clients, or a browser):

```bash
lw-native --headless --models ./models --port 8101
```

The native app (`lw-gui` → `lenswright.exe` / `lenswright`) embeds the same
`lw-server` and provides the UI with egui in the same order as the WebUI and
the Android app: Overview, Generate, Transcribe, Upscale, Caption,
Edit & Inpaint, Tools, Voice, Outputs, Models, Settings, Tasks. It builds on
Windows, macOS and Linux (CI builds all three).

The desktop app also keeps a Start Menu shortcut, starts minimized when asked
(Settings -> Startup or `--minimized`), and closing the window minimizes it -
the server keeps running in the background.

> The native app requires no WebView (the old `lw-desktop` WebView shell was
> removed).

> The `pc/` folder is the legacy Python/FastAPI server kept for reference and
> Python-only tooling; its installers live under `pc/scripts/install-legacy.*`.
> The Rust server in `rust/` is the current product, and the root
> `install.ps1` / `install.sh` / `Start-Lenswright.bat` build and launch it.
> The installers also detect the GPU/NPU and download only the matching
> engine package (`scripts/install-runtime.ps1|sh`; `-DryRun` to preview,
> `-SkipRuntime` to build only).

Model weights are never stored in the checkout by default: set
`LENS_MODELS_DIR` (for example `D:\AI\Models`) and the Python server, the
Rust server and the GUI all read the same cache. Without it they use
`pc/models`, which stays git-ignored.

3D work is shared with Blender: the media server exposes `/v1/3d/generate`
(parametrics CAD) plus `/v1/blender/*` (live scene, code, import/export,
screenshot) through the MCP-for-Blender addon on `127.0.0.1:9876`. See
`docs/BLENDER-BRIDGE.md` and the `skills/3d-cad` skill. Android forwards these
routes to the PC server or answers an honest 503.

## What is in the box

| Path | Contents |
|---|---|
| `rust/` | Rust workspace: the server and the native app |
| `rust/crates/lw-server` | Axum HTTP server: OpenAI-shaped API + WebUI |
| `rust/crates/lw-native` | The headless server binary: config, settings, lazy loading, service install |
| `rust/crates/lw-gui` | The native desktop app (`lenswright`): egui UI for Windows, macOS and Linux, embeds `lw-server` |
| `rust/crates/lw-engine` | Model discovery, process runners for sd-cli / llama-mtmd-cli / whisper.cpp, FFmpeg builders |
| `rust/crates/lw-gguf`, `lw-mmap`, `lw-moe` | GGUF reader, memory-mapped loading, MoE expert cache |
| `rust/crates/lw-cli` | `lw serve`, `lw models`, `lw inspect` CLI |
| `data/catalogue/` | Unified PC + Android model catalogue (JSON/CSV/MD/YAML, additions, aliases) |
| `data/runtimes/` | Runtime manifests (llama.cpp, whisper, ffmpeg, LiteRT, ...) |
| `pc/` | Legacy Python server and its WebUI/tests |
| `docs/` | Architecture, research and deployment notes |
| `testdata/` | Small fixtures for the test suite |

Model weights are **not** included. They are downloaded on demand and are
ignored by Git.

Each runtime needs its **own** weights - there is no single shared file even
when the container format is the same:

| Runtime | Weight format | Example |
|---|---|---|
| llama.cpp (chat/VLM) | GGUF | `Qwen3-8B-Q4_K_M.gguf` |
| stable-diffusion.cpp | GGUF | `stable-diffusion-v1-5-Q4_0.gguf` |
| whisper.cpp | GGML `.bin` | `ggml-base-q8_0.bin` |
| OCR / VLM (Transformers) | HF folder | `granite-docling-gguf/` |
| ONNX engines | `.onnx` + data | LCM / Real-ESRGAN |

Two GGUF files are not interchangeable: each runtime defines its own tensor
layout. The catalogue (`/v1/catalogue/models`) lists which runtime a model
belongs to.

## Models

The catalogue is one merged list (`data/catalogue/` → `/v1/catalogue/models`)
covering PC and Android: 72 models with ids, sizes, RAM/VRAM targets, licences,
download links, per-platform fit and a live compatibility verdict for *this*
machine.

```bash
# see the whole catalogue with your device's fit
curl http://127.0.0.1:8101/v1/catalogue/models

# download a model by Hugging Face repo id (or a direct URL)
curl -X POST http://127.0.0.1:8101/v1/models/add \
  -H "content-type: application/json" \
  -d '{"repo_id": "owner/repo", "kind": "image"}'

# check progress
curl http://127.0.0.1:8101/v1/models/progress/<id>
```

A model is not "supported" just because it downloaded: the server reports
runtime execution separately and answers `503` with a reason when an engine or
runtime is missing.

### Running on almost anything

Every entry is rated against the current machine (RAM, free disk, runtime) and
reports `READY`, `INSUFFICIENT_MEMORY`, `INSUFFICIENT_DISK` or
`RUNTIME_MISSING`. The server works with CPU-only inference, and the model
loader unloads idle models after 15 minutes by default, so small machines can
run big models one at a time.

## 24/7 operation

```cmd
lw-native --install-service      :: Windows service, auto-start, restart on crash
sc start Lenswright
```

Login autostart (starting minimized) is in the app under **Settings → Startup** and in the WebUI Settings; it uses the Windows Run key, a macOS LaunchAgent or an XDG autostart entry. Linux (systemd) and macOS (launchd) service units are in [`docs/DEPLOY.md`](docs/DEPLOY.md).

Low-RAM defaults: one engine at a time (`--max-engines 1`), lazy loading
(`--lazy-load-timeout 900`, configurable in `settings.json`).

## Android

The Android app talks to this server over the same OpenAI-compatible API:

- USB: `adb reverse tcp:8101 tcp:8101` then use `http://127.0.0.1:8101`
  (helper: `tools/adb-connect.ps1`)
- LAN: run with `--bind 0.0.0.0` and use `http://<pc-ip>:8101`
- Optional API token: `server.api_token` in settings, sent as
  `Authorization: Bearer ...`

Details: [`docs/DEPLOY.md`](docs/DEPLOY.md#android-app--pc).

## API

OpenAI-shaped, on port `8101`:

| Endpoint | Purpose |
|---|---|
| `GET /v1/models` | installed models |
| `GET /v1/catalogue/models` | unified PC + Android catalogue with fit |
| `POST /v1/chat/completions` | chat (stream supported) |
| `POST /v1/images/generations` | image generation |
| `POST /v1/images/*` | edits, inpaint, outpaint, upscale, restore, colorize |
| `POST /v1/audio/transcriptions` | speech to text |
| `POST /v1/audio/translations` | translate to English |
| `POST /v1/audio/speech` | text to speech (Voice tab) |
| `GET /v1/audio/voices` | available TTS voices |
| `POST /v1/documents/extract` | text from txt/md/csv/docx/PDF |
| `POST /v1/3d/generate` | text → 3D model (build123d script, GLB/STL/STEP/OBJ) |
| `GET /v1/ffmpeg/presets` | media conversion presets |
| `GET/POST /v1/tasks` | scheduled tasks (interval/daily/hourly/manual) |
| `GET /v1/jobs` | job history |
| `GET /healthz` | health check |
| `GET /webui` | the full browser UI |

## Development

Rust:

```bash
cd rust
cargo test -p lw-moe -p lw-gguf -p lw-mmap -p lw-engine -p lw-server -p lw-native -p lw-cli -p lw-gui
cargo clippy -p lw-server -p lw-gui -p lw-cli -p lw-native
cargo fmt --all -- --check
```

Python server and WebUI:

```bash
cd pc
pip install -r requirements.txt -r requirements-test.txt
python -m pytest tests -q            # server + WebUI contract tests
python -m playwright install chromium
python -m pytest tests/web -m ui     # browser smoke + WCAG 2.2 AA (axe)
python -m pytest tests/web -m ui_visual   # screenshot regression (per-platform baselines)
```

Optional stacks (not in the base requirements):

```bash
pip install -r pc/requirements-cad.txt   # 3D/CAD: cad + build123d (OCP)
```

CI runs formatting, clippy, tests and a release build on **Windows, macOS and
Linux**, plus `cargo audit` (`.github/workflows/rust.yml`); the Python suite and
the WebUI browser tests run in `.github/workflows/python.yml` and
`.github/workflows/ui-tests.yml`. Testing strategy:
[`README-TESTING.md`](README-TESTING.md).

Architecture notes: [`rust/README.md`](rust/README.md),
[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/DEPLOY.md`](docs/DEPLOY.md).

## Security

- Binds `127.0.0.1` by default; LAN access is a setting (`listen_lan` in
  `native.json` or `--bind 0.0.0.0`).
- When listening on the LAN, `/v1/*` requires `Authorization: Bearer <token>`
  (set `LENSWRIGHT_API_TOKEN`, or save an API token in Settings and restart).
  Without a token the desktop app stays on this PC and says so in Settings; the
  headless server refuses to start. `/health` and `/webui` stay open.
- Every response carries CSP, `X-Frame-Options: DENY`, `X-Content-Type-Options:
  nosniff` and a Referrer-Policy; cross-origin writes are rejected.
- Model download URLs are validated (no loopback/private/link-local targets)
  and the raw ffmpeg endpoint rejects file-reading flags.
- Never expose port 8101 directly to the internet; use a LAN firewall or a
  private overlay network.
- Scanned with gitleaks, semgrep, trivy, cargo-audit and OSV-Scanner; the last
  audit is in [`docs/security/2026-12-17-security-audit.md`](docs/security/2026-12-17-security-audit.md).

## Licence

MIT. Model weights and third-party runtimes keep their own licences - see each
catalogue record.

## Showcase

![Lenswright PC showcase](docs/showcase/showcase-pc.png)

![Lenswright PC showcase animation](docs/showcase/showcase-pc.gif)

Every UI surface (WebUI, native desktop app, CLI/API) and the example outputs
are documented in [docs/UI.md](docs/UI.md).
