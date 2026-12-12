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

## Honest limits

- DirectML is not a universal backend: only some ONNX models support it, and
  the QDQ LCM UNet is deliberately kept on CPU.
- `onnxruntime-directml` and `onnxruntime-gpu` replace the base
  `onnxruntime` package; install exactly one.
- ROCm wheel indexes change over time (`rocm6.4` is the default in
  `install.sh`; pass `--torch-index=https://download.pytorch.org/whl/rocm7.0`
  to use another).
