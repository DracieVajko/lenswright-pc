import json
import sys

from fastapi.testclient import TestClient

import unified_server as us
from unified import mcp_routes

FAKE = '''
import json
import sys

for line in sys.stdin:
    msg = json.loads(line)
    method = msg.get("method")
    if method == "initialize":
        result = {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
                  "serverInfo": {"name": "fake", "version": "1"}}
    elif method == "tools/list":
        result = {"tools": [{"name": "blender_ping", "description": "Ping",
                             "inputSchema": {"type": "object"}}]}
    elif method == "tools/call":
        result = {"content": [{"type": "text", "text": "pong"}]}
    else:
        continue
    print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": result}), flush=True)
'''


def test_routes_list_tools_and_call(tmp_path, monkeypatch):
    fake = tmp_path / "fake_mcp.py"
    fake.write_text(FAKE, encoding="utf-8")
    config = tmp_path / "mcp_servers.json"
    config.write_text(json.dumps({"servers": [{
        "id": "blender", "name": "Blender", "command": sys.executable,
        "args": [str(fake)],
    }]}), encoding="utf-8")
    monkeypatch.setattr(mcp_routes, "CONFIG", config)

    client = TestClient(us.app)

    servers = client.get("/v1/mcp/servers")
    assert servers.status_code == 200
    assert servers.json()["servers"][0]["id"] == "blender"

    tools = client.get("/v1/mcp/servers/blender/tools")
    assert tools.status_code == 200
    assert tools.json()["tools"][0]["name"] == "blender_ping"

    called = client.post("/v1/mcp/tools/call", json={
        "server_id": "blender", "tool": "blender_ping", "arguments": {}})
    assert called.status_code == 200
    assert called.json()["result"]["content"][0]["text"] == "pong"

    assert client.get("/v1/mcp/servers/nope/tools").status_code == 404
