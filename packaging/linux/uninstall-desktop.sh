#!/usr/bin/env bash
# Remove Lenswright's app-launcher registration.
#
#   ./uninstall-desktop.sh           # this user (~/.local/share)
#   sudo ./uninstall-desktop.sh --system   # all users (/usr/local/share)
#
# Only the launcher entry and icons are removed; the binary, models and
# outputs are untouched.
set -euo pipefail

DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
if [ "${1:-}" = "--system" ]; then
  DATA_HOME="/usr/local/share"
fi

rm -f "$DATA_HOME/applications/eu.lenswright.app.desktop"
for s in 16 32 48 64 128 256 512; do
  rm -f "$DATA_HOME/icons/hicolor/${s}x${s}/apps/lenswright.png"
done

command -v gtk-update-icon-cache >/dev/null 2>&1 \
  && gtk-update-icon-cache -f -t "$DATA_HOME/icons/hicolor" 2>/dev/null || true
command -v update-desktop-database >/dev/null 2>&1 \
  && update-desktop-database "$DATA_HOME/applications" 2>/dev/null || true

echo "Lenswright launcher entry removed from $DATA_HOME."
