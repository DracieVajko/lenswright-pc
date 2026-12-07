# Unsloth Studio analysis (read-only) and Lenswright inspiration map

**Date:** 2026-12-06  
**Target:** Unsloth Studio Desktop installed on this PC  
**Mode:** read-only static inspection; nothing was changed in the Unsloth installation.  
**Licence boundary:** Unsloth Studio is **AGPL-3.0-only**. This document records
observed behavior and product ideas only. No Unsloth code, assets or strings may
be copied into Lenswright; any future implementation must be written
independently from Lenswright's own design.

## What was inspected

- `C:\Users\DracieVajko\.unsloth\studio\tauri.log` (runtime log)
- `C:\Users\DracieVajko\.unsloth\studio\unsloth_studio\Lib\site-packages\studio\`
  - `backend\routes\*.py` (route inventory, read-only)
  - `backend\routes\__init__.py`, `sidebar_sections.py`
  - `INFERENCE_ENGINES.md`, `MCP.md`, `PDF_OCR.md`
  - `frontend\` (shipped dist + smoke harnesses)
- Directory layout of the studio home (`outputs`, `exports`, `transcripts`,
  `images`, `videos`, `library`, `rag`, `runs`, `data-designer`, `auth`).

No REA MCP tools were available in this session, so no binary/decompilation
workflow was run. The source and docs above are shipped alongside the app, which
is enough for a product-level comparison.

## Observed architecture

| Layer | Observation |
|---|---|
| Desktop shell | Tauri (Rust) with a bundled frontend in `studio\frontend\dist` |
| Backend | Python 3.13 FastAPI/uvicorn process, launched by the desktop shell |
| State | SQLite databases: `studio.db`, `auth\auth.db`, `rag\rag.db` |
| Auth | Local accounts, bootstrap admin, desktop secret exchange, LAN-access toggle, optional Cloudflare tunnel |
| Models | Local inventory scanning plus HF downloads; optional vLLM/SGLang engines installed into separate environments |
| Inference | llama.cpp bundled, optional vLLM/SGLang, audio.cpp/whisper.cpp, video routes |
| Training | Unsloth fine-tuning, dataset scanning, data recipes, training history, VRAM budget, export |
| Extensibility | MCP servers (Blender, Unity, Unreal, Godot, Figma, Roblox), skills, computer use, sandbox capability |
| Knowledge | RAG database, research runs, YouTube ingestion |

The route list alone is large: training, models, inference, video, datasets,
auth, data recipes, export, chat history/export, providers, MCP, skills,
computer use, RAG, research, YouTube and OpenAI fine-tuning.

## Capabilities worth drawing inspiration from

Ordered by value to Lenswright, not by Unsloth's own priority.

1. **Unified local model inventory.** Unsloth lists models from its own folder,
   the HF cache, LM Studio, Hermes and Ollama in one picker. Lenswright already
   has PC/Android catalogs; a read-only “Import local model” scan of LM Studio,
   Ollama and the HF cache would make Lenswright the single front door for
   weights the user already owns.
2. **Persistent job store with progress and queue.** Unsloth keeps jobs,
   downloads, generations and training runs in a database and exposes progress
   after refresh. Lenswright's `/v1/jobs` is in-memory and bounded. A durable
   SQLite job store would let console/job history survive restarts, matching the
   UI state policy already planned.
3. **Optional inference-engine manager.** vLLM/SGLang are installed, cancelled,
   repaired, removed and restored as separate environments with locked profiles.
   Lenswright's runtime packaging is close; the useful addition is a per-engine
   install/repair/rollback UI with honest indeterminate progress.
4. **Model precision and parallelism controls.** Model-default/BF16/FP16/4-bit/
   INT8/FP8 and tensor/pipeline/data modes are explicit and validated before
   unloading the current model. Lenswright exposes backends; these controls
   belong in the compatibility layer only where the runtime supports them.
5. **Export pipeline.** Checkpoint export to GGUF, safetensors and downstream
   apps (LM Studio/Ollama/HF) is a first-class workflow. Lenswright has
   conversion tools but no guided export flow.
6. **Chat organization.** Projects, folders, custom sidebar sections, prompt
   queue, chat export and reasoning transcripts are UI ideas directly relevant
   to Lenswright's Outputs/console organization.
7. **MCP server manager with per-tool approval.** A managed list of external
   tools with enable/test/approval and explicit “runs outside the sandbox”
   warnings. Lenswright has no MCP client UI yet.
8. **Data recipes.** LLM-generated or cleaned datasets with per-column progress
   and a dataset viewer. Useful for a future “prepare my recordings/documents”
   workflow.
9. **RAG knowledge base.** Local documents, embeddings and retrieval with the
   transcript/document outputs Lenswright already produces.
10. **Scheduled tasks and research runs.** Lenswright has a task scheduler;
    Unsloth adds run history and a research pipeline around it.
11. **Honest indeterminate progress.** When byte totals are unknown, Unsloth
    keeps the bar indeterminate instead of inventing percentages or ETA. This
    matches Lenswright's evidence rules and should be the default.
12. **Desktop auth pattern.** Bootstrap admin + desktop secret exchange +
    LAN toggle. Lenswright currently uses an optional bearer token; a local
    account flow is a later option, not a reason to weaken the current one.

## What not to copy

- **Code or UI assets:** AGPL-3.0-only; copying would impose AGPL on Lenswright
  (MIT). Reimplement independently.
- **Giant route modules:** `inference.py` alone is ~2.5 MB and `models.py`
  ~217 KB. Lenswright's split by capability is healthier.
- **Automatic privileged defaults:** MCP/computer-use tools that can run code
  outside the sandbox need explicit consent and per-tool limits.
- **Printed bootstrap credentials:** Lenswright's token-based access is simpler;
  do not introduce default passwords.
- **Bundling a second full ML stack:** Lenswright's “Core starts without Torch/
  Diffusers/Transformers” rule stays.

## Proposed Lenswright follow-ups (not implemented)

| Idea | Where | Priority |
|---|---|---|
| Import local models from LM Studio/Ollama/HF cache | PC + Android remote picker | high |
| Durable SQLite job/console store | PC server, Android tasks | high |
| Guided export (GGUF / safetensors / downstream app) | PC WebUI | medium |
| MCP server manager + approvals | PC agent tools | medium |
| Projects/folders + prompt queue for chat | PC WebUI | medium |
| RAG over Outputs | PC | medium |
| Engine install/repair/rollback panel | runtime packages UI | medium |
| Data recipe (dataset cleaning) | PC | low |

These are product ideas only. Each needs its own design doc and evidence before
implementation.

## Deep dive: downloads, engines and local inventory (read-only)

This section records how Unsloth Studio manages model files and serving engines,
because those are the parts most worth reimplementing independently.

### Model downloads

Observed in `backend/hub/` (huggingface_hub based):

- Weights live in the standard HF cache; Studio keeps its own **manifest v2**
  next to it with expected files, variants, verification results and a
  completion marker. Legacy v1 manifests are migrated with size limits and a
  settle delay.
- Downloads run in a **separate worker process**, not the API process. The
  worker has a parent-death watchdog, an orphan reaper at boot, a speed pacer,
  and a bounded number of parallel file workers.
- The transport is chosen explicitly: **HTTP or Xet**. Capability reporting says
  whether each works, why not, what "auto" would pick, whether HTTP has a file
  size ceiling, and whether partial files are resumable for the installed hub
  version.
- The file list for large pipeline repos is staged in a temp JSON file rather
  than passed on the command line.
- Downloads are scoped to an account, cancellable, and refused while the model
  is being loaded. Progress is exposed through job-status endpoints.
- Local inventory scans HF caches, LM Studio, Hermes, Ollama stores and custom
  scan folders, with memoized scans and explicit "not installed" rows.

### Serving engines

Observed in `core/inference/engine_install.py` and `routes/engines.py`:

- Optional engines (vLLM, SGLang) live in **separate Python environments** under
  `engines/`, each with locked requirement profiles per torch/CUDA flavour.
- APIs: list, install (with repair), cancel, remove, rollback, and (Windows)
  delete the private WSL environment.
- A lease/reap model: a crashed engine holds a lease until reaped, which blocks
  repair/removal and is handled explicitly.
- Per-model settings include precision (`auto/bf16/fp16/int4/int8/fp8`) and
  parallelism (`tensor/pipeline/data`) with GPU selection and validation before
  unloading the current model.
- Progress stays indeterminate when byte totals are unknown; the UI never
  invents percentages or ETA.

## What Lenswright applied now

`pc/unified/download_transport.py` now reports HTTP/Xet availability, the reason
when unavailable, the resolved auto transport, the HTTP size ceiling, whether
partials are resumable for the installed `huggingface_hub`, and the hub version.
It is exposed at `GET /v1/models/transports` and covered by
`pc/tests/test_download_transport.py`. `preflight_bytes()` additionally checks
disk space and refuses when no transport can carry the largest file;
`POST /v1/models/preflight` exposes it, `start_install` calls it before writing
anything, and the install route maps a refusal to 409. The WebUI preflights on
click and shows the transport line in Models. Covered by
`pc/tests/test_download_preflight.py`. This is a new, independent implementation
of the capability idea; no Unsloth code was copied.

Everything else in this document remains a proposal.
