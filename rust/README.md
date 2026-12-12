# Lenswright PC Rust core

This is the Rust side of Lenswright PC, described in
`docs/RUST-ENGINE-PLAN.md`. It is the inference and API core, not a rewrite of
the Python agent/tool layer yet.

## What works today

- `lw-engine`: model discovery (GGUF/ONNX/safetensors/NCNN/...), LES model +
  mmproj pairing (chat projector preferred over the OCR 4x one), command
  builders for `sd-cli`, `llama-mtmd-cli` and whisper.cpp, a PATH-resolving
  process runner with timeout and kill-on-drop, FFmpeg presets/builders, and
  output parsing (assistant-only text, think-block removal, decode tok/s).
- `lw-gguf`: a bounded GGUF header/metadata/tensor-directory reader. It never
  reads tensor data, so it is safe on multi-gigabyte files. Used for quant,
  architecture, context length and parameter count, and dequantizes
  F32/F16/Q4_0/Q4_1/Q5_0/Q5_1/Q8_0 rows (K-quants are parsed, not decoded yet).
- `lw-mmap`: read-only model mapping with standard (populated) or low-memory
  (demand-paged) strategies and ranged prefetch/release advice. `lw-moe` uses
  it behind the optional `mmap` feature (`MappedReader`).
- `lw-moe`: the lossless disk-streamed MoE expert cache (same crate as the
  Android repo's `rust/crates/lw-moe`; keep the two copies in sync manually
  until a shared workspace exists).
- `lw-server`: an Axum server that serves the existing
  `pc/webui_unified.html` and the OpenAI-shaped API:

  - health, models (`/v1/models`, `find`, `catalog`, `transports`, `custom`,
    `add`, `import`, `install`, `cancel`, `status`, `progress`, `verify`,
    `delete`, `uninstall`, `warm`, `preflight`, `resident`, `release`);
  - image generation and edits, inpaint, outpaint, harmonize, restore,
    upscale, colorize, face-restore (honest 503), restore-upscale, caption,
    OCR, and a bounded image/upscale batch runner;
  - LES generation, chat completions, context estimate and the MoE cache plan;
  - audio voices, speech, transcriptions, translations and the realtime
    transcription WebSocket (`/v1/realtime`);
  - FFmpeg presets, convert/trim/compress/info/run, extract-audio and video
    scale; documents (txt/md/csv/docx/text-layer PDF) and tasks;
  - live transcription sessions (`/v1/live/sessions...`), outputs, jobs,
    settings/secrets (redacted), catalogue/studios/doctor/diagnostics,
    runtimes, runtime packages and benchmarks.

- `lw-cli`: `lw serve`, `lw models` and `lw inspect <file.gguf>`.
- `lw-desktop`: the native desktop shell - one Rust process that starts `lw-server`
  on a free local port and shows the existing WebUI in the OS WebView
  (WebView2 / WebKitGTK / WKWebView). See `docs/DESKTOP.md`.
- `/v1/update/check` and `/v1/update/apply` are real: they fast-forward the git
  checkout, stash and restore local changes, refuse to overwrite unpushed
  commits and report a non-git copy honestly. `/v1/settings` includes a
  hardware summary (accelerator, Vulkan loader, CPU threads).
- Heavy engine calls share one semaphore (`LW_MAX_ENGINES`, default 1), so
  concurrent requests queue instead of loading two checkpoints at once.
  Measured with a fake `sd-cli`: two concurrent image requests returned 200/200
  and ran 1099 ms then 1029 ms, the second starting 92 ms after the first.

The engines stay as child processes (`sd-cli`, `llama-mtmd-cli`, whisper.cpp,
FFmpeg), the same isolation rule as on Android. Tensor kernels are not ported
yet; `lw-gguf` is the first native piece of that work.

## Build and test

Linux (WSL Ubuntu) is the tested build:

```bash
cd rust
cargo test
cargo build --release
```

