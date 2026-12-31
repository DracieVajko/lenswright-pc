# Agent quickstart

Download and install Lenswright, then tell your agent (Claude Desktop, Claude
Code, Codex, OpenCode, Cursor, …):

> *Set up Lenswright.*

The agent runs `lw` from the Lenswright install folder
(`C:\Program Files\Lenswright\lw.exe`, `%LOCALAPPDATA%\Programs\Lenswright\lw.exe`
for a per-user install, or the portable folder):

1. `lw agent doctor` – system check. JSON with `ok`, `problems[]` and a `fix`
   command for each problem.
2. `lw agent setup --profile recommended` – prints what would be installed
   (engines, models, GB, free disk). After you agree:
   `lw agent setup --profile recommended --yes`. Progress goes to stderr;
   downloads resume. Profiles: `minimal` (FFmpeg), `recommended`, `full`.
3. `lw agent providers list` – optional API providers.
   `lw agent providers set openai --key-env OPENAI_API_KEY --model gpt-…`,
   `--key-file PATH`, or `--ask` (opens the app's Settings page so you type
   the key yourself). Keys are never arguments, never printed.
4. `lw agent integrate all --write` – registers the MCP server in every
   installed harness (each file is backed up to `*.bak-lenswright-<time>`
   first; `--remove` undoes it). Without `--write` it only prints the
   snippets.

Restart the harness. It now has the `lenswright_*` tools; the first call should
be `lenswright_capabilities`.

## HTTP clients

`lw agent mcp --http` serves streamable HTTP on `http://127.0.0.1:8103/mcp`
(loopback only). Send `Authorization: Bearer <token>`; the token is created on
first start in `<data>/agent-token` (`%APPDATA%\Lenswright\agent-token`), or
set `LENSWRIGHT_MCP_TOKEN`.

## Files and folders

| What | Where |
|---|---|
| Data folder | `%APPDATA%\Lenswright` (`LW_DATA_DIR`, `--data-dir`) |
| Discovery file of a running app | `<data>/agent.json` |
| Audit log of agent write actions | `<data>/agent-audit.log` |
| Outputs | `<data>/outputs/<kind>/` |
| Allowed input folders | home, temp, data folder; or `LENSWRIGHT_MCP_ROOTS` |

See [AGENTS-BRIDGE.md](AGENTS-BRIDGE.md) for the design and
[../skills/lenswright/SKILL.md](../skills/lenswright/SKILL.md) for the skill.
