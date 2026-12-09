import json
import urllib.request

data = json.load(urllib.request.urlopen("http://127.0.0.1:8106/v1/models"))["data"]
for model in data:
    print(
        model["id"],
        model.get("quant"),
        model.get("architecture"),
        model.get("context_length"),
        model.get("parameter_count"),
        model.get("estimated_ram_gb"),
    )
