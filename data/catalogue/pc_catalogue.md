# Local AI Model Catalogue — PC

**Snapshot:** 2026-12-02  
**Scope:** local image generation/editing, upscaling/restoration, transcription, VLM, OCR/document AI, colorization, segmentation and related image utilities.

## Reading the tiers
- **S:** strongest practical default in its category, not necessarily the absolute best benchmark score.
- **A:** strong specialist or good alternative.
- **B:** useful with constraints, older ecosystem, or more experimental deployment.
- **C:** niche/experimental or poor fit for typical consumer hardware.

Tier is a curated recommendation, not a universal benchmark ranking. A model's suitability depends on image resolution, context length, precision, backend, drivers and workload.

## Hardware profiles considered
- NVIDIA laptop GPU profile: RTX 3060 Laptop, 6 GB VRAM.
- AMD mini-PC profile: Ryzen 7 8845HS / Radeon 780M, system RAM shared with iGPU. 32 GB system RAM is a planning target, not a dedicated VRAM pool.
- For both, CPU offload and Vulkan/ROCm support vary by model/runtime. No throughput claims are made without device-specific tests.

## Important sizing rules
- `download_gb` is a planning estimate or a specifically identified file/repository size. Read `download_note`.
- RAM/VRAM figures are conservative planning estimates, not official vendor minimums unless explicitly stated.
- Quantized Q4/Q5/Q8 files are not interchangeable with BF16/FP16 checkpoints.
- For diffusion, total pipeline includes text encoders, VAE, transformer/UNet and sometimes multiple components.
- `unknown` is preferable to a fabricated value.

## PC tierlist by category

### Image generation and editing
| tier | name | download_gb | vram_min_gb | ram_min_gb | license |
|---|---|---|---|---|---|
| S | FLUX.2 Klein 4B | 7.75 | 8 | 16 | Apache-2.0 |
| S | Z-Image-Turbo | 32.9 | 12 | 24 | Apache-2.0 |
| A | Stable Diffusion 1.5 | 2.1 | 4 | 8 | CreativeML Open RAIL-M (check each checkpoint) |
| A | Stable Diffusion XL Base 1.0 | 6.9 | 8 | 16 | OpenRAIL++ (read model card) |
| B | Stable Diffusion 3.5 Medium | 5.0 | 8 | 16 | Stability AI Community License (review terms) |
| A | FLUX.1 Schnell | 23.8 | 12 | 24 | Apache-2.0 |

### Vision-language
| tier | name | download_gb | vram_min_gb | ram_min_gb | license |
|---|---|---|---|---|---|
| S | Qwen3-VL 8B Instruct | 5.0 | 8 | 10 | Apache-2.0 for applicable Qwen3-VL release; confirm exact variant card |
| A | Qwen3-VL 4B Instruct | 2.8 | 4 | 6 | Apache-2.0 (verify exact model card) |
| A | SmolVLM2 2.2B Instruct | 2.0 | 3 | 5 | Apache-2.0 |
| A | Gemma 3n E2B-it | 3.0 | 3 | 5 | Gemma Terms of Use |

### Transcription
| tier | name | download_gb | vram_min_gb | ram_min_gb | license |
|---|---|---|---|---|---|
| S | Whisper large-v3-turbo | 1.6 | 2 | 4 | MIT |
| A | Whisper Small | 0.5 | 1 | 2 | MIT |
| S | Qwen3-ASR 0.6B | 1.88 | 2 | 4 | Apache-2.0 |
| S | Parakeet TDT 0.6B v3 | 2.4 | 2 | 4 | CC-BY-4.0 |

### OCR and document understanding
| tier | name | download_gb | vram_min_gb | ram_min_gb | license |
|---|---|---|---|---|---|
| S | PP-OCRv6 tiny/small/medium | 0.05 | 0.5 | 1 | Apache-2.0 (project; verify model assets) |
| S | PaddleOCR-VL 0.9B | 1.8 | 6 | 8 | Check exact PaddleOCR-VL model card and assets |
| A | HunyuanOCR-1.5 | 2.0 | 6 | 8 | Tencent Hunyuan Community License |
| A | Tesseract 5 OCR | 0.05 | 0 | 0.2 | Apache-2.0 |

### Upscaling and restoration
| tier | name | download_gb | vram_min_gb | ram_min_gb | license |
|---|---|---|---|---|---|
| S | Real-ESRGAN x4plus | 0.07 | 1 | 2 | BSD-3-Clause (code; check weights/source terms) |
| S | Real-ESRGAN x4plus Anime 6B | 0.02 | 0.5 | 1 | BSD-3-Clause (code; verify model asset terms) |
| A | waifu2x-ncnn-vulkan | 0.1 | 0.5 | 1 | MIT (project; check model assets) |
| A | SwinIR | 0.1 | 2 | 2 | Check repository/model weight terms |
| A | SUPIR | 10.0 | 16 | 32 | Research/non-commercial restrictions may apply; inspect repository and each dependency |

### Colorization
| tier | name | download_gb | vram_min_gb | ram_min_gb | license |
|---|---|---|---|---|---|
| S | DDColor (Large / Tiny) | 0.3 | 2 | 4 | Check official repository and checkpoint terms |
| A | DeOldify (Artistic / Stable) | 1.0 | 4 | 8 | MIT code; verify pretrained model/data terms |

### Other vision utilities
| tier | name | download_gb | vram_min_gb | ram_min_gb | license |
|---|---|---|---|---|---|
| A | CodeFormer | 0.3 | 1 | 2 | NTU S-Lab License 1.0 / check repo terms |
| A | GFPGAN | 0.35 | 1 | 2 | Apache-2.0 code; check model asset provenance |
| S | SAM 2 | 0.4 | 4 | 4 | Apache-2.0 |
| A | Florence-2-base / large | 1.5 | 2 | 3 | MIT (model card) |
| A | BRIA RMBG 2.0 | 1.0 | 2 | 4 | BRIA license; commercial use may require conditions/license |

## Suggested install order for the target PC hardware
1. PP-OCRv6 + Tesseract fallback.
2. Whisper large-v3-turbo (or Whisper Small for lower latency) and Parakeet TDT v3 for European-language comparison.
3. Qwen3-VL 4B Q4 first; attempt 8B only with careful offload/context limits.
4. Real-ESRGAN x4plus + anime model; then CodeFormer/GFPGAN if face restoration is needed.
5. SD 1.5 for RTX 3060 6GB; SDXL only with memory optimizations.
6. FLUX.2 Klein 4B / Z-Image Turbo only after confirming quantized workflow and memory budget.

## Source and verification policy
Each record has an official download/model page, code/runtime link, verification note and date. Some model memory figures and file footprints are planning estimates, not vendor guarantees. Licenses must be reviewed for the exact checkpoint, adapter, quantization and commercial use.
