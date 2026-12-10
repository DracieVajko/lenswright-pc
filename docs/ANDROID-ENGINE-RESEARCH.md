# Android engine research and implementation (2026-12-10)

Target: the V2415 (Android 17/API 37, arm64-v8a, 11.08 GB RAM, 8 CPUs).
This document separates what was observed from what was built.

## CPU BYTE LLM Runner: static inspection

The installed APK was pulled from the device and inspected without running
model weights:

- `com.cpubyte.llmrunner` v1.0, 11,802,389 bytes, SHA-256
  `f28a2c74136a46dab092c5b9562aad95383d07234d56a3a289fd71f0006f58d3`.
- Manifest: `MainActivity` accepts `ACTION_VIEW` for GGUF files, `largeHeap`,
  no network permission, one native library.
- `lib/arm64-v8a/libcpubyte_llama.so` (5.94 MB uncompressed) is a llama.cpp
  build; `readelf` shows the ggml/llama kernels plus exactly 12 JNI exports:
  `nativeLoadModel`, `nativeAnalyzeGguf`, `nativeStartGeneration`,
  `nativeStopGeneration`, `nativeUnloadModel`, `nativeIsModelLoaded`,
  `nativeGetBuildInfo`, `nativeGetLoadedModelInfo`, `nativeGetRuntimeStats`,
  `nativeSetSystemPrompt`, `nativeSetConversationHistory`,
  `nativeResetConversation`, `nativeSetThinkingEnabled`, `nativeSetVerbose`.
- All model I/O goes through a **detached SAF file descriptor** (`int fd`), not
  a path. The app reads the display name, declared length/offset, GGUF magic
  and `statSize`, then closes its `ParcelFileDescriptor`. Non-zero provider
  offsets fall back to a cache copy.
- Four loading modes: Standard (populated mmap), Low Memory (demand-paged,
  smaller context/batch), Layer-by-layer Offload (verify layers with progress,
  then stream from storage) and Flash-MoE (only active experts read per token).
- Auto configuration measures RAM/CPU cores and model metadata, then chooses
  threads, context, batch/ubatch, low-memory mode and a load mode. The observed
  safe budget on the V2415 is **6.65 GB of 11.08 GB**; its planner reserves
  max(1.4 GiB, 21%) for the system, 420 MiB for the process and 8% safety, caps
  the result at 60% of RAM and floors it at 384 MiB. Its footprint estimate is
  weights + KV f16 + compute buffers + 260 MiB runtime. Those formulas were
  reimplemented independently in `LlmPlanner.kt`; they are behavior, not code.
- The app also ships a model hub (Hugging Face search, pause/resume download,
  library), chat history, thinking mode, diagnostics and a low-memory watchdog.
- **No source and no license** (GitHub has only README and release APKs, all
  rights reserved). No code, resource or asset from this APK is reused. The
  inspection supplied architecture evidence only.
- Tooling: the REA CLI decoded the manifest and resources with apktool;
  `inspect-android-package` was blocked because the optional JADX MCP JAR was
  not configured, so jadx 1.5.6 decompiled the DEX. The APK identity was
  verified independently (size and SHA-256 above).

## Open-source engines surveyed

| Project | License | What it offers |
|---|---|---|
| `whyisitworking/llama-bro` | Apache-2.0 | Kotlin SDK on llama.cpp, Maven Central, NPU/GPU/CPU, speculative decoding, documents, server, scripted JVM fake engine |
| `jegly/OfflineLLM` | Apache-2.0 | Compact llama.cpp app, Vulkan, per-layer GPU offload |
| `ExperimentalMachines/openweights` | Apache-2.0 | llama.cpp + ExecuTorch, fit-before-download from the GGUF header |
| `shubham0204/SmolChat-Android` | Apache-2.0 | Minimal llama.cpp chat reference |
| `12ziyad/llmobi` | Apache-2.0 | One-engine-many-models product shape |
| `PocketLLM/pocketllm-lite` | MIT | Flutter + llama.cpp via `llamadart` |

`llama-bro` remains the strongest third-party SDK candidate, but adopting it
would replace a working engine and its native packaging. The decision here is:

- **llama.cpp/ggml kernels** (the omni fork already in the APK) for compute.
- **Our own JNI wrapper** for load, chat-template application, sampling and
  streaming; no CLI process per turn, no stale HTTP server.
- **Kotlin** for SAF, UI, documents and policy.
- **Rust `lw-*`** stays the orchestration/residency reference (PC repo:
  `lw-gguf`, `lw-mmap`, `lw-moe`).

## Implemented

### Resident engine

`app/src/main/cpp/lw_llama_jni.cpp` is a new JNI bridge over the llama.cpp C
API and `common_chat_templates`:

- `nativeLoad(path, nCtx, threads, batch, ubatch)` loads once with mmap,
  builds the context and initializes the model's embedded Jinja template.
