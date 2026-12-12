#!/usr/bin/env bash
# build_whisper_vulkan.sh - build whisper.cpp with the Vulkan backend (Linux
# AMD/Intel) or the Metal backend (macOS).
#
# Vulkan is the GPU ASR path on an AMD GPU: PyTorch ROCm covers the Python
# engines on Linux, while whisper.cpp Vulkan covers Whisper on any GPU.
#
# Requires: git, CMake 3.20+, a C++ compiler and, on Linux, the Vulkan SDK
# (vulkan headers + loader: libvulkan-dev, glslc).
#
#   ./tools/build_whisper_vulkan.sh
#   ./tools/build_whisper_vulkan.sh --download-model
#   ./tools/build_whisper_vulkan.sh --cpu
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="$ROOT/.tools/whisper.cpp"
MODEL_DIR="$ROOT/.tools/whisper-models"
MODEL="ggml-large-v3-turbo-q5_0.bin"
DOWNLOAD_MODEL=0
BACKEND="auto"

for arg in "$@"; do
  case "$arg" in
    --download-model) DOWNLOAD_MODEL=1 ;;
    --cpu) BACKEND="cpu" ;;
    --vulkan) BACKEND="vulkan" ;;
    --metal) BACKEND="metal" ;;
    *) echo "unknown option: $arg" >&2; exit 2 ;;
  esac
done

command -v git >/dev/null || { echo "git is required" >&2; exit 1; }
command -v cmake >/dev/null || { echo "cmake is required" >&2; exit 1; }

OS="$(uname -s)"
if [ "$BACKEND" = "auto" ]; then
  if [ "$OS" = "Darwin" ]; then BACKEND="metal"; else BACKEND="vulkan"; fi
fi

if [ "$BACKEND" = "vulkan" ]; then
  if [ -z "${VULKAN_SDK:-}" ] && [ ! -e /usr/include/vulkan/vulkan.h ] && [ ! -e /usr/local/include/vulkan/vulkan.h ]; then
    echo "Vulkan headers not found. Install the Vulkan SDK (or libvulkan-dev + glslc), or use --cpu." >&2
    exit 1
  fi
fi

if [ ! -d "$DIR/.git" ]; then
  echo "==> Cloning whisper.cpp into $DIR"
  git clone --depth 1 https://github.com/ggml-org/whisper.cpp "$DIR"
else
  echo "==> Reusing $DIR"
fi

CMAKE_ARGS=(-S "$DIR" -B "$DIR/build" -DCMAKE_BUILD_TYPE=Release)
case "$BACKEND" in
  vulkan) echo "==> Configuring with Vulkan"; CMAKE_ARGS+=(-DGGML_VULKAN=ON) ;;
  metal)  echo "==> Configuring with Metal";  CMAKE_ARGS+=(-DGGML_METAL=ON) ;;
  *)      echo "==> Configuring CPU only" ;;
esac
cmake "${CMAKE_ARGS[@]}"
cmake --build "$DIR/build" --config Release --parallel

CLI=""
for cand in "$DIR/build/bin/whisper-cli" "$DIR/build/bin/Release/whisper-cli" "$DIR/build/bin/main"; do
  [ -x "$cand" ] && CLI="$cand" && break
done
[ -n "$CLI" ] || { echo "whisper-cli not found under $DIR/build/bin" >&2; exit 1; }
echo "==> whisper-cli: $CLI"

if [ "$DOWNLOAD_MODEL" = "1" ]; then
  mkdir -p "$MODEL_DIR"
  if [ -f "$MODEL_DIR/$MODEL" ]; then
    echo "==> Model already present: $MODEL_DIR/$MODEL"
  else
    echo "==> Downloading $MODEL (Hugging Face)"
    curl -L --fail -o "$MODEL_DIR/$MODEL" \
      "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/$MODEL"
  fi
fi

echo ""
echo "Use it with the Rust server:"
echo "  export LW_WHISPER_CLI='$CLI'"
echo "  export LW_MODELS='$MODEL_DIR'"
