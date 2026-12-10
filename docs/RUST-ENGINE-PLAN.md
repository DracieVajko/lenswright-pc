# Rust engine plan (Android + PC)

Status: research and feasibility, 2026-12-09. This document is the plan for
moving the inference hot paths to Rust on both products. It does not claim that
the migration is finished; only the probes marked **measured** were executed.

## Goal

One engine core, two products:

- **Android:** Kotlin UI + HTTP server stay. Native inference moves to a Rust
  `cdylib` behind the existing engine interfaces, with small C/JNI shims.
- **PC:** the Python server and WebUI stay. A Rust sidecar (`lw-cli` /
  `lw-server`) becomes the local engine and exposes the same OpenAI-shaped API.

The reason is not "Rust is nicer". It is one implementation of the model
pipeline, memory-safe native boundaries, static binaries, and one place to fix
quantization, KV-cache and MoE-expert bugs. UI and product logic are not worth
rewriting.

## What already exists (and should not be rewritten)

| Layer | Android today | PC today | Rust plan |
|---|---|---|---|
| Image generation | ONNX Runtime LCM, `sd.cpp` CLI for GGUF | PyTorch Diffusers, `sd.cpp` | Keep `sd.cpp` as a C++ sidecar; call it from Rust |
| Upscale | NCNN Real-ESRGAN | PyTorch/Real-ESRGAN | Keep NCNN; Rust wrapper only |
| OCR / VLM | LiteRT-LM + llama.cpp in `:native` | Python/llama.cpp | Keep the native runtimes; Rust orchestrates |
| ASR | whisper.cpp JNI | faster-whisper / whisper.cpp | Keep whisper.cpp; Rust wrapper only |
| TTS | sherpa-onnx | Python TTS | Keep sherpa-onnx |
| LLM chat | llama.cpp + LiteRT-LM | llama.cpp / Diffusers | **Rust core is the main win** |
| Media | FFmpeg + MediaCodec | FFmpeg | Keep FFmpeg |

`lw-mmap` provides the residency mechanism: standard (populated) or
low-memory (demand-paged) mappings with ranged prefetch/release advice, wired
into `lw-moe` as an optional `MappedReader`. See
`docs/ANDROID-ENGINE-RESEARCH.md` for the Android engine survey and decisions.

The server now serializes heavy engine child processes with a semaphore
(`LW_MAX_ENGINES`, default 1) so peak RAM is one checkpoint, not one per
concurrent request. This is the Rust scheduler part of the plan, already in
use; kernel rewrites are still ahead.

Rewriting kernels is the expensive, low-value part. The valuable part is the
scheduler, model loader, quantized weight layout, KV cache and MoE expert
streaming. That is exactly what a Rust core can own.

## Feasibility probes (measured)

- `rustc`/`cargo` 1.99.1 are installed; the `aarch64-linux-android` target is
  already present.
- A minimal `ort` project failed to build **on Windows** because MSVC
  `link.exe` / Visual C++ Build Tools are missing; `ort` is also still
  `2.0.0-rc.15`, not a final release.
- The Android target does not need MSVC: the NDK supplies `clang`/`lld`. A Rust
  `cdylib` was **built here** for `aarch64-linux-android` (NDK 27, API 28
  linker): `liblw_android_probe.so` is 0.44 MB and needs only `libdl.so` and
  `libc.so`. So Rust-on-Android is not blocked by the Windows host linker gap.
- `sd-cli` (stable-diffusion.cpp) was built for arm64 here with NDK 27; the
  stripped binary is 49.1 MB and depends only on `libm`, `libdl`, `libc`.
- `llama.cpp-omni` (OpenBMB LES) was built here as a static arm64
  `llama-mtmd-cli`: **7.01 MB stripped**, NEEDED only `libm`, `libdl`, `libc`,
  packaged as `libllamomni.so`. The Linux build runs and exposes
  `--moe-slot-bank` / `--moe-experts`; the Android on-device run is pending.
