# Lenswright PC Rust workspace

The Rust core of Lenswright PC: the HTTP server, the native application and
the inference engine layer. See `docs/RUST-ENGINE-PLAN.md` for the original
plan and `docs/DEPLOY.md` for deployment.

## Crates

| Crate | What it does |
|---|---|
| `lw-server` | Axum server: OpenAI-shaped API + the WebUI. Also owns the unified model catalogue, the lazy model manager, the scheduler and the job registry. |
| `lw-native` | The headless server binary: config, settings, lazy-loading integration, headless server mode, Windows service and cross-platform login autostart (Windows Run key, macOS LaunchAgent, Linux XDG). |
| `lw-gui` | The native desktop app (`lenswright`): egui UI for Windows, macOS and Linux, laid out and styled like the WebUI (light default + dark toggle, hero panel, stat cards, console panel, recent outputs). Tabs: Overview, Generate, Transcribe, Upscale, Caption, Edit & Inpaint, 3D model, Outputs, Models (catalogue download buttons + filters + Hugging Face search), Settings, Tasks. Embeds `lw-server` on loopback - no WebView, no browser. |
| `lw-engine` | Model discovery (GGUF/ONNX/safetensors/NCNN/...), LES model + mmproj pairing (chat projector preferred over the OCR 4x one), command builders for `sd-cli`, `llama-mtmd-cli` and whisper.cpp, a PATH-resolving process runner with timeout and kill-on-drop, FFmpeg presets/builders, and output parsing (assistant-only text, think-block removal, decode tok/s). |
| `lw-gguf` | Bounded GGUF header/metadata/tensor-directory reader. It never reads tensor data, so it is safe on multi-gigabyte files. Used for quant, architecture, context length and parameter count, and dequantizes F32/F16/Q4_0/Q4_1/Q5_0/Q5_1/Q8_0 rows (K-quants are parsed, not decoded yet). |
| `lw-mmap` | Read-only model mapping with standard (populated) or low-memory (demand-paged) strategies and ranged prefetch/release advice. `lw-moe` uses it behind the optional `mmap` feature (`MappedReader`). |
| `lw-moe` | The lossless disk-streamed MoE expert cache (same crate as the Android repo's `rust/crates/lw-moe`; keep the two copies in sync manually until a shared workspace exists). |
| `lw-cli` | `lw serve`, `lw models` and `lw inspect <file.gguf>`. |

The old `lw-desktop` WebView shell was removed; `lw-gui` (`lenswright`) is the
single desktop implementation on all platforms.

## Low-RAM design

- One heavy engine process at a time (`--max-engines 1`, a semaphore), so two
  requests never load two checkpoints.
- **Lazy model loading** (`lw-server::lazy_loader`): at most one model is
  registered as loaded, and it is unloaded after an idle timeout (default
  **15 minutes**, configurable with `--lazy-load-timeout` or
  `settings.json → performance.lazy_load_*`), or immediately under memory
  pressure.
- Models are streamed from disk with `lw-mmap` where possible instead of being
  read into RAM.
- The release profile is size-optimized (`opt-level = "z"`, fat LTO, stripped,
  `panic = "abort"`); `lw-native.exe` is ~4 MB.

## What works today

- `lw-server` serves `pc/webui_unified.html` and the OpenAI-shaped API:
  - health, models (`/v1/models`, `find`, `catalog`, `transports`, `custom`,
    `add`, `import`, `install`, `cancel`, `status`, `progress`, `verify`,
    `delete`, `uninstall`, `warm`, `preflight`, `resident`, `release`);
  - image generation and edits, inpaint, outpaint, harmonize, restore,
    upscale, colorize, face-restore (honest 503), restore-upscale, caption,
    OCR, and a bounded image/upscale batch runner;
  - 3D models from text (`/v1/3d/*`), connections to other programs' text
    models (`/v1/connections`, `/v1/chat/completions`), context estimate and the MoE cache plan;
  - audio voices, speech, transcriptions, translations and the realtime
    transcription WebSocket (`/v1/realtime`);
  - FFmpeg presets, convert/trim/compress/info/run, extract-audio and video
    scale; documents (txt/md/csv/docx/text-layer PDF) and tasks;
  - live transcription sessions (`/v1/live/sessions...`), outputs, jobs,
    settings/secrets (redacted), catalogue/studios/doctor/diagnostics,
    runtimes, runtime packages and benchmarks.
  - The **scheduler** runs due tasks every 30 s (interval / daily / hourly /
    manual schedules, persisted in `tasks.json`).
- `/v1/update/check` and `/v1/update/apply` are real: they fast-forward the git
  checkout, stash and restore local changes, refuse to overwrite unpushed
  commits and report a non-git copy honestly. `/v1/settings` includes a
  hardware summary (accelerator, Vulkan loader, CPU threads).

The engines stay as child processes (`sd-cli`, `llama-mtmd-cli`, whisper.cpp,
FFmpeg) - the same isolation rule as on Android. Tensor kernels are not ported
yet; `lw-gguf` is the first native piece of that work.

## Unified model catalogue

`data/catalogue/` (PC snapshot + Android snapshot + additions overlay +
aliases) is embedded into `lw-server` at build time and served as one list:

- `/v1/catalogue/models` - 70 models with id, size, RAM/VRAM targets, licence,
  download URL, platform (`pc`/`android`/both) and a live compatibility verdict
  (`READY` / `INSUFFICIENT_MEMORY` / `INSUFFICIENT_DISK` / `RUNTIME_MISSING`).
- `/v1/catalogue/categories` - categories derived from the same data.
- `/v1/catalogue/resolve/{local_id}` and aliases link installed folders (e.g.
  `DreamShaper_8`) to their curated base record without claiming equality.

Update the JSON snapshots in `data/catalogue/` and rebuild - no Rust changes
are needed to add a model.

## Build and test

```bash
cd rust
cargo test -p lw-moe -p lw-gguf -p lw-mmap -p lw-engine -p lw-server -p lw-native
cargo build --release -p lw-native -p lw-gui
cargo fmt --all -- --check
cargo clippy -p lw-server -p lw-native -p lw-gui
```

Windows: build from a Visual Studio Developer Prompt (or run
`build_lw_native.ps1` in the repository root, which builds both `lw-native.exe`
and `lenswright.exe`), which provides `link.exe`. Linux needs X11/Wayland/GL
headers for `lw-gui` (`libxkbcommon-dev libx11-dev libxcursor-dev libxi-dev
libxrandr-dev libgl1-mesa-dev libegl1-mesa-dev libwayland-dev`). CI tests and
builds the release binaries on Windows, macOS and Linux.

## Run

```bash
# Native desktop app (Windows: lenswright.exe, macOS/Linux: lenswright)
./target/release/lenswright --models /path/to/models

# Server (headless) with a fixed port
./target/release/lw-native --headless --models /path/to/models --port 8101

# LAN access for the Android app
./target/release/lw-native --headless --bind 0.0.0.0 --port 8101

# 24/7 as a Windows service
./target/release/lw-native.exe --install-service
sc start Lenswright

# Autostart at login instead (Windows Run key / macOS LaunchAgent / Linux XDG)
# In the desktop app and WebUI this is Settings -> Startup (starts --minimized).
./target/release/lw-native.exe --enable-autostart
./target/release/lw-native.exe --disable-autostart

# List models / inspect a GGUF with the CLI
./target/release/lw models --models /path/to/models
./target/release/lw inspect /path/to/model.gguf
```

Environment variables: `LW_SD_CLI`, `LW_LES_CLI`, `LW_WHISPER_CLI`,
`LW_FFMPEG`, `LW_FFPROBE`, `LW_DATA_DIR`, `LW_TASKS_FILE`, `LW_MAX_ENGINES`,
`LW_MAX_UPLOAD_BYTES` (multipart cap, default 4 GiB; bodies are spooled to disk).

Then:

```bash
curl localhost:8101/healthz
curl localhost:8101/v1/models
curl localhost:8101/v1/catalogue/models
curl 'localhost:8101/v1/models/find?q=dreamshaper&limit=3'
curl -X POST localhost:8101/v1/models/add \
  -H 'Content-Type: application/json' \
  -d '{"repo_id":"Lykon/dreamshaper-8"}'
curl localhost:8101/v1/connections
curl -X POST localhost:8101/v1/3d/generate -H 'Content-Type: application/json' \
  -d '{"prompt":"A small stool with three legs.","largest_mm":400}'
curl -X POST localhost:8101/v1/images/generations -H 'Content-Type: application/json' \
  -d '{"prompt":"a red cube","size":"512x512"}'
```

`/v1/models/add` accepts a direct `url` or a `repo_id`. For a repo it resolves
one single-file GGUF/safetensors artifact; sharded or multi-file repos are
refused with a reason instead of downloading one unusable shard.

## Verified

- `cargo test` across the workspace: **140 tests, 0 failures** (lw-moe 29,
  lw-gguf 6, lw-mmap 3, lw-engine 6, lw-server 93, lw-native 3).
- `lw-native.exe --headless` starts the server, the lazy idle monitor and the
  scheduler; `/healthz`, `/v1/models`, `/v1/settings` and
  `/v1/catalogue/models` (70 models, 13 categories) answer live.
- A scheduled task created through the API ran end to end
  (`check_folder` → `save_output` copied a file).
- Server tests exercise image, LES and FFmpeg routes against fake engine
  scripts: argument passing, base64 output, multipart parsing and log parsing.
- Real FFmpeg 6.1 through the Rust server converted a WAV tone to MP3 128;
  `ffprobe` confirmed it and the output store listed it.
- HuggingFace search and a tiny single-file repo add/download/uninstall were
  run end to end.
- `/v1/realtime` completed session.update, append, commit and finish; with no
  whisper CLI it sent `transcription.failed` rather than pretending to work.

## Not done yet

- Native llama.cpp / diffusion / whisper bindings (the server shells out to
  engine binaries; no engine libraries are linked).
- Full multi-file HuggingFace snapshot downloads: the Rust add path installs a
  single GGUF/safetensors artifact or a direct URL; a GGUF + mmproj pair is two
  files and needs manual placement (catalogue entries like whisper/OCR still
  point at Transformers repos, not runtime-ready GGML/GGUF files).
- The Python legacy server (`pc/`) and Android are separate stacks; request
  shapes and the model catalogue are shared by hand and kept in sync manually.
- Android builds from its own repository/crates (the PC workspace does not
  share crates with it yet).
- Login autostart on macOS/Linux is implemented (LaunchAgent / XDG desktop
  entry) and covered by CI builds and unit tests for entry formatting, but was
  only executed end-to-end on Windows in this environment.
