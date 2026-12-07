# Repository audit — 2026-12-02

Scope: the PC and Android products in this repository as they exist at the
start of the runtime/catalogue migration. This audit distinguishes measured
facts from estimates and explicitly marks what was not tested.

## Current architecture

| Area | Current implementation |
|---|---|
| PC composition root | `pc/unified_server.py` (1367 lines) owns the FastAPI app, lifespan, image routes, model routes and security middleware. |
| PC route split | `pc/unified/media_routes.py` (2627 lines) owns audio, documents, FFmpeg, outputs, live sessions, tasks, settings/secrets and some image routes. |
| PC model registry | `pc/models.json` (local, git-ignored) + `pc/unified/registry.py`; image entries are diffusers paths, audio entries are faster-whisper sizes. |
| PC installer | `pc/unified/model_catalog.py` downloads by HTTP(S), tracks progress, verifies Whisper file sizes and supports uninstall. |
| PC engines | Diffusers/torch through `pc/diffusion_server.py` (legacy but imported as an engine library), ONNX LCM via `pc/unified/lcm_onnx_numpy.py`, Real-ESRGAN/SwinIR, Qwen3-VL through the shared OCR/VLM engine, faster-whisper, FFmpeg. |
| PC WebUI | `pc/webui_unified.html`; all inference is reached over the local API. |
| Android UI | Native Kotlin `MainActivity` with 11 tabs; model library and generation forms are in the same activity. |
| Android model catalog | `ModelCatalog.kt` (35 Kotlin files total); exact file lists and download URLs for whisper.cpp, ONNX LCM, Real-ESRGAN, SmolVLM, OCR and colorization. |
| Android downloads | `ModelDownloader.kt` with resume, manifest, cancel, install states and custom assets. |
| Android residency | `ModelManager.kt` single-resident gate plus `EngineRelease.kt` native release owner. |
| Android engines | `LcmOnnxEngine`, `RealEsrganNcnnEngine`, `RealEsrganOnnxEngine`, `WhisperLib`, `SmolVlmEngine`, `XiaomiOcrEngine`, `ColorizeEngine`, `SherpaOnnxLib` (honest not-implemented), `MediaTools` (MediaCodec). |

## Measured footprint

| Artifact | Measurement |
|---|---|
| Android debug APK | 114,908,695 bytes (109.6 MiB) |
| PC tree excluding `models/`, `.venv`, outputs, logs, caches | 199 files, 148,562,779 bytes (141.7 MiB); includes tools, legacy files and native packages, not a deployment image |
| Android `app/src/main` tree | 2594 files, 267.6 MiB including staged native sources/artifacts; not the installed APK |
| PC Python route files | 1367 + 2627 lines |
| Android application Kotlin files | 35 |

These are workspace measurements, not installer or AAB sizes. A packaged PC
release and an Android AAB must be measured separately.

## Current capabilities

- PC and Android expose the same OpenAI-style local API shape on port 8101.
- Both use a catalog → downloader → single-resident gate → engine → output store
  pattern.
- PC supports image generation/editing/inpainting/outpainting/upscale/caption,
  transcription, OCR/documents, FFmpeg, live transcription and scheduled tasks.
- Android supports LCM ONNX image generation, Real-ESRGAN, whisper.cpp,
  SmolVLM, OCR, colorization and MediaCodec media tools, with honest 503s where
  a runtime is missing.
- Model downloads are lazy; weights are not committed and are not packaged in
  the APK.

## Known problems

1. **Two PC route owners.** Image and settings routes are split between
   `unified_server.py` and `media_routes.py` with no capability rule, and
   `media_routes` reaches back into `unified_server` through `_us()`.
2. **Second runnable server.** `pc/diffusion_server.py` still exposes its own
   `/v1/images/*`, `/v1/models`, `/health` and `/webui` on port 8101, while the
   unified server imports it as an engine. Port 8101 has two potential owners.
3. **No shared runtime/model manifest layer.** PC `models.json` and Android
   `ModelCatalog.kt` use different fields and no compatibility status.
4. **No device profiler.** PC and Android do not produce a structured profile
   of RAM, VRAM, GPU, Vulkan, NPU, storage or thermal state.
5. **No compatibility engine.** The UI cannot say whether a model is safe,
   merely inefficient, unsupported, unknown or blocked for a device.
6. **No evidence database.** There is no record of which
   device/runtime/backend/model combination actually initialized and executed.
7. **No optional runtime packaging.** Heavy PC dependencies (torch, diffusers,
   CUDA) and Android native libraries are not managed as independently
   installable, verifiable packages.
8. **Image output validation is incomplete.** Android LCM has no golden
   regression matrix; the MediaTek grey-stripe issue is not reproduced on
   available hardware.
9. **The catalogue is not in the app.** The curated PC (30) and Android (19)
   model records live only in the provided documents; the UI shows only the
   small installed/downloadable catalogue.
10. **No Creative Studio information architecture.** Models are presented as a
    flat list rather than task/studio profiles with model + LoRA + workflow.

## Heavy startup imports

- `unified_server.py` imports `numpy`, `PIL`, FastAPI and `unified.engine` at
  startup. Torch/diffusers are only imported inside `_have_torch()` and engine
  calls, so Core can start without torch.
- `pc/diffusion_server.py` is imported only when torch/diffusers are available
  or an image request needs the legacy engine.
- Android native libraries are loaded by their engine `init` blocks; missing
  optional libraries are caught and reported, but the base APK still contains
  the staged native code.
- A dependency/import graph should be generated by tooling before the packaging
  phase; this audit does not claim a measured cold-start trace.

## Missing capabilities

