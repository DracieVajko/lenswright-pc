# Legacy Python server: installation

> This is about the old Python server in `pc/`. The current app and server need
> no Python, see the [main README](../../README.md).

The legacy server is a Python 3.12 FastAPI server with a single-file WebUI.
The server starts without model weights; models are optional downloads and are
never committed.

## Windows

### 1. Python and environment

Install Python 3.12 from python.org and enable “Add Python to PATH”.

From the repository root:

```powershell
.\install.ps1
```

The installer detects the GPU and installs the matching PyTorch wheel:
NVIDIA CUDA, or the CPU wheel on AMD/Intel (ROCm has no Windows build). It
creates `pc\.venv`, installs `pc\requirements.txt` and faster-whisper. Use
`.\install.ps1 -Cpu` to force CPU, `-Cuda` to force CUDA.

On AMD, GPU Whisper is still possible through whisper.cpp with Vulkan: see
[`docs/AMD.md`](../../docs/AMD.md).

Manual equivalent:

```powershell
cd <repo>
python -m venv pc\.venv
pc\.venv\Scripts\activate
pip install torch torchvision --index-url https://download.pytorch.org/whl/cpu
pip install -r pc\requirements.txt
```

### 2. Models (optional)

```powershell
cd pc
python download_models.py --list
python download_models.py --preset odysseus-default   # ~19 GB image set
# Smaller presets:
python download_models.py --preset sd15               # ~5 GB
python download_models.py --preset sdxl               # ~14 GB
# One model:
python download_models.py AbsoluteReality_1.8
```

Weights go to `pc/models/` and are ignored by Git. The WebUI model manager and
`/v1/models/catalog` show the same install state. Runtime execution is not the
same as a downloaded file: a model without its engine returns an honest `503`.

### 3. Start the server

```powershell
cd pc
python -m uvicorn unified_server:app --host 127.0.0.1 --port 8101
```

Open `http://127.0.0.1:8101/webui`.

The repository-root `Start-Lenswright.bat` finds a Python environment, starts
the server, opens the WebUI, and falls back to port 8102 if 8101 is occupied.
Stop it with `Stop-Lenswright.bat`.

### 4. Start at login / boot

Elevated PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File pc\scripts\install-lenswright-service.ps1 -RemoveLegacy
```

Without elevation the script writes a Startup-folder launcher instead. Remove
legacy services with:

```powershell
powershell -ExecutionPolicy Bypass -File pc\scripts\remove-legacy-services.ps1 -WhatIf
powershell -ExecutionPolicy Bypass -File pc\scripts\remove-legacy-services.ps1
```

Use the Windows service **or** a scheduled task, never both: they compete for
port 8101.

### 5. LAN, Tailscale and firewall

Default bind is `127.0.0.1`. For LAN/Tailscale access:

```powershell
python -m uvicorn unified_server:app --host 0.0.0.0 --port 8101
```

The optional firewall helper opens port 8101 only to the Tailscale CGNAT range:

```powershell
# elevated PowerShell
.\pc\scripts\fix_firewall_8101.ps1
```

For a plain LAN, create a firewall rule scoped to your subnet instead. Do not
expose port 8101 directly to the internet. Set `LENSWRIGHT_API_TOKEN` to require
`Authorization: Bearer <token>` on `/v1/*` routes; `/health` remains open.

## Linux

```bash
./install.sh            # AMD gets the ROCm wheel, NVIDIA the CUDA wheel
cp pc/models.json.example pc/models.json
pc/.venv/bin/python pc/download_models.py --list
pc/.venv/bin/python pc/download_models.py --preset odysseus-default   # optional
pc/.venv/bin/python -m uvicorn unified_server:app --host 127.0.0.1 --port 8101 --app-dir pc
```

Use `pc/scripts/start-lenswright.sh` and `stop-lenswright.sh` for a managed
local run. Install the systemd user unit with:

```bash
./pc/scripts/install-lenswright-service.sh
```

## macOS

The same Python steps apply. Install the launchd agent with:

```bash
./pc/scripts/install-lenswright-service.sh
```

## Android

The Android app is independent: see [`android/README.md`](https://github.com/DracieVajko/lenswright-android)
and [`android/docs/ANDROID.md`](https://github.com/DracieVajko/lenswright-android). The PC server is
optional for Android’s Remote/Auto connection modes; Local mode never needs it.

## Verify

```bash
curl http://127.0.0.1:8101/health
curl http://127.0.0.1:8101/v1/models/catalog
curl -F "file=@testdata/audio/jfk.wav" -F "language=en" \
  http://127.0.0.1:8101/v1/audio/transcriptions
```

`/health` reports loaded model state, RAM, engine/provider, and runtime inventory.
`503` with a reason means the feature/model/runtime is not available; it is not a
successful inference.

## Troubleshooting

See [`TROUBLESHOOTING.md`](TROUBLESHOOTING.md), [`UNIFIED-OPS.md`](UNIFIED-OPS.md),
and the shared [`docs/ARCHITECTURE.md`](../../docs/ARCHITECTURE.md).
