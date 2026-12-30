# LES engine: MiniCPM-V 4.7 35B-A3B on Android

Status 2026-12-09: engine built for arm64, not yet run on a phone. This is the
first 35B-class MoE path that is actually designed for a phone, and it is a
better starting point than writing a new MoE runtime from scratch.

## Why this model

OpenBMB's **MiniCPM-V 4.7 35B-A3B** is a 35.2B-parameter sparse MoE with about
3B active parameters, built on the Qwen3.5-MoE language backbone:

- 40 language layers, 256 routed experts per layer, 8 routed + 1 shared per
  token; every fourth layer is full attention, the rest are Gated DeltaNet
  linear attention.
- 27-layer SigLIP vision tower with early visual-token compression (4x/16x),
  262,144-token native context.
- Apache-2.0 weights and app code; the runtime fork `llama.cpp-omni` is MIT.

It is the same class of model as Qwen4-35B-A3B, but OpenBMB ships the missing
piece: **Lookahead Expert Scheduling (LES)** and an Android demo.

## What LES does

The routed experts are stored in the GGUF, expert-major (each expert's
gate/up/down weights are byte-contiguous). During decode:

1. The real router selects the experts for the current layer.
2. The **next** layer's router is applied to the current layer's post-attention
   hidden state to predict its likely experts (one small GEMV, no extra model).
3. Predicted experts are read from flash into free slots while the current
   layer computes.
4. Computation always uses the real router output. A wrong guess costs a read,
   never accuracy; a miss is fetched on demand.

This overlaps SSD latency with compute, which is the whole trick. It is not
"lock the router to a fixed expert subset" and it does not change the output.

Measured by OpenBMB:

| Device | Mode | Decode | Memory |
|---|---|---|---|
| iPhone 18 Pro Max 12 GB | full LES + DSpark | 20.51 tok/s | 4.23 GiB Metal in memory-saver |
| iPad Pro 11 M4 16 GB | full LES + DSpark | 17.39 tok/s | — |
| iPhone 18 Pro Max 12 GB | baseline SSD, no LES | 3.38 tok/s | — |

The "3 GB" headline is the working set in the best case. The demo README
recommends **≥12 GB device RAM** and **~17 GB free storage**; an 8 GB phone
falls back to a smaller expert cache and is considerably slower. The V2415 has
11.6 GB RAM, so it is just below the recommendation but still worth measuring.

## Model files

The phone needs the **LCO repack**, not the standard GGUF. Standard llama.cpp
cannot read it: the routed experts are expert-major and described by an
`les.moe.descriptor` metadata entry.

| File | Size | Source |
|---|---|---|
| `LCO-MiniCPM-V-4_7-35B-A3B-mix_q3gud_im.gguf` | ~14.4 GB | `LComni/LCO-MiniCPM-V-4.7-35B-A3B-gguf` on Hugging Face |
| `mmproj-model-f16.gguf` | ~1.1 GB | same repository |

Put both in `models/minicpm-les/` (Android app external files dir):

```
Android/data/eu.odysseus.diffusion/files/models/minicpm-les/
  LCO-MiniCPM-V-4_7-35B-A3B-mix_q3gud_im.gguf
  mmproj-model-f16.gguf
```

The standard quants (`Q4_0` 19.7 GB, `Q4_K_M` 21.2 GB) are for desktop/server,
not the phone runtime.

### Smaller fallback: MiniCPM-V 4.7 1B

The same engine handles the dense 1B sibling:

| File | Size | SHA-256 |
|---|---|---|
| `MiniCPM-V-4_7-1B-Q4_K_M.gguf` | 672 MB | `f18f5947…` |
| `mmproj-model-f16.gguf` | 1.11 GB | `fb9cc047…` |

Total ~1.8 GB, recommended ≥4 GB RAM. It is the practical choice for an 8 GB
phone and a good smoke test for the engine before downloading 16.6 GB. The
catalogue exposes it as **MiniCPM-V 4.7 1B**; the Tools screen has a **Run LES**
box that uses whichever MiniCPM model is installed.

## What is built in this repository

`android/tools/build_llama_omni.ps1` clones `OpenBMB/llama.cpp-omni` at
`a64932e`, applies the Android portability patch in
`android/tools/patches/llama-omni-android-fnocache.patch`, builds a **static**
`llama-mtmd-cli` with NDK 27 and strips it.

Measured result:

- `libllamomni.so`: **7.01 MB**, NEEDED only `libm.so`, `libdl.so`, `libc.so`.
- The same source builds and runs on Linux; `--help` exposes
  `--moe-slot-bank`, `--moe-experts`, `--moe-k-prefill`, `--moe-k-decode`,
  `--mmproj`.
- Packaged into `jniLibs/arm64-v8a/libllamomni.so` (gitignored, like
  `libsd.so` and `libffmpeg.so`).

## API

The app exposes an experiment surface, independent of the UI:

- `GET /v1/les/models` — engine status plus installed model folders.
- `POST /v1/les/generate` (Android only; the PC app no longer writes text itself)
  ```json
  {
    "model": "minicpm-les",
    "prompt": "Describe this image briefly.",
    "max_tokens": 128,
    "slots": 16,
    "context": 4096,
    "threads": 4,
    "temperature": 0.2,
    "depth": 1
  }
  ```
  Returns `{ text, elapsed, model, engine: "llama.cpp-omni-les" }`.