- A zero-dependency Rust `lw-gguf` crate parses the header, metadata and
  tensor directory without reading tensor data. `cargo test`: **3/3 passed**;
  `/v1/models`, `/v1/models/preflight` and `lw inspect <file>` use it for
  quantization, architecture, context length and parameter count. It also
  dequantizes F32/F16/Q4_0/Q4_1/Q5_0/Q5_1/Q8_0 rows to f32 (6/6 tests);
  K-quants are parsed but refused by the dequantizer until implemented.
- A zero-dependency Rust `lw-moe` crate now implements the LES cache policy
  (expert index, per-layer slot bank, LRU, prefetch that never evicts demand
  slots). `cargo test` under WSL: **6/6 passed**; `cargo check` for
  `aarch64-linux-android` succeeds.

## Target models

### MiniCPM-V 4.7 35B-A3B (the first 35B path to try)

OpenBMB's MiniCPM-V 4.7 35B-A3B is the same class of model as Qwen4-35B-A3B
(Qwen3.5-MoE, 40 layers, 256 experts, 8+1 active) but it ships the on-device
runtime: `llama.cpp-omni` with Lookahead Expert Scheduling (LES), an Android
demo, and a 16.6 GB LCO GGUF Q3_K expert repack. OpenBMB measures 20.51 tok/s
on an iPhone 18 Pro Max (12 GB) and 17.39 tok/s on an iPad Pro M4 (16 GB).
The demo recommends ≥12 GB RAM; an 8 GB phone falls back to a smaller cache.

This is now the **primary** experiment: use the proven C++ engine, not a new
MoE runtime. The Rust work is the scheduler/cache reference and the future
replacement, not a blocker. See `docs/LES-ENGINE.md`.

### Qwen4-35B-A3B (the reference model)

Facts from the model card and the TensorFold iPhone implementation:

- 35B total, **~3B active** per token; 40 layers, **256 routed experts per
  layer**, **8 routed + 1 shared** selected per token.
- NVFP4 experts-only build: **46.9 GB on disk** (16.9 GB of routed experts,
  plus attention/PLE/MTP and shared weights).
- TensorFold on an iPhone 16 Pro Max (8 GB RAM) keeps a **1536 MB expert
  cache** and peaks at **~4.3 GiB**, at **5.9–6.0 tok/s** short answers and
  **4.2–5.8 tok/s** in a long spoken conversation.
- Prefill is layer-by-layer so each layer's experts are read once per prompt,
  not once per 16-token step. 163-token prompt: 11.9 tok/s (13.7 s), 8.3 GB
  flash read instead of 24.1 GB.
- Model load 13 s; time to first token 3.0–4.1 s.

What that means for Android:

- A 4–8 GB resident budget is realistic **only if** the dense/shared weights
  are quantized and the routed experts are mmap'd from flash, not loaded.
- At 8 experts × 40 layers × 2 tokens of lookahead, the working set is small;
  a 1.5–2.0 GB LRU expert cache is enough for a conversation. The flash is the
  bottleneck, not the RAM.
- Android's page cache can evict mmap'd pages under pressure; use
  `madvise(MADV_RANDOM)`/`MADV_DONTNEED` deliberately and never count mmap
  pages as free heap.
- Thermal throttling on a phone will be worse than the iPhone number. Plan for
  a 2–4 tok/s sustained target on a flagship, and measure before promising
  more.

### Qwythos-9B-Claude-Mythos-5-1M (dense, long context)

- Qwen3.5-9B base, full-parameter fine-tune, 1M-token context, thinking and
  tool calling.
- Q4_K_M is roughly 5.5 GB; the weights fit an 8 GB phone, the **1M-token KV
  cache does not**. A realistic phone window is 32k–64k with int8/int4 KV
  cache; 1M is a PC/RTX target, or a "retrieve, don't attend" target.
- Good second experiment: it exercises the dense path and the KV cache, while
  Qwen4 exercises the expert cache.

### Gemma

- Gemma 3n / Gemma 4 are best served by LiteRT-LM (`.litertlm`, GPU/NPU, MTP,
  multimodal, tools) on Android and by candle/mistral.rs on PC.
