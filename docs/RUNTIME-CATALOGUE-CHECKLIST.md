# Lenswright Runtime & Catalogue Checklist

Source specification: `docs/specs/2026-12-02-lenswright-runtime-and-catalogue.md`
Runtime package contract: `docs/RUNTIME-PACKAGES.md`
Creative Studios: `docs/CREATIVE-STUDIOS.md`
Pipeline validation: `docs/IMAGE-PIPELINE-VALIDATION.md`
Benchmark records: `docs/BENCHMARK-RECORDS.md`
Worker protocol: `docs/WORKER-PROTOCOL.md`
ONNX trace: `docs/ONNX-PROVIDER-TRACE.md`
Android LCM trace: `docs/ANDROID-LCM-PIPELINE.md`
Diagnostic preview: `docs/DIAGNOSTICS-PREVIEW.md`
Curated model data: `data/catalogue/`
Status: in progress. Every box is evidence-gated: only checked after the linked
test or measured artifact exists.

## Global rules

- [x] Preserve the PC/Android two-product architecture and existing APIs.
- [x] Never present unknown memory requirements as safe.
- [x] Never claim hardware support without a validated inference run.
- [x] Keep model weights optional and out of the Android APK.
- [x] Keep heavy runtimes optional; the Core must start without Torch/Diffusers.
- [x] Use honest statuses and 503s where a runtime or model is unavailable.
- [x] Record licence, source, snapshot date and verification state per model.
- [x] No arbitrary shell execution from downloaded manifests.
- [ ] One heavy inference job at a time by default on constrained devices.

## Phase 0 — Repository audit

- [x] `docs/REPOSITORY-AUDIT.md` maps every engine, dependency, API and native library.
- [x] Base PC install size and Android APK/AAB size measured and recorded.
- [x] Heavy startup imports identified; Core starts without them.
- [x] ONNX provider/runtime selection traced end to end.
- [x] Android LCM prompt-to-image pipeline traced end to end.
- [x] MediaTek grey-stripe issue reproduced or explicitly marked unverified.
- [x] Duplicated and obsolete engine code recorded before removal.
- [x] Migration risks and API-preservation plan documented.

## Phase 1 — Shared contracts

- [x] Runtime manifest schema (`schema_version`, id, version, platform, arch, accelerators, formats, dependencies, conflicts, artifact, install, license).
- [x] Model manifest schema (task, family, components, variants, quantizations, runtimes, profiles, memory, licence).
- [x] Device profile schema shared by PC and Android.
- [x] Compatibility status enum: `SAFE`, `SAFE_REDUCED`, `TOO_SMALL_OR_INEFFICIENT`, `UNSUPPORTED_BACKEND`, `UNSUPPORTED_OPERATORS`, `UNKNOWN_REQUIREMENTS`, `UNSAFE_MEMORY`, `INSUFFICIENT_DISK`, `TEMPORARILY_BLOCKED`, `UNSTABLE`.
- [x] Runtime support levels: `DETECTED`, `API_AVAILABLE`, `RUNTIME_INSTALLED`, `INITIALIZED`, `EXECUTED`, `VALIDATED`.
- [x] Runtime adapter interface (`detect`, `evaluate`, `load`, `execute`, `metrics`, `cancel`, `unload`).
- [x] Contract tests for valid/invalid manifests and status serialization.
- [x] Runtime inventory manifests for existing PC/Android runtimes.
- [x] `GET /v1/runtimes` and `GET /v1/runtimes/{id}` inventory endpoints.
- [x] Inventory reports installed state and support level without loading a model.
- [x] Regression test: no runtime is reported `VALIDATED` without evidence.

## Phase 2 — Device profiler

### PC

- [x] OS/version and CPU architecture/instruction sets.
- [x] Total/available RAM.
- [x] Every GPU, dedicated VRAM and shared memory separately.
- [x] Driver/runtime versions where available.
- [x] CUDA, ROCm, Vulkan, Metal, OpenVINO, WinML, DirectML availability.
- [ ] NPU availability where exposed.
- [x] Free storage.
- [x] Installed runtimes.

### Android

- [x] Android version/API and ABI.
- [x] SoC manufacturer/model and hardware identifiers.
- [x] CPU cores/architecture.
- [ ] GPU vendor/renderer and supported graphics APIs.
- [ ] Vulkan capabilities/extensions.
- [ ] OpenCL availability where exposed.
- [ ] NPU/DSP runtime availability.
- [x] Total/available RAM, app memory class and low-memory state.
- [x] Free storage.
- [x] Thermal status.

