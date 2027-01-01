# Lenswright PC

Local-first AI workbench for the PC (Windows, macOS, Linux). One
OpenAI-compatible server, one model catalogue, one WebUI - everything runs on
your own hardware. Version **0.9.8**.

**Repository:** `DracieVajko/lenswright-pc` · **Android app:**
[DracieVajko/lenswright-android](https://github.com/DracieVajko/lenswright-android).

- **3D models from a description**, built in Blender; the text comes from a program
  you already run (Unsloth, LM Studio, Ollama, llama.cpp, Colibri, Strata) or an
  online service
- **Image generation & editing** (stable-diffusion.cpp)
- **Audio transcription & translation** (whisper.cpp; Qwen3-ASR through
  llama.cpp), saved as TXT and SRT named after the recording
- **Recording** from the microphone and, on Windows, of what the computer plays,
  written down while it is recorded
- **Vision, OCR, upscaling, restoration, FFmpeg media tools** and a live
  transcription WebSocket
- **A short catalogue of models that work as they are**, plus an overview list
  shared with the Android app
- Runs as a normal app, a Windows service, a systemd unit or a launchd agent.
  A model is in memory only while it works

## Installation

### Ready to use

Download a file from
[GitHub Releases](https://github.com/DracieVajko/lenswright-pc/releases):

| System | File | How |
|---|---|---|
| Windows 10/11 | `Lenswright-0.9.8-windows-x64-setup.exe` | Run it. It installs for all users (asks for an administrator), adds Lenswright to the Start menu and to Settings > Apps, and can start it at sign-in or as a background service |
| Windows, without installing | `Lenswright-0.9.8-windows-x64-portable.zip` | Unpack it anywhere and start `lenswright.exe` |
| macOS (Apple silicon) | `Lenswright-0.9.8-macos-arm64.dmg` or `.zip` | Drag Lenswright to Applications |
| macOS (Intel) | `Lenswright-0.9.8-macos-x64.dmg` or `.zip` | The same; see the engines below |
| Linux x64 / arm64 | `Lenswright-0.9.8-linux-x64.tar.gz` / `-linux-arm64.tar.gz` | Unpack, run `./install-desktop.sh` once so that it appears among your applications, then start `lenswright`. `./uninstall-desktop.sh` takes it out again. Needs GTK 3, libayatana-appindicator3, libxdo and ALSA |

Every file has a `.sha256` file next to it. The files are not signed with a
paid certificate, so Windows SmartScreen and macOS warn at the first start: on
Windows choose *More info > Run anyway*, on macOS allow it in *System
Settings > Privacy & Security*.

**Updates:** Settings > Updates looks for a new version, checks its SHA-256 and
installs it. On a Mac, move Lenswright to Applications first.

**Engines and models are not included.** Lenswright offers them when a page
needs them: *Models > Engines* and *Models > Catalogue*. Everything in these two
lists is checked against a pinned SHA-256. Not every engine exists for every system:

| Engine | Windows x64 | Linux x64 | Linux arm64 | macOS Apple silicon | macOS Intel |
|---|---|---|---|---|---|
| llama.cpp (descriptions, reading text) | yes | yes | yes | yes | no |
| stable-diffusion.cpp (pictures) | yes | yes | no | yes | no |
| whisper.cpp (speech to text) | yes | yes | yes | no | no |
| FFmpeg (sound and video) | yes | yes | yes | no | no |

3D models need Blender and the small library Sand3D (*Models > Engines*), on every system
Blender runs on. Or choose Sculta there: a small program that needs no Blender (not for
Windows on arm64).

Where an engine is missing, a program you installed yourself can be used, for
example `lw-native --whisper-cli /path/to/whisper-cli`.

### From source

#### Windows

```powershell
git clone https://github.com/DracieVajko/lenswright-pc.git
cd lenswright-pc
.\build_lw_native.ps1          # builds lw-native.exe and the native app lenswright.exe
# optional: the full system installer (Program Files + all-users Start
# Menu + Settings > Apps entry), needs Inno Setup 6:
iscc /DAppVersion=0.9.8 windows\lenswright.iss
# or everything at once (setup.exe + portable zip in dist\out, as the release
# workflow builds them); needs Git Bash, Python 3 and Inno Setup 6:
#   & "C:\Program Files\Git\bin\bash.exe" scripts/release.sh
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
lw-native --models ./models --port 8101
```

The desktop app has the pages Overview, Generate, Edit, Upscale, Describe,
3D model, Transcribe, Voice, Convert, Outputs, Models, Tasks and Settings, in ten languages
(English by default), light and dark, with five accent colours. Closing its window leaves the
server running in the tray unless you switch that off in Settings. Details:
[`docs/DESKTOP.md`](docs/DESKTOP.md).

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
| `rust/crates/lw-native` | The headless server: command line, sign-in start, Windows service |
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
| llama.cpp (pictures, speech) | GGUF + mmproj | `Qwen3-VL-2B-Instruct-Q4_K_M.gguf` |
| stable-diffusion.cpp | GGUF | `stable-diffusion-v1-5-Q4_0.gguf` |
| whisper.cpp | GGML `.bin` | `ggml-base-q8_0.bin` |
| OCR / VLM (Transformers) | HF folder | `granite-docling-gguf/` |
| ONNX engines | `.onnx` + data | LCM / Real-ESRGAN |

Two GGUF files are not interchangeable: each runtime defines its own tensor
layout. The catalogue (`/v1/catalogue/models`) lists which runtime a model
belongs to.

## Models

`data/catalogue/ready.json` lists the models the built-in engines run as they
are, with exact files and checksums; the desktop app offers these. The larger
overview (`/v1/catalogue/models`) also describes models for Android and for
other programs. An entry there does not mean Lenswright can run it.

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

### Memory

Every engine is a separate process that loads its model, does one job and ends,
so an idle Lenswright uses little memory. One engine works at a time by default
(`--max-engines`). Overview entries are rated against this computer (`READY`,
`INSUFFICIENT_MEMORY`, `INSUFFICIENT_DISK`, `RUNTIME_MISSING`).

## Running all the time

- **At sign-in:** Settings > Start when I sign in, or `lw-native --enable-autostart`.
- **Windows service:** `lw-native --install-service` as an administrator. It
  starts with Windows, runs under the limited account *LocalService* and is
  started again after a failure.
- **Linux (systemd) and macOS (launchd):** see [`docs/DEPLOY.md`](docs/DEPLOY.md).

## Android

The Android app talks to this server over the same OpenAI-compatible API:

- USB: `adb reverse tcp:8101 tcp:8101` then use `http://127.0.0.1:8101`
  (helper: `tools/adb-connect.ps1`)
- LAN: Settings > Allow devices on my network (or `--bind 0.0.0.0`) and use
  `http://<pc-ip>:8101`. A password (API token) is required, sent as
  `Authorization: Bearer ...`

Details: [`docs/DEPLOY.md`](docs/DEPLOY.md#android-app--pc).

## API

OpenAI-shaped, on port `8101`:

| Endpoint | Purpose |
|---|---|
| `GET /v1/models` | installed models |
| `GET /v1/catalogue/models` | unified PC + Android catalogue with fit |
| `POST /v1/chat/completions` | passed on to the connected text model; pictures are described here |
| `GET /v1/connections` | programs with text models that run on this PC |
| `POST /v1/images/generations` | image generation |
| `POST /v1/images/*` | edits, inpaint, outpaint, upscale, restore, colorize |
| `POST /v1/audio/transcriptions` | speech to text |
| `POST /v1/audio/translations` | translate to English |
| `POST /v1/audio/speech` | text to speech (Voice tab): a voice of the system, or a downloaded voice model by its id |
| `GET /v1/audio/voices` | available TTS voices |
| `POST /v1/documents/extract` | text from txt/md/csv/docx/PDF |
| `POST /v1/3d/generate` | text → 3D model (Sand3D in Blender, or Sculta; GLB, STL, with Blender also BLEND) |
| `GET /v1/ffmpeg/presets` | media conversion presets |
| `GET/POST /v1/tasks` | scheduled tasks (interval/daily/hourly/manual) |
| `GET /v1/jobs` | job history |
| `GET /healthz` | health check |
| `GET /webui` | the full browser UI |

### Agents (MCP)

`lw` (next to `lenswright.exe`) is the entry point for agent harnesses:
`lw agent doctor`, `lw agent setup --profile recommended [--yes]`,
`lw agent providers list|set|test`, `lw agent integrate all [--write]` and
`lw agent mcp` (stdio; `--http` serves `http://127.0.0.1:8103/mcp` with a
Bearer token). Tell your agent *"set up Lenswright"* - see
[docs/agent-quickstart.md](docs/agent-quickstart.md) and
[skills/lenswright/SKILL.md](skills/lenswright/SKILL.md).

## Development

Rust:

```bash
cd rust
cargo test --workspace
cargo clippy --workspace --all-targets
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

`.github/workflows/release.yml` builds, starts and publishes the files for all
systems when a tag `pc-v<version>` is pushed; see `scripts/release.sh`.

CI runs formatting, clippy, tests and a release build on **Windows, macOS and
Linux**, plus `cargo audit` (`.github/workflows/rust.yml`); the Python suite and
the WebUI browser tests run in `.github/workflows/python.yml` and
`.github/workflows/ui-tests.yml`. Testing strategy:
[`README-TESTING.md`](README-TESTING.md).

Architecture notes: [`rust/README.md`](rust/README.md),
[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md), [`docs/DEPLOY.md`](docs/DEPLOY.md).

## Security

- Binds `127.0.0.1` by default; LAN access is a setting (or `--bind 0.0.0.0`).
- When listening on the LAN, `/v1/*` requires `Authorization: Bearer <token>`
  (set `LENSWRIGHT_API_TOKEN`, or save an API token in Settings and restart).
  Without a token the desktop app stays on this PC and says so in Settings; the
  headless server refuses to start. `/health` and `/webui` stay open.
- Every response carries CSP, `X-Frame-Options: DENY`, `X-Content-Type-Options:
  nosniff` and a Referrer-Policy; requests from other web sites and with a
  foreign `Host` name are rejected.
- Model download URLs are validated (no loopback/private/link-local targets,
  also after redirects)
  and the raw ffmpeg endpoint rejects file-reading flags.
- Never expose port 8101 directly to the internet; use a LAN firewall or a
  private overlay network.
- Scanned with gitleaks, semgrep, trivy, cargo-audit and OSV-Scanner; the last
  review is in [`docs/security/2026-12-26-security-review.md`](docs/security/2026-12-26-security-review.md).

## Licence

MIT. Model weights and third-party runtimes keep their own licences - see each
catalogue record.

## Showcase

![The WebUI with example data](docs/showcase/showcase-pc.png)

![A walk through the pages of the WebUI](docs/showcase/showcase-pc.gif)

The pictures show the WebUI with invented example data. It has the same menu, look
and colours as the desktop app, in English and Slovak.

Every UI surface (WebUI, native desktop app, CLI/API) and the example outputs
are documented in [docs/UI.md](docs/UI.md).
