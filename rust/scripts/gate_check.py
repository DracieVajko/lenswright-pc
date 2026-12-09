import json
import threading
import urllib.request


def generate():
    request = urllib.request.Request(
        "http://127.0.0.1:8107/v1/images/generations",
        data=json.dumps({"prompt": "gate test", "size": "64x64", "model": "DreamShaper_8"}).encode(),
        headers={"content-type": "application/json"},
    )
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.status


results = []
threads = [threading.Thread(target=lambda: results.append(generate())) for _ in range(2)]
for thread in threads:
    thread.start()
for thread in threads:
    thread.join()
print(results)
