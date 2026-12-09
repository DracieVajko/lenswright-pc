# Rust port - running notes

Updated 2026-12-09, end of session. Plan: `docs/RUST-PORT-STATUS.md`,
engine design: `docs/RUST-ENGINE-PLAN.md`, UI study: `docs/UNSLOTH-UI-STUDY.md`.

## Done

- Android Rust workspace: `lw-moe` (expert slot cache, 6 tests) and `lw-jni`
  (`liblw_native.so` for arm64-v8a, 0.28 MB, NEEDED libdl/libc). Kotlin
  `LwNative.kt` with pure fallbacks. Build: `android/tools/build_rust_android.ps1`.
  Android unit tests: 148/148.
- PC Rust workspace `rust/`:
  - `lw-engine`: model discovery, LES model+mmproj pairing, sd.cpp / llama.cpp-omni
    / FFmpeg argument builders, process runner with PATH resolution and timeout,
    answer/think/tps parsing.
  - `lw-server`: health, models (+custom registry, curl installer, verify),
    image generation and 7 image operations, LES, chat completions, audio
    voices/speech/transcriptions/translations, 9 FFmpeg routes, outputs, jobs,
    settings/secrets, catalogue/compatibility, studios, Doctor, diagnostics,
    runtime registry, benchmarks, documents, tasks, text processing, MoE cache
    plan, context estimate. Serves the existing `pc/webui_unified.html`.
  - `lw-cli`: `lw serve`, `lw models`.
- WSL `cargo test`: 92 tests, 0 failures.
- Real evidence: FFmpeg WAV->MP3 through the Rust server (ffprobe verified);
  llama.cpp VLM read a test image in WSL; MiniCPM-V 4.7 1B read the text in WSL.
- Android release 0.9.2: 78.5 MB, SHA-256
  `BAE0966BDF13DAE83D63DA3D358F998990ED16220E11B818DF521EB8E2CC680B`.
- Device suite on V2415: 24 checks, 0 failed (before the LES experiments).

## In progress / next (in order)

1. `docs/RUST-PORT-STATUS.md` remaining Todo rows: batch, live sessions, video
   upscale, caption/OCR, face-restore, restore-upscale, PDF/OCR documents,
   runtime-packages, models warm/preflight, cleanup, realtime WebSocket.
2. Point the Python app at the Rust server, then remove the duplicated Python
   server routes only after each Rust row is Done and verified.
3. Port the engines themselves to Rust (the long pole): diffusion, whisper,
   MoE kernels. `lw-moe` is the first piece.
4. Android: move more logic behind `LwNative`, then replace Kotlin server/UI.
5. UI tasks from `docs/UNSLOTH-UI-STUDY.md`: model-memory row, context bar,
   resident panel, tabbed settings, download sheet.

## Blocked

- **LES on the V2415**: the 1B run rebooted the phone once. Not retried
  unattended; needs a supervised test with mmap and a small context.
- **Windows Rust binary**: MSVC Build Tools are missing on the PC, so only the
  WSL/Linux binary links. Android cross-build works with the NDK.
- **Android device**: not attached at the end of the session.
- Model runs on the PC were skipped on request (a 16 GB llama-server was also
  already resident, leaving ~5 GB free).

## Decisions and reasons

- Engines stay process-backed (sd-cli, llama-mtmd-cli, whisper-cli, ffmpeg):
  native aborts cannot kill the server, and the C++ engines are already fast.
- Keep the Python app until its Rust row is Done; no big-bang rewrite.
- The WebUI is served as-is by Rust; no second UI.
- Prefer reversible changes; every increment is a separate commit.
- Do not claim Done for a route without a test or measured run.

## Resume

```powershell
# PC Rust tests (Linux linker is in WSL)
wsl -d Ubuntu-24.04 -- bash -lc "cd /mnt/e/LenswrightPC/rust && CARGO_TARGET_DIR=/tmp/lw-pc-target /root/.cargo/bin/cargo test"

# Android unit tests
cd C:\Users\DracieVajko\Downloads\PC_Commands\AI\Lenswright\android
.\gradlew.bat :app:testDebugUnitTest --no-daemon

# Android Rust bridge
powershell -ExecutionPolicy Bypass -File tools\build_rust_android.ps1
```

Repos: Android `feat/runtime-catalogue`, PC `main`. Both pushed and clean.
