import json
import urllib.error
import urllib.request


def post(path, payload):
    request = urllib.request.Request(
        "http://127.0.0.1:8106" + path,
        data=json.dumps(payload).encode(),
        headers={"content-type": "application/json"},
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.status, json.load(response)
    except urllib.error.HTTPError as error:
        return error.code, json.loads(error.read().decode())


print("folder preflight:", post("/v1/models/preflight", {"model": "UnitGGUF"}))
print("bad repo:", post("/v1/models/add", {"repo_id": "../escape/x"}))
print("unknown repo:", post("/v1/models/add", {"repo_id": "no-such-owner/no-such-model-xyz"}))
