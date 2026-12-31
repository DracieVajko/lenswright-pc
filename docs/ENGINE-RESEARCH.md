# Image engine research (Android + PC)

Research log for the "which engine should Lenswright use?" work, split into the
two sides: **Android** and **PC (Windows / Linux / macOS)**. External facts are
cited; anything measured here is marked **measured**; everything else is
**inferred**.

Date: 2026-12-09. Device: vivo V2415, Android 17, arm64-v8a, 11.6 GB RAM.
PC: RTX 3060 Laptop, Ryzen 7 8845HS class.

## TL;DR

- **Android:** ONNX Runtime + LCM (ours) is correct but not the fastest or most
  reliable. The strongest alternatives are **stable-diffusion.cpp** (GGUF,
  CPU/Vulkan/OpenCL, same exec-from-jniLibs pattern as FFmpeg) and the
  **Qualcomm QNN + MNN** pair used by shipping SD apps. LiteRT/ExecuTorch are
  strong for small vision models, not for diffusion today.
- **PC:** PyTorch+Diffusers is still the quality reference; `sd.cpp` is the
  portable small one; vendor stacks (TensorRT, OpenVINO, CoreML, MLX, DirectML,
  ROCm) are per-hardware accelerators.
- **Rust:** realistic for the engine core with `candle` (CUDA/Metal/CPU,
  SD1.5/SDXL/Turbo examples) or `ort` (ONNX Runtime bindings), not for
  reimplementing every kernel. Keep the Kotlin UI/server and the Python PC server.

## 1. Android engines

| Engine | Maintainer | Model format | Backends | Strengths | Limits | Licence |
|---|---|---|---|---|---|---|
| ONNX Runtime | Microsoft | `.onnx` | CPU/XNNPACK, NNAPI, QNN | Broadest coverage, one format for PC+Android | NNAPI deprecated; QDQ rejected on some devices; no Vulkan | MIT |
| NCNN | Tencent | `.param` + `.bin` | ARM CPU, Vulkan | Tiny, fast ARM CPU, Vulkan | Own format, conversion needed | BSD-3 |
| MNN | Alibaba | `.mnn` | CPU, Vulkan, OpenCL, Metal, NNAPI | Strong mobile GPU path, shipping SD apps | Conversion/op coverage varies | Apache-2.0 |
| Qualcomm QNN | Qualcomm | QNN context | Hexagon NPU, Adreno | Fastest on Snapdragon | Snapdragon only, vendor terms | Qualcomm terms |
| LiteRT | Google | `.tflite`, `.litertlm` | CPU, GPU, NNAPI, Hexagon | Most mature Android runtime, best delegate coverage | Not a diffusion runtime today | Apache-2.0 |
| ExecuTorch | Meta | `.pte` | XNNPACK, Vulkan, QNN | PyTorch-native export, Vulkan delegate | Younger, diffusion coverage thin | BSD-style |
| stable-diffusion.cpp | leejet | GGUF, safetensors | CPU, Vulkan, OpenCL (CUDA on PC) | One small binary, SD1.5/SDXL/Flux, quantization, VAE tiling | No official Android binary; NDK build | MIT |
| llama.cpp (mtmd) | ggml-org | GGUF | CPU, Vulkan | VLM caption/chat | Not an image generator | MIT |

