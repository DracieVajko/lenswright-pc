#!/usr/bin/env bash
# Build Lenswright PC release files for the system this runs on.
#
#   scripts/release.sh            build into dist/ (what the release workflow runs)
#   scripts/release.sh --upload   build and upload to GitHub Releases (needs gh)
#
# Normally nobody runs this by hand: pushing a tag `pc-v<version>` starts
# .github/workflows/release.yml, which builds every system and publishes.
#
# Files (dist/, never committed), each with a matching .sha256:
#   Windows:  Lenswright-<ver>-windows-x64-setup.exe, -windows-x64-portable.zip
#   macOS:    Lenswright-<ver>-macos-<arm64|x64>.dmg and .zip
#   Linux:    Lenswright-<ver>-linux-<x64|arm64>.tar.gz
# The in-app updater looks for exactly these names (lw-server/src/update.rs).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
VERSION="$(tr -d ' \r\n' < VERSION)"
UPLOAD=0
[ "${1:-}" = "--upload" ] && UPLOAD=1
TARGET_DIR="${CARGO_TARGET_DIR:-rust/target}/release"
PY="$(command -v python3 || command -v python)"
# The Windows Store alias called python3 exists but only opens the Store.
"$PY" -c 'pass' 2>/dev/null || PY="$(command -v python)"

echo "== Lenswright PC $VERSION =="
CARGO_VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' rust/Cargo.toml | tr -d '\r' | head -1)"
[ "$CARGO_VERSION" = "$VERSION" ] || {
  echo "VERSION says $VERSION but rust/Cargo.toml says $CARGO_VERSION" >&2
  exit 1
}
"$PY" scripts/check_clean_release.py

# Only this version's files: an older build must never be uploaded again.
rm -rf dist/out
mkdir -p dist/out
OUT="$ROOT/dist/out"
NAME="Lenswright-$VERSION"
(cd rust && cargo build --locked -p lw-gui -p lw-native -p lw-cli --release)

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*)
    echo "-- Windows --"
    if [ -z "${ISCC:-}" ]; then
      for c in "$HOME/AppData/Local/Programs/Inno Setup 6/ISCC.exe" \
               "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" \
               "/c/Program Files/Inno Setup 6/ISCC.exe"; do
        [ -f "$c" ] && ISCC="$c" && break
      done
    fi
    [ -n "${ISCC:-}" ] || { echo "Inno Setup 6 (ISCC.exe) was not found" >&2; exit 1; }
    # MSYS would rewrite /D... as a path.
    MSYS2_ARG_CONV_EXCL='*' "$ISCC" "/DAppVersion=$VERSION" \
      "/DReleaseDir=$(cygpath -aw "$TARGET_DIR")" "/DOutDir=$(cygpath -w "$OUT")" \
      "$(cygpath -w "$ROOT/windows/lenswright.iss")" > "$TMP/iscc.log" \
      || { tail -20 "$TMP/iscc.log"; exit 1; }
    APP="$TMP/Lenswright"; mkdir -p "$APP"
    cp "$TARGET_DIR/lenswright.exe" "$TARGET_DIR/lw-native.exe" "$TARGET_DIR/lw.exe" "$APP/"
    cp assets/icon/lenswright.ico LICENSE "$APP/"
    cp packaging/README-portable.txt "$APP/README.txt"
    "$PY" - "$(cygpath -w "$TMP")" "$(cygpath -w "$OUT/$NAME-windows-x64-portable.zip")" <<'PYZIP'
import pathlib, sys, zipfile
root, out = pathlib.Path(sys.argv[1]), sys.argv[2]
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for f in sorted((root / "Lenswright").rglob("*")):
        if f.is_file():
            z.write(f, f.relative_to(root).as_posix())
