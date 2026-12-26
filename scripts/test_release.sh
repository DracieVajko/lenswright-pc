#!/usr/bin/env bash
# Unpack the release file for this Mac or Linux PC and start what is inside.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="$(tr -d ' \r\n' < VERSION)"
WORK="$(mktemp -d)"
PID=""
trap '[ -z "$PID" ] || kill "$PID" 2>/dev/null || true' EXIT
(cd dist/out && for s in *.sha256; do
  if command -v sha256sum >/dev/null; then sha256sum -c "$s"; else shasum -a 256 -c "$s"; fi
done)

case "$(uname -s)" in
  Darwin)
    IMAGE="$(ls dist/out/*.dmg)"
    hdiutil attach "$IMAGE" -nobrowse -mountpoint "$WORK/image"
    test -L "$WORK/image/Applications"
    cp -R "$WORK/image/Lenswright.app" "$WORK/"
    hdiutil detach "$WORK/image"
    codesign --verify --deep --strict "$WORK/Lenswright.app"
    test -s "$WORK/Lenswright.app/Contents/Resources/Lenswright.icns"
    BIN="$WORK/Lenswright.app/Contents/MacOS"
    ;;
  *)
    tar xzf dist/out/*.tar.gz -C "$WORK"
    BIN="$WORK/Lenswright"
    for f in README.txt LICENSE icon.png install-desktop.sh uninstall-desktop.sh; do test -s "$BIN/$f"; done
    # The menu entry must point at the unpacked program.
    XDG_DATA_HOME="$WORK/share" "$BIN/install-desktop.sh"
    grep -q "Exec=\"$BIN/lenswright\"" "$WORK/share/applications/eu.lenswright.app.desktop"
    XDG_DATA_HOME="$WORK/share" "$BIN/uninstall-desktop.sh"
    test ! -e "$WORK/share/applications/eu.lenswright.app.desktop"
    ;;
esac

"$BIN/lenswright" --version | grep -F "$VERSION"
"$BIN/lw-native" --version | grep -F "$VERSION"

# Both programs must serve from an empty data folder.
for prog in lw-native lenswright; do
  data="$WORK/data-$prog"
  HOME="$WORK/home" "$BIN/$prog" --headless --port 18231 --models "$WORK/models" --data-dir "$data" >"$WORK/$prog.log" 2>&1 &
  PID=$!
  ok=0
  for _ in $(seq 1 40); do
    curl -fsS http://127.0.0.1:18231/health >/dev/null 2>&1 && ok=1 && break
    sleep 0.5
  done
  [ "$ok" = 1 ] || { cat "$WORK/$prog.log"; exit 1; }
  curl -fsS http://127.0.0.1:18231/v1/settings | grep -F "\"version\":\"$VERSION\""
  curl -fsS http://127.0.0.1:18231/webui -o "$WORK/webui.html"
  grep -qi "<title>" "$WORK/webui.html"
  kill "$PID"; wait "$PID" 2>/dev/null || true; PID=""
  echo "$prog: OK"
done