- A shipping comparison reports `local-dream` at ~5–10 s (QNN NPU) and
  ~15–30 s (MNN/OpenCL GPU) for 512×512, while `sd-server` (sd.cpp CPU) is
  minutes ([expo-ondevice-diffusion](https://github.com/gauthamvr/expo-ondevice-diffusion)).
- That project runs both engines as **standalone ARM64 executables** spawned by
  the app, so a native crash kills the child, not the app.
- `sdcpp-on-android` documents the NDK build and renaming `sd-cli` to
  `libsd.so` in `jniLibs/arm64-v8a` ([repo](https://github.com/akleine/sdcpp-on-android)).
- LiteRT leads on maturity, ExecuTorch on PyTorch-native export
  ([comparison](https://faun.dev/toolbox/executorch-vs-litert)).
- NCNN reaches near-desktop CPU parity on-device for Real-ESRGAN
  ([realesrgan-mobile](https://github.com/IbrahimGhadre/realesrgan-mobile)).

### Measured in this repository

- ONNX LCM SD1.5 FP32, 256×256, 4 steps: **31.0 s cold / 16.3 s warm** after
  thread tuning, golden hash unchanged.
- INT8 DreamShaper failed with `ConvInteger`; after QDQ conversion NNAPI
  rejected the graph and the CPU/XNNPACK retry worked.
- OCR or VLM after diffusion in one process caused a native `Scudo`
  heap-corruption abort; now they run in a `:native` worker process.
- **stable-diffusion.cpp `sd-cli` was built for arm64 here** (NDK 27.3.13750724):
  49.1 MB stripped, NEEDED only `libm/libdl/libc`, packaged as `libsd.so`
  (gitignored; `android/tools/build_sd_cpp.ps1`). On-device generation is the
  next experiment.
- A 3D modeling CLI experiment proved the exec-from-jniLibs pattern generalizes
  (later removed from the app).

### Android verdict

1. Keep ONNX Runtime for compatibility and the existing catalogue.
2. Add `sd.cpp` as a second image backend once the on-device run is verified.
3. Treat QNN as an optional Snapdragon accelerator, not the default.
4. Do not move the server or UI to another language.

## 2. PC engines (Windows / Linux / macOS)

| Engine | Platforms | Backends | Strengths | Limits | Licence |
|---|---|---|---|---|---|
| PyTorch + Diffusers | all | CUDA, ROCm, MPS, CPU, DirectML | Reference quality, new models first | 2–10 GB install, slow cold start | Apache-2.0 |
| ONNX Runtime | all | CUDA, TensorRT, DirectML, CoreML, OpenVINO, ROCm, CPU | One format across PC and Android | Provider op gaps | MIT |
| stable-diffusion.cpp | all | CPU, CUDA, Vulkan, Metal, OpenCL, SYCL | Tiny, GGUF, low VRAM | Fewer model families | MIT |
| ComfyUI | all | via nodes | Huge ecosystem | Heavy, GPL, not embeddable | GPL-3.0 |
| TensorRT | Win/Linux NVIDIA | NVIDIA | Fastest RTX | Engine per GPU/driver | NVIDIA terms |
| OpenVINO | Win/Linux Intel | Intel CPU/iGPU/NPU | Best Intel path | Intel only | Apache-2.0 |
| DirectML | Windows | DX12 GPUs | AMD/Intel/NVIDIA | Sustained-engineering mode | MIT |
| Core ML | macOS | ANE/GPU/CPU | Apple-optimized | macOS only | Apple terms |
| MLX | macOS | Apple GPU | Fast on M-series | macOS only | MIT |

### Rust option on PC

| Crate | What it gives | Backends | Fit |
|---|---|---|---|
| `candle` | Minimal tensor framework with SD1.5/2.1/SDXL/Turbo examples | CUDA, Metal, CPU | Best fit for a portable diffusion core |
| `burn` | General DL framework | CUDA, ROCm, Metal, Vulkan, WebGPU, CPU | One backend abstraction |
| `ort` | ONNX Runtime bindings | Whatever ORT supports | Reuse of our ONNX models |
| `tch-rs` | libtorch bindings | CUDA/CPU | Heavy, defeats the purpose |

**Probe result (measured 2026-12-09):** rustc/cargo 1.99.1 are installed and the
`aarch64-linux-android` target is already present, but a `cargo build` of a
minimal `ort` project failed on the host: no MSVC linker / Visual C++ build
tools (`link.exe`) on this PC. `ort` is also still at `2.0.0-rc.15`, not a final
release. Rust for Android is therefore feasible (the NDK supplies the target
linker) but the PC needs VS Build Tools or the GNU toolchain first.

Sources: [candle SD example](https://github.com/huggingface/candle/tree/main/candle-examples/examples/stable-diffusion),
[candle docs](https://docs.rs/candle-transformers/latest/candle_transformers/models/stable_diffusion/),
[burn](https://github.com/tracel-ai/burn), [ort](https://github.com/pykeio/ort).

### PC verdict

- Keep Python Diffusers as the compatibility path.
- Use `sd.cpp` for low-VRAM machines and the Rust core long-term.
- A Rust engine can be a sidecar with a stable HTTP contract (like FFmpeg).

## 3. Why outputs sometimes look wrong

First-hand findings:

1. **INT8 vs QDQ:** ORT Android cannot run `ConvInteger`; convert to QDQ.
2. **VAE layout:** NCHW vs NHWC decoders; the engine probes a dummy inference,
   a wrong guess shows as channel garbage.
3. **Grey stripes:** historically a bad VAE/stride path on some MediaTek GPUs;
   the pipeline now rejects grey-stripe-like frames.
4. **Quantization artefacts:** q5_0 and INT8 are visibly worse than FP16.
5. **Cross-engine corruption:** ORT + LiteRT + llama.cpp in one process aborted
   with `Scudo ERROR`; worker-process isolation is the fix.
6. **Provider mismatch:** NNAPI can claim support and then reject the graph;
   always keep the CPU/XNNPACK retry.

## 4. Proposed Rust architecture

```
lenswright-core/            Rust library (no UI)
  src/lib.rs                C ABI: lw_generate(params) -> result
  src/backend/              ort.rs | candle.rs | ncnn.rs | mnn.rs
  src/model/                onnx / gguf loaders, quantization metadata
  src/image/                VAE layout probe, tiling, validation
android/app/.../jni        Kotlin JNI wrapper
pc/                         Python server calls the Rust sidecar
```

- **Android:** Rust `cdylib` built with the NDK; `ort` for the ONNX models,
  NCNN/MNN adapters where they win.
- **PC:** Rust binary or PyO3 extension; `candle` with CUDA/Metal.
- **Why Rust:** one engine core, memory safety at the native boundary, static
  binaries, no Python on the hot path.
- **Risks:** JNI+NDK build complexity, `ort`/bundled ORT version matching,
  Vulkan differences per phone.
- **Migration:** (1) port the ONNX LCM pipeline to `ort` on PC, (2) compare
  golden hashes with Kotlin, (3) add candle, (4) build the Android `cdylib`
  behind the existing HTTP API.

## 5. Next experiments

- [x] Build `sd-cli` for Android arm64.
- [ ] Run `sd-cli` on the phone with `gpustack/stable-diffusion-v1-5-GGUF`
      Q4_0 (1.75 GB, SHA-256 pinned) and record time/quality vs ONNX LCM.
- [ ] Build the NCNN Stable Diffusion example for Android, same test.
- [ ] Try the MNN diffusion demo on Adreno, same test.
- [ ] Install VS Build Tools (or the Rust GNU toolchain), then port the ONNX
      LCM pipeline to Rust `ort` and compare golden hashes.
- [ ] Add `sd.cpp` as a second PC backend and compare on the RTX 3060.
- [ ] Keep a per-engine artifact gallery as regression data.

## 6. Open questions

- Two model formats (ONNX + GGUF), or standardize on GGUF?
- Is the Rust port worth it before the engine comparison finishes?
- Licence policy: LGPL FFmpeg is in; GPL components are opt-in only.

## 7. Sources

- https://github.com/leejet/stable-diffusion.cpp
- https://github.com/gauthamvr/expo-ondevice-diffusion
- https://github.com/akleine/sdcpp-on-android
- https://github.com/Tencent/ncnn
- https://github.com/alibaba/MNN
- https://github.com/google-ai-edge/LiteRT
- https://github.com/pytorch/executorch
- https://github.com/huggingface/candle
- https://github.com/tracel-ai/burn
- https://github.com/pykeio/ort
- https://faun.dev/toolbox/executorch-vs-litert
- https://github.com/IbrahimGhadre/realesrgan-mobile

## 8. Addendum 2026-12-09: Rust-first engines and the 8 GB target

The first pass compared model runtimes. This addendum compares the *whole
engine* and asks a narrower question: can Android and PC share a Rust core, and
can a 35B MoE model run on an 8 GB phone without loading 47 GB into RAM?

### 8.1 Engine shortlist

| Project | Language | Where it runs | What it proves | Fit for Lenswright |
|---|---|---|---|---|
| **TensorFold** | Zig | Metal, CUDA, Vulkan | 35B-A3B MoE streamed from flash into a 1.5 GB expert cache at ~4.3 GiB peak on an 8 GB iPhone | **Reference design** for the Rust `lw-moe` crate |
| **mistral.rs** | Rust | CPU, CUDA, Metal | Rust LLM engine with GGUF, ISQ, paged attention, MoE, OpenAI API | **PC baseline**; no Android Vulkan backend yet |
| **Crane** | Rust (Candle) | CPU, CUDA, Metal, ROCm, SYCL | Qwen3.5/3.8, Qwen4-exp 177B MoE, GGUF, TTS/ASR, OpenAI server | **Code reference** for Rust model families and GGUF loading |
| **cellm** | Rust | CPU, Metal | Paged KV, multi-session scheduler, Android JNI bindings | Architecture reference; Android Vulkan is CPU-only today |
| **mLLM** | C++ | ARM CPU, OpenCL, QNN, Ascend | Qwen3.5 0.8B/4B w4a8 on phones, in-app Go server | Small-model Android path; no 35B expert streaming |
| **LiteRT-LM** | Kotlin/C++ | CPU, GPU, NPU | `.litertlm`, MTP, multimodal, tools, NPU | Best Gemma path on Android |
| **Open Generative AI** | Electron/Next.js | Desktop | Bundles `sd.cpp` and drives Wan2GP; proves portable local image engines | PC UX/reference for local model management |
| **nobodywho** | Rust | Desktop/Godot | Local LLM integration for games/apps | Useful pattern for an embeddable Rust sidecar |
| **ElevenLabs** | Cloud | Web/API | High-quality hosted TTS/voice clone | Optional cloud voice, never the default local engine |

Sources:

- TensorFold iPhone: https://github.com/ThinkOffApp/tensorfold-iphone
- TensorFold: https://github.com/ashhart/TensorFold
- mistral.rs: https://github.com/EricLBuehler/mistral.rs
- Crane: https://github.com/lucasjinreal/Crane
- cellm: https://github.com/jeffasante/cellm
- mLLM: https://github.com/UbiquitousLearning/mLLM
- LiteRT-LM: https://developers.google.com/edge/litert-lm/android
- Open Generative AI: https://github.com/Anil-matcha/Open-Generative-AI
- nobodywho: https://www.everydev.ai/tools/nobodywho
- awesome-mobile-llm: https://github.com/stevelaskaridis/awesome-mobile-llm

### 8.2 The measured 35B phone result

TensorFold reports, on an iPhone 16 Pro Max (8 GB RAM, 2026-12-08):

| Metric | Value |
|---|---|
| Model | `RadixArk/Qwen4-35B-A3B-NVFP4`, 46.9 GB on disk |
| Architecture | 40 layers, 256 routed experts/layer, 8 routed + 1 shared per token |
| Expert cache | 1536 MB |
| Peak app memory | ~4.3 GiB |
| Short answers | 5.9–6.0 tok/s |
| Long spoken chat | 4.2–5.8 tok/s |
| Prompt read (163 tokens) | 11.9 tok/s, 8.3 GB flash read |
| Model load | 13 s |

This is the first public evidence that the 4–8 GB budget the user asked for is
not fantasy. The trick is not a smaller model; it is streaming only the routed
experts and keeping the dense/shared weights quantized.

### 8.2.1 MiniCPM-V 4.7 35B-A3B — the shipping on-device MoE

OpenBMB released the first open-source 35B-A3B MoE designed for phones:
**MiniCPM-V 4.7 35B-A3B** (Qwen3.5-MoE backbone, 40 layers, 256 experts, 8+1
active, SigLIP vision, 262k context, Apache-2.0). The important part is not the
model card; it is the runtime:

- `llama.cpp-omni` (MIT) implements **Lookahead Expert Scheduling (LES)**:
  apply the next layer's router to the current hidden state, prefetch the
  predicted experts while the current layer computes. Computation still uses
  the real router output, so the method is lossless.
- The LCO GGUF is an expert-major repack with an `les.moe.descriptor`; standard
  llama.cpp cannot read it.
- On-device package: 14.4 GB Q3_K LCO GGUF + 1.1 GB mmproj = ~16.6 GB, ≥12 GB
  RAM recommended. OpenBMB measured 20.51 tok/s on an iPhone 18 Pro Max 12 GB
  and 17.39 tok/s on an iPad Pro M4 16 GB with full LES + DSpark. The "3 GB"
  headline is the working set, not the device requirement.
- Android app and source: https://github.com/OpenBMB/MiniCPM-V-Apps

This is now the primary 35B experiment for Lenswright. The engine was built here
for arm64: static `llama-mtmd-cli`, **7.01 MB stripped**, NEEDED `libm/libdl/libc`,
packaged as `libllamomni.so`; `/v1/les/models` and `/v1/les/generate` expose it
for an on-device test. See `docs/LES-ENGINE.md`.

### 8.3 The two model experiments

- **Qwen4-35B-A3B** — MoE, 35B total, ~3B active, 1M context, NVFP4 build
  46.9 GB. Android experiment: expert LRU cache 1.5–2.0 GB, mmap from flash,
  8-bit shared weights, 32k context. Success metric: coherent replies and
  2+ tok/s sustained on the V2415 without LMK kills.
- **Qwythos-9B-Claude-Mythos-5-1M** — dense Qwen3.5-9B fine-tune, 1M context.
  Q4_K_M is ~5.5 GB; the weights fit, the 1M KV cache does not. Android
  experiment: 32k–64k context with int8/int4 KV, measure the quality loss.
- **Gemma** — use LiteRT-LM (Gemma 3n/4 `.litertlm`) rather than a custom
  runtime; it already covers GPU/NPU and MTP.

### 8.4 Rust verdict, revised

The first pass said "a Rust core is realistic". After reading TensorFold,
mistral.rs and Crane the sharper statement is:

1. **Write the scheduler/loader/cache in Rust, not the whole app.**
   `lw-core` + `lw-moe` + `lw-kv` + `lw-server`; keep `sd.cpp`, whisper.cpp,
   LiteRT-LM and FFmpeg as native sidecars.
2. **Android needs a custom Vulkan/CPU backend for the MoE path.** candle has
   no Android Vulkan backend; `ort` covers ONNX but not GGUF MoE. A small
   Vulkan compute layer (or CPU NEON first) is the honest path.
3. **PC can use candle/mistral.rs behind the same Rust API.** No need to write
   CUDA/Metal kernels from scratch.
4. **Do not wait for the perfect engine.** Ship the PC sidecar first; use it to
   validate the model loader and sampler, then reuse the crates in the Android
   `cdylib`.

See `docs/RUST-ENGINE-PLAN.md` for the crate layout, MoE streaming design and
migration order.

### 8.5 Android build note

The `aarch64-linux-android` Rust target is installed and the NDK provides the
linker, so Android Rust does not need MSVC. A probe `cdylib` was built here
with NDK 27 and API 28: **0.44 MB, NEEDED only `libdl.so` and `libc.so`**. The
PC host still needs Visual C++ Build Tools (or the GNU toolchain) before
`cargo build` can link a Windows binary. This is a toolchain gap, not a
language or engine limitation.

### 8.6 Additional sources

- MiniCPM-V 4.7 35B-A3B: https://huggingface.co/openbmb/MiniCPM-V-4.7-35B-A3B
- MiniCPM-V Apps: https://github.com/OpenBMB/MiniCPM-V-Apps
- llama.cpp-omni LES: https://github.com/OpenBMB/llama.cpp-omni
- LCO GGUF: https://huggingface.co/LComni/LCO-MiniCPM-V-4.7-35B-A3B-gguf
- Qwen4-35B-A3B: https://huggingface.co/Qwen/Qwen4-35B-A3B
- Qwen4-35B-A3B NVFP4: https://huggingface.co/RadixArk/Qwen4-35B-A3B-NVFP4
- Qwythos-9B: https://huggingface.co/empero-ai/Qwythos-9B-Claude-Mythos-5-1M
- Mistral.rs Rust SDK: https://docs.mistralrs.dev/guides/rust/getting-started/
- Crane Qwen4-exp notes: https://github.com/lucasjinreal/Crane#qwen38-flash-next-qwen4_exp
- On-device LLM guide:
  https://medium.com/@baharudinmaulana78/running-llms-on-device-a-practical-guide-to-on-device-ai-inference-on-android-d26840501484
- Rust LLM engine article:
  https://medium.com/@rothyyorn9/someone-built-an-llm-inference-engine-in-rust-meet-mistral-rs-3f20e4935ca0

## 9. Addendum 2026-12-18: hardware / accelerator support matrix

Every accelerator Lenswright can plausibly run on, and which engine path
reaches it. **Supported** = a shipping runtime exposes it and Lenswright's
engine wrapper can select it; **partial** = runtime exists but our wrapper
does not expose it yet or op coverage is spotty; **inferred** = documented by
the runtime vendor but not measured here.

### 9.1 One matrix

| Hardware | Runtime path | Engines that reach it | Status |
|---|---|---|---|
| **NVIDIA GPU** (RTX/GTX) | CUDA | PyTorch (`torch==cu130`), ONNX Runtime CUDA EP, llama.cpp CUDA, whisper.cpp CUDA, sd.cpp CUDA | supported |
| | TensorRT | ONNX Runtime TensorRT EP | partial (engine per GPU/driver) |
| | Vulkan | llama.cpp, sd.cpp, ncnn | supported |
| | CPU | every engine | supported |
| **AMD GPU / iGPU** (Radeon 780M…) | ROCm (Linux) | PyTorch `rocm6.4` (gfx1103 needs `HSA_OVERRIDE_GFX_VERSION=11.0.0`), ONNX Runtime ROCm EP, llama.cpp HIP | partial (Linux only; Windows ROCm unsupported for this class) |
| | DirectML (Windows) | ONNX Runtime DirectML EP | partial (non-QDQ models only) |
| | Vulkan | llama.cpp, sd.cpp, ncnn | supported |
| | CPU | every engine | supported |
| **Intel CPU / iGPU / NPU** | CPU (AVX2/AVX-512) | every engine | supported |
| | OpenVINO | ONNX Runtime OpenVINO EP | partial (wrapper not exposed yet) |
| | oneAPI / SYCL | sd.cpp SYCL backend, llama.cpp SYCL | partial |
| | Vulkan | llama.cpp, sd.cpp, ncnn | supported |
| | DirectML | ONNX Runtime DirectML EP | partial |
| **Apple Silicon** | Metal / MPS | PyTorch MPS, llama.cpp Metal, whisper.cpp Metal, sd.cpp Metal | supported (macOS builds) |
| | Core ML | ONNX Runtime CoreML EP | partial |
| | MLX | mlx runtimes (not wired) | none yet |
| **Qualcomm NPU** (Snapdragon Hexagon) | QNN | ONNX Runtime QNN EP (Android) | partial (vendor SDK needed) |
| **MediaTek / generic Android NPU** | NNAPI | ONNX Runtime NNAPI EP | deprecated (Android 15) |
| | LiteRT delegates | LiteRT-LM (.litertlm OCR/VLM) | supported for text models |
| **Generic CPU** | x86-64 AVX2/AVX-512; ARM64 NEON | whisper.cpp, llama.cpp, sd.cpp, ncnn, ORT XNNPACK | supported |
| **Raspberry Pi 4/5** (ARM64 Linux) | CPU (NEON) | Rust server, whisper.cpp, llama.cpp, sd.cpp (slow), ncnn | supported (CPU; small models only) |
| | Vulkan (V3D, Pi 4/5) | llama.cpp Vulkan, ncnn Vulkan (if the mesa driver exposes it) | inferred / experimental |
| | OpenCL (Mesa) | sd.cpp OpenCL | inferred / experimental |

### 9.2 Practical notes

- **Raspberry Pi**: the Lenswright Rust server runs there (Linux ARM64); the
  heavy image models are too slow on the Pi's CPU, so treat it as a
  transcription / small-LLM / OCR server, not a diffusion box. `release.sh`
  names the artifact `linux-arm64` there.
- **NPU reality check**: NPU support is never "just a flag" - it needs vendor
  SDKs (QNN, OpenVINO, NNAPI) and model-specific compilation. Lenswright
  treats NPU as optional acceleration; CPU/Vulkan stays the baseline.
- **AMD on Windows**: the reliable path is Vulkan (llama.cpp, sd.cpp, ncnn)
  or DirectML; ROCm on Windows is not usable for this GPU class.
- **Intel Arc / iGPU**: Vulkan works today; OpenVINO is the fast path once the
  wrapper exposes it.
- Selection is automatic in the engines where possible (`auto`), with an
  explicit override in Settings (`Acceleration: auto / cpu / gpu`).

### 9.3 Sources

- ONNX Runtime execution providers:
  https://onnxruntime.ai/docs/execution-providers/
- llama.cpp backends:
  https://github.com/ggml-org/llama.cpp/blob/master/docs/build.md
- stable-diffusion.cpp backends:
  https://github.com/leejet/stable-diffusion.cpp
- whisper.cpp:
  https://github.com/ggml-org/whisper.cpp
- OpenVINO:
  https://docs.openvino.ai/
- ROCm supported GPUs:
  https://rocm.docs.amd.com/projects/install-on-linux/en/latest/reference/system-requirements.html
- Raspberry Pi Vulkan (V3D):
  https://docs.mesa3d.org/drivers/v3d.html
- Qualcomm QNN:
  https://onnxruntime.ai/docs/execution-providers/QNN-ExecutionProvider.html

## 10. Addendum 2026-12-18: 3D / CAD generation

Text-to-3D is a new capability next to the image engines:

| Piece | What it is | How Lenswright uses it |
|---|---|---|
| **text-to-cad** (earthtojake, MIT) | Agent toolkit that writes CAD models as Python (build123d) and shows them in a viewer; ships the `cad` package and skills. https://github.com/earthtojake/text-to-cad | The script-writing model + the build123d execution model that `/v1/3d/generate` follows |
| **build123d / OCP** (Apache-2.0) | Python CAD kernel (OCCT). Exports GLB, STL, STEP, OBJ. | Runs the generated script in a separate process and exports the mesh |
| **Forma (Sculta)** | Headless pure-Rust 3D modeller (Sculta-Pipe language, MCP/CLI). https://github.com/wrong-nebula/sculta | Second way to make 3D models in the native app, without Blender (`engine: "sculta"`) |
| **dust-research-v1-9b** (Sandflow, CC-BY-NC-4.0) | 9B Qwen3.5 VLM fine-tune, safetensors, vLLM/Transformers ready. https://huggingface.co/Sandflow/dust-research-v1-9b | Optional LLM for writing CAD scripts; registered in the PC catalogue (non-commercial licence) |

- The CAD stack is **optional** (`pc/requirements-cad.txt`), exactly like
  torch: without it `/v1/3d/generate` answers an honest `503` with the install
  hint instead of failing later.
- The generated script is untrusted model output: it runs in its own Python
  process with a timeout, never inside the server process.
- On this machine the OCCT DLL is blocked by an Application Control policy
  (`DLL load failed while importing _TKernel`), so the end-to-end export was
  not run here; the pipeline is tested with a stubbed runner.