PYZIP
    ;;
  Darwin)
    echo "-- macOS --"
    case "$(uname -m)" in arm64) ARCH=arm64 ;; *) ARCH=x64 ;; esac
    APP="$TMP/Lenswright.app"
    mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
    cp "$TARGET_DIR/lenswright" "$TARGET_DIR/lw-native" "$TARGET_DIR/lw" "$APP/Contents/MacOS/"
    cp LICENSE "$APP/Contents/Resources/LICENSE.txt"
    # A real .icns: LaunchServices ignores a loose .png in Resources.
    "$PY" scripts/make_icns.py "$APP/Contents/Resources/Lenswright.icns"
    sed "s/@VERSION@/$VERSION/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
    plutil -lint "$APP/Contents/Info.plist"
    # Ad-hoc signature: Apple Silicon refuses to run unsigned code. It is not
    # an Apple Developer ID, so the first start still needs the user's OK.
    codesign --force --deep --sign - "$APP"
    codesign --verify --deep --strict "$APP"
    (cd "$TMP" && zip -qry "$OUT/$NAME-macos-$ARCH.zip" Lenswright.app)
    # Image with an Applications link: open it and drag the app across.
    mkdir -p "$TMP/dmg"
    cp -R "$APP" "$TMP/dmg/"
    ln -s /Applications "$TMP/dmg/Applications"
    # hdiutil on shared runners sometimes reports "Resource busy".
    for try in 1 2 3 4; do
      hdiutil create -volname Lenswright -srcfolder "$TMP/dmg" -ov -format UDZO \
        "$OUT/$NAME-macos-$ARCH.dmg" && break
      [ "$try" = 4 ] && exit 1
      sleep 5
    done
    ;;
  Linux)
    echo "-- Linux --"
    case "$(uname -m)" in
      x86_64|amd64) ARCH=x64 ;;
      aarch64|arm64) ARCH=arm64 ;;
      *) ARCH="$(uname -m)" ;;
    esac
    APP="$TMP/Lenswright"
    mkdir -p "$APP/share/applications"
    cp "$TARGET_DIR/lenswright" "$TARGET_DIR/lw-native" "$TARGET_DIR/lw" "$APP/"
    cp LICENSE "$APP/"
    cp packaging/README-portable.txt "$APP/README.txt"
    cp assets/icon/lenswright.256.png "$APP/icon.png"
    # Without a .desktop entry the app never appears in GNOME/KDE search.
    cp packaging/linux/eu.lenswright.app.desktop "$APP/share/applications/"
    cp packaging/linux/install-desktop.sh packaging/linux/uninstall-desktop.sh "$APP/"
    chmod +x "$APP/install-desktop.sh" "$APP/uninstall-desktop.sh" "$APP/lenswright" "$APP/lw-native" "$APP/lw"
    for s in 16 32 48 64 128 256 512; do
      d="$APP/share/icons/hicolor/${s}x${s}/apps"; mkdir -p "$d"
      cp "assets/icon/lenswright.$s.png" "$d/lenswright.png"
    done
    (cd "$TMP" && tar czf "$OUT/$NAME-linux-$ARCH.tar.gz" Lenswright)
    ;;
  *) echo "unsupported system: $(uname -s)" >&2; exit 1 ;;
esac

# One checksum per file, in the format `sha256sum -c` reads. The updater
# refuses a download without it.
(cd "$OUT" && for f in Lenswright-*; do
  if command -v sha256sum >/dev/null; then sha256sum "$f"; else shasum -a 256 "$f"; fi \
    | sed 's/ \*/  /' > "$f.sha256"
done)
"$PY" scripts/check_clean_release.py "$OUT"/*.zip "$OUT"/*.tar.gz
ls -la "$OUT"

if [ "$UPLOAD" = 1 ]; then
  command -v gh >/dev/null || { echo "gh CLI not found - cannot upload" >&2; exit 1; }
  TAG="pc-v$VERSION"
  gh release view "$TAG" >/dev/null 2>&1 || gh release create "$TAG" --title "Lenswright PC $VERSION" --generate-notes
  gh release upload "$TAG" "$OUT"/* --clobber
  echo "uploaded to GitHub Release $TAG"
fi
