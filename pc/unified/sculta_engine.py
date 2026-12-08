"""Optional Sculta 3D engine for the PC server.

Runs a native ``sculta`` binary when ``LENSWRIGHT_SCULTA`` is set, otherwise the
npm WASM CLI (``npx -y sculta-3d``). Each call uses a temporary directory and
returns the produced GLB/PNG/SVG bytes.

Sculta is GPL-3.0-or-later; the binary or npm package keeps its own licence.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path

MAX_SCRIPT_CHARS = 64 * 1024
TIMEOUT_S = 180


class ScultaMissing(RuntimeError):
    """No native binary and no npx available."""


@dataclass
class ScultaOutput:
    ok: bool
    stdout: str
    glb: bytes | None
    png: bytes | None
    svg: bytes | None


def valid_script(script: str) -> bool:
    return bool(script and script.strip()) and len(script) <= MAX_SCRIPT_CHARS


def _npx() -> str | None:
    return shutil.which("npx.cmd") or shutil.which("npx")


def build_command(
    script: Path,
    out_glb: Path,
    out_png: Path | None,
    out_svg: Path | None,
) -> list[str] | None:
    binary = (os.environ.get("LENSWRIGHT_SCULTA") or "").strip()
    if binary:
        base = [binary]
    else:
        npx = _npx()
        if npx is None:
            return None
        base = [npx, "-y", "sculta-3d"]
    cmd = base + ["eval", "--strict", "--out", str(out_glb)]
    if out_png is not None:
        cmd += ["--render", str(out_png)]
    if out_svg is not None:
        cmd += ["--draw", str(out_svg)]
    cmd.append(str(script))
    return cmd


def run_eval(script: str, timeout: int = TIMEOUT_S) -> ScultaOutput:
    if not valid_script(script):
        raise ValueError(f"script required (max {MAX_SCRIPT_CHARS} chars)")
    with tempfile.TemporaryDirectory(prefix="lenswright_sculta_") as tmp:
        work = Path(tmp)
        script_file = work / "model.sculta"
        script_file.write_text(script, encoding="utf-8")
        glb = work / "model.glb"
        png = work / "model.png"
        svg = work / "model.svg"
        cmd = build_command(script_file, glb, png, svg)
        if cmd is None:
            raise ScultaMissing(
                "Sculta is not installed: set LENSWRIGHT_SCULTA or install Node.js")
        try:
            proc = subprocess.run(
                cmd, cwd=tmp, capture_output=True, text=True, timeout=timeout)
        except subprocess.TimeoutExpired:
            return ScultaOutput(False, f"timed out after {timeout}s", None, None, None)
        output = ((proc.stdout or "") + (proc.stderr or ""))[-4000:]

        def read(path: Path) -> bytes | None:
            return path.read_bytes() if path.is_file() else None

        return ScultaOutput(
            ok=proc.returncode == 0,
            stdout=output,
            glb=read(glb),
            png=read(png),
            svg=read(svg),
        )
