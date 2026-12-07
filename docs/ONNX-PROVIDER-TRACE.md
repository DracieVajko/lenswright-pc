# ONNX provider selection trace

Static trace of which execution provider each path can choose. This is a code
map, not a runtime measurement: the actual provider chosen on a specific device
still requires the engine log.

## PC

1. `pc/unified/onnx_env.py:register_nvidia_dlls()` adds pip-installed NVIDIA
   DLL directories on Windows before ONNX Runtime loads.
2. `available_providers()` calls `onnxruntime.get_available_providers()`.
3. `pick_providers(kind)` chooses:
   - override `LENSWRIGHT_ONNX_PROVIDER=cpu` → CPU;
   - `cuda` → CUDA + CPU when available, else CPU;
   - `dml` → DirectML for generic models, CPU for QDQ;
   - auto → CUDA, then DirectML for generic, else CPU.
4. QDQ models deliberately skip DirectML because DML cannot fuse those graphs.
5. `pc/unified/lcm_onnx_numpy.py` calls `pick_providers("qdq")` and may still
   downgrade CUDA to CPU when less than 2500 MB VRAM is free, because a resident
   Torch pipeline caused CUDA launch failures (error 719).
6. Session options: basic graph optimisation, memory pattern disabled on GPU,
   intra-op threads limited on CPU.

## Android

`android/app/src/main/java/eu/dracievajko/lenswright/LcmOnnxEngine.kt:init()`

1. `AppConfig.acceleration` is `auto`, `gpu` or `cpu`.
2. `auto`/`gpu`: `addNnapi()` is tried first.
3. `gpu` + Snapdragon: QNN HTP is tried if NNAPI did not succeed.
4. If neither succeeded: XNNPACK, then the default CPU provider.
5. `cpu`: default CPU provider.
6. Sessions are created for `unet/model.onnx`, `text_encoder/model.onnx` and
   `vae_decoder/model.onnx` with the same options; the VAE layout is detected
   with a dummy inference.

Other Android runtimes are independent:

- `ColorizeEngine` uses default ONNX Runtime providers (CPU here).
- `RealEsrganOnnxEngine` uses NNAPI for `gpu` and XNNPACK/CPU otherwise.
- Whisper uses whisper.cpp, SmolVLM uses llama.cpp, OCR uses LiteRT-LM.

## Known discrepancy

`android/app/src/main/AndroidManifest.xml` contains a comment claiming NNAPI is
not used. The code **does** call `addNnapi()` in `auto` and `gpu` modes. The
comment is stale and should not be treated as documentation.

## Not traced

- Which provider actually initialized on a given phone (needs the engine log).
- Operator fallback counts inside a session.
- NPU delegate acceptance for LiteRT/ExecuTorch.

## Evidence

- `pc/unified/onnx_env.py`
- `pc/unified/lcm_onnx_numpy.py`
- `android/.../LcmOnnxEngine.kt`
- `android/.../RealEsrganOnnxEngine.kt`
- `android/.../AndroidManifest.xml`
