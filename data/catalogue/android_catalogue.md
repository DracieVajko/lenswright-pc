# Local AI Model Catalogue — Android

**Snapshot:** 2026-12-02  
**Scope:** general Android catalogue across total device RAM classes of 4, 6, 8, 12 and 16 GB. No specific phone/SoC assumed.

## Android RAM policy
Total device RAM is not available to the model. Android, launcher, camera, runtime and app buffers consume memory. The `free_ram_target_gb` field is a practical target for memory available to the inference process, not total phone RAM. Close other apps and expect thermal throttling.

| Total phone RAM | Practical model strategy |
|---|---|
| 4 GB | OCR, Whisper Tiny/Base, small image utilities; VLM only tiny models if runtime supports it |
| 6 GB | OCR, Whisper Base, small VLM experiments |
| 8 GB | Gemma 3n E2B, SmolVLM 500M, Whisper Small with care, SD 1.5 on suitable device |
| 12 GB | Quantized 2B–4B VLM experiments, SD 1.5; SDXL remains experimental |
| 16 GB | Larger quantized VLMs and SDXL experiments; still not equivalent to PC GPU |

## Compatibility labels
- **Native / documented:** official Android app or SDK path exists.
- **Port-dependent:** model may run through community native/ONNX/Vulkan port; APK and ABI must be checked.
- **Experimental:** conversion or custom app/runtime work required.
- **Not recommended:** footprint or lack of mobile runtime makes it a poor practical choice.

## Android tierlist by category

### Image generation
| tier | name | total_ram_class | free_ram_target_gb | download_gb | compatibility |
|---|---|---|---|---|---|
| S | Stable Diffusion 1.5 (pruned/mobile checkpoint) | 8–16 GB | 3 | 2.0 | Demonstrated Android project support; actual speed varies greatly by SoC/GPU and resolution. |
| S | SD 1.5 + LCM/LCM-LoRA | 8–16 GB | 3 | 0.2 | LoRA is an add-on, not a standalone generator; exact mobile support depends on app/backend. |
| C | SDXL (mobile experimental) | 12–16 GB | 6 | 6.9 | Android project publishes SDXL memory measurements; high resolution increases memory and latency. |

### Vision-language
| tier | name | total_ram_class | free_ram_target_gb | download_gb | compatibility |
|---|---|---|---|---|---|
| S | Gemma 3n E2B-it | 4–8 GB | 2.5 | 2.0 | Designed for edge/on-device multimodal use; confirm supported Android runtime and model packaging. |
| S | SmolVLM2 500M | 4–6 GB | 2 | 0.5 | Small architecture, but no universal one-tap Android runtime verified. |
| A | SmolVLM2 2.2B | 8–16 GB | 4 | 2.0 | Official model card reports 5.2GB GPU RAM for video inference; quantized Android use is an experiment. |
| A | Qwen3-VL 2B Instruct | 8–12 GB | 3 | 1.5 | Model exists; no universal native Android package assumed. |
| B | Qwen3-VL 4B Instruct | 12–16 GB | 5 | 2.8 | Experimental high-memory phone target; large image resolution and context add memory. |

### Transcription
| tier | name | total_ram_class | free_ram_target_gb | download_gb | compatibility |
|---|---|---|---|---|---|
| S | Whisper Tiny | 4 GB+ | 0.7 | 0.08 | Official whisper.cpp Android sample recommends tiny/base for phones. |
| S | Whisper Base | 4–6 GB | 1.2 | 0.15 | Official Android sample supports model selection and recommends tiny/base. |
| A | Whisper Small | 8–12 GB | 2.5 | 0.5 | Not the upstream example's recommended baseline; test device memory and thermal throttling. |

### OCR
| tier | name | total_ram_class | free_ram_target_gb | download_gb | compatibility |
|---|---|---|---|---|---|
| S | PP-OCRv6 Tiny | 4 GB+ | 0.5 | 0.02 | Tiny model is explicitly designed for edge deployment; direct Android integration still requires supported package. |
| S | PP-OCRv6 Small | 4–8 GB | 0.8 | 0.04 | Edge/mobile candidate; 50 languages documented for small/medium. |
| S | Google ML Kit Text Recognition (Latin + other scripts) | 4 GB+ | 0.3 | 0.02 | Native Android SDK; script-specific recognizers and model delivery options. |
| A | Tesseract 5 + traineddata | 4 GB+ | 0.3 | 0.05 | Lightweight CPU fallback; download only required language packs. |

### Upscaling and colorization
| tier | name | total_ram_class | free_ram_target_gb | download_gb | compatibility |
|---|---|---|---|---|---|
| A | Real-ESRGAN x4plus (mobile port) | 6–16 GB | 1.5 | 0.07 | Model is lightweight; Android compatibility depends on available native wrapper and Vulkan driver. |
| A | waifu2x (ncnn/Vulkan Android port) | 4–8 GB | 1 | 0.1 | Vulkan-capable devices may run ports; check APK provenance and ABI. |
| B | DDColor Tiny (converted/ported) | 8–16 GB | 2 | 0.1 | No turnkey official Android deployment verified. |

## Best practical Android picks
- **4 GB:** ML Kit OCR or Tesseract; Whisper Tiny; image generation generally not recommended unless the device is unusually capable and app supports it.
- **6 GB:** PP-OCRv6 Tiny/Small; Whisper Base; small VLM only after verifying runtime.
- **8 GB:** Gemma 3n E2B; SmolVLM2 500M; Whisper Small; SD 1.5 on supported Vulkan/CPU/GPU build.
- **12–16 GB:** Qwen3-VL 2B/4B and SmolVLM2 2.2B are experiments, not guaranteed installs; SDXL is also experimental.
- **Upscaling:** Real-ESRGAN and waifu2x weights are small, but a working Android native port is required.
- **Colorization:** DDColor Tiny exists, but official turnkey Android deployment was not verified; PC is the dependable route.

## Important caveats
A model being small does not prove that it runs on Android. A working runtime, model conversion, tokenizer/preprocessor support, accelerator delegate and compatible APK are also required. Snapdragon NPU support is device-specific; do not assume NNAPI/QNN acceleration on every Android phone.