- Runtime manifest and registry (started in this branch).
- Device profile schema and PC/Android detectors.
- Resource budget, reservation and peak-memory estimators.
- Compatibility statuses and evidence-based support levels.
- Optional runtime packages, hashes/signatures, rollback and atomic activation.
- PC worker-process isolation.
- Android runtime adapters for ExecuTorch, LiteRT, QNN, NeuroPilot, Exynos and
  Tensor paths.
- Doctor, Benchmark Lab and compatibility database.
- Creative Studios, Creative Profiles and smart model selection.
- Catalogue ingestion and filtering in the real UIs.

## Recommended replacements/migrations

- Keep the existing API paths during migration; add `/v1/runtimes`,
  `/v1/catalogue/models`, `/v1/device/profile` and compatibility endpoints.
- Keep `models.json` and `ModelCatalog.kt` as install/source-of-truth for now;
  layer the shared catalogue and compatibility metadata on top instead of
  deleting working model definitions.
- Move PC HTTP routes into capability routers only after the runtime/catalogue
  contracts and tests exist.
- Add Android runtime adapters behind the existing `ModelManager`/`EngineRelease`
  lifecycle; do not replace working engines just to match a new abstraction.
- Validate each compatibility claim with a real load/execute test on the exact
  device/runtime/backend/model configuration.

## Migration risks

- Changing model IDs breaks existing model directories, saved tasks and clients.
- Importing new runtimes at Core startup can grow the base install and cause
  driver conflicts.
- Aggressive memory estimates can hide usable models; optimistic estimates can
  crash phones or OOM PCs.
- Android vendor SDKs have licensing, ABI and packaging constraints.
- The MediaTek grey-stripe bug may be a pipeline/VAE/stride issue, not merely a
  backend choice; do not “fix” it by forcing CPU without evidence.

## Implementation priorities

1. Runtime manifest/registry and inventory API (this branch).
2. Catalogue schema/loader and read-only catalogue APIs.
3. PC and Android device profilers.
4. Resource budget and compatibility engine.
5. Catalogue + compatibility UI in both products.
6. Optional runtime packaging and PC worker isolation.
7. Android modular runtime adapters.
8. Image pipeline diagnostics and golden tests.
9. Doctor, benchmark and compatibility database.
10. Creative Studios and smart model selection.

## Verification status

- PC suite baseline before this migration: 282 passed, 3 skipped
  (`python -m pytest -q -ra`).
- Android debug build baseline: successful; no device attached for on-device
  runtime validation.
- No model weights were run for this audit. No benchmark or device-support
  claim is made.

## Follow-up audit — 2026-12-05

### Baseline tools

- `desloppify` 1.0.1: overall **80.6/100**, objective **98.2/100**, strict
  **79.0/100**, verified **92.0/100**; 354 open issues, mostly subjective.
  Mechanical detectors are effectively clean (98.2), but 73 review work items
  and 10 subjective dimensions remain open.
- `safe-anything` 1.0.2: 23 findings (1 high, 21 medium, 1 low). Reviewed:
  the remaining high hit is the environment-variable name
  `LENSWRIGHT_LLM_API_KEY` in `pc/unified/secrets.py`, not a credential; the
  WebUI `innerHTML` uses are static or pass through `esc()`; Android cleartext
  is intentional for localhost/LAN server use. Remaining real item: torch
  2.12.1+cu130 is reported as a low-severity dependency advisory.
- `gitleaks`: 321 commits scanned, no leaks.
- `semgrep` (p/Python): 0 findings; one rule timed out on
  `pc/diffusion_server.py`.
- Android lint: **0 errors, 308 warnings** after fixes. The Kotlin metadata
  warnings from ML Kit/LiteRT dependencies remain dependency-version noise.

### Safe changes made

- Removed personal one-off tools `tools/create_desktop_report.py` and
  `tools/check_encoding.py`; both were unreferenced and contained private
  machine paths.
- Moved the tracked LoRA utility from `temp_models/apply_lora.py` to
  `tools/apply_lora.py`; added `temp_models/` to `.gitignore`.
- Removed hard-coded personal home/repository paths from PC scripts, Android
  live-test helper, shell tooling and documentation.
- Fixed the 15 Android lint errors:
  - `LiveCapture.buildRecord` now documents the permission contract.
  - `MediaTools` handles `WEBP_LOSSY` below API 30 and maps extractor sync
    flags to `MediaCodec` buffer flags.
  - Added the missing Slovak/Czech/German translations.
- Added `PcModelJson` so PC model calls reject non-2xx responses, parse model
  lists without slicing, and build JSON with proper escaping; added JVM tests.
- Reconciled the runtime/catalogue checklist with the new transcription,
  console, model and catalogue work.

### Verification after changes

- PC: `python -m pytest pc/tests -q` → **393 passed, 3 skipped**.
- Android: `:app:testDebugUnitTest :app:assembleDebug` → **BUILD SUCCESSFUL**.
- Android lint: `:app:lintDebug` → **BUILD SUCCESSFUL**, 0 errors, 308 warnings.
- Catalogue hygiene: **4 passed**.
- `git diff --check`: no whitespace errors; only line-ending warnings.

### Remaining real debt

- Desloppify subjective review queue remains open (API coherence 70%, elegance
  70.7%, error consistency 71.5%, type safety 64%).
- `TaskScheduler` still accepts untyped task dictionaries; `MediaTools` preset
  metadata remains map-based; several Android HTTP helpers still return bare
  bodies; `/v1/images/progress/{id}` is not populated by image routes.
- No Android device or model execution was available; no runtime, thermal,
  Vulkan or benchmark claim is made.
- Liquid Fusion VL 2B remains `runtime_pending` until a llama.cpp build with
  LFM3-VL support is bundled and tested.
