"""Unified WebUI must expose every real tab, including Tasks."""
import re

import unified_server as us
from fastapi.testclient import TestClient


def test_webui_has_unified_tabs():
    c = TestClient(us.app)
    r = c.get("/webui")
    assert r.status_code == 200
    html = r.text
    for tab in ("Transcribe", "Video", "Upscale", "Inpaint", "Generate", "Caption", "Tools", "Models", "Settings", "Tasks"):
        assert tab in html, f"missing tab {tab}"


def test_tasks_tab_is_wired_into_the_tab_list():
    """A visible tab button and panel are not enough: showTab() only walks TABS."""
    html = TestClient(us.app).get("/webui").text
    match = re.search(r"const TABS = \[(.*?)\];", html)
    assert match, "TABS array not found"
    assert "'tasks'" in match.group(1), "Tasks button exists but is missing from TABS"
    assert "'vid'" in match.group(1), "Video button exists but is missing from TABS"
    assert 'id="vidAsr"' in html and 'id="vidOcr"' in html
    assert 'name="vidOrder"' in html
    assert 'id="formTasks"' in html
    assert 'id="tabTasks"' in html


def test_task_rows_escape_user_fields_and_use_delegated_actions():
    """Task names/folders are user-controlled; inline handlers would be stored XSS."""
    html = TestClient(us.app).get("/webui").text
    assert "esc(t.name" in html
    assert 'data-task-action="run"' in html
    assert 'onclick="runTask(' not in html
    assert "encodeURIComponent(id)" in html


def test_webui_supports_optional_bearer_token():
    """The bundled UI must keep working when LENSWRIGHT_API_TOKEN is enabled."""
    html = TestClient(us.app).get("/webui").text
    assert 'id="apiToken"' in html
    assert "lenswright_api_token" in html
    assert "Authorization" in html
