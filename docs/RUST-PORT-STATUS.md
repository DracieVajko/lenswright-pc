# Rust port status (PC + Android)

Last updated 2026-12-10. This is the honest checklist for "rewrite everything in
Rust". A row is **Done** only when the Rust code exists, compiles and has a
test or a measured run; **Partial** means the route exists but a backend or
input format is missing; **Todo** means it still lives only in Python.

The Rust PC server is `rust/` (`lw-server`). It builds and tests with
`cargo test` in WSL: **133 tests, 0 failures** (29 engine, 89 server, 6 `lw-moe`, 6 `lw-gguf`, 3 `lw-mmap`); 134 with `-p lw-moe --features mmap`.

## PC API

| Route family | Status | Notes |
|---|---|---|
| `/`, `/webui` | Done | Serves the existing `pc/webui_unified.html`. |
| `/health`, `/healthz` | Done | |
| `/v1/models/custom`, `add`, `install`, `cancel`, `status/{id}`, `add/status/{id}`, `progress/{id}`, `delete`, `uninstall` | Done | Direct-URL downloads and single-file HF repo resolution (sharded/multi-file repos are refused with a reason); curl resume, progress, SHA-256 `.READY`, guarded uninstall. |
| `/v1/models`, `find`, `catalog`, `transports` | Done | One row per installed group or custom URL with kind, size, GGUF quant/context, fit and install state; `/find` searches HuggingFace; `/catalog` returns `{models, kinds}`; `/transports` reports HTTP/Xet honestly. Builtin multi-file HF snapshots remain Python-only. |
| `/v1/models/import` | Done | Multipart local import with a `.READY` manifest and registry entry. |
| `/v1/models/warm`, `preflight`, `verify` | Done | Warm is honest (process-backed); preflight checks size/fit/MoE budget; verify re-hashes the manifest. |
| `/v1/catalogue/models`, `categories`, `models/{id}`, `resolve/{local_id}`, `models/{id}/compatibility` | Done | |
| `/v1/device/profile` | Done | |
| `/v1/doctor`, `/v1/diagnostics/preview` | Done | Read-only, evidence kept. |
| `/v1/studios`, `/{id}`, `/recommend` | Done | |
| `/v1/runtimes`, `/{id}`, `/catalog` | Done | |
| `/v1/runtime-packages[...]` | Done | Staged install with HTTPS/SHA-256/size verification and atomic move; list and delete. |
| `/v1/benchmarks` (GET/POST) | Done | Append-only, cannot self-declare validated. |
| `/v1/images/generations` | Done | sd.cpp. |
| `/v1/images/edits`, `inpaint`, `outpaint`, `harmonize`, `restore`, `upscale`, `colorize` | Done | sd.cpp `-i`/`--mask`/`--strength`. |
| `/v1/images/caption`, `/v1/images/ocr` | Done | Base64 image ? LES (`-sys` instruction); 503 without the engine. |
| `/v1/images/face-restore`, `/v1/images/restore-upscale` | Done | face-restore is an honest 503 (removed upstream); restore-upscale chains restore then upscale. |
| `/v1/images/progress/{id}` | Partial | Returns `unknown` because generation is synchronous. |
| `/v1/les/generate` | Done | llama.cpp-omni. |
| `/v1/moe/cache-plan` | Done | Uses the `lw-moe` slot-bank budget to answer resident MB and whether it fits free RAM. |
| `/v1/chat/completions` | Done | OpenAI shape; SSE single chunk. |
| `/v1/audio/voices`, `speech`, `transcriptions`, `translations` | Done | Device voice; whisper.cpp via `LW_WHISPER_CLI`. |
| `/v1/ffmpeg/*` (9 routes) | Done | Ported presets and commands; real WAV→MP3 verified. |
| `/v1/documents/extract` | Partial | txt/md/csv/docx and text-layer PDF Done; scanned PDF/image need OCR. |
| `/v1/documents/svg` | Done | Sanitizes model-written SVG (scripts, handlers, remote refs, HTML, unsafe CSS removed) and stores it as an image output. |
| `/v1/tasks` (CRUD + run) | Done | Interval/daily/hourly/manual, JSONL. |
| `/v1/jobs`, `/{rid}`, `/{rid}/cancel` | Done | |
| `/v1/outputs`, `/{rel}`, `/open` | Done | Traversal-safe. |
| `/v1/settings`, `/v1/settings/secrets` | Done | Redacted, 0600 on Unix. |
| `/v1/batch`, `/{bid}`, `/{bid}/cancel` | Partial | Image and upscale jobs run; other job types return an explicit per-job error. |
| `/v1/live/sessions[...]` | Done | Create/append/close/status with per-source text files, timestamped lines and duplicate `item_id` suppression. |
| `/v1/videos/upscale` | Partial | ffmpeg Lanczos scale works; AI frame upscalers (Real-ESRGAN) are not ported. |
| `/v1/upscale/vendors` | Done | Detects NVIDIA/AMD tooling and always lists the portable Real-ESRGAN path. |
| `/v1/text/process` | Done | Runs the local LES engine; 503 when no engine/model is installed. |
| `/v1/update/check`, `/v1/update/apply` | Partial | Check answers honestly; apply returns 501. |
| `/v1/cleanup` | Done | Removes only `lw-*` temp files; dry-run by default. |
| `/v1/realtime` WebSocket | Done | session.update/append/commit/finish; commits resample PCM16 to 16 kHz and transcribe with whisper.cpp. Bearer-token auth is not ported yet. |

Engine note: heavy engine calls share one semaphore (`LW_MAX_ENGINES`, default 1),
so concurrent requests queue instead of loading two checkpoints at once.
`lw-gguf` now parses GGUF metadata and tensor directories in Rust for
quant/context/parameter reporting. `sd.cpp`, `llama.cpp-omni`,
`whisper.cpp` and FFmpeg are still
native child processes. Their argument builders, lifecycle, parsing and API are
in Rust; rewriting the kernels themselves is the open long-term engine work and
is not claimed done.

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

## Platform matrix (PC)

- Linux x86_64: tested (121 tests) and run.
- Windows x86_64: built natively with the GNU toolchain + MinGW, run on port
  8103, real FFmpeg conversion, memory/disk reported. `cargo check --all-targets`
  for `x86_64-pc-windows-msvc` also passes from WSL.
- macOS aarch64/x86_64: `cargo check --all-targets` passes; not run (no Mac).

## Measured checks

- 2026-12-10: Windows native server (GNU build) ran a real WAV->MP3 conversion and
  reported real RAM/disk; a verbatim `\\?\` path bug was found and fixed.
- 2026-12-10: preflight accepts an installed model folder and `/v1/models`
  reports its default image model and installed state (covered by a test).
- 2026-12-10: two concurrent `POST /v1/images/generations` against the Rust
  server with a fake `sd-cli` returned 200/200 and ran 1099 ms then 1029 ms;
  the second start was 92 ms after the first end. The engine gate serializes
  heavy child processes as intended.
- 2026-12-10: HuggingFace search (`/v1/models/find?q=dreamshaper`) returned
  live results; a tiny single-file repo add downloaded, verified and
  uninstalled through `/v1/models/*`.
- 2026-12-10: `/v1/realtime` completed session.update, append, commit and
  finish; with no whisper CLI it reported a transcription.failed event instead
  of pretending to transcribe.
