import struct
from pathlib import Path

out = Path("/tmp/lw-models-test/UnitGGUF")
out.mkdir(parents=True, exist_ok=True)

def s(value: str) -> bytes:
    b = value.encode()
    return struct.pack("<Q", len(b)) + b

data = bytearray()
data += struct.pack("<I", 0x46554747)
data += struct.pack("<I", 3)
data += struct.pack("<Q", 1)
data += struct.pack("<Q", 3)
data += s("general.architecture") + struct.pack("<I", 8) + s("llama")
data += s("general.name") + struct.pack("<I", 8) + s("unit-test")
data += s("llama.context_length") + struct.pack("<I", 4) + struct.pack("<I", 8192)
data += s("token_embd.weight")
data += struct.pack("<I", 2)
data += struct.pack("<Q", 4096) + struct.pack("<Q", 8)
data += struct.pack("<I", 12)
data += struct.pack("<Q", 0)
# Pad so the file has a plausible size for the model listing.
data += b"\0" * 4096
(out / "model.gguf").write_bytes(data)
print(len(data))
