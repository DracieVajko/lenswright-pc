import json
import urllib.error
import urllib.request

for mid in ("remote-test", "../escape"):
    req = urllib.request.Request(
        "http://127.0.0.1:8106/v1/models/uninstall",
        data=json.dumps({"id": mid}).encode(),
        headers={"content-type": "application/json"},
    )
    try:
        print(mid, urllib.request.urlopen(req).read().decode())
    except urllib.error.HTTPError as error:
        print(mid, error.code, error.read().decode())
