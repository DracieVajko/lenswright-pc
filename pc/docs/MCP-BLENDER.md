# Blender MCP in Lenswright PC

Lenswright is the **MCP client**. Blender runs an MCP server (usually through an
add-on inside Blender), and Lenswright starts that server as a child process,
lists its tools and calls them.

References:

- Blender Lab MCP server: https://www.blender.org/lab/mcp-server/
- Blender skills: https://github.com/el4cteo/blender-skills
- Agent skills: https://github.com/oh-ashen-one/blender-agent-skills

No Blender or MCP code is bundled; the Blender add-on and server keep their own
licences.

## Setup

1. Install the Blender MCP add-on in Blender (from the server project above)
   and start its server. Keep Blender open.
2. Copy the example config:
   ```powershell
   Copy-Item pc\mcp_servers.example.json pc\mcp_servers.json
   ```
3. Set `command`, `args`, `env` and `cwd` for the server you installed. The
   `uvx blender-mcp` values are a placeholder, not a verified command.
4. Start the PC server and check:
   ```powershell
   curl http://127.0.0.1:8101/v1/mcp/servers
   curl http://127.0.0.1:8101/v1/mcp/servers/blender/tools
   ```
5. Call a tool:
   ```powershell
   curl -X POST http://127.0.0.1:8101/v1/mcp/tools/call `
     -H "Content-Type: application/json" `
     -d '{\"server_id\":\"blender\",\"tool\":\"get_scene_info\",\"arguments\":{}}'
   ```

## Endpoints

| Endpoint | Purpose |
|---|---|
| `GET /v1/mcp/servers` | configured servers |
| `GET /v1/mcp/servers/{id}/tools` | tool list with JSON schemas |
| `POST /v1/mcp/tools/call` | `{server_id, tool, arguments}` |

Each request starts the configured server, performs the handshake, runs the
call and closes it. That keeps no Blender connection resident in the Lenswright
process; Blender itself stays open.

## Security

- Commands come **only** from `pc/mcp_servers.json`; the API cannot be used to
  run arbitrary commands.
- A Blender MCP server can execute Python inside Blender, with access to the
  files Blender can read. Only enable servers you trust, on your own machine.
- `mcp_servers.json` is local configuration; keep it out of Git if it contains
  personal paths or tokens.

## Verification

`pc/tests/test_mcp_client.py` and `pc/tests/test_mcp_routes.py` run a fake MCP
server over stdio (handshake, tools/list, tools/call, error and exit paths). A
real Blender run needs Blender installed with the add-on, which is not part of
this test suite.
