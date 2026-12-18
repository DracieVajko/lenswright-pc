# Plan: engine backends - NPU, Vulkan, NVIDIA (CUDA), Intel

Status: plan (not implemented). Date: 2026-12-18.

Related: `RUNTIME-ARCHITECTURE.md`, `ENGINE-RESEARCH.md`, `AMD.md`,
`PLAN-ROCM-RUST.md`, `data/runtimes/*.json`.

## Goal

Every accelerator becomes a **runtime manifest entry + probe + capability
flag**, never a fork of the app: this adds first-class NPU support (AMD XDNA,
Intel NPU, Qualcomm Hexagon, Apple ANE), improves Vulkan, and completes the
NVIDIA (CUDA/TensorRT) and Intel (OpenVINO/SYCL) paths.

## Current state (evidence)

- Runtimes already described in `data/runtimes/`: `llama-cpp`, `onnxruntime`,
  `openvino`, `torch-diffusers`, `mlx`, `litert`, `executorch`, `sherpa-onnx`,
  `faster-whisper`, `ffmpeg`.
- Accelerators reachable today: CPU everywhere; Vulkan for llama.cpp and
  whisper.cpp; DirectML/ROCm for ONNX Runtime where the wheel exists; CUDA
  only when the NVIDIA runtime is installed.
- Measured on the current PC (Ryzen 7 PRO 8845HS, Radeon 780M; see the LLM
  optimiser report): llama.cpp HIP `-ngl 99` 7.50 tok/s, Vulkan 7.13-7.37,
  CPU 3.21-3.96 on gemma-4-E4B. The AMD NPU (XDNA) is **not** integrated yet;
  the Ryzen AI SDK is installed separately (`E:\AI\RyzenAI`) and is out of
  scope for the app until this plan is accepted.

## Target matrix

| Accelerator | Windows | Linux | Android | Runtime / EP | Status |
|---|---|---|---|---|---|
| CPU | yes | yes | yes | llama.cpp, ORT CPU, PyTorch | shipping |
| Vulkan (AMD/Intel/NVIDIA) | yes | yes | via ExecuTorch | llama.cpp Vulkan, sd.cpp, whisper.cpp | shipping, to tune |
| AMD ROCm (gfx11xx) | no | yes | no | PyTorch ROCm, ORT ROCm | partial |
| AMD XDNA NPU | yes (Ryzen AI) | yes (XRT) | no | ORT Vitis AI EP, Ryzen AI SW | planned |
| NVIDIA CUDA | yes | yes | no | llama.cpp CUDA, ORT CUDA, PyTorch | planned |
| NVIDIA TensorRT | yes | yes | no | ORT TensorRT EP, TensorRT-LLM | optional |
| Intel GPU/NPU | yes | yes | no | OpenVINO EP (GPU/NPU), llama.cpp SYCL | planned |
| Qualcomm Hexagon | via WinML | no | yes | QNN EP, ExecuTorch QNN | Android side |
| Apple ANE | no | no | no | Core ML EP | macOS only |

## Principles

1. The core never branches per vendor: a backend is data in a manifest plus a
   probe result.
2. Fail closed to CPU. Never open a CUDA context on an AMD machine, never ask
   for an NPU that the device profile does not report (`AMD.md` rule).
3. Every backend gets a benchmark record in the standard evidence format
   before it is marked supported.
4. Vendor SDKs are optional runtime packages: user-approved, versioned in the
   manifest, installed outside the app tree where the vendor requires it.
5. One model format per runtime when possible (GGUF for llama.cpp, ONNX for
   ORT/OpenVINO) so a backend change does not change the model package.

## Phases

### P0 - Vulkan tuning (no new dependencies)

- Device selection (`--device Vulkan0`), device memory in the device profile,
  `-ngl 99`, `-fa on`, KV cache `q8_0`, split-mode row vs layer, batch/ubatch
  sweep on the 780M.
- Same for `sd.cpp` Vulkan (image) and `whisper.cpp` Vulkan (ASR).
- Acceptance: Vulkan numbers recorded next to HIP and CPU; no CPU fallback
  silently.

### P1 - NVIDIA CUDA

- `llama-cpp` CUDA manifest variant, ORT CUDA EP, optional TensorRT EP.
- Hardware-gated: runs only on a machine with an NVIDIA device; on this PC it
  reports "not available" and skips.
- Acceptance: probe reports driver/runtime version and VRAM; a CUDA run on an
  NVIDIA box produces the same outputs as CPU within tolerance.

### P2 - Intel (OpenVINO + SYCL)

- OpenVINO EP for ONNX models on CPU/GPU/NPU; llama.cpp SYCL build as an
  alternative for GGUF.
- Acceptance: capability probe lists OpenVINO devices (`CPU`, `GPU`, `NPU`)
  with versions; per-device benchmark records.

### P3 - NPU

- AMD XDNA (Ryzen AI): ORT Vitis AI EP + the installed Ryzen AI stack; start
  with the Qwen3-VL-4B RAI package already on disk (`E:\AI\RyzenAI`).
- Intel NPU: OpenVINO NPU plugin.
- Android: QNN (Snapdragon), NeuroPilot (MediaTek), Exynos (Samsung) through
  the existing ExecuTorch/LiteRT path.
- Apple: Core ML EP for ANE.
- Acceptance: per-device probe (name, driver, memory), model compatibility
  matrix (supported/unsupported ops), automatic fallback to CPU, and one
  measured task per supported NPU.

## Acceptance criteria

- `lw-server` reports `accelerator: <id> (available|unavailable: reason)` for
  every manifest entry, on every platform.
- Selecting a runtime is deterministic and documented; unsupported
  combinations are rejected before a process starts.
- Each supported backend has a benchmark record and a regression check on the
  CPU baseline.

## Non-goals

- Replacing ONNX Runtime or writing our own kernels.
- Running CUDA on AMD hardware, or NPUs on unsupported chips.
- Shipping vendor SDKs inside the installer.

## Risks

- Vendor SDK size, licence terms and driver coupling (Ryzen AI, OpenVINO).
- NPU operator coverage and model conversion cost.
- Shared memory between iGPU and NPU on APUs.
- Version skew between the manifest and the installed driver.

## Open questions

1. Which NPU first: AMD XDNA on this PC, or Intel NPU on an Intel box?
2. TensorRT-LLM, or stay with llama.cpp CUDA + ORT TensorRT EP?
3. Do we expose NPU use per task (LLM vs diffusion vs ASR) or globally?
