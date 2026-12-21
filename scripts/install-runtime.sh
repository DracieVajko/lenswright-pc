#!/usr/bin/env bash
# Install optional Lenswright engine packages for this machine's hardware.
#
#   scripts/install.sh                 # install everything the hardware needs
#   scripts/install.sh --dry-run       # only print the plan
#   scripts/install.sh --package sd-cpp --force
#   LENS_MODELS_DIR=/mnt/models scripts/install.sh
#
# The published app is bare: no inference engine is bundled. This script
# detects the GPU/NPU, reads data/runtime-catalog/catalog.json and downloads
# only the matching variants after verifying HTTPS, size and SHA-256.
# Requires: curl, sha256sum (or shasum), unzip/tar and python3 (JSON parsing).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CATALOG="$ROOT/data/runtime-catalog/catalog.json"
DATA_DIR="${LW_DATA_DIR:-$ROOT/data}"
PACKAGES_DIR="$DATA_DIR/runtime-packages"
DRY_RUN=0
FORCE=0
SELECTED=()

while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) DRY_RUN=1 ;;
    --force) FORCE=1 ;;
    --package) shift; SELECTED+=("${1:?missing package id}") ;;
    --package=*) SELECTED+=("${1#*=}") ;;
    --data-dir) shift; DATA_DIR="${1:?missing dir}"; PACKAGES_DIR="$DATA_DIR/runtime-packages" ;;
    -h|--help) sed -n '2,15p' "$0"; exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
  shift
done

[ -f "$CATALOG" ] || { echo "missing catalog: $CATALOG" >&2; exit 1; }
command -v curl >/dev/null || { echo "curl is required" >&2; exit 1; }
PYTHON=""
for candidate in python3 python; do
  if command -v "$candidate" >/dev/null 2>&1 && "$candidate" -c 'pass' >/dev/null 2>&1; then PYTHON="$candidate"; break; fi
done
[ -n "$PYTHON" ] || { echo "python3 is required (JSON parsing)" >&2; exit 1; }
command -v sha256sum >/dev/null && HASH="sha256sum" || HASH="shasum -a 256"

case "$(uname -s)" in
  Darwin) PLATFORM=macos ;;
  Linux) PLATFORM=linux ;;
  MINGW*|MSYS*|CYGWIN*) PLATFORM=windows ;;  # Git Bash; prefer scripts/install.ps1 on Windows
  *) echo "unsupported platform: $(uname -s)" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  x86_64|amd64) ARCH=x86_64 ;;
  aarch64|arm64) ARCH=arm64 ;;
  *) ARCH="$(uname -m)" ;;
esac

PREFS=()
NOTES=()
if [ "$PLATFORM" = macos ]; then
  PREFS+=(metal cpu)
else
  GPU_TEXT="$( (command -v lspci >/dev/null && lspci 2>/dev/null | grep -Ei 'vga|3d|display') || true)"
  HAS_NVIDIA=0; command -v nvidia-smi >/dev/null && HAS_NVIDIA=1
  echo "$GPU_TEXT" | grep -qi nvidia && HAS_NVIDIA=1
  HAS_AMD=0; echo "$GPU_TEXT" | grep -qiE 'amd|radeon' && HAS_AMD=1
  HAS_INTEL=0; echo "$GPU_TEXT" | grep -qi intel && HAS_INTEL=1
  HAS_VULKAN=0; command -v vulkaninfo >/dev/null && HAS_VULKAN=1
  HAS_ROCM=0; { command -v rocminfo >/dev/null || command -v hipconfig >/dev/null; } && HAS_ROCM=1
  HAS_OPENVINO=0; command -v benchmark_app >/dev/null && HAS_OPENVINO=1
  HAS_NPU=0; compgen -G "/dev/accel/*" >/dev/null 2>&1 && HAS_NPU=1
  [ "$HAS_NPU" = 1 ] && NOTES+=("NPU detected; the catalog has no upstream NPU variant yet, so it falls through to GPU/CPU.")
  [ "$HAS_NVIDIA" = 1 ] && PREFS+=(nvidia-cuda)
  [ "$HAS_AMD" = 1 ] && [ "$HAS_ROCM" = 1 ] && PREFS+=(amd-rocm)
  [ "$HAS_INTEL" = 1 ] && [ "$HAS_OPENVINO" = 1 ] && PREFS+=(intel-openvino)
  [ "$HAS_VULKAN" = 1 ] && PREFS+=(vulkan)
  [ "$HAS_AMD" = 1 ] && [ "$HAS_ROCM" = 0 ] && NOTES+=("AMD GPU without ROCm: using Vulkan when available.")
  [ "$HAS_INTEL" = 1 ] && [ "$HAS_OPENVINO" = 0 ] && NOTES+=("Intel GPU without OpenVINO toolkit: using Vulkan when available.")
  { [ "$HAS_NVIDIA$HAS_AMD$HAS_INTEL$HAS_VULKAN" = "0000" ]; } && NOTES+=("No GPU accelerator detected: CPU only.")
  PREFS+=(cpu)
fi

echo "Platform: $PLATFORM/$ARCH"
echo "Accelerator preference: ${PREFS[*]}"
for n in "${NOTES[@]:-}"; do [ -n "$n" ] && echo "  note: $n"; done
[ -n "${LENS_MODELS_DIR:-}" ] && echo "Model cache: $LENS_MODELS_DIR"
echo "Runtime packages: $PACKAGES_DIR"
[ "$DRY_RUN" = 1 ] && echo "(dry run: nothing will be downloaded)"

JSON_SELECTED="$(printf '%s\n' "${SELECTED[@]:-}" | "$PYTHON" -c 'import json,sys; print(json.dumps([l.strip() for l in sys.stdin if l.strip()]))')"

