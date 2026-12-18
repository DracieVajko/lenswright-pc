# Lenswright — PC server

FastAPI server with an OpenAI-compatible API and a single-file WebUI.

## Quick start (Windows)

```powershell
cd pc
python -m venv .venv
.venv\Scripts\activate
pip install -r requirements.txt
copy models.json.example models.json      # adjust if needed
python download_models.py --list          # optional: inspect models
python download_models.py --preset odysseus-default   # optional: ~19 GB image set
python -m uvicorn unified_server:app --host 127.0.0.1 --port 8101
```

Open `http://127.0.0.1:8101/webui`.

**Easiest:** double-click `Start-Lenswright.bat` (in the repository root, or in
this `pc/` folder if you downloaded only PC). It finds a Python with the
dependencies, starts the server and opens the WebUI; if port 8101 is occupied
by the old service it uses 8102. Stop with `Stop-Lenswright.bat`.

Linux/macOS: `./scripts/start-lenswright.sh` (venv at `pc/.venv` or repo root `.venv`),
stop with `./scripts/stop-lenswright.sh`.

To run Lenswright automatically at boot/login on either platform:

```bash
# Linux (systemd user unit, enables lingering so it starts before login)
# macOS (launchd agent)
./pc/scripts/install-lenswright-service.sh

# Windows, elevated PowerShell
powershell -ExecutionPolicy Bypass -File pc\scripts\install-lenswright-service.ps1 -RemoveLegacy
```

`-RemoveLegacy` deletes the old `Lenswright` and `whisper-api` services.
To remove them later, or on a machine where Lenswright is already installed:

```powershell
# preview first, then run for real
powershell -ExecutionPolicy Bypass -File pc\scripts\remove-legacy-services.ps1 -WhatIf
powershell -ExecutionPolicy Bypass -File pc\scripts\remove-legacy-services.ps1
```

## GPU (optional)

```powershell
pip install onnxruntime-gpu nvidia-cudnn-cu13       # NVIDIA CUDA
pip install torch --index-url https://download.pytorch.org/whl/cu130
pip install transformers                            # SmolVLM caption/chat

# AMD: separate env with a non-QDQ model
pip install onnxruntime-directml
```

- `LENSWRIGHT_ONNX_PROVIDER=auto|cuda|dml|cpu` (default `auto`).
- `LENSWRIGHT_UPSCALE_ENGINE=auto|torch|onnx|pillow`.
- `/health` reports `device` and `onnx_provider`.
- The INT8 QDQ LCM model cannot use DirectML; AMD stays on CPU unless a
  non-QDQ FP16/FP32 model is exported.

## Models

- `models/` (downloaded by `download_models.py`, never committed).
- `models.json` — local config (copy from `models.json.example`).
- Upscale: `download_models.py --preset upscale`, then
  `python tools/convert_esrgan_onnx.py` for torch-free ONNX inference.
- VLM: `download_models.py --preset vlm`.
- Colorize: `python download_models.py ddcolor-tiny` (DDColor, ~130 MB, Apache-2.0).

## Transcription and batch work

The WebUI Transcribe tab supports single files and browser upload batches:

- model pickers show installed models only; downloads live in the Models tab;
- output: transcript, Markdown, SRT/VTT, JSON, or transcript + SRT;
- optional Silero VAD and 30 s splitting;
- LLM cleanup/translation/summary through the configured provider;
- per-job progress via `/v1/jobs/{id}`, cancel, and stored outputs under `output/`;
- browser upload batches cannot delete the original file.

For server-side folder work, use the **Tasks** tab or the CLI runner
`pc/scripts/transcribe_recordings.py`. It writes `.txt/.srt/.json/.digest.md`
next to each source and deletes the source only when all four artifacts exist and
`--delete-after` is set. Its default root is `~/Music/Recordings`; use `--root`
for another directory.

## Tests

```powershell
python -m pytest tests -q                   # full PC suite (server + WebUI contracts)
python -m pytest tests/web -m ui            # browser smoke + WCAG 2.2 AA (needs playwright install chromium)
python -m pytest tests/web -m ui_visual     # screenshot regression (per-platform baselines)
python tools/test_pc_features.py            # e2e against :8200
python tools/test_ffmpeg_presets.py
python tools/test_pc_states.py
python tools/test_resident_model_concurrency.py
```

The e2e drivers expect the server on `http://127.0.0.1:8200` (start uvicorn
with `--port 8200`). The browser tests start their own server on a free port.

Optional extras, installed only when needed:

```powershell
pip install -r requirements-test.txt   # jsonschema, pytest, playwright
pip install -r requirements-cad.txt    # cad + build123d for /v1/3d/generate
```

## Layout

| Path | Purpose |
|---|---|
| `unified_server.py` | FastAPI app, endpoints, WebUI route |
| `unified/` | domain modules: `audio/` (ASR, TTS, VAD), `media/` (LCM ONNX, upscale, OCR, VLM, FFmpeg, CAD), `models/` (catalogue, registry, runtimes), `runtime/` (hardware, scheduler, diagnostics), `llm/` (providers, action extraction), `http/` (origin guard, secrets) |
| `diffusion_server.py` | legacy Diffusers engine (CUDA) used when torch is installed |
| `webui_unified.html` | WebUI |
| `scripts/` | Start/Stop (`.ps1` + `.sh`), service install, legacy cleanup, firewall, systemd |
| `tools/` | e2e tests, model conversion, reference scripts |
| `tests/` | pytest unit tests |
| `legacy/` | old image-only launcher and scripts (kept for reference) |
| `docs/` | PC operations and contract |

## Service (Windows)

The legacy services (`Lenswright`, `whisper-api`) are replaced by the
single `Lenswright` service. Install it from an elevated PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File pc\scripts\install-lenswright-service.ps1 -RemoveLegacy
```

Without elevation the same command writes a hidden launcher into the user's
Startup folder instead, which also works but only starts at login.

To delete the old services and their files later:

```powershell
powershell -ExecutionPolicy Bypass -File pc\scripts\remove-legacy-services.ps1 -WhatIf   # preview
powershell -ExecutionPolicy Bypass -File pc\scripts\remove-legacy-services.ps1           # delete
```

## Security and LAN access

By default, the server binds to **127.0.0.1** (localhost only). To allow LAN
access, pass `--host 0.0.0.0` (or use `-Remote` in the PowerShell launchers,
or set `LENSWRIGHT_HOST=0.0.0.0`).

**Authentication:** the API is unauthenticated by default. Set
`LENSWRIGHT_API_TOKEN` to require `Authorization: Bearer <token>` on every
`/v1/*` route (`/health` stays open for probes). Binding to 0.0.0.0 without a
token exposes an unauthenticated API to the network; do **not** expose port
8101 to the internet. Use Tailscale or your LAN firewall to restrict access.

## Docs

- `docs/INSTALL.md` — current Windows/Linux/macOS installation and service setup.
- `docs/ADMIN-SETUP.md` — service install, legacy removal, verification.
- `docs/UNIFIED-OPS.md` — operations, CLI, models, GPU, FFmpeg.
- `docs/UNIFIED-CONTRACT.md` — API contract.
- `docs/ASR-MODELS.md` / `docs/OCR-MODELS.md` — model tables.
- `../docs/ARCHITECTURE.md` — shared PC/Android architecture.
- `../docs/RUNTIME-CATALOGUE-CHECKLIST.md` — runtime/catalogue status.
- `../docs/ODYSSEUS-CONTRACT.md` — shared integration contract.
