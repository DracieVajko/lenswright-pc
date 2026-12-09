import json
import urllib.request

repo = "hf-internal-testing/tiny-random-LlamaForCausalLM"
with urllib.request.urlopen(f"https://huggingface.co/api/models/{repo}", timeout=30) as response:
    data = json.load(response)
print([item["rfilename"] for item in data.get("siblings", [])])
