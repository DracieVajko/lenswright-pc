#!/usr/bin/env bash
# Test double for sd-cli: records start/end times and copies a fixture PNG.
set -u
out=""
prev=""
for arg in "$@"; do
  if [ "$prev" = "-o" ]; then out="$arg"; fi
  prev="$arg"
done
start=$(date +%s%3N)
printf 'start %s\n' "$start" >> /tmp/lw-gate.log
sleep 1
cp /mnt/e/LenswrightPC/testdata/images/android_colorize.png "$out"
end=$(date +%s%3N)
printf 'end %s\n' "$end" >> /tmp/lw-gate.log
