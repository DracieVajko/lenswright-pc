# Rust port status (PC + Android)

Last updated 2026-12-09. This is the honest checklist for "rewrite everything in
Rust". A row is **Done** only when the Rust code exists, compiles and has a
test or a measured run; **Partial** means the route exists but a backend or
input format is missing; **Todo** means it still lives only in Python.

The Rust PC server is `rust/` (`lw-server`). It builds and tests with
`cargo test` in WSL: **89 tests, 0 failures** (28 engine, 55 server, 6 `lw-moe`).

## PC API

| Route family | Status | Notes |
|---|---|---|
| `/`, `/webui` | Done | Serves the existing `pc/webui_unified.html`. |
| `/health`, `/healthz` | Done | |
| `/v1/models` | Done | File discovery with kinds. |
| `/v1/models/custom`, `add`, `install`, `cancel`, `status/{id}`, `progress/{id}`, `delete` | Done | curl downloader with resume, progress, SHA-256 `.READY`. |
| `/v1/models/find`, `catalog`, `transports`, `warm`, `preflight`, `verify` | Todo | Needs the HF/Civitai transport layer. |
| `/v1/catalogue/models`, `categories`, `models/{id}` (single), `resolve/{local_id}`, `models/{id}/compatibility` | Partial | List, categories, resolve and compatibility are Done; the single-model GET is Todo. |
| `/v1/device/profile` | Done | |
| `/v1/doctor`, `/v1/diagnostics/preview` | Done | Read-only, evidence kept. |
| `/v1/studios`, `/{id}`, `/recommend` | Partial | List and recommend are Done; single studio GET is Todo. |
| `/v1/runtimes`, `/{id}`, `/catalog`; `/v1/runtime-packages[...]` | Partial | Inventory and catalog are Done; single runtime and package install/delete are Todo. |
| `/v1/benchmarks` (GET/POST) | Done | Append-only, cannot self-declare validated. |
| `/v1/images/generations` | Done | sd.cpp. |
| `/v1/images/edits`, `inpaint`, `outpaint`, `harmonize`, `restore`, `upscale`, `colorize` | Done | sd.cpp `-i`/`--mask`/`--strength`. |
| `/v1/images/caption`, `/v1/images/ocr`, `/v1/images/face-restore`, `/v1/images/restore-upscale` | Todo | Caption/OCR need the VLM image path; face-restore is removed upstream. |
| `/v1/images/progress/{id}` | Partial | Returns `unknown` because generation is synchronous. |
| `/v1/les/generate` | Done | llama.cpp-omni. |
| `/v1/chat/completions` | Done | OpenAI shape; SSE single chunk. |
| `/v1/audio/voices`, `speech`, `transcriptions`, `translations` | Done | Device voice; whisper.cpp via `LW_WHISPER_CLI`. |
| `/v1/ffmpeg/*` (9 routes) | Done | Ported presets and commands; real WAV→MP3 verified. |
| `/v1/documents/extract` | Partial | txt/md/csv/docx Done; PDF/image need OCR. |
| `/v1/tasks` (CRUD + run) | Done | Interval/daily/hourly/manual, JSONL. |
| `/v1/jobs`, `/{rid}`, `/{rid}/cancel` | Done | |
| `/v1/outputs`, `/{rel}`, `/open` | Done | Traversal-safe. |
| `/v1/settings`, `/v1/settings/secrets` | Done | Redacted, 0600 on Unix. |
| `/v1/batch`, `/{bid}`, `/{bid}/cancel` | Todo | |
| `/v1/live/sessions[...]` | Todo | |
| `/v1/videos/upscale`, `/v1/upscale/vendors` | Todo | Needs frame extraction + NCNN upscaler. |
| `/v1/text/process` | Todo | Needs an external LLM provider client. |
| `/v1/update/check`, `/v1/update/apply` | Partial | Check answers honestly; apply returns 501. |
| `/v1/cleanup` | Todo | |
| `/v1/realtime` WebSocket | Todo | |

The Python app (WebUI, agents, provider plumbing) is unchanged and can point at
the Rust server for the routes above. Replacing it entirely is the remaining
work; nothing is claimed done that is not.

## Android

| Piece | Status |
|---|---|
| `lw-moe` expert cache | Done (6 tests) |
| `lw-jni` bridge (`liblw_native.so`, arm64) | Done; 0.28 MB, NEEDED `libdl`/`libc` |
| `LwNative.kt` with pure fallbacks | Done; 148 Android unit tests pass |
| LES engine (`libllamomni.so`) | Built; on-device run restarted the V2415 once, so it is not retried unattended |
| Replacing the Kotlin server/UI with Rust | Not started; the JNI bridge is the first step |

## Rules

- Never mark a row Done because the code "looks right": run it.
- Missing engines return 503 with a reason; missing input support returns 400.
- The Python implementation stays until its Rust row is Done and verified.
