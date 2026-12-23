# Lenswright PC — Architecture

Lenswright PC is a single local Rust service (`lw-server`) with three front ends
on top of it: the native desktop app (`lw-gui` → `lenswright`), the headless
server/service binary (`lw-native`), and the embedded WebUI served by the server
at `/webui`. The Android app talks to the same HTTP API from a phone.

## Runtime topology

```
lenswright (lw-gui, egui/glow)          lw-native (headless / Windows service)
        │  embeds in-process                    │  embeds in-process
        └──────────────► lw-server (Axum, 127.0.0.1:8101) ◄──────────────┘
                              │
        ┌─────────────────────┼─────────────────────────┐
        ▼                     ▼                         ▼
  /v1/* HTTP API       WebUI (pc/webui_unified.html)   /v1/realtime WS
        │
        ├─ lw-engine ──► child processes: sd-cli, llama-mtmd-cli, whisper-cli
        ├─ ffmpeg / ffprobe
        ├─ outputs store (data/outputs + .meta sidecars)
        └─ lazy model loader (one resident model, 15 min idle unload)
```

- **One binary, no WebView.** `lw-gui` links `lw-server` and runs it on a Tokio
  runtime in a background thread; the UI is native egui. `lw-native` links the
  same `lw-server` without any window (headless, service, autostart).
- **One engine process at a time.** `lw-server` serializes heavy inference with
  an engine semaphore; models are passed to external CLI engines
  (stable-diffusion.cpp, llama.cpp-omni, whisper.cpp) as short-lived child
  processes. The lazy manager tracks which model is resident and releases it
  after the idle timeout (`/v1/models/resident`, `/v1/models/release`).
- **Outputs** are written under `<data_dir>/outputs/<kind>/` with `.meta`
  sidecars (elapsed, prompt, seed, steps, model) used by the Outputs lists in
  the native app, WebUI and Android.
- **Catalogue** is data, not code: `data/catalogue/*.json` is embedded at build
  time and shared with the Android app; `data/runtimes/*.json` describes
  runtimes.
- **Settings** persist in `<data_dir>`; login autostart is a per-user OS entry
  (Windows Run key, macOS LaunchAgent, Linux XDG autostart), toggled from
  Settings → Startup, the WebUI or `lw-native --enable-autostart`.

## Rust workspace (`rust/crates`)

| Crate | Responsibility |
|---|---|
| `lw-mmap` → `lw-gguf` / `lw-moe` | Memory-mapped reads, bounded GGUF metadata/reader, MoE expert cache |
| `lw-engine` | Model discovery and classification, process runner, command builders for sd-cli / llama-mtmd-cli / whisper-cli / ffmpeg, output parsing |
| `lw-server` | Axum router, handlers, model manager, catalogue, lazy loader, outputs, jobs/tasks, autostart |
| `lw-cli` | `lw serve`, `lw models`, `lw inspect` |
| `lw-native` | Headless server binary: CLI, settings, Windows service, cross-platform login autostart |
| `lw-gui` | Native desktop app (`lenswright`): egui screens, embedded server, theme matching the WebUI |

Dependency direction is acyclic: utility crates → `lw-engine` → `lw-server` →
front ends (`lw-gui`, `lw-native`, `lw-cli`).

## API contract

OpenAI-shaped endpoints live under `/v1` on loopback port 8101 (see
[`DEPLOY.md`](DEPLOY.md) and `rust/README.md`): models and catalogue, image
generation/editing/upscale/OCR/caption, chat and LES, audio
transcription/translation/speech, FFmpeg media tools, documents, tasks, jobs,
outputs, settings/secrets, realtime WebSocket. Errors use
`{"error": "...", "detail": "..."}` with 400 (bad input), 404 (unknown
resource), 409 (conflict), 503 (engine/model unavailable) and 500 (internal).
Cross-origin writes are rejected; optional bearer-token auth protects `/v1`
when a token is configured.

## Legacy Python server (`pc/`)

`pc/` holds the earlier Python/FastAPI implementation of the same API
(`unified_server.py`, `unified/`, engines such as torch/diffusers, ONNX,
faster-whisper) and the shared `pc/webui_unified.html` (embedded by the Rust
server). It is kept for reference and Python-only tooling; it is no longer the
primary PC server. Root install/start scripts target the Rust product; the
Python installers live under `pc/scripts/install-legacy.*`.

## Android

The Android app (`DracieVajko/lenswright-android`) implements the same HTTP contract on
the phone with Kotlin + Ktor + ONNX Runtime + whisper.cpp + ncnn and the shared
model catalogue. The PC server can be used as a backend over LAN or `adb
reverse`. Keep request/response shapes and the catalogue schema in sync between
both.