Windows: the default MSVC toolchain cannot link without MSVC Build Tools, but
the GNU toolchain plus MinGW works and the resulting `lw.exe` was run and
tested:

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal
cargo +stable-x86_64-pc-windows-gnu build --release --target x86_64-pc-windows-gnu -p lw-cli
```

macOS: `cargo check --all-targets --target aarch64-apple-darwin` (and
`x86_64-apple-darwin`) passes from WSL; it has not been run on a Mac. Memory and
disk reporting uses `sysinfo`, so it works on all three platforms.

## Run

```bash
# Linux/macOS (or WSL)
./target/release/lw serve --bind 127.0.0.1:8102 --models /path/to/models \
  --sd-cli /path/to/sd-cli --les-cli /path/to/llama-mtmd-cli

# list models, inspect a GGUF
./target/release/lw models --models /path/to/models
./target/release/lw inspect /path/to/model.gguf

# native desktop window (same WebUI, embedded server)
cargo run --release -p lw-desktop -- --models /path/to/models
```

Environment variables: `LW_SD_CLI`, `LW_LES_CLI`, `LW_WHISPER_CLI`,
`LW_FFMPEG`, `LW_FFPROBE`, `LW_DATA_DIR`, `LW_TASKS_FILE`, `LW_MAX_ENGINES`,
`LW_MAX_UPLOAD_BYTES` (multipart cap, default 4 GiB; bodies are spooled to disk).

Then:

```bash
curl localhost:8102/healthz
curl localhost:8102/v1/models
curl 'localhost:8102/v1/models/find?q=dreamshaper&limit=3'
curl -X POST localhost:8102/v1/models/add \
  -H 'Content-Type: application/json' \
  -d '{"repo_id":"Lykon/dreamshaper-8"}'
curl -X POST localhost:8102/v1/les/generate -H 'Content-Type: application/json' \
  -d '{"prompt":"Say hello.","max_tokens":64}'
curl -X POST localhost:8102/v1/images/generations -H 'Content-Type: application/json' \
  -d '{"prompt":"a red cube","size":"512x512"}'
```

`/v1/models/add` accepts a direct `url` or a `repo_id`. For a repo it resolves
one single-file GGUF/safetensors artifact; sharded or multi-file repos are
refused with a reason instead of downloading one unusable shard.

## Verified

- `cargo test -p lw-server`: 89 tests, 0 failures, including the git
  fast-forward test (a real temporary repository) and the AMD vendor-id test.
- `cargo test -p lw-gguf`: 6 tests, 0 failures.
- `cargo build -p lw-desktop` links on Windows (MinGW toolchain). A live
  `lw-desktop --serve-only` run answered `/healthz`, `/v1/settings` (hardware
  summary), `/v1/update/check` and served the WebUI with HTTP 200.
- Server tests exercise image, LES and FFmpeg routes against fake engine
  scripts: argument passing, base64 output, multipart parsing and log parsing.
- Real FFmpeg 6.1 through the Rust server converted a WAV tone to MP3 128;
  `ffprobe` confirmed it and the output store listed it.
- HuggingFace search and a tiny single-file repo add/download/uninstall were
  run end to end.
- `/v1/realtime` completed session.update, append, commit and finish; with no
  whisper CLI it sent `transcription.failed` rather than pretending to work.

## Not done yet

- Native llama.cpp / diffusion / whisper bindings (the server shells out).
- Full multi-file HuggingFace snapshot downloads (the Python app still owns
  those); the Rust add path handles single-file artifacts and direct URLs.
- The Python server/WebUI and agents are unchanged; they can call this sidecar
  but have not been switched over.
- Android has its own small Rust bridge (`lw-moe` + JNI); the PC crates are not
  shared with it yet.
- Windows binary needs MSVC Build Tools (or the GNU toolchain).
- A real LES run on this PC was skipped because another 16 GB `llama-server`
  was resident; the phone remains the first real LES target.
