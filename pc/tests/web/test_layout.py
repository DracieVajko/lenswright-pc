"""Keyboard, zoom, text size and motion of the WebUI, with content on the pages."""
from __future__ import annotations

import pytest

from . import demo
from .conftest import AXE_CDN
from .selectors import all_tab_selectors
from .test_language import open_page

pytestmark = pytest.mark.ui

# What sticks out of the window, or is cut off inside a button.
OUTSIDE = """() => {
    const wide = document.documentElement.scrollWidth > innerWidth;
    const bad = [];
    for (const e of document.querySelectorAll('button, input, select, textarea, h1, h2, h3, p, label, .stat-card, .badge, .state')) {
        const r = e.getBoundingClientRect();
        if (!r.width || !r.height || e.closest('.skip, .sr-only') || getComputedStyle(e).clipPath !== 'none') continue;
        if (r.left < -1 || r.right > innerWidth + 1) bad.push((e.id || e.className || e.textContent).slice(0, 40));
        else if (e.tagName === 'BUTTON' && !e.closest('.sidebar') && e.scrollWidth > e.clientWidth + 1) bad.push('cut: ' + e.textContent.slice(0, 40));
    }
    return wide || bad.length ? {wide, bad} : null;
}"""


def problems(page):
    found = {}
    for name, sel in all_tab_selectors().items():
        page.click(sel)
        demo.settle(page)
        wrong = page.evaluate(OUTSIDE)
        if wrong:
            found[name] = wrong
    return found


@pytest.mark.parametrize("width", [320, 375, 768, 1280, 1920])
@pytest.mark.parametrize("locale", ["sk-SK", "en-GB"])
def test_nothing_sticks_out(browser, live_server, width, locale):
    """640 x 400 is 1280 x 800 with a zoom of 200 %; 320 is the narrowest WCAG asks for."""
    page = open_page(browser, live_server, locale)
    page.set_viewport_size({"width": width, "height": 800})
    assert problems(page) == {}
    page.context.close()


@pytest.mark.parametrize("size", ["zoom", "text"])
def test_zoom_200_and_the_largest_text(browser, live_server, size):
    page = open_page(browser, live_server, "sk-SK")
    if size == "zoom":
        page.set_viewport_size({"width": 640, "height": 400})
    else:
        before = page.evaluate("parseFloat(getComputedStyle(document.body).fontSize)")
        page.evaluate("setLook('lenswright-size', '150')")
        after = page.evaluate("parseFloat(getComputedStyle(document.body).fontSize)")
        assert after == pytest.approx(before * 1.5, rel=0.02)
    assert problems(page) == {}
    page.context.close()


def test_the_menu_works_with_the_keyboard(browser, live_server):
    page = open_page(browser, live_server, "en-GB")
    page.keyboard.press("Tab")
    assert page.evaluate("document.activeElement.className") == "skip"
    page.keyboard.press("Tab")
    assert page.evaluate("document.activeElement.id") == "tabOverview"
    outline = page.evaluate("getComputedStyle(document.activeElement).outlineStyle")
    assert outline == "solid"
    seen = [page.inner_text("#pageTitle")]
    for _ in range(12):
        page.keyboard.press("ArrowDown")
        seen.append(page.inner_text("#pageTitle"))
    assert seen == ["Overview", "Generate", "Edit", "Upscale", "Describe", "Transcribe", "Video", "Voice",
                    "Outputs", "Models", "Tools", "Tasks", "Settings"]
    page.keyboard.press("Home")
    assert page.inner_text("#pageTitle") == "Overview"
    # Only the chosen page is in the tab order, so the content is one key away.
    page.keyboard.press("Tab")
    assert page.evaluate("!!document.activeElement.closest('.sidebar')") is False
    page.context.close()


def test_every_control_can_be_reached_and_shows_it(browser, live_server):
    page = open_page(browser, live_server, "en-GB")
    for name, sel in all_tab_selectors().items():
        page.click(sel)
        demo.settle(page)
        page.focus("#page")
        wanted = page.evaluate("""() => [...document.querySelectorAll('#page button, #page a[href], #page input, #page select, #page textarea, #page summary')]
            .filter(e => !e.disabled && e.tabIndex >= 0 && e.checkVisibility() && e.type !== 'radio').length""")
        reached = 0
        for _ in range(wanted + 12):
            page.keyboard.press("Tab")
            state = page.evaluate("""() => { const e = document.activeElement; if (!e.closest('#page')) return null;
                const s = getComputedStyle(e); return {radio: e.type === 'radio', plain: e.matches('button, a[href], input, select, textarea, summary'),
                    ring: s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) >= 2, id: e.id || e.textContent.slice(0, 30)}; }""")
            if state is None:
                break
            assert state["ring"], (name, state)
            reached += state["plain"] and not state["radio"]
        assert reached >= wanted, name
    page.context.close()


def test_the_preview_closes_with_escape_and_returns_the_focus(browser, live_server):
    page = open_page(browser, live_server, "en-GB")
    page.click("#tabOutputs")
    button = page.locator("[aria-label='Preview lighthouse.svg']")
    button.focus()
    page.keyboard.press("Enter")
    assert page.evaluate("document.getElementById('outputPreview').open") is True
    page.keyboard.press("Escape")
    assert page.evaluate("document.getElementById('outputPreview').open") is False
    assert button.evaluate("e => e === document.activeElement") is True
    page.context.close()


@pytest.mark.parametrize("how", ["system", "setting"])
def test_less_motion(browser, live_server, how):
    page = open_page(browser, live_server, "en-GB")
    panel = "getComputedStyle(document.getElementById('formOverview')).animationName"
    assert page.evaluate(panel) == "appear"
    if how == "system":
        page.emulate_media(reduced_motion="reduce")
    else:
        page.click("#tabSettings")
        page.check("#lookCalm")
        page.click("#tabOverview")
    assert page.evaluate(panel) == "none"
    assert page.evaluate("getComputedStyle(document.querySelector('button')).transitionDuration") in ("0s", "")
    page.context.close()


@pytest.mark.parametrize("theme", ["light", "dark"])
def test_pages_with_content_are_wcag22aa_clean(browser, live_server, theme):
    """The same check as in test_a11y.py, with filled pages, in Slovak and all colours."""
    page = open_page(browser, live_server, "sk-SK", color_scheme=theme)
    page.add_script_tag(url=AXE_CDN)
    found = {}
    for i, (name, sel) in enumerate(all_tab_selectors().items()):
        page.evaluate("a => setLook('lenswright-accent', a)", ["sage", "midnight", "plum", "amber", "coral"][i % 5])
        page.click(sel)
        demo.settle(page)
        wrong = page.evaluate("""async () => (await axe.run(document, {runOnly: {type: 'tag',
            values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']}})).violations
            .map(v => [v.id, v.nodes.map(n => n.target.join(' ') + ' ' + (n.any[0] || {}).message)])""")
        if wrong:
            found[name] = wrong
    assert found == {}
    page.context.close()
