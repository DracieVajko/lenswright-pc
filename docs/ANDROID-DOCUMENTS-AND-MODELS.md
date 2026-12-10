# Android documents and GGUF models (2026-12-10)

Android-only notes. The PC side is unchanged.

## GGUF models added to the catalogue

All four are `kind = les`, `engine = llama.cpp-omni`, and were marked
**experimental** until one ran on the phone. Every file URL was HEAD-verified
(HTTP 200 + Content-Length) on 2026-12-10.

| Catalogue id | Files (Q4_K_M + mmproj) | Download | Device status |
|---|---|---|---|
| `deepseek-v4-pro-4b-heretic` | DeepSeek-V4-Pro Qwen3.5 4B heretic Q4_K_M 2.78 GB + mmproj Q8_0 0.37 GB | 3.15 GB | not run yet; the 9B sibling proves qwen35 text support |
| `deepseek-v4-pro-9b-heretic` | DeepSeek-V4-Pro Qwen3.5 9B heretic Q4_K_M 5.78 GB + mmproj Q8_0 0.62 GB | 6.40 GB | **text generation validated on the V2415**; mmproj vision not wired |
| `nemotron-3.5-bolt-e4b` | Nemotron 3.5 Bolt E4B UD-Q4_K_XL 5.06 GB + mmproj Q8_0 0.56 GB | 5.62 GB | not run yet |
| `qwythos-9b-mythos` | Qwythos 9B Mythos Q4_K_M 5.63 GB + mmproj F16 0.92 GB | 6.55 GB | not run yet |

Sources:
`mradermacher/DeepSeek-V4-Pro-Qwen3.5-4B-UNCENSORED-heretic-GGUF`,
`mradermacher/DeepSeek-V4-Pro-Qwen3.5-9B-UNCENSORED-heretic-GGUF`,
`unsloth/NVIDIA-Nemotron-3.5-Bolt-E4B-GGUF`,
`empero-ai/Qwythos-9B-Claude-Mythos-5-1M-GGUF`.

The 9B DeepSeek run used the new resident `liblwllama.so` engine, not
`libllamomni.so`: the GGUF loaded, the qwen35 chat template applied, and the
model produced a reasoning block plus a Slovak answer. The catalogue entry is
now `runtimeAvailable = true` with a note that vision is not wired yet.

## Documents

`DocumentText` (pure Kotlin, JVM-tested):

- **Extract**: txt, md, csv, tsv, json, xml, html, yaml, ini, srt, vtt, log,
  docx, pptx, xlsx, odt/ods/odp.
- **Create**: txt, md, csv, json, docx (real OOXML package) and pdf (minimal
  valid multi-page PDF with Helvetica text).

Additional chat attachment paths:

- **PDF text layer** through PDFBox-Android (`PdfText.kt`) before any OCR.
- **Screenshots/photos** through offline ML Kit Latin OCR (`ImageText.kt`).
  The model receives the recognised text; the mmproj/VLM pixel path is not
  wired into the JNI engine yet.
- **DOCX/PPTX/XLSX/ODF/TXT** through `DocumentText`.

UI:

- Tools → **Local AI** → *Open local chat & documents*.
- Pick any installed GGUF, inspect its GGUF metadata and memory verdict, load
  it, chat with streaming, attach a document/image, and save an answer as TXT,
  Markdown, DOCX or PDF. Saved files land in `Download/Lenswright` through
  `OutputStore`.
- The chat stores conversations as JSON under the app's files directory.

API routes remain available:

- `POST /v1/documents/extract` - multipart `file` or JSON
  `{file|image|data: base64, filename, password, language}`. Text/office formats
  use `DocumentText`; images and scanned PDF pages go through Xiaomi-OCR-0.
- `POST /v1/documents/create` - JSON
  `{format, title, text, filename?, request_id?}`. The generated file is
  written to the output store and its metadata returned.

## LLM Runner by CPU BYTE

Checked 2026-12-10 by pulling the installed APK and inspecting its manifest,
resources, DEX and native exports:

- model I/O uses a detached SAF file descriptor;
- four load modes (Standard, Low Memory, Layer offload, Flash-MoE);
- automatic thread/context/batch policy from RAM and GGUF metadata;
- model hub, chat history, thinking mode, diagnostics and memory watchdog.

Its GitHub repository contains only a README and release APKs: **no source and
no license** (all rights reserved). No code, resource or asset was reused. The
inspection supplied behavior and architecture evidence; the independent
implementation is described in `ANDROID-ENGINE-RESEARCH.md`.

## Next steps

1. Wire `--mmproj`/mtmd into `liblwllama.so` so images reach the VLM instead of
   OCR only.
2. Pass a SAF fd directly to the native loader (`llama_model_load_from_file_ptr`)
   and keep the cache-copy fallback only for non-zero offsets.
3. Run the 4B DeepSeek, Nemotron 3.5 Bolt and Qwythos 9B on the V2415 and mark
   them validated or remove them.
4. Measure load time, tok/s and peak PSS per model in this document.
5. Consider per-model quant variants instead of one Q4_K_M entry per model.
