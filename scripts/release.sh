#!/usr/bin/env bash
# Build and publish Lenswright PC release artifacts.
#
#   scripts/release.sh            build only
#   scripts/release.sh --upload   build and upload to GitHub Releases (needs gh)
#
# Artifacts (dist/, never committed):
#   Windows:  Lenswright-<ver>-windows-x64-setup.exe + -portable.zip
#   macOS:    Lenswright-<ver>-macos-<arch>.zip     (built on macOS)
#   Linux:    Lenswright-<ver>-linux-x64.tar.gz     (built on Linux)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
VERSION="$(tr -d ' \r\n' < VERSION 2>/dev/null || echo 0.9.2)"
UPLOAD=0
[ "${1:-}" = "--upload" ] && UPLOAD=1
ISCC="${ISCC:-$HOME/AppData/Local/Programs/Inno Setup 6/ISCC.exe}"
TARGET_DIR="rust/target/release"
mkdir -p dist

echo "== Lenswright PC $VERSION =="
python scripts/check_clean_release.py
(cd rust && cargo build -p lw-gui -p lw-server -p lw-cli -p lw-native --release)

case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*)
    echo "-- Windows artifacts --"
    "$ISCC" "/DAppVersion=$VERSION" windows/lenswright.iss > /tmp/iscc.log && tail -1 /tmp/iscc.log
    TMP="$(mktemp -d)"; mkdir -p "$TMP/Lenswright"
    cp "$TARGET_DIR/lenswright.exe" "$TMP/Lenswright/"
    cp assets/icon/lenswright.ico assets/icon/lenswright.256.png "$TMP/Lenswright/"
    (cd "$TMP" && powershell -NoProfile -Command \
      "Compress-Archive -Path Lenswright -DestinationPath '$(cygpath -w "$ROOT/dist")/Lenswright-$VERSION-windows-x64-portable.zip' -Force")
    rm -rf "$TMP"
    python scripts/check_clean_release.py "dist/Lenswright-$VERSION-windows-x64-portable.zip"
    ;;
  Darwin)
    echo "-- macOS artifact --"
    ARCH="$(uname -m)"
    TMP="$(mktemp -d)"; mkdir -p "$TMP/Lenswright.app/Contents/MacOS"
    cp "$TARGET_DIR/lenswright" "$TMP/Lenswright.app/Contents/MacOS/"
    cp assets/icon/lenswright.256.png "$TMP/Lenswright.app/Contents/Resources/" 2>/dev/null || true
    cat > "$TMP/Lenswright.app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Lenswright</string>
  <key>CFBundleIdentifier</key><string>eu.lenswright.app</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleExecutable</key><string>lenswright</string>
</dict></plist>
PLIST
    (cd "$TMP" && zip -qry "$ROOT/dist/Lenswright-$VERSION-macos-$ARCH.zip" Lenswright.app)
    rm -rf "$TMP"
    ;;
  Linux)
    echo "-- Linux artifact --"
    # x86_64 on desktops, aarch64 on a Raspberry Pi and similar boards.
    ARCH="$(uname -m)"
    case "$ARCH" in
      x86_64|amd64) ARCH=x64 ;;
      aarch64|arm64) ARCH=arm64 ;;
    esac
    TMP="$(mktemp -d)"; mkdir -p "$TMP/Lenswright"
    cp "$TARGET_DIR/lenswright" "$TMP/Lenswright/"
    cp assets/icon/lenswright.256.png "$TMP/Lenswright/icon.png"
    (cd "$TMP" && tar czf "$ROOT/dist/Lenswright-$VERSION-linux-$ARCH.tar.gz" Lenswright)
    rm -rf "$TMP"
    ;;
esac

ls -la dist/

if [ "$UPLOAD" = 1 ]; then
  command -v gh >/dev/null || { echo "gh CLI not found - cannot upload"; exit 1; }
  TAG="pc-v$VERSION"
  gh release view "$TAG" >/dev/null 2>&1 || gh release create "$TAG" --title "Lenswright PC $VERSION" --notes "PC release $VERSION"
  gh release upload "$TAG" dist/* --clobber
  echo "uploaded to GitHub Release $TAG"
fi