"""Shared semantic selectors - the single source of truth for the WebUI tests.

Every entry is a stable id/role from pc/webui_unified.html, never a CSS path
or position. Platform ports (Android/desktop) should mirror these names.
"""

TABS = {
    "overview": "tabOverview",
    "generate": "tabTxt",
    "transcribe": "tabTr",
    # tabVid is hidden: this server has no video analysis.
    "voice": "tabVoice",
    "upscale": "tabUp",
    "caption": "tabCap",
    "edit": "tabImg",
    "tools": "tabTools",
    "outputs": "tabOutputs",
    "models": "tabModels",
    "settings": "tabSettings",
    "tasks": "tabTasks",
}

THEME = {
    "toggle": "themeBtn",
    "label": "themeLabel",
}

CONSOLE = {
    "log": "webConsole",
}

GENERATE = {
    "prompt": "prompt",
    "negative": "negprompt",
    "model": "model",
    "submit": "btnTxt",
    "width": "param-width",
    "height": "param-height",
    "seed": "param-seed",
    "steps": "param-steps",
}

OVERVIEW = {
    "server_status": "statusTitle",
}


def tab_selector(name: str) -> str:
    """CSS selector for one tab button by logical name."""
    return f"#{TABS[name]}"


def all_tab_selectors() -> dict[str, str]:
    return {name: f"#{ident}" for name, ident in TABS.items()}
