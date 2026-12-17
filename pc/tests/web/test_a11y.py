"""Accessibility gate: axe-core WCAG 2.2 AA must report zero violations.

Required for release (see README-TESTING.md). Manual screen-reader checks are
still required for full WCAG conformance - axe catches roughly a third.
"""
from __future__ import annotations

import pytest

from .selectors import THEME, all_tab_selectors

pytestmark = pytest.mark.ui


@pytest.mark.parametrize("theme", ["light", "dark"])
def test_every_tab_is_wcag22aa_clean(page, axe, theme):
    if theme == "dark":
        page.click(f"#{THEME['toggle']}")
    failures: dict[str, list] = {}
    for name, sel in all_tab_selectors().items():
        page.click(sel)
        page.wait_for_timeout(150)
        violations = axe()
        if violations:
            failures[name] = violations
    assert failures == {}, f"axe violations ({theme}): {failures}"
