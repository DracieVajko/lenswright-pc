#!/usr/bin/env bash
# Register Lenswright in this user's app launcher / Activities search.
#
# Run from the extracted release folder (next to the `lenswright` binary):
#   ./install-desktop.sh                 # this user (~/.local/share)
#   sudo ./install-desktop.sh --system   # all users (/usr/local/share)
#
# Copies the hicolor icons and a .desktop entry with absolute paths into
# the data home. After this, typing "Lenswright" in the launcher search
# opens the app. The desktop app also does this itself on first launch;
# this script is for registering it without launching first (or for a
# headless-only install).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [ "${1:-}" = "--system" ]; then
  DATA_HOME="/usr/local/share"
  if [ "$(id -u)" -ne 0 ]; then
    echo "error: --system needs root (try: sudo $0 --system)" >&2
    exit 1
  fi
else
  DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
fi
APPS="$DATA_HOME/applications"
ICONS="$DATA_HOME/icons/hicolor"

mkdir -p "$APPS" "$ICONS"
if [ -d "$HERE/share/icons/hicolor" ]; then
  cp -r "$HERE/share/icons/hicolor/." "$ICONS/"
fi
sed -e "s|@EXE@|$HERE/lenswright|g" -e "s|@ICON@|$HERE/icon.png|g" \
  "$HERE/share/applications/eu.lenswright.app.desktop" \
  > "$APPS/eu.lenswright.app.desktop"

command -v gtk-update-icon-cache >/dev/null 2>&1 \
  && gtk-update-icon-cache -f -t "$ICONS" 2>/dev/null || true
command -v update-desktop-database >/dev/null 2>&1 \
  && update-desktop-database "$APPS" 2>/dev/null || true

echo "Lenswright registered for this user: $APPS/eu.lenswright.app.desktop"
echo "Type 'Lenswright' in your app launcher / Activities search to open it."
