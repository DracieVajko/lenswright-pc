# Android engine research (2026-12-10)

## CPU BYTE LLM Runner

- Installed the official arm64 APK
  (`LLM-Runner-v1.0-arm64.apk`, 11,802,389 bytes, SHA-256
  `f28a2c74136a46dab092c5b9562aad95383d07234d56a3a289fd71f0006f58d3`)
  on the V2415 and ran it.
- Observed UI: IDLE, "Load your model" through the Storage Access Framework,
  auto configuration from RAM/CPU cores/model metadata with optional thread,
  context and batch overrides, a reported safe budget of 6.65 GB of 11.08 GB
  RAM, 8 arm64 CPUs, settings and diagnostics screens, no model loaded.
- Public documentation describes storage-backed mmap, lazy vs populated
  mappings, layer-by-layer offload and a memory watchdog.
- Its GitHub repository (`cpubyteofficial/LLM-Runner-Android`) contains only a
  README and release binaries: **no source, no license** (all rights reserved).
  The app is therefore not reusable and is not reverse engineered here. The
  documented ideas are implemented independently where they make sense.

## Other Android on-device engines found

Licenses come from each project's README/repository:

| Project | License | Notes |
|---|---|---|
| `jegly/OfflineLLM` | Apache-2.0 | llama.cpp + Vulkan, zero network permission, per-layer GPU offload |
| `whyisitworking/llama-bro` | Apache-2.0 | Kotlin SDK on llama.cpp, NPU/GPU/CPU, speculative decoding, documents, server |
| `ExperimentalMachines/openweights` | Apache-2.0 | llama.cpp + ExecuTorch, HF search, fit-before-download |
| `shubham0204/SmolChat-Android` | Apache-2.0 | Minimal llama.cpp chat app, good reference |
| `12ziyad/llmobi` | Apache-2.0 | App-store style model manager, one engine for many models |
| `PocketLLM/pocketllm-lite` | MIT | Flutter, llama.cpp via `llamadart` |
| `jegly/OfflineLLM` / `openweights` | Apache-2.0 | Both also have documented model-fit estimation |

Projects whose license was not confirmed in this pass (`ServLlama`,
`on-device-llm`, `OfflineOnDevice-LLM-Android`, `PocketLLM/Kimi-syl`) must be
checked before any code is reused.

## Decision

Rewriting llama.cpp's kernels in Rust would be slower to build and most likely
slower at runtime. The efficient split is:

- **llama.cpp (MIT) or the llama-bro SDK (Apache-2.0)** for tensor kernels.
- **Rust `lw-*` crates** for orchestration, GGUF inspection, expert/cache
  scheduling and residency control.
- **Kotlin** for Android UI, SAF file access and the JNI bridge.

The ideas worth adopting from the CPU BYTE documentation are platform
mechanisms, not kernels: SAF file descriptors handed to native code, populated
vs lazy mappings, layer prefetch/release and a memory watchdog. The watchdog
and idle unload already exist in Lenswright; the mapping control is now
implemented.

## Implemented in this pass

- `lw-mmap` (new crate): read-only model mapping with `Standard`
  (`MAP_POPULATE`) and `LowMemory` (demand paging + `MADV_RANDOM`) strategies,
  plus ranged `WillNeed` / `Sequential` / `Random` / `DontNeed` advice. `len`
  is clamped to the mapping end, an offset past the end is an error, and
  non-Unix targets validate and no-op. 3 tests.
- `lw-moe` gained an optional `mmap` feature with `MappedReader`, which serves
  expert bytes from the mapping and exposes `prefetch`/`release` for a layer
  range. The default build stays dependency-free. 7 tests with the feature.

Cross-checks: `cargo check --all-targets` passes for `x86_64-pc-windows-msvc`,
`aarch64-apple-darwin` and `x86_64-apple-darwin`; tests run on Linux.

## Reading the open-source engines

- `whyisitworking/llama-bro` is the strongest candidate: Apache-2.0, a real
  Kotlin SDK over llama.cpp published on Maven Central, with documented
  decision records (`docs/decisions.md`, over 250 decisions), NPU/GPU/CPU
  backends, speculative decoding, documents, a server module and a scripted
  fake engine for JVM tests. Its D30 record is titled "Load weights without
  mmap": the project deliberately chose not to mmap, which is worth reading
  before we default to mmap. Its D194 reads PDFs with the platform text API on
  Android 12+.
- `jegly/OfflineLLM` (Apache-2.0) is a compact llama.cpp app with Vulkan and
  per-layer GPU offload: a good reference for the layer split, not for a
  reusable SDK.
- `ExperimentalMachines/openweights` (Apache-2.0) pairs llama.cpp and
  ExecuTorch and documents fit-before-download from the GGUF header: close to
  what `lw-gguf` now does.
- `SmolChat-Android` (Apache-2.0) is the smallest readable llama.cpp chat
  reference (its native wrapper is the base of OfflineLLM too).
- `12ziyad/llmobi` (Apache-2.0) shows the one-engine-many-models product
  shape.

The practical conclusion is that writing a new inference kernel is the wrong
investment. Either adopt llama-bro as the Android kernel SDK (a large,
testable migration) or keep llama.cpp-omni and grow the Rust orchestration
(`lw-gguf`, `lw-mmap`, `lw-moe`). I recommend a time-boxed llama-bro spike
before more native code is written.

## Next steps

1. Pass a SAF `ParcelFileDescriptor` fd from Kotlin through JNI and map it in
   Rust (`MappedReader` over an fd), keeping the app's zero-copy intent.
2. Derive per-layer byte spans from `lw-gguf` tensor offsets and feed them to
   `prefetch`/`release` while a layer decodes.
3. Evaluate `llama-bro` as the Android kernel SDK (Apache-2.0, Maven Central)
   against the current hand-written JNI before writing more native code.
4. Benchmark any of the above on the V2415 with one 4B model; no benchmark
   exists yet.
