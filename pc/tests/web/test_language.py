"""The running WebUI in Slovak and English: nothing may stay untranslated."""
from __future__ import annotations

import json
import re

import pytest

from . import demo
from .selectors import all_tab_selectors

pytestmark = pytest.mark.ui

# What the invented data brings along: names, licences, addresses, versions.
NAMES = set(re.findall(r'"((?:[^"\\]|\\.)*)"', json.dumps(demo.ANSWERS)))
# Sample values in the fields.
NAMES |= {"-c:v libx264 -crf 23 -preset medium", "http://127.0.0.1:1234/v1", "qwen3.5-9b", "LENSWRIGHT_API_TOKEN"}


def open_page(browser, live_server, locale, choice="system", **options):
    page = browser.new_context(locale=locale, viewport={"width": 1280, "height": 800}, **options).new_page()
    page.lw_errors = []
    page.on("pageerror", lambda e: page.lw_errors.append(str(e)))
    if choice:
        # Only when nothing is stored, so a later choice in the page survives a reload.
        page.add_init_script(f"localStorage.getItem('lenswright-lang') || localStorage.setItem('lenswright-lang', '{choice}')")
    demo.fill(page)
    page.goto(f"{live_server}/webui", wait_until="networkidle")
    demo.settle(page)
    return page


def test_english_is_the_default(browser, live_server):
    page = open_page(browser, live_server, "sk-SK", choice="")
    assert page.get_attribute("html", "lang") == "en"
    assert page.inner_text("#pageTitle") == "Overview"
    page.context.close()


@pytest.mark.parametrize("locale, lang, title", [("sk-SK", "sk", "Prehľad"), ("en-GB", "en", "Overview"), ("de-DE", "en", "Overview")])
def test_the_language_can_follow_the_browser(browser, live_server, locale, lang, title):
    page = open_page(browser, live_server, locale)
    assert page.get_attribute("html", "lang") == lang
    assert page.inner_text("#pageTitle") == title
    page.context.close()


def test_the_choice_in_settings_wins_and_is_kept(browser, live_server):
    page = open_page(browser, live_server, "sk-SK")
    page.click("#tabSettings")
    page.select_option("#lookLang", "en")
    assert page.inner_text("#pageTitle") == "Settings"
    page.reload(wait_until="networkidle")
    assert page.inner_text("#pageTitle") == "Overview"
    page.click("#tabSettings")
    page.select_option("#lookLang", "sk")
    assert page.inner_text("#pageTitle") == "Nastavenia"
    # The value sent to the server stays the same in both languages.
    assert page.eval_on_selector("#trppkind, #trpp", "e => e.options[1].value") == "cleanup"
    page.context.close()


def test_no_text_is_left_untranslated(browser, live_server):
    page = open_page(browser, live_server, "sk-SK")
    dialogs = []
    page.on("dialog", lambda d: (dialogs.append(d.message), d.dismiss()))
    for sel in all_tab_selectors().values():
        page.click(sel)
        demo.settle(page)
    for name in ("Models", "Connections", "Keys", "About"):
        page.evaluate("n => { showTab('settings'); showSettings(n.toLowerCase()); }", name)
        demo.settle(page)
    page.evaluate("""async () => {
        showTab('txt');
        document.getElementById('add-styles-btn').click();
        document.getElementById('sample-prompts-btn').click();
        generateTxt();                       // asks for a description
        document.getElementById('studioBrief').value = 'logo'; recommendStudio();
        document.getElementById('modelQuery').value = 'whisper'; findModels();
        document.querySelector('#catalogueList button').click();
        showNewTaskForm();
        await deleteTask('t1');              // asks, and the test says no
    }""")
    demo.settle(page)
    missing = page.evaluate("[...MISSING]")
    assert {m for m in missing if not all(p in NAMES for p in m.split(" · "))} == set()
    memory = page.evaluate("document.querySelector('.model-mem span:last-child').textContent")
    assert memory == "približne 2.7 GB pamäte · 2.1 GB · stable-diffusion.cpp · teraz voľné 9.4 GB"
    assert dialogs == ["Najprv opíš obrázok (chýba opis).", "Zmazať úlohu t1?"]
    assert page.lw_errors == []
    page.context.close()


def test_file_fields_follow_the_page_not_the_browser(browser, live_server):
    page = open_page(browser, live_server, "en-GB")
    page.evaluate("setLook('lenswright-lang', 'sk')")
    page.click("#tabCap")
    field = page.locator(".file", has=page.locator("#capimg"))
    assert field.inner_text().split("\n") == ["Vybrať súbor", "Zatiaľ nič nie je vybrané"]
    page.set_input_files("#capimg", {"name": "photo.png", "mimeType": "image/png", "buffer": b"x"})
    assert field.inner_text().split("\n") == ["Vybrať súbor", "photo.png"]
    page.context.close()


def test_a_new_text_without_translation_is_reported(browser, live_server):
    page = open_page(browser, live_server, "sk-SK")
    page.evaluate("document.getElementById('pageNote').textContent = 'A brand new sentence'")
    assert "A brand new sentence" in page.evaluate("[...MISSING]")
    page.context.close()


def test_results_of_the_user_are_not_translated(browser, live_server):
    page = open_page(browser, live_server, "sk-SK")
    page.evaluate("showResult('txtout', 'Stop')")
    assert page.evaluate("document.getElementById('txtout').textContent") == "Stop"
    page.context.close()
