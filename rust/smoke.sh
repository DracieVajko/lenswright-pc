#!/usr/bin/env bash
set -u
B=http://127.0.0.1:8106
echo -n "webui="; curl -s -o /tmp/webui.html -w "%{http_code} %{size_download}\n" "$B/"
echo -n "models="; curl -s "$B/v1/models"; echo
echo -n "resident="; curl -s "$B/v1/models/resident"; echo
echo -n "preflight="; curl -s -X POST "$B/v1/models/preflight" -H 'content-type: application/json' -d '{"model":"nope"}'; echo
echo -n "studios="; curl -s "$B/v1/studios" | head -c 300; echo
echo -n "vendors="; curl -s "$B/v1/upscale/vendors"; echo
echo -n "packages="; curl -s "$B/v1/runtime-packages"; echo
echo -n "cleanup="; curl -s -X POST "$B/v1/cleanup" -H 'content-type: application/json' -d '{"dry_run":true}'; echo
echo -n "batch-empty="; curl -s -o /dev/null -w "%{http_code}\n" -X POST "$B/v1/batch" -H 'content-type: application/json' -d '{"jobs":[]}'
echo -n "live-create="; curl -s -X POST "$B/v1/live/sessions" -H 'content-type: application/json' -d '{"language":"sk","model":"turbo","label":"smoke"}'; echo
python3 - <<'PY'
import json, urllib.request
b="http://127.0.0.1:8106"
def req(path, data=None):
    r=urllib.request.Request(b+path, data=None if data is None else json.dumps(data).encode(), headers={"content-type":"application/json"})
    return json.load(urllib.request.urlopen(r))
s=req("/v1/live/sessions", {"language":"sk","model":"turbo","label":"smoke2"})
sid=s["id"]
print("live-append=", req(f"/v1/live/sessions/{sid}/append", {"source":"mic","text":"ahoj","item_id":"u1","elapsed_ms":1200}))
print("live-dup=", req(f"/v1/live/sessions/{sid}/append", {"source":"mic","text":"ahoj","item_id":"u1","elapsed_ms":1200}))
print("live-status=", req(f"/v1/live/sessions/{sid}")["lines"])
print("live-close=", req(f"/v1/live/sessions/{sid}/close", {})["closed"])
try:
    import websockets
    print("websockets=", websockets.__version__)
except Exception as e:
    print("websockets=missing", e)
PY
find /mnt/e/LenswrightPC/testdata -maxdepth 2 -type f 2>/dev/null | head -5