PLAN="$(PLATFORM="$PLATFORM" ARCH="$ARCH" PREFS="${PREFS[*]}" SELECTED="$JSON_SELECTED" "$PYTHON" - "$CATALOG" <<'PY'
import json, os, sys
cat = json.load(open(sys.argv[1], encoding="utf-8"))
prefs = os.environ["PREFS"].split()
wanted = set(json.loads(os.environ["SELECTED"]))
for pkg in cat["packages"]:
    if wanted and pkg["id"] not in wanted:
        continue
    cands = [v for v in pkg["variants"]
             if v["platform"] == os.environ["PLATFORM"] and v["arch"] == os.environ["ARCH"]]
    if not cands:
        print(f"NOTE\t{pkg['id']}\tno {os.environ['PLATFORM']}/{os.environ['ARCH']} variant")
        continue
    chosen = None
    for acc in prefs:
        chosen = next((v for v in cands if v["accelerator"] == acc), None)
        if chosen:
            break
    chosen = chosen or cands[0]
    print(f"PLAN\t{pkg['id']}\t{chosen['id']}\t{chosen['label']}\t{chosen['accelerator']}")
    for d in chosen["downloads"]:
        print(f"DL\t{pkg['id']}\t{d['url']}\t{d['sha256']}\t{d['size_bytes']}")
PY
)"

PKG_NAMES=(); PKG_VARIANTS=(); PKG_LABELS=()
while IFS=$'\t' read -r kind a b c d; do
  case "$kind" in
    NOTE) echo "  note: $a: $b" ;;
    PLAN)
      PKG_NAMES+=("$a"); PKG_VARIANTS+=("$b"); PKG_LABELS+=("$c")
      echo "[plan] $a -> $b ($c)" ;;
  esac
done <<< "$PLAN"

if [ "$DRY_RUN" = 1 ]; then
  while IFS=$'\t' read -r kind a b c d; do [ "$kind" = DL ] && echo "  would download: $b"; done <<< "$PLAN"
  exit 0
fi

install_package() {
  local pkg="$1" variant="$2" label="$3"
  local target="$PACKAGES_DIR/$pkg"
  if [ -f "$target/record.json" ] && [ "$FORCE" = 0 ]; then
    echo "[skip] $pkg: already installed ($target); use --force to reinstall"
    return
  fi
  local staging="$PACKAGES_DIR/.staging/$pkg"
  rm -rf "$staging"; mkdir -p "$staging/.downloads" "$staging/payload"
  local idx=0 url sha size archive name actual_size actual_hash
  while IFS=$'\t' read -r kind p url sha size; do
    [ "$kind" = DL ] || continue
    [ "$p" = "$pkg" ] || continue
    [ "$size" = "None" ] && size=0
    case "$url" in https://*) ;; *) echo "non-HTTPS download: $url" >&2; return 1 ;; esac
    [ "${#sha}" = 64 ] || { echo "missing SHA-256 for $url" >&2; return 1; }
    name="${url##*/}"
    archive="$staging/.downloads/$idx-$name"
    echo "  downloading $name ..."
    curl -fL --retry 3 -o "$archive" "$url"
    actual_size=$(wc -c < "$archive" | tr -d ' ')
    if [ "$size" != "0" ] && [ "$actual_size" != "$size" ]; then
      echo "size mismatch for $name (expected $size, got $actual_size)" >&2; return 1
    fi
    actual_hash=$($HASH "$archive" | awk '{print $1}' | tr '[:upper:]' '[:lower:]')
    [ "$actual_hash" = "$(echo "$sha" | tr '[:upper:]' '[:lower:]')" ] || { echo "SHA-256 mismatch for $name" >&2; return 1; }
    case "$name" in
      *.zip)
        command -v unzip >/dev/null || { echo "unzip is required" >&2; return 1; }
        unzip -Z1 "$archive" | while read -r e; do
          case "$e" in /*|\\*|[A-Za-z]:*) echo "unsafe archive entry: $e" >&2; exit 1 ;; esac
          case "/$e/" in *"/../"*) echo "unsafe archive entry: $e" >&2; exit 1 ;; esac
        done
        unzip -q -o "$archive" -d "$staging/payload" ;;
      *)
        tar -tf "$archive" | while read -r e; do
          case "$e" in /*|[A-Za-z]:*) echo "unsafe archive entry: $e" >&2; exit 1 ;; esac
          case "/$e/" in *"/../"*) echo "unsafe archive entry: $e" >&2; exit 1 ;; esac
        done
        tar -xf "$archive" -C "$staging/payload" ;;
    esac
    rm -f "$archive"; idx=$((idx + 1))
  done <<< "$PLAN"
  chmod -R u+rwX "$staging/payload"
  find "$staging/payload" -type f \( -name '*-cli' -o -name 'llama-*' -o -name 'ffmpeg' -o -name 'ffprobe' \) -exec chmod +x {} +
  RECORD_PKG="$pkg" RECORD_VARIANT="$variant" RECORD_LABEL="$label" RECORD_JSON="$staging/payload/record.json" "$PYTHON" - <<'PY'
import json, os, datetime
json.dump({
    "runtime_id": os.environ["RECORD_PKG"],
    "variant_id": os.environ["RECORD_VARIANT"],
    "label": os.environ["RECORD_LABEL"],
    "installed_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
}, open(os.environ["RECORD_JSON"], "w", encoding="utf-8"), indent=2)
PY
  rm -rf "$target"
  mv "$staging/payload" "$target"
  echo "  installed -> $target"
}

i=0
while [ "$i" -lt "${#PKG_NAMES[@]}" ]; do
  install_package "${PKG_NAMES[$i]}" "${PKG_VARIANTS[$i]}" "${PKG_LABELS[$i]}"
  i=$((i + 1))
done
echo "done"