- `nativeGenerate(messagesJson, …)` applies the model's own chat template,
  tokenizes, clears the KV cache, decodes the prompt in batches, samples with
  penalties/top-k/top-p/temperature and streams each piece to Kotlin.
- The token position bug was caught and fixed (`decode_one` uses `n_past`);
  prompt tokens are trimmed to the context with room for the answer.
- `nativeCancel`, `nativeUnload`, `nativeIsLoaded`.
- Built as `liblwllama.so` (7.25 MB stripped) by
  `android/tools/build_llama_server.ps1`, which clones OpenBMB's llama.cpp-omni
  at `a64932e`, applies two Android `F_NOCACHE` guards, and links only the
  llama/ggml/common static libraries.

### Kotlin

- `GgufMeta.kt`: streaming GGUF v2/v3 header parser. Metadata, tensor table,
  exact byte spans from adjacent offsets, architecture/quant/parameter counts,
  KV bytes per token, MoE expert/shared/active bytes and chat-template flag.
- `LlmPlanner.kt`: independent safe-budget, footprint, verdict and auto-config
  implementation. Modes: Standard, Low memory, Layer offload, Flash-MoE.
- `LocalLlmEngine.kt`: resident JNI calls, installed-model discovery, SAF import
  with progress, generation and ` thinking` extraction.
- `LocalLlmActivity.kt`: model picker, analysis/verdict dialog, load/unload,
  streaming chat, settings, diagnostics, history, attachments and save-as.
- `LlmChatStore.kt`: JSON conversation persistence.
- `PdfText.kt`: PDF text layer via PDFBox-Android.
- `ImageText.kt`: offline ML Kit OCR for screenshots/photos (the mmproj VLM
  path is not wired yet, so images contribute OCR text rather than pixels).
- `DocumentText` already handles TXT/MD/CSV/JSON/DOCX/PPTX/XLSX/ODF extraction
  and TXT/MD/CSV/JSON/DOCX/PDF creation; answers can be saved from chat.

The Tools screen now has a **Local AI** card that opens the chat.

## Device evidence (V2415)

- Qwen2.5-0.5B-Instruct Q4_K_M (491,400,032 bytes):
  - analysis: qwen2, Q4_K_M, 630.2M parameters, 24 layers, ctx train 32768,
    embd 896, vocab 151936, embedded chat template;
  - footprint 843.0 MB (weights 463.0 + KV 24.0 + compute 96.0 + runtime 260);
  - verdict RUNNABLE; loaded with 6 threads, ctx 2048, batch 512/512;
  - answered "Hello! I am a digital assistant created by Alibaba Cloud…"
    in about 3 seconds on the phone.
- DeepSeek-V4-Pro-Qwen3.5-9B-UNCENSORED-heretic Q4_K_M
  (5,780 MB class):
  - analysis: qwen35, Q4_K_M, 9.20B parameters, 33 layers, ctx train 262144,
    embd 4096, vocab 248320;
  - footprint 5.98 GB; planner chose Layer offload because current
    `availBudget` was below the estimate; loaded and generated a reasoning
    block followed by "Ahoj!".
  - `dumpsys meminfo` after load: total PSS 2.60 GB, total RSS 2.74 GB,
    native heap 228 MB (mmap pages are demand-paged, so RSS grows with use).
- Document attachment: a TXT with "Project Phoenix deadline is 14 March 2027.
  Budget is 42000 EUR. Owner is Mira." was attached and the 0.5B model answered
  the deadline and budget correctly.
- Save-as: the answer was written to
  `/sdcard/Download/Lenswright/20261210-135554-chat.pdf`.
- The UI reports the same 6.65 GB safe budget as the CPU BYTE app on this
  device, which validates the independent planner constants.

## Limits and next steps

1. **Vision**: the engine is text-only. Images are OCR'd; `--mmproj`/mtmd is
   the next native step. Until then, screenshots with readable text work best.
2. **SAF**: models are copied into the app folder on import because the JNI
   loader needs a stable path. Direct fd handoff (as the CPU BYTE app does)
   needs `llama_model_load_from_file_ptr` plus fd ownership rules.
3. **Layer offload / Flash-MoE** are planner policies mapped to llama.cpp mmap
   demand paging. Actual per-layer `madvise`/expert streaming needs a custom
   loader; `lw-mmap` and `lw-moe` in the PC repo are the reference.
4. 4B DeepSeek, Nemotron 3.5 Bolt and Qwythos 9B are still unverified on the
   phone; the 9B DeepSeek run confirms Qwen3.5 text support.
5. The device disconnected during the final pass; reinstall the latest APK and
   rerun the 9B check after reconnect.

## Verification

- Android JVM tests: 169 tests, 0 failures (41 suites), including 2 GGUF
  parser tests, 6 planner tests and 3 thinking-split tests.
- Release APK: 101.96 MB with `liblwllama.so` (7.25 MB), PDFBox-Android and
  ML Kit text recognition.