- Do not build a custom Gemma runtime first; wrap LiteRT-LM and use the Rust
  core for models LiteRT-LM does not cover.

## Architecture

```
lenswright-core/                 Rust workspace
  crates/
    lw-core/                     tensor, GGUF/safetensors reader, tokenizer, sampler
    lw-moe/                      expert index, mmap arena, LRU cache, prefetch
    lw-kv/                       paged KV cache, int8/int4 quantized pages
    lw-backend-cpu/              NEON/AVX2 kernels, quantized matvec
    lw-backend-vulkan/           Android + Windows/Linux Vulkan compute
    lw-backend-cuda/             PC only (candle or own kernels)
    lw-backend-metal/            macOS only (candle)
    lw-server/                   axum OpenAI-compatible API
    lw-cli/                      `lw run`, `lw serve`, benchmarks
    lw-jni/                      Android cdylib + JNI exports
```

### MoE disk streaming

1. Parse the GGUF/safetensors index once; build `(layer, expert) -> (file,
   offset, length, quant)`.
2. `mmap` the expert file read-only. Do **not** read the whole file.
3. For each token, the router selects 8 experts per layer. Look them up in the
   LRU cache; on a miss, `pread` the expert slice into a cache slot.
4. Prefetch the next layer's selected experts while the current layer computes.
   On Android use a small worker pool (2–4 threads), not one thread per expert.
5. Quantized matvec directly from the mapped bytes (Q4_K/Q5_K/Q6_K/Q8_0,
   NVFP4 on devices with the right instructions; scalar fallback otherwise).
6. Keep shared attention, norms, router and dense FFN resident at 8-bit.
7. Release cache pages with `madvise(MADV_DONTNEED)` when the budget is tight;
   never `munmap` the weights during a generation.

This is the TensorFold design, expressed as a reusable Rust crate. TensorFold's
engine is Apache-2.0 and is a fork of `ashhart/TensorFold`; its iPhone numbers
are the reference, not a dependency. We can study it and implement the same
policy in Rust without copying its Zig code.

### Backends

| Backend | Android | PC | Notes |
|---|---|---|---|
| CPU | ARM NEON, dotprod/i8mm | AVX2/AVX-512 | Always available; correctness reference |
| Vulkan | Adreno/Mali/Xclipse | Windows/Linux | One shader set for both products |
| CUDA | — | NVIDIA | candle backend or custom kernels |
| Metal | — | macOS | candle |
| OpenCL | optional Adreno | optional | Only if Vulkan is slower |

Start with CPU + Vulkan. CUDA/Metal can come from candle on PC; do not write
three kernel sets before the scheduler works.

## Phase 1 status (2026-12-09)

The first Rust slice now exists in `rust/`:

| Crate | State |
|---|---|
| `lw-moe` | Expert index, per-layer slot bank, LRU, prefetch (6 tests) |
| `lw-engine` | Model discovery, LES model/mmproj pairing, sd/les/FFmpeg argument builders (incl. `-i`/`--mask`/`--strength`), timed process runner with PATH resolution, output parsing (28 tests) |
| `lw-server` | Axum `lw-server`: health, models, image generation, LES, chat completions (SSE chunk), audio voices/speech/transcriptions/translations, the FFmpeg family, outputs, jobs, settings and redacted secrets (29 tests, incl. fake-engine and real-FFmpeg end-to-end) |
| `lw-cli` | `lw serve` (bind, models, sd/les CLI overrides), `lw models` |

`cargo test` in WSL: **89 tests, 0 failures**. A real FFmpeg WAV→MP3 run through
the Rust server was verified with ffprobe. `cargo build --release` works in WSL;
a Windows binary still needs MSVC Build Tools. The Python app is untouched and
can call the sidecar.

Still to port from the Python API: live sessions, video upscale, caption/OCR through VLM engines
and MCP.
The Rust server serves the same `pc/webui_unified.html` directly; no second UI.

## Migration order (small, reversible steps)