## Phase 3 — Resource budget and reservation

- [ ] PC RAM/VRAM reserves with shared-memory treatment.
- [ ] Android free-RAM target and conservative app budget.
- [x] Peak memory estimator for LLM (weights, KV cache, workspace, offload).
- [x] Peak memory estimator for diffusion (encoders, denoiser, VAE, latents, attention workspace, resolution/batch).
- [x] Peak memory estimator for VLM and audio.
- [x] Download size separate from peak inference memory.
- [x] Disk-space check before install.
- [ ] Single heavy-job reservation and conflict prevention.
- [ ] Cancellation and release on failure.
- [ ] No same-OOM automatic retry.
- [x] Unknown values stay `null`/unknown, never zero.

## Phase 4 — Compatibility engine

- [x] Evaluate model + variant + quantization + runtime + backend + device + config.
- [x] Format/backend/operator/disk/memory/thermal checks.
- [x] `SAFE_REDUCED` only for a tested reduced profile.
- [x] `TOO_SMALL_OR_INEFFICIENT` for devices that can run a model but shouldn't.
- [x] Evidence list and warnings in every compatibility response.
- [x] Compatibility API endpoint.
- [x] UI chips expose the exact status, never a generic “compatible”.
- [x] Unknown requirements default to `UNKNOWN_REQUIREMENTS`, not `SAFE`.

## Phase 5 — PC host, package manager and workers

- [x] PC WebUI never owns hardware inference.
- [x] FastAPI Core exposes local API/WebSocket.
- [x] Runtime catalogue and dependency resolution.
- [x] OS/architecture/device validation.
- [ ] Download size, installed size, resume, cancel.
- [ ] SHA-256 and signature verification before activation.
- [ ] Staged install, atomic activation, version pinning, rollback, uninstall.
- [ ] Shared dependency tracking and licence inventory.
- [ ] Separate environments per heavy runtime group.
- [ ] Worker processes for ONNX/Torch/llama.cpp/audio/vision.
- [x] Worker HELLO/CAPABILITIES/LOAD/INFER/CANCEL/METRICS/UNLOAD/SHUTDOWN protocol.
- [ ] Worker crash keeps Core alive and marks runtime unhealthy.
- [x] No pickle across a trust boundary.
- [x] Base install starts without Torch/Diffusers.

## Phase 6 — Android modular runtimes

- [ ] Base app: Kotlin Core, device detection, runtime catalogue, CPU fallback, model manager.
- [ ] Optional native modules isolated from the base APK.
- [ ] CPU/XNNPACK baseline.
- [ ] Vulkan GPU adapter.
- [ ] Qualcomm QNN adapter.
- [ ] MediaTek NeuroPilot adapter (documented limits only).
- [ ] Exynos adapter.
- [ ] Google Tensor/LiteRT/ExecuTorch path.
- [ ] llama.cpp, LiteRT, ExecuTorch, MNN and ncnn adapters behind one interface.
- [ ] No NNAPI dependency.
- [ ] Runtime loading never blocks the UI thread.
- [ ] Missing optional native library leaves the base app usable.

## Phase 7 — Image pipeline and MediaTek grey stripes

- [ ] Instrument tokenizer, text encoder, latents, denoiser, scheduler, VAE decode and bitmap conversion.
- [ ] Log shape, dtype, layout, strides, min/max, NaN/Inf, backend and buffer dimensions.
- [ ] Test CPU-only, GPU-only, NPU-only where real, and hybrid.
- [ ] Check NCHW/NHWC, RGB/BGR, row stride, FP16, quantization, operators and synchronization.
- [ ] Golden regression tests with fixed model revision, prompt, seed, resolution and scheduler.
- [ ] Validate dimensions, finite values, ranges and perceptual quality.
- [ ] Never return success for an invalid image.
- [ ] MediaTek reproduction status explicitly recorded.

## Phase 8 — Doctor, benchmark and compatibility database

