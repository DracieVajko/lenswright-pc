import json
import urllib.request

try:
    with urllib.request.urlopen(
        "http://127.0.0.1:8106/v1/models/find?q=dreamshaper&limit=3", timeout=40
    ) as response:
        print(response.status)
        print(response.read().decode()[:900])
except Exception as error:
    print(type(error).__name__, error)