1. **PC sidecar, no UI change.** `lw-cli` loads a GGUF Qwen3.5/Qwythos model,
   runs greedy generation, and exposes `/v1/chat/completions`. Compare tokens
   with llama.cpp on the same prompt.
2. **MoE expert cache.** Add Qwen4-35B-A3B GGUF/NVFP4 index + LRU cache; measure
   tok/s and peak RSS on the RTX 3060 laptop and on the 8 GB phone.
3. **Android `cdylib`.** Build `lw-jni` for `aarch64-linux-android` with the
   NDK; expose `load`, `generate`, `reset`, `close`. Keep it behind a Kotlin
   interface so the existing HTTP API does not change.
4. **Replace one engine at a time.** Start with LLM chat (llama.cpp wrapper is
   the least risky), then OCR/VLM, then image generation. Keep the old path
   behind a settings switch until the new one wins on golden outputs.
5. **PC server.** Point the Python server at `lw-server` as a sidecar; leave
   Diffusers for model families the Rust core does not support.

## Why not rewrite everything now

- The image stack is already portable C++ (`sd.cpp`) and ONNX; a Rust rewrite
  adds months and no quality gain.
- LiteRT-LM and whisper.cpp are vendor-maintained and hardware-accelerated;
  wrapping them is cheaper than replacing them.
- The UI/server rewrite has no inference benefit and would break the existing
  API contract.
- The measurable wins are in LLM scheduling, quantization and MoE streaming;
  that is where the Rust effort goes first.

## Experiments for the next session

- [ ] Install Visual C++ Build Tools (or the GNU toolchain) and build `ort` on
      the PC.
- [ ] Build a minimal Rust `cdylib` for `aarch64-linux-android` with the NDK
      linker and load it from the app.
- [ ] Push the LCO MiniCPM-V 4.7 GGUF + mmproj to `models/minicpm-les/`, call
      `/v1/les/generate` with slots 8/16/32 and record tok/s + peak RSS.
- [ ] Add Qwen4-35B-A3B and Qwythos-9B to the model catalogue as **research**
      entries (not installable by default; 47 GB / 5.5 GB).
- [ ] Port the `lw-moe` tests to an Android instrumentation run and compare its
      slot policy with `llama.cpp-omni` on the same trace.
- [ ] Measure phone flash read throughput (sequential and random 4K/64K) before
      promising a tok/s number.
- [ ] Keep the TensorFold iPhone table in the benchmark lab as the external
      reference.

## Sources

- TensorFold iPhone: https://github.com/ThinkOffApp/tensorfold-iphone
- TensorFold engine: https://github.com/ashhart/TensorFold
- MiniCPM-V 4.7 35B-A3B: https://huggingface.co/openbmb/MiniCPM-V-4.7-35B-A3B
- LCO on-device GGUF: https://huggingface.co/LComni/LCO-MiniCPM-V-4.7-35B-A3B-gguf
- MiniCPM-V Apps (Android demo): https://github.com/OpenBMB/MiniCPM-V-Apps
- llama.cpp-omni (LES): https://github.com/OpenBMB/llama.cpp-omni
- LES design: https://github.com/OpenBMB/llama.cpp-omni/blob/master/docs/les/lookahead-expert-scheduling.md
- Qwen4-35B-A3B NVFP4: https://huggingface.co/RadixArk/Qwen4-35B-A3B-NVFP4
- Qwythos-9B: https://huggingface.co/empero-ai/Qwythos-9B-Claude-Mythos-5-1M
- mLLM: https://github.com/UbiquitousLearning/mLLM
- LiteRT-LM Android: https://developers.google.com/edge/litert-lm/android
- cellm: https://github.com/jeffasante/cellm
- mistral.rs: https://github.com/EricLBuehler/mistral.rs
- Crane: https://github.com/lucasjinreal/Crane
- Open Generative AI (sd.cpp desktop reference):
  https://github.com/Anil-matcha/Open-Generative-AI
- awesome-mobile-llm: https://github.com/stevelaskaridis/awesome-mobile-llm
