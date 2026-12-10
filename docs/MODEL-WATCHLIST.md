# Model watchlist

Models that are announced but not yet usable, and the runnable alternative
that is used in the meantime. Checked manually from time to time; this file is
the record of the last check.

## Qwen-SVG (QwenLM) - waiting for weights

- Source: <https://github.com/QwenLM/Qwen-SVG>
- Homepage: <https://qwen.ai/blog?id=qwen-svg>
- Last checked: **2026-12-10**
- Status: the repository contains only `README.md`, `README.zh-CN.md` and the
  technical report PDF. No model weights, no inference code, no license, no
  parameter count and no API.
- What it is: one code representation (SVG plus cosine audio elements) for
  images, video, text and audio.
- Decision: do not integrate or catalogue it until weights, inference code and
  a license exist. Do not guess a file name or size.

How to re-check:

```powershell
curl.exe -sL https://raw.githubusercontent.com/QwenLM/Qwen-SVG/main/README.md |
  Select-String -Pattern 'weights|checkpoint|license|inference|download'
curl.exe -s "https://huggingface.co/api/models?search=Qwen-SVG"
```

When a checkpoint appears, record the exact repo, file, size, license and
SHA-256 here before adding it to `ModelCatalog`.

## Unlimited-SVG (Baidu) - runnable, PC GPU only

- Project: <https://unlimited-svg.github.io/>
- Code: <https://github.com/baidu/Unlimited-SVG>
- Weights: <https://huggingface.co/baidu/Unlimited-SVG>
- License: MIT (repository).
- What it is: image-to-SVG redrawing. DeepSeek-OCR-derived encoder compresses a
  2048 x 2048 image into 1024 vision tokens; a MoE decoder activates about
  0.5B parameters per token and can emit 10k+ SVG tokens.
- Requirements: x86-64 Linux, `uv`, a BF16-capable NVIDIA GPU. The reference
  launch is Transformers or vLLM.
- Platform verdict: **PC only**. There is no Android/arm64 build, no GGUF, and
  the reference stack is CUDA. It is not added to the Android catalogue.

## What runs on both platforms today

The practical alternative is to let the already-supported local GGUF models
write SVG and to sanitize the result before saving:

- Android: `SvgSanitizer` + *Save as SVG* in the local chat
  (`LocalLlmActivity`).
- PC: `POST /v1/documents/svg` (`lw-server::svg`), which sanitizes and stores
  the file.

Both remove scripts, event handlers, remote references, embedded HTML and
unsafe CSS, and keep presentation markup (paths, gradients, groups, animation).
This is output handling, not a replacement for a dedicated image-to-SVG model;
Unlimited-SVG would be the PC upgrade once it is wired into the Rust server.
