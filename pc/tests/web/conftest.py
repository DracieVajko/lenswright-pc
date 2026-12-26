"""Fixtures for browser-based WebUI tests (Playwright + axe-core).

The suite starts the real Python server on an ephemeral port, so tests never
depend on a manually running instance or on a fixed port.

Markers:
    ui          browser tests (fast smoke + accessibility)
    ui_visual   screenshot regression (baselines under tests/web/baselines/)

Requirements: playwright (``pip install playwright && playwright install``).
Without it the whole module is skipped, keeping the default pytest run free
of browser dependencies.
"""
from __future__ import annotations

import json
import os
import socket
import subprocess
import sys
import time
from pathlib import Path

import pytest

playwright = pytest.importorskip(
    "playwright.sync_api", reason="playwright is not installed")

PC_DIR = Path(__file__).resolve().parents[2]
ARTIFACTS = PC_DIR / "tests" / "web" / "artifacts"
BASELINES = PC_DIR / "tests" / "web" / "baselines"
AXE_CDN = "https://cdn.jsdelivr.net/npm/axe-core@4.10.2/axe.min.js"


def _free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


@pytest.fixture(scope="session")
def live_server(tmp_path_factory):
    """Start unified_server on an ephemeral port and wait for /health."""
    import urllib.request

    data_dir = tmp_path_factory.mktemp("lw-data")
    port = _free_port()
    env = dict(os.environ)
    env.update({
        "HOST": "127.0.0.1",
        "PORT": str(port),
        "LW_DATA_DIR": str(data_dir),
        "LENSWRIGHT_API_TOKEN": "",
    })
    proc = subprocess.Popen(
        [sys.executable, "-m", "uvicorn", "unified_server:app",
         "--host", "127.0.0.1", "--port", str(port), "--log-level", "warning"],
        cwd=str(PC_DIR), env=env,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    base = f"http://127.0.0.1:{port}"
    deadline = time.time() + 60
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(f"{base}/health", timeout=1) as r:
                if r.status == 200:
                    break
        except Exception:
            time.sleep(0.25)
    else:
        proc.kill()
        raise RuntimeError("unified_server did not become healthy")
    yield base
    proc.terminate()
    try:
        proc.wait(timeout=10)
    except subprocess.TimeoutExpired:
        proc.kill()


@pytest.fixture(scope="session")
def browser():
    from playwright.sync_api import sync_playwright

    with sync_playwright() as p:
        br = p.chromium.launch(headless=True)
        yield br
        br.close()


@pytest.fixture()
def page(browser, live_server):
    pg = browser.new_page(locale="en-GB", viewport={"width": 1280, "height": 800})
    errors: list[str] = []
    pg.on("pageerror", lambda e: errors.append(str(e)))
    pg.goto(f"{live_server}/webui", wait_until="load")
    pg.wait_for_selector("#tabOverview")
    pg.lw_errors = errors  # type: ignore[attr-defined]
    yield pg
    pg.close()


@pytest.fixture()
def axe(page):
    """axe-core injected into the page; returns a runner callable."""
    page.add_script_tag(url=AXE_CDN)

    def run(tags=("wcag2a", "wcag2aa", "wcag21aa", "wcag22aa")):
        return page.evaluate(
            """async (tags) => {
                const r = await axe.run(document,
                    {runOnly: {type: 'tag', values: tags}});
                return r.violations.map(v => ({
                    id: v.id, impact: v.impact,
                    nodes: v.nodes.map(n => n.target.join(' ')),
                }));
            }""", list(tags))

    return run


@pytest.fixture(scope="session")
def artifacts():
    ARTIFACTS.mkdir(parents=True, exist_ok=True)
    return ARTIFACTS


def save_json(path: Path, value) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2), encoding="utf-8")