The wrapper runs the CLI as a child process, so a native abort kills the
generation, not the server. `--no-mmap` and `--no-repack` are the defaults;
`--log-file` keeps llama.cpp logs out of the stdout that becomes `text`.

The same call is available without curl: **Tools → Run LES**. It picks the
first installed MiniCPM model, takes a slot count (`16` by default), shows the
answer and, when llama.cpp prints it, the decode tok/s.

## Tuning knobs

| Knob | Default | Effect |
|---|---|---|
| `--moe-slot-bank N` | 16 | Resident experts per layer; RAM grows linearly. Must be ≥ 8. |
| `LLAMA_MOE_LOOKAHEAD_PREFETCH` | 1 | Arms LES. |
| `LLAMA_MOE_LOOKAHEAD_PREFETCH_DEPTH` | 1 | Layers to look ahead; deeper hides more I/O but needs more slots. |
| `--moe-slot-bank 8` | — | Minimum; lowest RAM, most stalls. |
| `--moe-slot-bank 32` | — | ~1.8 GB of expert slots for this model; smoother if RAM allows. |
| `--ctx-size` | 4096 | KV cache grows linearly; 4K is the demo default. |

## Verification performed without a phone

- Built the static arm64 engine and the Linux equivalent.
- Ran the Linux `llama-completion` (same common CLI/log code) with a
  135M SmolLM2 Q4_K_M: exit 0, decode logged at **170.33 tok/s** on 4 threads.
- Ran the Linux **multimodal** `llama-mtmd-cli` with SmolVLM2-256M Q4_K_M +
  mmproj on an 800x400 test image. It answered:
  `The image displays a white background with bold black text that reads
  "LENSWRIGHT 2026 TEST IMAGE".` This validates the `-m` + `--mmproj` +
  `--image` path and the stdout shape (`cleanOutput` returns the sentence).
- Confirmed the real stdout shape in conversation mode is
  `user\n<prompt>\nassistant\n<answer>\n\n> EOF by user`. `cleanOutput` now
  extracts only the assistant answer, and `parseDecodeTps` takes the last
  `tokens per second` line (decode, not prompt eval). Both are unit-tested.
  `llama-mtmd-cli` did not print timing lines in this build, so `decode_tps`
  may be null; `elapsed` is always reported.
- The 35B/1B MiniCPM weights were downloaded and SHA-256 verified; running them
  on this PC was skipped because another 16 GB `llama-server` was already
  resident and the host had only ~5 GB free. Phone run remains the next step.

## Device results on the V2415 (2026-12-09)

The 0.9.2 build passed the full 24-check device suite (install, server, sidebar,
FFmpeg, voices, MCP, jobs, compatibility, OCR, image generation, harmonize,
upscale, colorize, inpaint, outpaint, img2img edits) **before** the LES runs.

Then the LES experiments were tried on the same phone:

1. **Liquid Fusion VL 2B + `libllamomni.so`.** The child process crashed with
   `SIGSEGV` (null pointer) in `common_sampler_init` after the model failed to
   load; the app process disappeared and adb dropped. The crash is upstream:
   `mtmd-cli.cpp` calls `common_sampler_init(model, …)` before checking
   `if (!model || !lctx)`.
2. **MiniCPM-V 4.7 1B.** The first run failed honestly with
   `MoE experts path and slot bank size must be set together` (the slot bank
   flag is invalid for a dense model). The retry without the flag loaded the
   model and then the **phone rebooted**: `adb` dropped and `/proc/uptime` came
   back at ~10 s.

A userspace process cannot reboot Android by itself, so the reboot points to a
kernel/driver or watchdog problem under the combined storage and CPU load, not
to a bug we can fix in the wrapper. Until the cause is known:

- Do **not** run LES on the V2415 unattended.
- The 35B LCO model is not viable on this phone yet; the 1B is the only
  candidate for a supervised retry.
- The Tools **Run LES** button now asks for confirmation and says the phone may
  restart.
- Dense models run with mmap and repack; only MoE runs use `--no-mmap
  --no-repack --moe-slot-bank`.

## Risks and unknowns

- **Not run on the V2415 yet.** The engine is built, not validated.
- Android LMK may kill the CLI under memory pressure; a 16.6 GB model plus a
  1.5–2 GB slot bank on an 11.6 GB phone needs care.
- First load of a 14.4 GB file takes time; use fast internal storage.
- The 14.4 GB download is not bundled and is not in the default catalogue.
- QNN acceleration is for the *vision tower* on Snapdragon; the language model
  still runs on the CPU with LES. The V2415's SoC determines whether QNN applies.

## Next experiment

1. Push both files to `models/minicpm-les/`.
2. `curl http://127.0.0.1:8101/v1/les/models` — confirm the pair is found.
3. Generate with `slots: 8`, then `16`, then `32`; record decode tok/s and peak
   RSS (or `dumpsys meminfo`).
4. Compare with the TensorFold Qwen4 number; keep whichever is stable.
