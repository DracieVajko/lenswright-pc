# Optimization plan - PC and Android

Date: 2026-12-10. Every number below was measured this session on this
machine or the attached V2415; nothing is estimated unless it says so.
No model was loaded on the PC (per instruction), so PC inference numbers are
absent on purpose.

## Platform support (PC)

| Platform | How it was checked | Result |
|---|---|---|
| Linux x86_64 (WSL Ubuntu 24.04) | `cargo test` (121 tests) and the release server run | Works; startup 119 ms warm, RSS ~6.4 MB |
| Windows x86_64 | Native `lw.exe` built with the GNU host toolchain + MinGW, then run on port 8103 | Works; real FFmpeg WAV->MP3, `free_disk_gb` and RAM reported |
| macOS aarch64 / x86_64 | `cargo check --all-targets --target ...` (no Mac available) | Compiles; not run |

Windows build (the default MSVC toolchain cannot link without Build Tools):

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu --profile minimal
cargo +stable-x86_64-pc-windows-gnu build --release --target x86_64-pc-windows-gnu -p lw-cli
```

macOS cross-check from WSL:

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo check --all-targets --target aarch64-apple-darwin
cargo check --all-targets --target x86_64-apple-darwin
```

Runtime requirements on every platform: `ffmpeg` and `ffprobe` on PATH (or
`LW_FFMPEG`/`LW_FFPROBE`), `curl` for downloads, and the engine binaries you
want (`sd-cli`, `llama-mtmd-cli`, `whisper-cli`). TTS uses PowerShell on
Windows, `say` on macOS and `espeak-ng` on Linux.

## PC measurements

- Release binary: 6.8 MB (`lw`), idle RSS ~6.4 MB, warm startup 119 ms
  (three runs: 119/119/119 ms).
- Endpoint latency over 50 runs (Windows client -> WSL server, no models):
  `/health` p50 2.7 ms, `/v1/outputs` 2.8 ms, `/v1/ffmpeg/presets` 2.7 ms,
  `/v1/settings` 7.9 ms, `/v1/models` 8.0 ms, `/v1/models/catalog` 8.4 ms,
  `/v1/device/profile` 8.0 ms.
- The 8 ms rows are dominated by re-reading memory and mount tables on every
  request.
- Engine gate: two concurrent image requests ran back to back
  (1099 ms then 1029 ms; second started 92 ms after the first ended).

## PC next steps, by expected value

1. **Verify with real engines** once model runs are allowed. Everything else
   is a guess until one image and one transcription run end to end.
2. **Cache the hardware probe** (`CompatibilityProfile`) for 2-5 s. It would
   cut `/v1/models`, `/v1/models/catalog` and `/v1/device/profile` from ~8 ms
   to ~3 ms. Low risk.
3. **Compress the WebUI response.** `webui_unified.html` is 181 KB served
   uncompressed on every load. `tower-http` compression (gzip/br) is a small
   dependency and a large transfer win on phones.
4. **Replace `curl` with an HTTP client** (`reqwest`/`hyper`) for model
   downloads. Today each download is a child process; an in-process client
   gives better resume, redirect and cancellation control. Costs binary size.
5. **Add request limits** (body size, timeout, concurrency) if the server is
   ever exposed beyond localhost.
6. **Native kernels**: Q4_K/Q6_K dequantization with reference vectors, then a
   matrix-vector kernel. This is the long pole; `lw-gguf` is the base.

## Android measurements

Device: V2415, Android 17 (API 37), arm64.

- Release APK: 79.59 MB (was 82.51 MB before the CIO change).
  - libraries ~65 MB zipped: `libsd.so` 18.6, `liblitertlm_jni.so` 9.9,
    `libonnxruntime.so` 6.3, `libffmpeg.so` 7.7, `libncnn.so` 4.1,
    `libllamomni.so` 3.0, `libsmolvlm_jni.so` 2.6 MB (zipped sizes).
  - dex 23.0 MB across 3 files; app code itself is only ~0.65 MB.
- Unit tests: 148 passed, 0 failed.
- Cold launch: 365 ms (release, after the CIO change).
- PSS: 153 MB after launch; 589 MB after one Real-ESRGAN upscale
  (64x64 -> 128x128, 2.686 s); 311 MB after the 45 s idle unload
  (native heap 332 MB -> 58 MB, but GL/EGL buffers ~165 MB stayed).
- Device smoke: server start, 12 screens navigate, 18 read-only endpoints
  answered (no 5xx), realtime WebSocket session.update/finish works.

## Android next steps, by expected value

1. **R8 with a real keep-rule set.** Minify and resource shrinking are off
   because R8 previously failed on Ktor + ONNX Runtime + Gson. With Netty now
   gone, retry on a branch: add keep rules for Gson models, ONNX Runtime and
   LiteRT-LM, build, then smoke-test every screen plus one model run. Potential
   win: several MB of dex (currently 23 MB).
2. **Release GL/EGL buffers on engine unload.** The idle unload frees the
   native heap but GL mtrack stays at ~141 MB. Investigate closing the
   upscaler's EGL surface before releasing the model.
3. **Trim remaining packaging waste** (jansi Windows/macOS DLLs still ship in
   an Android APK, ~0.3 MB) with `packaging.resources.excludes`.
4. **Revisit model-library residency.** `libsd.so` (51 MB raw) and
   `libllamomni.so` are the two largest libraries. If LES or SD is not needed
   on every device, a dynamic feature or an on-demand download would cut the
   APK substantially - at the cost of offline availability.
5. **Kotlin reflect**: 1.5 MB of dex comes from `kotlin-reflect`. Check whether
   LiteRT-LM actually needs it; if not, exclude it.
6. **Measure battery** for the foreground server before tuning it; no
   measurement exists yet.