- [ ] Lenswright Doctor checks profile, runtimes, hashes, drivers, initialization, model integrity, disk, memory, operators, workers, permissions, crashes.
- [x] Doctor results `PASS`/`WARNING`/`FAIL`/`NOT_CHECKED`/`NOT_APPLICABLE` with evidence and timestamp.
- [x] No destructive repair without explicit confirmation.
- [ ] Benchmark Lab records load time, TTFT, tokens/s, peak RAM/VRAM, context, thermal change and stability.
- [ ] Image benchmark records first-image latency, images/min, resolution, peak memory and validity.
- [ ] Audio benchmark records RTF, latency, memory and accuracy where ground truth exists.
- [ ] Every benchmark records device, OS, runtime/version, backend, model hash, quantization, config, warmup and thermal state.
- [ ] Compatibility database record with consent/privacy controls.
- [x] Diagnostic export preview before upload; no prompts/images by default.

## Phase 9 — Catalogue and Creative Studio

### Catalogue ingestion

- [x] PC catalogue 30 records preserved in Markdown/CSV/JSON/YAML.
- [x] Android catalogue 19 records preserved in Markdown/CSV/JSON/YAML.
- [x] Shared catalogue schema and loader.
- [x] PC (`/v1/catalogue/models`) catalogue API.
- [x] Android catalogue API and bundled catalogue asset.
- [ ] Model cards show task, family, tier, params, download size, RAM/VRAM, runtime, platforms, licence, source, verification.
- [x] Filter by category, tier, platform, RAM class, runtime, licence and installed state.
- [x] Search by name/task/style/language.
- [x] Separate download size from inference memory.
- [x] Unknown values rendered as unknown, never zero.
- [x] Installed models link to catalogue records without duplicating IDs.
- [ ] Model variants/quantizations and compatible LoRA families recorded.
- [x] Official source/runtime links and snapshot date.
- [x] Commercial-use/licence warnings.

### Creative Studios

- [ ] Anime Studio (NoobAI/Illustrious/Animagine/Pony profiles).
- [ ] Realism Studio (Z-Image/FLUX.2/Juggernaut/RealVis).
- [ ] Brand Studio (Qwen-Image/Ming + LLM + SVG/export).
- [ ] Graphic Studio (posters, banners, ads, social formats).
- [ ] Architecture Studio (interiors, exteriors, gardens).
- [ ] UI/UX Studio (dashboards, web, app screens).
- [ ] Game Art Studio (characters, assets, textures, pixel art).
- [ ] 3D Studio (image-to-3D, depth, segmentation; optional package).
- [ ] Image Tools: upscale, inpaint, outpaint, background removal, face restore, segmentation, ControlNet, editing.
- [ ] Creative Profiles bundle model + LoRA + sampler + prompt templates + upscale workflow.
- [x] Smart model selection from a natural-language brief.
- [x] Recommend only device-compatible models/tools.
- [ ] Export formats and dimensions (1:1, 4:5, 16:9, A4, A3, SVG/PNG/PDF where applicable).
- [x] Licence/commercial warning at profile level.

### Model priorities

- [ ] First-wave catalogue badges/priority for Z-Image, FLUX.2 Klein, NoobAI, Animagine, Juggernaut, Qwen-Image, Ming, Real-ESRGAN, BiRefNet, SAM, ControlNet, IP-Adapter, Trellis 2, Hunyuan3D.
- [x] Do not auto-download all models; mark optional packages and sizes.
- [ ] Video/animation as a separate optional package with clear memory/storage warnings.

## Transcription, console and additions (2026-12-04)

- [x] Installed-only audio model pickers with saved-selection fallback.
- [x] Android full turbo default, q5_0 fast fallback, large-v3 and tiny assets.
- [x] Output choices: transcript, subtitles, both; PC and Android contract.
- [x] Delete-source toggle guarded by successful output confirmation.
- [x] Android recording quality presets with standard fallback.
- [x] App-wide console logging with bounded scrollable history.
- [x] PC folder batch runner with progress/delete-after-outputs.
- [x] Liquid Fusion VL 2B catalogue overlay and active Q4_K_M + mmproj download,
      marked `runtime_pending`.
- [x] Qwen-Audio-3.1 recorded as cloud/API-only, not a local model.
- [x] Focused PC tests, Android JVM tests and Android debug build green.

## Verification gates

- [x] PC pytest suite green.
- [x] Android unit tests + debug APK build green (after catalogue/profiler/compatibility).
- [x] Contract tests for manifest/compatibility/status invariants.
- [x] Android lint/unit tests green after runtime changes (0 lint errors, warnings remain).
- [x] No model weights committed.
- [x] No fabricated benchmark or device-support claims.
- [x] Documentation updated with actual commands and evidence.
