# Lenswright for PC

Local-first AI server for Windows, Linux and macOS: image generation and editing,
transcription, OCR, upscaling, restoration, FFmpeg tools and live transcription,
with a single-file WebUI and an OpenAI-compatible API on port 8101.

This repository is the **PC product**, archived as a standalone public snapshot
from the original Lenswright monorepo (`DracieVajko/lenswright`, commit
`915b959`). It is published so the PC version can be used, forked and improved
independently; the original author now focuses on the Android app.

## What is here

| Path | Contents |
|---|---|
| `pc/` | FastAPI server, `unified/` modules, WebUI, tests, scripts, docs |
| `data/` | curated model/runtime catalogue metadata and schemas |
| `testdata/` | small audio/image/video fixtures used by the test drivers |
| `tools/` | developer utilities and launchers |
| `install.ps1` / `install.sh` | clean install: detects the GPU and installs the matching torch wheel + requirements |
| `Start-Lenswright.bat` / `Stop-Lenswright.bat` | Windows launchers |

Model weights are **not** included. They are downloaded on demand into
`pc/models/` and are ignored by Git.

## Quick start

Windows (PowerShell):

```powershell
git clone https://github.com/DracieVajko/lenswright-pc.git
cd lenswright-pc
.\install.ps1            # detects the GPU and installs the matching torch wheel
.\Start-Lenswright.bat
```

Linux / macOS:

```bash
git clone https://github.com/DracieVajko/lenswright-pc.git
cd lenswright-pc
./install.sh             # NVIDIA CUDA, AMD ROCm (Linux), Apple MPS or CPU
pc/.venv/bin/python -m uvicorn unified_server:app --host 127.0.0.1 --port 8101 --app-dir pc
```

Open `http://127.0.0.1:8101/webui`.

AMD machines: see [`docs/AMD.md`](docs/AMD.md) for what runs on the GPU, what
runs on the CPU, and the Vulkan whisper.cpp path.

Manual install (any OS):

```powershell
cd pc
python -m venv .venv
.venv\Scripts\activate
pip install -r requirements.txt
python -m uvicorn unified_server:app --host 127.0.0.1 --port 8101
```

Full instructions: [`pc/docs/INSTALL.md`](pc/docs/INSTALL.md). API contract:
[`pc/docs/UNIFIED-CONTRACT.md`](pc/docs/UNIFIED-CONTRACT.md).

## Tests

```bash
python -m pytest pc/tests -q
```

Last verified in the source monorepo: **404 passed, 3 skipped**.

## Models

The server ships no weights. The installable catalogue covers image generation,
vision-language, OCR/document AI, transcription, upscaling/restoration and
colorization; curated metadata lives in `data/catalogue/`. A model is not
"supported" just because its weights downloaded: runtime execution is reported
separately and unavailable features answer `503` with a reason.

## Security

The server binds `127.0.0.1` by default. LAN access requires
`--host 0.0.0.0` and is unauthenticated unless `LENSWRIGHT_API_TOKEN` is set.
Never expose port 8101 directly to the internet; use a LAN firewall or Tailscale.

## Licence

MIT. Model weights and third-party runtimes keep their own licences.
