#!/usr/bin/env bash
# Start the release server on an empty models dir and print startup + RSS.
# Usage: bash scripts/measure_server.sh [port]
set -u
port="${1:-8102}"
bin=/tmp/lw-pc-target/release/lw
data=/tmp/lw-pc-data
models=/tmp/lw-pc-empty
mkdir -p "$data" "$models"
fuser -k -9 "$port/tcp" >/dev/null 2>&1
sleep 1
start=$(date +%s%3N)
LW_DATA_DIR="$data" LW_TASKS_FILE=/tmp/lw-pc-tasks.json \
  nohup "$bin" serve --bind "0.0.0.0:$port" --models "$models" \
  >/tmp/lw-pc-server.log 2>&1 &
for _ in $(seq 1 100); do
  sleep 0.1
  if curl -sf -m 1 "http://127.0.0.1:$port/health" >/dev/null; then
    break
  fi
done
end=$(date +%s%3N)
echo "startup_ms=$((end - start))"
pid=$(ss -ltnp 2>/dev/null | grep ":$port" | sed -n 's/.*pid=\([0-9]*\).*/\1/p' | head -1)
if [ -n "$pid" ]; then
  ps -o pid,rss,etime,cmd -p "$pid" | tail -1
fi
ls -l "$bin"
curl -s "http://127.0.0.1:$port/v1/device/profile"
echo
curl -s "http://127.0.0.1:$port/v1/models"
echo
