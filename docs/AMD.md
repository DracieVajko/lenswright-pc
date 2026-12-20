# Running Lenswright PC on AMD (no CUDA)

Lenswright never requires NVIDIA. This page records what actually works on an
AMD machine, what does not, and which option to use.

Test machine: Ryzen 7 PRO 8845HS + Radeon 780M (gfx1103), 16 GB RAM,
Windows 11. The same rules apply on Linux.

## Summary

| Feature | AMD Windows | AMD Linux | Notes |
|---|---|---|---|
| Server + WebUI | Works (CPU) | Works | Rust `lw-server` or the Python server |
| Whisper ASR | Works on CPU | Works on CPU | faster-whisper / CTranslate2 has no AMD GPU backend |
| Whisper on the GPU | whisper.cpp **Vulkan** | whisper.cpp **Vulkan** | build it with `tools/build_whisper_vulkan.ps1` / `.sh` |
| Qwen3-ASR | CPU (slow but works) | CPU, or GPU with **ROCm** PyTorch | 1.7B is the biggest checkpoint |
| ONNX image models | CPU, or **DirectML** | CPU, or ROCm-enabled ORT | `pip install onnxruntime-directml` on Windows |
| Diffusers image generation | CPU (very slow) | GPU with ROCm PyTorch | no ROCm PyTorch for Windows |

ROCm exists for Linux only. On Windows, AMD drivers do not provide a ROCm
PyTorch runtime, so `torch.cuda.is_available()` is false and Lenswright falls
back to the CPU - it never tries to open a CUDA context that cannot exist.

## Install

Windows:

```powershell
.\install.ps1        # detects the GPU; AMD gets the CPU torch wheel
```

Linux / macOS:

```bash
./install.sh         # AMD on Linux gets the ROCm torch wheel automatically
```

## Whisper on an AMD GPU (Vulkan)

Vulkan works on Radeon iGPUs and dGPUs on both Windows and Linux. Build
whisper.cpp once:

```powershell
# Windows (needs CMake, a C++ compiler and the Vulkan SDK)
.\tools\build_whisper_vulkan.ps1 -DownloadModel
```

```bash
# Linux (needs cmake, g++, libvulkan-dev, glslc, vulkan-tools)
./tools/build_whisper_vulkan.sh --download-model
```

Then point the Rust server at the binary and the model folder:

```powershell
$env:LW_WHISPER_CLI = "D:\AI\LensWright\LenswrightPC\.tools\whisper.cpp\build\bin\Release\whisper-cli.exe"
$env:LW_MODELS = "D:\AI\LensWright\LenswrightPC\.tools\whisper-models"
cargo run --release -p lw-cli -- serve --bind 127.0.0.1:8102 --models $env:LW_MODELS
```

The whisper.cpp startup log says which backend it loaded (`ggml_vulkan: Found
1 Vulkan devices`). If it says CPU, the Vulkan build did not take.

## Whisper on the AMD GPU with ROCm/HIP (Windows)

A whisper.cpp build with the HIP backend runs on the Radeon iGPU on Windows
(ROCm is technically Linux-only, but the HIP runtime ships for Windows and the
780M is `gfx1103`). The one blocker is rocBLAS: it aborts with

```
rocBLAS error: Cannot read ...\rocblas\library/TensileLibrary.dat ... for GPU arch : gfx1103
```

when the Tensile kernels for that gfx target are not beside `rocblas.dll`. A
llama.cpp ROCm install usually ships them for several gfx targets, so point
rocBLAS at that folder and the same build works:

```powershell
$env:ROCBLAS_TENSILE_LIBPATH = "C:\Users\me\.unsloth\llama.cpp\build\bin\Release\rocblas\library"
```

`tools/run_whisper_rocm.ps1` does this and starts `whisper-server`:

```powershell
.\tools\run_whisper_rocm.ps1 -Model C:\models\ggml-base-q8_0.bin
```

Measured on the Ryzen 7 PRO 8845HS + Radeon 780M (whisper base q8_0):

| Audio | CPU (whisper.cpp) | iGPU (ROCm/HIP) |
|---|---|---|
| 11 s | 1,25 s | 0,39 s |
| 60 s | 5,36 s | 1,75 s |

That is about 3x faster than the CPU, with the same transcript. Without the
env var the HIP build still detects the GPU but the first GEMM aborts.

## Qwen3-ASR

`qwen3-asr-0.6b` and `qwen3-asr-1.7b` run through Transformers. On Windows AMD
they run on the CPU; on Linux with the ROCm wheel they run on the GPU. The
server picks the device through `unified/hardware.py`, so a ROCm GPU is used
through the normal `torch.cuda` API without a separate code path.

On gfx1103 (Radeon 780M) ROCm is unofficial. If the GPU is not detected:

```bash
export HSA_OVERRIDE_GFX_VERSION=11.0.0
```

## Transcription on the CPU

CPU Whisper is usable: Whisper Turbo (int8) on 8 cores transcribes faster than
real time. Choose the checkpoint with `LENSWRIGHT_ASR_MODEL` and force the CPU
with `LENSWRIGHT_ASR_DEVICE=cpu`; thread count follows
`LENSWRIGHT_ASR_THREADS` (default: all logical cores).

```powershell
python pc\scripts\transcribe_recordings.py --root C:\Users\me\Music\Recordings
```

## AMD Ryzen AI NPU (optional)

Some AMD laptops (e.g. Ryzen 7 PRO 8845HS, Ryzen AI 300) have an XDNA NPU.
Lenswright uses it only through ONNX Runtime's **VitisAI execution provider**,
which exists only when the AMD Ryzen AI runtime is installed - so on every
other machine nothing changes.

What the NPU is good for: small INT8 CNN graphs (image classification,
object detection, OCR text detection). LLM/VLM decoder graphs are not
accelerated on first-generation XDNA1 hardware.

1. Install the Ryzen AI runtime (AMD's installer creates
   `C:\Program Files\RyzenAI\ryzen-ai-1.9.0`). The Python server needs the
   VitisAI ONNX Runtime wheel from that install
   (`onnxruntime_vitisai-1.30.0-*.whl`) inside its own venv - install it only
   on machines that actually have the NPU.
2. Point Lenswright at it and opt in:

```powershell
$env:RYZEN_AI_INSTALLATION_PATH = "C:\Program Files\RyzenAI\1.9.0"
$env:LENSWRIGHT_NPU = "1"                 # opt in (default: off)
$env:LENSWRIGHT_ONNX_PROVIDER = "npu"     # or force it for one run
```

Optional tuning: `LENSWRIGHT_VITISAI_TARGET` (default `X1` = Hawk Point),
`LENSWRIGHT_VITISAI_CONFIG` (path to `vaip_config.json`),
`LENSWRIGHT_VITISAI_XCLBIN`. `LENSWRIGHT_NPU=0` disables NPU detection.

The local NPU inference server used for OCR experiments lives in
`E:\AI\RyzenAI\scripts\npu_server.py` (`/health`, `/classify`, `/detect`,
`/ocr` on port 8137).

## Honest limits

- DirectML is not a universal backend: only some ONNX models support it, and
  the QDQ LCM UNet is deliberately kept on CPU.
- `onnxruntime-directml` and `onnxruntime-gpu` replace the base
  `onnxruntime` package; install exactly one.
- ROCm wheel indexes change over time (`rocm6.4` is the default in
  `install.sh`; pass `--torch-index=https://download.pytorch.org/whl/rocm7.0`
  to use another).
