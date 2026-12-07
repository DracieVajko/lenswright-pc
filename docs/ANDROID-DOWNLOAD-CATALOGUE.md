# Android download catalogue verification

Checked 2026-12-03 with `HEAD` requests against every literal download URL in
`ModelCatalog.kt`. All remaining file URLs return **200**. Whisper URLs are
built from the `ggerganov/whisper.cpp` base and were checked separately.

## Removed entries and why

| Asset | Reason |
|---|---|
| `sd15-turbo-onnx` | `stabilityai/sd-turbo` has no ONNX files. Community exports are SD 2.1 (1024-dim text embeddings) or CUDA-only, while `LcmOnnxEngine` expects SD 1.5 (768-dim, 77 tokens). Repointing would still fail. |
| `paddleocr-v4` | No Android OCR engine uses it, and the upstream `PaddlePaddle/PaddleOCR` paths returned 401. |
| `moondream2-gguf` | `vikhyatk/moondream2` no longer has `text-model-f16.gguf` (404). The current GGUF repo uses different filenames and is ~3.7 GB; llama.cpp VLM support is unverified. |
| `phi3.5-vision-gguf` | Microsoft's GGUF repo returned 401 (gated); the catalogue has no gating UI. |
| `hyper-sd15-1step-lora` | A LoRA file, not a standalone model; the app has no LoRA loader. |

The alias entries for `sd15-turbo-onnx` and `hyper-sd15-1step-lora` were removed
from both `data/catalogue/aliases.json` and the Android asset copy.

## Corrected metadata

- `lcm-sd15-onnx`: the external `unet/model.onnx_data` is 3.2 GiB, so the model
  is ~3.9 GiB, not 2.4 GiB.
- `lcm-dreamshaper-int8-onnx`: sizes match the HuggingFace LFS objects.
- Whisper: exact sizes from HuggingFace LFS metadata (full turbo 1.55 GiB,
  large-v3 2.95 GiB, medium 1463 MiB, small 465 MiB, base 141 MiB,
  tiny 74 MiB).
- `realesrgan-x4plus-anime-6b`: uses the anime `.param`/`.bin` inside the same
  official NCNN zip, not a separate download. `pickWeights()` now prefers the
  anime weights when the directory name contains `anime`.
- `ddcolor-artistic` 935 MiB, `deoldify-artistic` 243 MiB, Gemma 4 E2B 3.2 GB.

## Integrity

SHA-256 pins were added from HuggingFace LFS metadata for:

- Whisper full large-v3-turbo, large-v3, q5_0, medium, small, base and tiny;
- Liquid Fusion VL 2B Q4_K_M + mmproj (downloadable; `runtime_pending` because
  LFM3-VL support is still in llama.cpp upstream review);
- LCM Dreamshaper v7 ONNX and INT8 ONNX files;
- SmolVLM2 500M GGUF + mmproj;
- Gemma 4 E2B;
- DDColor and DeOldify ONNX;
- Xiaomi-OCR-0 (the old pin was wrong and would have rejected a correct file);
- the Real-ESRGAN NCNN release zip.

The downloader verifies each hash before the file counts as installed. A stale
pin fails loudly instead of activating different weights.

## Error messages

- 401/403: tells the user to add a HuggingFace token, accept the licence, or
  choose an ungated model.
- 404: says the catalogue URL is stale.
- A socket abort after cancellation is now reported as `CANCELLED`, not
  `FAILED`.

## Regression guard

`pc/tests/test_android_catalog_hygiene.py` fails if a known-broken URL, a
removed asset id, or the old Xiaomi hash is reintroduced.

## Obsolete downloads

Removed catalogue entries leave their old directories on disk. The Models tab
now shows an **Obsolete downloads** section with a per-folder Delete action, so
stale weights can be reclaimed without a file manager.

## Still unverified

No Android device was attached, so no download was completed end to end and no
model was loaded. The statuses above are HTTP and metadata checks, not runtime
validation.
