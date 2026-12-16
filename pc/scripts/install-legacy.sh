#!/usr/bin/env bash
# Legacy Python server install for Lenswright PC. The Rust product is installed by the repository-root install.sh.
# install.sh - clean install for Lenswright PC on Linux and macOS.
#
# Detects the GPU, creates pc/.venv, installs the matching PyTorch wheel
# (NVIDIA CUDA / AMD ROCm on Linux / Apple MPS / CPU) and the server
# requirements.
#
#   ./install.sh              # auto-detect
#   ./install.sh --cpu        # force the CPU wheel
#   ./install.sh --cuda       # force the NVIDIA CUDA wheel
#   ./install.sh --rocm       # force the AMD ROCm wheel (Linux only)
#   ./install.sh --skip-audio # do not install faster-whisper
set -euo pipefail

PC_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ROOT="$(cd "$PC_DIR/.." && pwd)"
VENV_DIR="$PC_DIR/.venv"
PY="$VENV_DIR/bin/python"

FORCE_CPU=0 FORCE_CUDA=0 FORCE_ROCM=0 SKIP_AUDIO=0 TORCH_INDEX_OVERRIDE=""
for arg in "$@"; do
  case "$arg" in
    --cpu) FORCE_CPU=1 ;;
    --cuda) FORCE_CUDA=1 ;;
    --rocm) FORCE_ROCM=1 ;;
    --skip-audio) SKIP_AUDIO=1 ;;
    --torch-index=*) TORCH_INDEX_OVERRIDE="${arg#*=}" ;;
    *) echo "unknown option: $arg" >&2; exit 2 ;;
  esac
done

step() { printf '\033[36m==> %s\033[0m\n' "$1"; }
warn() { printf '\033[33m    %s\033[0m\n' "$1"; }

OS="$(uname -s)"
ARCH="$(uname -m)"

# --- GPU detection -----------------------------------------------------------
HAS_NVIDIA=0 HAS_AMD=0 IS_APPLE=0
command -v nvidia-smi >/dev/null 2>&1 && HAS_NVIDIA=1
if [ "$OS" = "Darwin" ]; then
  IS_APPLE=1
elif [ -d /sys/class/drm ]; then
  for vendor in /sys/class/drm/card*/device/vendor; do
    [ -r "$vendor" ] || continue
    if grep -qi '0x1002' "$vendor"; then HAS_AMD=1; fi
  done
fi
if [ "$OS" = "Linux" ] && command -v lspci >/dev/null 2>&1; then
  if lspci | grep -Eiq 'vga|3d|display' && lspci | grep -Eiq 'amd|ati|radeon'; then
    HAS_AMD=1
  fi
fi

INDEX="" LABEL="CPU"
if [ "$FORCE_CPU" = "1" ]; then
  INDEX="https://download.pytorch.org/whl/cpu"; LABEL="CPU (forced)"
elif [ "$FORCE_CUDA" = "1" ]; then
  INDEX="https://download.pytorch.org/whl/cu130"; LABEL="NVIDIA CUDA 13.0"
elif [ "$FORCE_ROCM" = "1" ]; then
  if [ "$OS" != "Linux" ]; then
    echo "--rocm is only supported on Linux (ROCm has no macOS/Windows wheel)." >&2
    exit 2
  fi
  INDEX="https://download.pytorch.org/whl/rocm6.4"; LABEL="AMD ROCm 6.4"
elif [ "$IS_APPLE" = "1" ]; then
  INDEX=""; LABEL="Apple Silicon (MPS, default PyPI wheel)"
elif [ "$HAS_NVIDIA" = "1" ]; then
  INDEX="https://download.pytorch.org/whl/cu130"; LABEL="NVIDIA CUDA 13.0"
elif [ "$HAS_AMD" = "1" ]; then
  INDEX="https://download.pytorch.org/whl/rocm6.4"; LABEL="AMD ROCm 6.4 (Linux)"
else
  INDEX="https://download.pytorch.org/whl/cpu"; LABEL="CPU"
fi
[ -n "$TORCH_INDEX_OVERRIDE" ] && INDEX="$TORCH_INDEX_OVERRIDE" && LABEL="custom index $INDEX"

echo "==> Lenswright PC installer"
echo "    OS    : $OS $ARCH"
echo "    torch : $LABEL"

if [ "$HAS_AMD" = "1" ] && [ "$OS" = "Linux" ] && [ -z "$TORCH_INDEX_OVERRIDE" ]; then
  if [ ! -e /dev/kfd ]; then
    warn "AMD GPU found but /dev/kfd is missing: the amdgpu kernel driver (or ROCm) is not active."
    warn "PyTorch will fall back to the CPU. Install ROCm/HIP first for GPU use."
  fi
  warn "On gfx1103 (Radeon 780M) ROCm is unofficial; if the GPU is not detected try:"
  warn "  export HSA_OVERRIDE_GFX_VERSION=11.0.0"
fi

# --- Python ------------------------------------------------------------------
PYTHON_BIN=""
for cand in python3.12 python3.13 python3.11 python3.10 python3 python; do
  if command -v "$cand" >/dev/null 2>&1; then
    if "$cand" -c 'import sys; raise SystemExit(0 if sys.version_info >= (3, 10) else 1)' 2>/dev/null; then
      PYTHON_BIN="$cand"; break
    fi
  fi
done
if [ -z "$PYTHON_BIN" ]; then
  echo "Python 3.10+ was not found. Install it with your package manager and re-run." >&2
  exit 1
fi
echo "    python: $(command -v "$PYTHON_BIN")"

if [ ! -x "$PY" ]; then
  step "Creating virtual environment in pc/.venv"
  "$PYTHON_BIN" -m venv "$VENV_DIR"
else
  step "Reusing pc/.venv"
fi

step "Upgrading pip"
"$PY" -m pip install --upgrade pip --quiet

step "Installing PyTorch ($LABEL)"
if [ -n "$INDEX" ]; then
  if ! "$PY" -m pip install torch torchvision --index-url "$INDEX"; then
    warn "torch install failed from $INDEX; retrying on the CPU index"
    "$PY" -m pip install torch torchvision --index-url https://download.pytorch.org/whl/cpu
  fi
else
  "$PY" -m pip install torch torchvision
fi

step "Installing server requirements"
"$PY" -m pip install -r "$PC_DIR/requirements.txt"

if [ "$SKIP_AUDIO" = "0" ]; then
  step "Installing local ASR (faster-whisper)"
  "$PY" -m pip install faster-whisper || warn "faster-whisper failed; local ASR stays unavailable"
fi

echo ""
echo "Done."
echo "Start the server:  pc/.venv/bin/python -m uvicorn unified_server:app --host 127.0.0.1 --port 8101 --app-dir pc"
echo "WebUI:             http://127.0.0.1:8101/webui"
