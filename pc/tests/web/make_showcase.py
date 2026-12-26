"""Draw the WebUI pictures in docs/showcase again, with the invented data.

    cd pc && python -m tests.web.make_showcase http://127.0.0.1:8101

Any running Lenswright server will do: the page comes from it, all answers of
the API come from demo.py.
"""
from __future__ import annotations

import io
import sys
from pathlib import Path

from PIL import Image
from playwright.sync_api import sync_playwright

from . import demo

OUT = Path(__file__).resolve().parents[3] / "docs" / "showcase"
STILLS = {"showcase-pc": ("Overview", "dark"), "webui-generate": ("Txt", "light"), "webui-tools": ("Tools", "light")}
WALK = ["Overview", "Txt", "Img", "Tr", "Outputs", "Models", "Settings"]


def main(base):
    demo.ANSWERS["/v1/models"]["missing_models"] = []
    demo.ANSWERS["/health"].update(busy=False, queue=0)
    with sync_playwright() as p:
        browser = p.chromium.launch()

        def shot(tab, theme):
            page = browser.new_context(locale="en-GB", color_scheme=theme, reduced_motion="reduce",
                                       viewport={"width": 1280, "height": 800}).new_page()
            demo.fill(page)
            page.goto(f"{base}/webui", wait_until="networkidle")
            page.click(f"#tab{tab}")
            demo.settle(page)
            png = page.screenshot()
            page.context.close()
            return Image.open(io.BytesIO(png)).convert("RGB")

        for name, (tab, theme) in STILLS.items():
            shot(tab, theme).save(OUT / f"{name}.png", optimize=True)
        frames = [shot(tab, "dark").resize((1024, 640), Image.LANCZOS).quantize(255, method=Image.Quantize.MAXCOVERAGE) for tab in WALK]
        frames[0].save(OUT / "showcase-pc.gif", save_all=True, append_images=frames[1:], duration=2200, loop=0, optimize=True)
        browser.close()


if __name__ == "__main__":
    main(sys.argv[1].rstrip("/"))
