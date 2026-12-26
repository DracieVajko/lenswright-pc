"""Invented answers of the server, so that every page of the WebUI has content.

Used by the language, layout and accessibility tests and by make_showcase.py.
There is no real file, name or picture of anyone here.
"""
from __future__ import annotations

import json
from urllib.parse import urlparse

WHEN = 1767225600  # 1 January 2026, so pictures never change
SCENES = [
    ("lighthouse", "#1b2a4a", "#e08e5b", "#20344f", "#122036"),
    ("green-valley", "#8fc7e8", "#f6edc9", "#5d9a5b", "#2f5d3a"),
    ("desert-road", "#f0b27a", "#fbe6c2", "#c4703f", "#7a3b22"),
    ("winter-lake", "#a9c4dc", "#eef4f8", "#7f9db5", "#3e5a72"),
]


def scene(name):
    """A small drawn landscape."""
    _, top, low, hill, front = next(s for s in SCENES if s[0] == name)
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">
<defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="{top}"/><stop offset="1" stop-color="{low}"/></linearGradient></defs>
<path fill="url(#g)" d="M0 0h512v512H0z"/><circle cx="360" cy="170" r="42" fill="#fff" opacity=".85"/>
<path fill="{hill}" d="M0 330 120 220l90 80 110-120 192 160v172H0z"/>
<path fill="{front}" d="M0 400q130-70 260-10t252-20v142H0z"/></svg>"""


def _output(i, name, kind, size, **more):
    return {"name": name, "path": name, "url": f"/demo/{name}", "kind": kind, "size": size,
            "modified": WHEN - i * 5400, "mtime": WHEN - i * 5400, **more}


OUTPUTS = [
    _output(i, f"{s[0]}.svg", "image", 812_000 + i * 90_000, prompt="a drawn landscape", seed=41 + i, dims="512x512", elapsed=6 + i)
    for i, s in enumerate(SCENES)
] + [
    _output(4, "team-meeting.srt", "text", 5_300, elapsed=31),
    _output(5, "welcome.wav", "audio", 642_000, elapsed=3),
    _output(6, "garden-tour.mp4", "video", 18_400_000, elapsed=74),
]


def _model(ident, kind, size, installed=False, **more):
    return {"id": ident, "label": ident, "kind": kind, "size_gb": size, "installed": installed, "has_source": True,
            "engine": {"image": "stable-diffusion.cpp", "audio": "whisper.cpp"}.get(kind, "ONNX Runtime"),
            "estimated_ram_gb": size * 1.3, "compatibility": {"status": "READY", "warnings": [], "evidence": {"free_ram_gb": 9.4}},
            **more}


CATALOG = [
    _model("dream-small", "image", 2.1, True),
    _model("dream-large", "image", 6.9, install_state="downloading", install_progress=42),
    _model("huge-painter", "image", 23.8, compatibility={"status": "INSUFFICIENT_MEMORY", "warnings": ["needs 30 GB free RAM, only 9.4 GB available"]}),
    _model("whisper-turbo", "audio", 1.6, True),
    _model("ExamplePainters/VeryLongModelNameWithoutSpaces_v1", "image", 1.5),
    _model("whisper-small", "audio", 0.5),
    _model("sharp-x4", "upscale", 0.07, True),
    _model("page-reader", "ocr", 1.9, compatibility={"status": "RUNTIME_MISSING", "warnings": ["runtime 'onnx' is not installed"]}),
    _model("photo-repair", "restoration", 1.1, install_state="error"),
    _model("look-and-tell", "vlm", 1.2, has_source=False, context_length=8192, parameter_count=2.2e9),
]

ANSWERS = {
    "/health": {"status": "ok", "current_model": "dream-small", "busy": True, "queue": 2, "version": "0.0.0"},
    "/v1/models": {"data": CATALOG, "default_image_model": "dream-small", "missing_models": ["page-reader.onnx"]},
    "/v1/models/catalog": {"models": CATALOG, "kinds": [{"id": k, "label": k} for k in ("image", "audio", "upscale", "ocr", "restoration", "vlm")]},
    "/v1/models/resident": {"resident": [{"id": "dream-small", "model": "dream-small", "memory_mb": 2310, "idle_secs": 95}]},
    "/v1/models/custom": {"models": [{"name": "my-painter", "size_gb": 3.2, "state": "ready"}, {"name": "my-voice", "size_gb": 0.4, "state": "downloading", "progress": 12}]},
    "/v1/models/find": {"models": [{"id": "example/whisper-tiny", "pipeline_tag": "automatic-speech-recognition", "downloads": 1200, "likes": 31, "gated": True}]},
    "/v1/outputs": {"files": OUTPUTS, "outputs": OUTPUTS, "dir": "D:/Lenswright/outputs"},
    "/v1/runtime-catalog": {"hardware": {"platform": "windows", "arch": "x64"}, "packages": [
        {"id": "whisper.cpp", "label": "whisper.cpp", "license": "MIT", "installed": True, "recommended_variant": "cpu", "variants": [{"id": "cpu", "size_gb": 0.02}], "binaries_found": ["whisper-cli.exe"]},
        {"id": "sd.cpp", "label": "stable-diffusion.cpp", "installed": False, "recommended_variant": "vulkan", "variants": [{"id": "vulkan", "size_gb": 0.1}]}]},
    "/v1/catalogue/models": {"data": [
        {"model_id": "paint-one", "name": "Paint One", "tier": "S", "category": "image_generation", "download_gb": 6.5, "ram_min_gb": 16, "vram_min_gb": 8, "license": "Apache-2.0", "runtime": "Diffusers", "params": "3.5B", "verified": "yes", "verified_date": "2026-01-01"},
        {"model_id": "read-two", "name": "Read Two", "tier": "B", "category": "ocr", "license": "community"}]},
    "/v1/catalogue/models/paint-one/compatibility": {"status": "INSUFFICIENT_MEMORY", "warnings": ["needs 16 GB free RAM, only 9.4 GB available"]},
    "/v1/studios/recommend": {"studios": [{"id": "brand", "label": "Brand Studio"}], "models": [{"model_id": "paint-one", "name": "Paint One", "category": "image_generation", "download_gb": 6.5, "license": "Apache-2.0", "compatibility": {"status": "SAFE"}}], "warnings": []},
    "/v1/tasks": {"tasks": [
        {"id": "t1", "name": "Team meetings", "enabled": True, "run_count": 12, "last_run": WHEN, "last_result": {"ok": True}, "schedule": {"type": "daily"}},
        {"id": "t2", "name": "Lectures", "enabled": False, "run_count": 0, "schedule": {"type": "manual"}}]},
    "/v1/settings": {"version": "0.0.0", "port": 8101, "models_dir": "D:/Lenswright/models", "output_dir": "D:/Lenswright/outputs", "engines": {}},
    "/v1/settings/secrets": {"hf_token": "", "llm": {"provider": "ollama"}},
    "/v1/autostart": {"enabled": True, "supported": True, "location": ""},
    "/v1/cleanup": {"would_remove": 7, "removed": 7, "bytes": 5_200_000},
    "/v1/update/check": {"update_available": True, "latest_version": "9.9.9", "current_version": "0.0.0"},
    "/v1/upscale/vendors": {"vendor": "example", "best": "realesrgan", "available": ["realesrgan"]},
}


def fill(page):
    """Answer the API of the page with the invented data. Load the page after."""
    def answer(route):
        path = urlparse(route.request.url).path
        if path.startswith("/demo/"):
            name = path.rsplit("/", 1)[1].removesuffix(".svg")
            if name in {s[0] for s in SCENES}:
                route.fulfill(body=scene(name), content_type="image/svg+xml")
            else:
                route.fulfill(body="", content_type="application/octet-stream")
        elif path in ANSWERS:
            route.fulfill(body=json.dumps(ANSWERS[path]), content_type="application/json")
        else:
            route.continue_()

    page.route("**/*", answer)


def settle(page):
    """Wait until the opened page has its content. (The "networkidle" state of
    Playwright stays reached after the first load, so it does not help here.)"""
    page.wait_for_timeout(120)
    page.wait_for_function("[...document.querySelectorAll('.skeleton')].every(e => !e.checkVisibility())")
    page.wait_for_timeout(120)
