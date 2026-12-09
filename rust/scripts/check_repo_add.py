import json
import time
import urllib.request


def post(path, payload):
    request = urllib.request.Request(
        "http://127.0.0.1:8106" + path,
        data=json.dumps(payload).encode(),
        headers={"content-type": "application/json"},
    )
    try:
        with urllib.request.urlopen(request, timeout=60) as response:
            return response.status, json.load(response)
    except urllib.error.HTTPError as error:
        return error.code, json.loads(error.read().decode())


print(post("/v1/models/add", {"repo_id": "hf-internal-testing/tiny-random-LlamaForCausalLM"}))
for _ in range(20):
    time.sleep(1)
    status, body = post("/v1/models/preflight", {"model": "tiny-random-LlamaForCausalLM"})
    print("preflight", status, body.get("ok"), body.get("installed"))
    if body.get("installed"):
        break
status, body = post("/v1/models/uninstall", {"id": "tiny-random-LlamaForCausalLM"})
print("uninstall", status, body)
