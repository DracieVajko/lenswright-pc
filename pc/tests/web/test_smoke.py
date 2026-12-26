"""Smoke tier: every tab opens, no JS errors, core controls respond.

Runs in every PR (see .github/workflows/ui-tests.yml). Keep it under ~3 min.
"""
from __future__ import annotations

import pytest

from .selectors import GENERATE, THEME, all_tab_selectors

pytestmark = pytest.mark.ui


def test_all_tabs_open_without_js_errors(page):
    """The 11 tabs must each show their panel and log no page errors."""
    for name, sel in all_tab_selectors().items():
        page.click(sel)
        page.wait_for_timeout(120)
        assert page.locator(sel).get_attribute("aria-selected") == "true", name
    assert page.lw_errors == [], f"JS errors: {page.lw_errors}"


def test_theme_toggle_switches_and_persists(page):
    page.click(f"#{THEME['toggle']}")
    assert page.evaluate("document.documentElement.classList.contains('dark')") is True
    page.click(f"#{THEME['toggle']}")
    assert page.evaluate("document.documentElement.classList.contains('dark')") is False


def test_theme_and_colour_choice_are_kept(page):
    def accent():
        return page.evaluate(
            "getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()"
        )

    is_dark = "document.documentElement.classList.contains('dark')"
    page.evaluate("look('lenswright-theme','system'); applyLook()")
    page.emulate_media(color_scheme="dark")
    page.wait_for_function(is_dark)
    page.emulate_media(color_scheme="light")
    page.wait_for_function(f"!{is_dark}")

    page.evaluate("look('lenswright-theme','dark'); look('lenswright-accent','plum'); applyLook()")
    assert accent() == "#d6a4f0"
    page.reload()
    assert page.evaluate(is_dark) is True
    assert accent() == "#d6a4f0"
    assert page.input_value("#lookAccent") == "plum"


def test_generate_requires_a_prompt(page):
    """An empty prompt must be rejected with a dialog, not a request.

    The submit button is disabled when no image model is installed, so the
    validation logic is invoked directly (it must guard regardless of UI).
    """
    page.click("#tabTxt")
    dialogs: list[str] = []
    page.on("dialog", lambda d: (dialogs.append(d.message), d.accept()))
    page.evaluate("generateTxt()")
    page.wait_for_timeout(300)
    assert dialogs, "empty prompt should warn the user"
    assert "prompt" in dialogs[0].lower()


def test_generate_form_has_core_controls(page):
    page.click("#tabTxt")
    for key, ident in GENERATE.items():
        assert page.locator(f"#{ident}").count() == 1, key
