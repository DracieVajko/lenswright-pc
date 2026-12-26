# Installation matrix

> Current PC product: the Rust server and native app (`lw-native`). Install it
> from [`../README.md`](../README.md); deployment (Windows service, systemd,
> launchd) is in [`DEPLOY.md`](DEPLOY.md). The matrix below records the
> legacy Python backends and their evidence level.

This matrix records **candidate** backends and the evidence level. A cell marked
`documented` means the vendor/runtime documents the path; it does **not** mean
Lenswright has initialized or validated it. Only `VALIDATED` evidence from this
repository counts as confirmed support.

Step-by-step installation lives in [`../README.md`](../README.md),
[`../pc/docs/INSTALL.md`](../pc/docs/INSTALL.md),
[`../android/README.md`](https://github.com/DracieVajko/lenswright-android) and
[`../android/docs/ANDROID.md`](https://github.com/DracieVajko/lenswright-android).

## PC

| OS | Hardware | Candidate backends | Evidence |
|---|---|---|---|
| Windows | NVIDIA | CUDA, TensorRT | documented path; not validated here |
| Windows | AMD | WinML, Vulkan | documented path; no validation |
| Windows | Intel | OpenVINO, WinML, Vulkan | documented path; no validation |
| Windows | CPU | ONNX Runtime CPU, llama.cpp, faster-whisper CPU | installed-path inventory only |
| Linux | NVIDIA | CUDA, TensorRT | documented path; no validation |
| Linux | AMD | ROCm/HIP where supported, Vulkan | generation/driver-specific; no validation |
| Linux | Intel | OpenVINO, Vulkan | documented path; no validation |
| Linux | CPU | ONNX Runtime CPU, llama.cpp, faster-whisper CPU | installed-path inventory only |
| macOS arm64 | Apple Silicon | MLX, Metal, Core ML | documented path; no validation |
| macOS x86_64 | Intel | CPU; only currently supported accelerators | documented path; no validation |

Notes:

- DirectML is in sustained engineering; WinML is the preferred new Windows
  path. Do not build new claims on DirectML alone.
- ROCm support depends on exact GPU generation, driver, distribution and
  release. Never infer it from the AMD brand.
- MLX uses Apple Silicon unified memory; do not model it as dedicated VRAM.

## Android

| SoC family | Candidate backends | Evidence |
|---|---|---|
| Snapdragon / Adreno / Hexagon | QNN, Vulkan, CPU/XNNPACK | documented; device-specific; no validation here |
| MediaTek Dimensity / Mali / Immortalis / APU | NeuroPilot through supported integrations, Vulkan, CPU | documented with generation limits; no validation; grey-stripe bug open |
| Samsung Exynos / Xclipse / Mali / NPU | supported Exynos backend, Vulkan, CPU | documented; no validation |
| Google Tensor / Pixel | LiteRT/ExecuTorch paths, Vulkan, CPU | documented; no validation |
| Arm CPU | XNNPACK | baseline candidate |
| IMG PowerVR | Vulkan where validated | device-specific; no validation |
| Rockchip / Unisoc | vendor/runtime integrations, CPU/Vulkan | device-specific; no validation |

NNAPI is deprecated in Android 15 and is not the foundation of this design.

## Installation profiles

### Base

- Lenswright Core, UI, API.
- Device discovery, runtime manager, model manager, compatibility engine,
  scheduler.
- Small CPU baseline if its footprint is justified.
- No mandatory Torch, Diffusers, CUDA, MLX, QNN, NeuroPilot, large native
  engines or weights.

### Optional packages

| Package | Examples |
|---|---|
| Runtime | ONNX Runtime CPU, MLX, ExecuTorch, LiteRT, MNN, ncnn |
| Accelerator | CUDA, ROCm, Vulkan, Metal, OpenVINO, QNN, NeuroPilot |
| Task engine | Image generation, VLM, OCR, audio, video |
| Model | Catalogue weights and components |
| Extension | OCR workflow, SVG/vector workflow, 3D |

## First-wave catalogue priorities

Recommendations, not bundled downloads:

1. Z-Image Turbo (realism/general).
2. FLUX.2 Klein 4B (generation/editing).
3. NoobAI-XL and Animagine XL (anime).
4. Juggernaut XL (photorealism).
5. Qwen-Image and Ming-Image-Design (text/design).
6. Real-ESRGAN (upscale).
7. BiRefNet and SAM 2/3 (background/segmentation).
8. ControlNet and IP-Adapter (composition/reference).
9. Trellis 2 and Hunyuan3D (optional 3D package).

The catalogue is intentionally broader than the first install set. Large models
must not download automatically.

## Status vocabulary

- `catalogue_only`: metadata exists; no verified install manifest yet.
- `runtime_missing`: model format is known but the runtime is not installed.
- `downloaded`: files verified locally.
- `initialized`: runtime loaded the model.
- `executed`: one real inference completed.
- `validated`: output quality/correctness and stability passed the golden test.

The current inventory implementation reports at most `RUNTIME_INSTALLED`.
