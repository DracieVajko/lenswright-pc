# Morning report - 2026-12-10

Session goal: rewrite Lenswright in Rust, keep RAM low, stay stable, adapt the
Unsloth Studio behaviours, and work through the night without checkpoints.
This report separates what is actually verified from what is still open.

## Finished

### PC Rust API

Every route family that was still marked Todo in `docs/RUST-PORT-STATUS.md` now
has a Rust implementation:

- image/upscale batch runner with cancel and per-job errors;
- live transcription sessions (create, append, close, status, dedupe);
- video scale and upscale vendor probing;
- caption/OCR through the LES image path;
- honest face-restore 503 and restore-then-upscale;
- text-layer PDF extraction;
- staged runtime-package install with HTTPS/SHA-256/size checks;
- model warm (honest no-op), preflight and cleanup;
- `/v1/realtime` WebSocket: session.update, PCM16 append/clear/commit, finish.

The WebUI shapes now match what `pc/webui_unified.html` expects:

- `/v1/models` returns one row per installed model group with kind, size,
  GGUF quant/context, fit and install state, plus default image/audio models;
- `/v1/models/catalog` returns `{models, kinds}`;
- `/v1/models/custom` carries name/state/progress;
- `/v1/models/add` accepts a direct URL or a single-file HuggingFace repo;
- `/v1/models/find` searches HuggingFace live;
- `/v1/settings` returns the Python-compatible fields;
- `/v1/models/uninstall` is guarded and `/v1/models/release` is honest.

### UI behaviour adopted from Unsloth

- Model memory line and fit chip on every installed model row: size, estimated
  RAM, `fits` status, engine, quant, context length and free RAM.
- Settings split into General / Models / Connections / API keys / About.
- Resident-now panel with a release action and an honest process-backed
  explanation.
- Temporary-file cleanup with preview and real run.
- Direct-URL downloads, local-file import and per-row install progress.
- Quant/context shown from the native GGUF reader.

Verified in the in-app browser: all tabs load, no console errors, no 4xx/5xx
network entries, Models and Settings screenshots checked.

### Engine work (the first native pieces)

- `lw-gguf`: bounded GGUF header/metadata/tensor-directory parser. It never
  reads tensor data, so it is safe on multi-gigabyte files.
- Dequantization to f32 for F32, F16, Q4_0, Q4_1, Q5_0, Q5_1 and Q8_0 rows.
  K-quants are parsed but refused by the dequantizer until they are implemented
  and reference-checked.
- `lw inspect <file.gguf>` prints the summary.
- Heavy engine processes share one semaphore (`LW_MAX_ENGINES`, default 1).
  Measured with a fake `sd-cli`: two concurrent image requests returned 200/200
  and ran 1099 ms then 1029 ms; the second started 92 ms after the first ended.

### Verification

- WSL `cargo test`: **119 tests, 0 failures**
  (78 server, 29 engine, 6 `lw-moe`, 6 `lw-gguf`).
- WebUI inline script passes `node --check`.
- HuggingFace search returned live results; a tiny single-file repo add,
  download, verify and uninstall ran end to end.
- `/v1/realtime` completed the full event sequence; with no whisper CLI it
  reported `transcription.failed` instead of pretending to transcribe.
- Real FFmpeg WAV to MP3 through the Rust server was already verified and still
  passes.
- Release build in WSL: `lw` is 6.4 MB.

## What broke and was fixed

- Two tests failed on the first run: live-session temp paths and the Q4_0
  nibble order. Both were fixed and are now covered.
- Restarting the WSL server with SIGTERM can hang on graceful shutdown; use
  `fuser -k -9 <port>/tcp` for test restarts (documented in the scripts).
- An unknown HuggingFace repo returned an empty 503 from `curl -s`; it now
  returns a clear missing/gated-repo message.
- Nothing is left failing in either repository.

## Not done (honest gaps)

- **Engines are still C++ child processes.** `sd.cpp`, `llama.cpp-omni`,
  `whisper.cpp` and FFmpeg run as supervised children. `lw-gguf` is the first
  native kernel piece, not a full inference engine.
- K-quant dequantization (Q4_K/Q6_K and friends) is not implemented yet; those
  files are read for metadata but refused by the dequantizer.
- The Python app still serves its own routes and has not been switched to the
  Rust sidecar. The Rust server serves the same WebUI and API.
- Android was not changed this session: the device was not attached and
  0.9.2 remains the latest APK. The Android Rust bridge is still `lw-moe` +
  JNI only.
- Multi-file HuggingFace snapshots remain in the Python app; Rust handles
  direct URLs and single-file GGUF/safetensors repos.
- `/v1/update/apply` is still 501; batch supports image/upscale only; video
  upscale is Lanczos, not AI frame upscaling; image progress is `unknown`
  because generation is synchronous.
- Windows host linking still needs MSVC Build Tools; WSL/Linux and Android
  builds work.

## Where to start next

1. Run the Rust server on the PC with the real models and the real `sd-cli` /
   `whisper-cli` when model runs are allowed, and verify one image and one
   transcription end to end.
2. Add Q4_K/Q6_K dequantization with reference vectors, then a matrix-vector
   kernel; that is the road from `lw-gguf` to a native engine.
3. Point the Python app at the Rust server (or add a launcher/sidecar switch)
   and remove duplicate Python routes only after each one is verified.
4. When the Android device returns: install 0.9.2, run the device smoke suite,
   then do the supervised LES 1B test (small context, mmap, watch for reboot).
5. Mirror the model-memory/resident/settings changes in the Android screens.

## Resume commands

```powershell
# PC Rust tests
wsl -d Ubuntu-24.04 -- bash -lc "cd /mnt/e/LenswrightPC/rust && CARGO_TARGET_DIR=/tmp/lw-pc-target /root/.cargo/bin/cargo test"

# PC Rust server (WSL; replace models path)
wsl -d Ubuntu-24.04 -- bash -lc "cd /mnt/e/LenswrightPC/rust && CARGO_TARGET_DIR=/tmp/lw-pc-target /root/.cargo/bin/cargo build -p lw-cli && /tmp/lw-pc-target/debug/lw serve --bind 0.0.0.0:8102 --models /path/to/models"

# Android unit tests
cd C:\Users\DracieVajko\Downloads\PC_Commands\AI\Lenswright\android
.\gradlew.bat :app:testDebugUnitTest --no-daemon

# Android Rust bridge
powershell -ExecutionPolicy Bypass -File tools\build_rust_android.ps1
```

Repos: Android `feat/runtime-catalogue`, PC `main`; both pushed and clean.
