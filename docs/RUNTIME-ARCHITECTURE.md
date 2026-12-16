# Runtime architecture

Lenswright separates six layers so that a runtime, accelerator, model package
or vendor SDK can be replaced without rewriting the application.

| Layer | Responsibility |
|---|---|
| Core | UI, API, catalogue, scheduler, device profile, compatibility, resource policy |
| Runtime | ONNX Runtime, PyTorch/Diffusers, llama.cpp, faster-whisper, ExecuTorch, LiteRT, MLX, MNN, ncnn |
| Accelerator | CUDA, ROCm, Vulkan, Metal, Core ML, OpenVINO, WinML, QNN, NeuroPilot, Exynos |
| Task engine | LLM, VLM, diffusion, OCR, audio, embeddings, video |
| Model package | Weights, tokenizer, VAE, encoders, adapters and configuration |
| Extension | External services, workflows and community modules |

## Shared contracts, platform-specific execution

Shared by PC and Android:

- runtime manifest schema (`data/runtimes/*.json`);
- model catalogue schema (`data/catalogue/*.json`);
- device profile fields;
- compatibility status list;
- resource-budget policy;
- runtime support levels;
- API error/status shapes;
- benchmark and evidence record format.

Platform-specific:

- PC hardware detection (Windows/Linux/macOS);
- Android hardware detection (Kotlin/Android APIs);
- PC package installation and Python environment isolation;
- Android feature delivery and JNI/native loading;
- worker-process supervision on PC;
- native adapter implementations on Android.

## Current PC topology

```
lenswright (lw-gui, egui) / lw-native (headless)
        │  embed lw-server in-process
        ▼
lw-server (Axum 127.0.0.1:8101)
        │
        ├── lw-engine: model discovery/classification, process runner
        │       └── child processes: sd-cli, llama-mtmd-cli, whisper-cli, ffmpeg
        ├── lw-server modules: catalogue, model manager, lazy loader,
        │       outputs (+ .meta sidecars), jobs, tasks, live WS, autostart
        └── pc/webui_unified.html (embedded, served at /webui)
```

The Rust server is the current PC product. The earlier Python topology
(`pc/unified_server.py` + `pc/unified/media_routes.py` + torch/ONNX engines)
remains in `pc/` as a legacy reference server and shares the same WebUI and API
shape; root install/launch scripts target the Rust binaries.

## Current Android topology

```
MainActivity ──► ApiServer (Ktor, localhost:8101)
                    │
                    ├── ModelCatalog.kt
                    ├── ModelDownloader.kt
                    ├── ModelManager.kt (single-resident gate)
                    ├── EngineRelease.kt
                    └── native engines (ONNX/whisper.cpp/SmolVLM/ncnn/MediaCodec)
```

Optional native runtimes must be loaded behind adapters. A missing library must
leave the base app usable and return an honest 503, not crash the process.

## Compatibility and resource flow

```
Device profile ─┐
Model manifest ─┼─► Compatibility Engine ─► status + selected profile
Runtime probe ──┤                              │
Storage check ──┘                              ▼
                                      Resource reservation
                                               │
                                      Load / initialize
                                               │
                                      Execute + monitor
                                               │
                              success ─► evidence, metrics, release
                              failure ─► structured error, preserve input
```

Rules:

- `DETECTED` is not support. A GPU/NPU name is not proof of a usable backend.
- Compatibility is evaluated per model + variant + quantization + runtime +
  backend + device + configuration.
- Unknown memory is `UNKNOWN_REQUIREMENTS`, not `SAFE`.
- Only `VALIDATED` evidence counts as confirmed support.
- One heavy inference job at a time by default on constrained devices.
- Release resources and reservations on every exit path.

## Migration boundaries

- Preserve existing `/v1/*` endpoints and model IDs during migration.
- Add runtime/catalogue/device endpoints alongside them.
- Do not rewrite working engines before the contracts, profiler and
  compatibility tests exist.
- Keep `models.json` / `ModelCatalog.kt` as the install source of truth until
  the shared catalogue can express their variants without loss.
- Optional runtime packages are independent of model packages.

## Non-goals for the first slice

- Installing arbitrary native binaries from untrusted manifests.
- Claiming MediaTek, Exynos, Tensor, AMD or Intel validation from SDK presence.
- Replacing the existing image/audio engines wholesale.
- Running model weights during CI or in the base package.
