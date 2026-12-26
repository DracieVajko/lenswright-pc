"""Every text the WebUI can show must exist in Slovak.

Two checks that need no browser: the texts written in the HTML, and the texts
the script writes to the page. `tests/web/test_language.py` adds the third one
and looks at the running page in Slovak.
"""
import re
from html.parser import HTMLParser
from pathlib import Path

HTML = (Path(__file__).resolve().parents[1] / "webui_unified.html").read_text(encoding="utf-8")
WORD = re.compile(r"[^\W\d_]{2}")
VOID = {"input", "br", "hr", "img", "meta", "link"}
LITERAL = re.compile(r"'((?:[^'\\\n]|\\.)*)'|\"((?:[^\"\\\n]|\\.)*)\"|`((?:[^`\\]|\\.)*)`")
# Where the script puts text on the page. log() writes the technical log,
# which stays English on purpose.
SINK = re.compile(
    r"(?:\.(?:textContent|innerHTML|title|placeholder)\s*\+?=(?!=)"
    r"|setAttribute\('(?:title|aria-label|placeholder)',"
    r"|\b(?:alert|confirm|tr|setLiveStatus|say\w*Status)\()"
)

# Names, codes and sample values that are the same in every language.
SAME = {
    "HTTP", "turbo", "LENSWRIGHT_API_TOKEN", "http://127.0.0.1:1234/v1", "qwen3.5-9b",
    "-c:v libx264 -crf 23 -preset medium",
}
SAME |= {f"{n} GB" for n in (4, 6, 8, 12, 16, 24, 32)}


def table():
    block = HTML.split("const SK = {", 1)[1].split("\n};", 1)[0]
    pairs = re.findall(r'^\s*"((?:[^"\\]|\\.)*)": "((?:[^"\\]|\\.)*)",?$', block, re.M)
    lines = [x for x in block.splitlines() if x.strip() and not x.strip().startswith("//")]
    assert len(pairs) == len(lines), "each line of the Slovak table is one \"English\": \"Slovak\" pair"
    assert len({k for k, _ in pairs}) == len(pairs), "a text is in the Slovak table twice"
    return {unescape(k): unescape(v) for k, v in pairs}


def unescape(text):
    text = re.sub(r"\\u\{?([0-9A-Fa-f]{4,5})\}?", lambda m: chr(int(m.group(1), 16)), text)
    return text.replace("\\n", "\n").replace("\\'", "'").replace('\\"', '"')


class _Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.open, self.found = [], []

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        hidden = tag in ("script", "style") or attrs.get("translate") == "no" or bool(self.open and self.open[-1][1])
        if not hidden:
            self.found += [attrs[k] for k in ("title", "placeholder", "aria-label") if attrs.get(k)]
        if tag not in VOID:
            self.open.append((tag, hidden))

    def handle_startendtag(self, tag, attrs):
        pass

    def handle_endtag(self, tag):
        while self.open and self.open.pop()[0] != tag:
            pass

    def handle_data(self, data):
        if self.open and not self.open[-1][1]:
            self.found.append(data)


def html_texts(html):
    page = _Page()
    page.feed(html)
    texts = (re.sub(r"\s+", " ", t).strip() for t in page.found)
    return sorted({t for t in texts if WORD.search(t)})


def statement(code, start):
    """The code from `start` to the end of its statement, strings respected."""
    depth, i = 0, start
    while i < len(code):
        c = code[i]
        if c in "'\"`":
            m = LITERAL.match(code, i)
            i = m.end() if m else i + 1
            continue
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth < 0:
                break
        elif c == ";" and depth == 0:
            break
        i += 1
    return code[start:i]


def js_texts(code):
    found = set()
    for sink in SINK.finditer(code):
        part = statement(code, sink.end())
        for m in LITERAL.finditer(part):
            before = part[: m.start()].rstrip()
            after = part[m.end():].lstrip()
            # Compared or looked up, not shown.
            if re.search(r"(?:[=!]==?|\[|\bget\w*\(|join\(|split\(|replace\(|querySelector\w*\(|getElementById\()$", before) or after[:2] in ("==", "!="):
                continue
            text = unescape(next(g for g in m.groups() if g is not None))
            if re.fullmatch(r'"? ?[\w-]+="', text):  # a piece of an attribute
                continue
            html_ish = "<" in text or ">" in text
            text = re.sub(r"\$\{.*?\}", "{}", text)
            if html_ish:
                text = re.sub(r"<[^>]*(?:>|$)|^[^<>]*(?<!/)>", "\n", text)
            for piece in re.split(r"\{\}|\n| · ", text):
                piece = bare(piece)
                if WORD.search(piece):
                    found.add(piece)
    return sorted(found)


def bare(text):
    return re.sub(r"\s+", " ", text).strip(" .:…·()?,+[]|→–—~%/")


def missing_js(code, words):
    """Texts of the script that are no whole part of a text in the table."""
    parts = {bare(p) for w in words for p in re.split(r"\{\}|\n| · ", w)} | {bare(w) for w in words}
    return [t for t in js_texts(code) if t not in parts and t not in SAME]


def script():
    code = HTML[HTML.rindex("<script>"):]
    a, b = code.index("const SK = {"), code.index("let LANG")
    return code[:a] + code[b:]


def test_the_html_is_translated():
    words = table()
    assert [t for t in html_texts(HTML[HTML.index("<body>"):]) if t not in words and t not in SAME] == []


def test_the_script_is_translated():
    assert missing_js(script(), table()) == []


def test_page_titles_are_translated():
    words = table()
    block = HTML.split("const PAGES = {", 1)[1].split("\n};", 1)[0]
    pairs = re.findall(r"\['([^']+)', '([^']+)'\]", block)
    assert len(pairs) == 13
    assert [t for pair in pairs for t in pair if t not in words] == []


def test_an_untranslated_text_is_found():
    assert html_texts('<p title="New tip">Brand new <b translate="no">Name</b></p>') == ["Brand new", "New tip"]
    code = "el.textContent = busy ? 'Brand new' : `Hello ${name} yonder`; log('only for the log'); if (k === 'x y') alert('Watch out');"
    assert missing_js(code, table()) == ["Brand new", "Hello", "Watch out", "yonder"]


def test_values_survive_the_translation():
    for english, slovak in table().items():
        assert slovak.strip(), english
        assert english.count("{}") == slovak.count("{}"), english
