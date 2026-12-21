#!/usr/bin/env bash
# install.sh - Build the Lenswright PC Rust product (lw-native + lenswright).
#
# Prerequisites: Rust toolchain; on Linux also X11/Wayland/GL headers
# (libxkbcommon-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev
# libgl1-mesa-dev libegl1-mesa-dev libwayland-dev).
# The legacy Python server installer is pc/scripts/install-legacy.sh.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SKIP_RUNTIME=0
RUNTIME_ARGS=()
for arg in "$@"; do
  case "$arg" in
    --skip-runtime) SKIP_RUNTIME=1 ;;
    --dry-run) RUNTIME_ARGS+=(--dry-run) ;;
    *) echo "unknown argument: $arg" >&2; exit 2 ;;
  esac
done
if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo not found. Install Rust from https://rustup.rs and re-run." >&2
  exit 1
fi
(cd "$ROOT/rust" && cargo build --release -p lw-native -p lw-gui)
if [ "$SKIP_RUNTIME" = 0 ]; then
  bash "$ROOT/scripts/install-runtime.sh" "${RUNTIME_ARGS[@]:-}"
fi
echo ""
echo "Done."
echo "Start the desktop app:  ./rust/target/release/lenswright --models ./models"
echo "Or run the headless server:  ./rust/target/release/lw-native --headless --models ./models --port 8101"
echo "WebUI:  http://127.0.0.1:8101/webui"
