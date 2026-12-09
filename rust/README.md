# Lenswright PC Rust core

This is the Rust side of Lenswright PC, described in
`docs/RUST-ENGINE-PLAN.md`. It is the inference and API core, not a rewrite of
the Python WebUI or the agent/tool layer yet.

## What works today

- `lw-engine`: model discovery (GGUF/ONNX/safetensors/NCNN/...), LES model +
  mmproj pairing (chat projector preferred over the OCR 4x one), command
  builders for `sd-cli` and `llama-mtmd-cli`, process runner with timeout, and
  output parsing (assistant-only text, think-block removal, decode tok/s).
- `lw-engine` also carries the FFmpeg presets and command builders ported from
  `pc/unified/ffmpeg_tools.py`.
- `lw-server`: an Axum server with `GET /healthz`, `GET /v1/models`,
  `POST /v1/images/generations` and the image operations
  (`edits`, `inpaint`, `outpaint`, `harmonize`, `restore`, `upscale`, `colorize`)
  through stable-diffusion.cpp's `-i` / `--mask` / `--strength`,
  `POST /v1/les/generate` (llama.cpp-omni / LES), the FFmpeg family
  (`/v1/ffmpeg/presets`, `convert-video`, `convert-audio`, `convert-image`,
  `extract-audio`, `trim`, `compress`, `info`, `run`), the output store
  (`GET/DELETE /v1/outputs[/{rel}]`, `POST /v1/outputs/open`),
  `POST /v1/chat/completions` (OpenAI shape over LES, SSE single chunk when
  `stream` is true), `/v1/jobs[/{rid}[/cancel]]`, `/v1/settings` and
  `/v1/settings/secrets` (redacted, 0600 on Unix), and the audio family
  (`/v1/audio/voices`, `speech` via the device voice, `transcriptions` and
  `translations` via whisper.cpp when `LW_WHISPER_CLI` is set), and the
  catalogue/compatibility surface (`/v1/catalogue/models`, `categories`,
  `resolve/{local_id}`, `models/{id}/compatibility`, `/v1/device/profile`),
  and scheduled tasks (`/v1/tasks`, `/{id}`, `/{id}/run`) with interval/daily/
  hourly/manual schedules and folder/save/delete steps. `/` and `/webui`
  serve the existing `pc/webui_unified.html`, so no second UI is introduced.
  `/v1/studios`, `/v1/studios/recommend`, `/v1/doctor` and
  `/v1/diagnostics/preview` are read-only and keep "unknown" as unknown.
  `/v1/runtimes`, `/v1/runtimes/catalog` and `/v1/benchmarks` keep the same
  evidence rules: manifests are validated without loading engines, and
  benchmark records never self-declare validated. Custom models can be listed, added,
  installed (resumable curl download with progress), cancelled, inspected and removed
  (`/v1/models/custom`, `add`, `install`, `cancel`, `status/{id}`, `progress/{id}`, `delete`).
- `lw-cli`: `lw serve` and `lw models`.
- `lw-moe`: the lossless disk-streamed MoE expert cache (same crate as the
  Android repo's `rust/crates/lw-moe`; keep the two copies in sync manually
  until a shared workspace exists).

The engines stay as child processes (`sd-cli`, `llama-mtmd-cli`, FFmpeg), the
same isolation rule as on Android.

## Build and test

Rust is installed on the PC, but linking a Windows binary needs MSVC Build
Tools. In WSL (Ubuntu) it builds with gcc:

```bash
cd rust
cargo test
cargo build --release
```

## Run

```bash
# Linux/macOS (or WSL)
./target/release/lw serve --bind 127.0.0.1:8102 --models /path/to/models \
  --sd-cli /path/to/sd-cli --les-cli /path/to/llama-mtmd-cli

# list models
./target/release/lw models --models /path/to/models
```

Then:

```bash
curl localhost:8102/healthz
curl localhost:8102/v1/models
curl -X POST localhost:8102/v1/les/generate -H 'Content-Type: application/json' \
  -d '{"prompt":"Say hello.","max_tokens":64}'
curl -X POST localhost:8102/v1/images/generations -H 'Content-Type: application/json' \
  -d '{"prompt":"a red cube","size":"512x512"}'
```

`LW_SD_CLI` and `LW_LES_CLI` can replace the CLI flags.

## Verified

- `cargo test` in WSL: 89 tests, 0 failures (28 engine, 55 server, 6 lw-moe).
- The server tests include end-to-end runs of the image, LES and FFmpeg routes
  against fake engine scripts, so argument passing, base64 output, multipart
  parsing and log parsing are exercised.
- A real FFmpeg 6.1 run through the Rust server in WSL converted a 1 s WAV tone
  to MP3 128 (17,901 bytes); `ffprobe` confirmed the result and the output
  store listed it.

## Not done yet

- Native llama.cpp binding (the Rust server shells out for now).
- The Python server/WebUI and agents are unchanged; they can call this
  sidecar but have not been switched over.
- Windows binary needs MSVC Build Tools (or the GNU toolchain).
- A real LES run on this PC was skipped because another 16 GB `llama-server`
  was resident; the phone remains the first real LES target.
