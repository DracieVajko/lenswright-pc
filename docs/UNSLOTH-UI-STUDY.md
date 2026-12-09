# Unsloth Studio (Desktop) UI/engine study

Date: 2026-12-09. Target: `C:\Users\DracieVajko\AppData\Local\Unsloth Studio (Desktop)\unsloth-studio.exe`
(36 MB), static inspection only. REA MCP tools are not registered in this session,
so this is a supported static pass (strings and asset names), not decompilation.
No Unsloth process was started or modified.

## Observed facts

- The binary is a **Tauri** desktop app: `tauri` appears 422 times, `WebView2`
  24 times, plus `unsloth_studio::browser_webview` and `src\browser_downloads.rs`
  Rust symbol paths. The UI is web assets embedded in the executable.
- Embedded asset names (hashed Vite bundles) describe the product structure:
  - Chat shell: `chat-page`, `chat-tab`, `composer-model-picker`,
    `chat-runtime-store`, `context-usage-bar`, `chat-history-storage`,
    `sidebar-organization-storage`, `active-chat-menu-store`,
    `sync-pinned-chats`, `confirm-stop-running-chats`.
  - Model/memory: `model-memory-section`, `monitor-loaded-models`,
    `use-loaded-models`, `model-auto-switch-section`, `per-model-config`,
    `model-config-draft`, `sampling-memory`, `unified-memory-load-refusal`,
    `model-load-prompt`.
  - Tabs: `profile-tab`, `voice-tab`, `knowledge-tab`, `connections-tab`,
    `agents-tab`, `browser-tab`, `personalization-tab`, `sandbox-tab`,
    `import-export-tab`, `api-keys-tab`, `debugging-tab`, `about-tab`,
    `keyboard-shortcuts-tab`.
  - Models/downloads: `Choose a GGUF model`, `GGUF models`,
    `Choose model download location`, `browser-downloads.json`,
    `download_and_install`.
  - Runtime: a managed `llama-server` under `~/.unsloth/llama.cpp`, with
    `stop_server`, model warm/loaded tracking and "Training is starting or
    still running" guards.
- Strings show per-model configuration, context usage, loaded-model monitoring
  and an explicit refusal path when memory is insufficient.

## Inferences (not proven)

- The UI is a chat-first workspace: a left sidebar of chats, a center chat with
  a composer that owns the model picker, and settings as tabbed panels.
- Memory management is a first-class UI concern: the app estimates model
  memory, shows what is loaded, and refuses to load with an explanation rather
  than crashing.
- Downloads are managed inside the app (location picker, GGUF chooser,
  progress) instead of being a browser side effect.
- The Rust backend owns process lifecycle (start/stop `llama-server`) and the
  webview; the UI is TypeScript assets.

## What Lenswright should adopt

Keep our own visual language; adopt the *behavior*, not the look:

1. **Composer owns the model picker.** Put the active model + kind directly
   above the Generate/Transcribe input, with the context-usage bar next to it,
   instead of a separate dropdown far from the action. (Android already has a
   spinner; the PC WebUI should mirror it.)
2. **Model memory section on every model card.** Show estimated RAM/VRAM,
   quant, context and a fit verdict (READY / LOW MEMORY / NO RUNTIME), using
   our existing compatibility engine. This matches `model-memory-section` and
   `unified-memory-load-refusal`.
3. **One refusal message.** When a model cannot load, return the reason,
   the numbers and the next action (unload X, pick a smaller quant) instead of
   a bare 503.
4. **Loaded-model monitor.** A small "resident now" panel (`monitor-loaded-models`)
   in Settings with a release button; we already have the engine release API.
5. **Sidebar organization.** Group outputs/jobs by kind, keep pinned items and
   show storage usage (`sidebar-organization-storage`).
6. **Download manager in-app.** Model location picker + GGUF chooser + progress
   (we now have the Rust model manager with resume/progress; the UI should use it).
7. **Tabbed settings.** General, Models, Voice, Connections, Agents, API keys,
   Import/Export, About, Shortcuts, Debugging - one tab per concern instead of a
   long scroll (our current Settings screen jumps to the console).
8. **Guard rails for long jobs.** "Stop running chats/tasks" confirmation and
   a training/task-in-progress quit guard.

## Concrete next UI tasks

- [x] PC WebUI: model-memory line + fit chip in each model row (size, estimated RAM, fit status, free RAM).
- [ ] PC WebUI: context-usage bar under the prompt. Skipped: this WebUI has no chat/context window; an image prompt has no model context limit. Add it when a chat/LES tab exists.
- [x] PC WebUI: resident-models panel with Release (honest empty state for process-backed engines) plus temp-file cleanup.
- [x] PC WebUI: tabbed settings (General/Models/Connections/API keys/About).
- [x] PC WebUI: direct-URL download form, local-file import and per-row install progress backed by `/v1/models/*`. Builtin HF snapshot downloads still run in the Python app.
- [ ] Android: mirror the same sections in the existing native screens (pending).

## Sources

- `unsloth-studio.exe` strings and embedded asset names (observed 2026-12-09).
- Lenswright's own compatibility engine (`docs/ANDROID-DOWNLOAD-CATALOGUE.md`).
