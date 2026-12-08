import sys
import textwrap

import pytest

from unified.mcp_client import McpError, McpStdioClient

FAKE_SERVER = textwrap.dedent('''
    import json
    import sys

    def reply(msg_id, result):
        print(json.dumps({"jsonrpc": "2.0", "id": msg_id, "result": result}), flush=True)

    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        msg = json.loads(line)
        method = msg.get("method")
        if method == "initialize":
            reply(msg["id"], {"protocolVersion": "2025-06-18",
                              "capabilities": {"tools": {}},
                              "serverInfo": {"name": "fake", "version": "1"}})
        elif method == "tools/list":
            reply(msg["id"], {"tools": [{
                "name": "blender_ping",
                "description": "Ping Blender",
                "inputSchema": {"type": "object", "properties": {"value": {"type": "integer"}}}}]})
        elif method == "tools/call":
            if msg["params"]["name"] == "missing":
                print(json.dumps({"jsonrpc": "2.0", "id": msg["id"],
                                  "error": {"code": -32602, "message": "unknown tool"}}), flush=True)
            else:
                reply(msg["id"], {"content": [{"type": "text", "text": "pong"}]})
        elif "id" in msg:
            print(json.dumps({"jsonrpc": "2.0", "id": msg["id"],
                              "error": {"code": -32601, "message": "no method"}}), flush=True)
''')


def fake_command(tmp_path):
    path = tmp_path / "fake_mcp.py"
    path.write_text(FAKE_SERVER, encoding="utf-8")
    return [sys.executable, str(path)]


def test_initialize_list_and_call(tmp_path):
    with McpStdioClient(fake_command(tmp_path)) as client:
        tools = client.list_tools()
        assert [t.name for t in tools] == ["blender_ping"]
        assert tools[0].description == "Ping Blender"
        result = client.call_tool("blender_ping", {"value": 1})
        assert result["content"][0]["text"] == "pong"


def test_tool_error_is_raised(tmp_path):
    with McpStdioClient(fake_command(tmp_path)) as client:
        with pytest.raises(McpError, match="unknown tool"):
            client.call_tool("missing", {})


def test_command_that_exits_is_reported(tmp_path):
    with pytest.raises(McpError):
        with McpStdioClient([sys.executable, "-c", "raise SystemExit(2)"]):
            pass
