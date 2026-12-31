"""Visual regression: screenshots per tab x viewport x theme.

Baselines live in tests/web/baselines/ (committed). A missing baseline is
written and the test is skipped for that case; a changed baseline fails with
the diff saved under tests/web/artifacts/.

    UPDATE_BASELINES=1  rewrite all baselines (review the diff before commit)
"""
from __future__ import annotations

import io
import os
import sys

import pytest

from .selectors import THEME, all_tab_selectors
from .conftest import BASELINES

# Pixel baselines are only comparable inside one rendering environment
# (font rasterisation differs between Windows, macOS and Linux). Each
# platform keeps its own set under baselines/<platform>/.
PLATFORM = ("windows" if sys.platform.startswith("win")
            else "macos" if sys.platform == "darwin" else "linux")
BASELINES = BASELINES / PLATFORM

pytestmark = pytest.mark.ui_visual

VIEWPORTS = [(375, 812), (768, 1024), (1280, 800), (1920, 1080)]
THEMES = ["light", "dark"]
MAX_DIFF_RATIO = 0.01  # 1% of pixels may differ (font AA)


def _diff_ratio(a: bytes, b: bytes) -> float:
    from PIL import Image, ImageChops

    ia = Image.open(io.BytesIO(a)).convert("RGB")
    ib = Image.open(io.BytesIO(b)).convert("RGB")
    if ia.size != ib.size:
        return 1.0
    diff = ImageChops.difference(ia, ib).convert("L")
    changed = sum(1 for px in diff.getdata() if px > 8)
    return changed / (ia.size[0] * ia.size[1])


@pytest.mark.parametrize("theme", THEMES)
@pytest.mark.parametrize("width,height", VIEWPORTS)
def test_tab_screenshots_match_baselines(browser, live_server, theme, width, height, artifacts):
    # Pinned like the smoke-test page: the WebUI picks Slovak or English from
    # the browser language, so the host locale must not leak into baselines.
    page = browser.new_page(locale="en-GB", viewport={"width": width, "height": height})
    try:
        page.goto(f"{live_server}/webui", wait_until="load")
        page.wait_for_selector("#tabOverview")
        if theme == "dark":
            page.click(f"#{THEME['toggle']}")
        # Volatile panels (console lines, recent outputs, toasts) change size
        # between runs and shift every element below them; hide them and stop
        # animations so the screenshots are deterministic.
        page.add_style_tag(content="""
            .console-panel, #recentPanel, #toast, #outputsList, #outputsHint,
            #outputsDir { display: none !important; }
            * { transition: none !important; animation: none !important; }
        """)
        # The test server gets another port every time.
        page.evaluate("document.getElementById('serverAddress').textContent = '127.0.0.1:8101'")
        update = os.environ.get("UPDATE_BASELINES") == "1"
        missing, changed = [], []
        for name, sel in all_tab_selectors().items():
            page.click(sel)
            # Let async data (models, status, outputs) settle before capturing,
            # so a screenshot never races the app's own fetches.
            page.wait_for_timeout(300)
            page.wait_for_load_state("networkidle")
            # Dynamic regions (console timestamps, live status, recent
            # outputs) are masked so screenshots are deterministic.
            shot = page.screenshot(full_page=False, mask=[
                page.locator(".console-panel"),
                page.locator("#statusDetail") if page.locator("#statusDetail").count() else page.locator(".console-panel"),
                page.locator("#recentPanel") if page.locator("#recentPanel").count() else page.locator(".console-panel"),
            ])
            base = BASELINES / f"{name}-{width}x{height}-{theme}.png"
            if update or not base.exists():
                base.parent.mkdir(parents=True, exist_ok=True)
                base.write_bytes(shot)
                missing.append(name)
                continue
            ratio = _diff_ratio(base.read_bytes(), shot)
            if ratio > MAX_DIFF_RATIO:
                out = artifacts / f"diff-{name}-{width}x{height}-{theme}.png"
                out.parent.mkdir(parents=True, exist_ok=True)
                out.write_bytes(shot)
                changed.append((name, round(ratio, 3)))
        assert not changed, f"visual changes ({theme} {width}x{height}): {changed}"
    finally:
        page.close()
