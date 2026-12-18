"""Text-to-CAD: one prompt -> build123d script -> mesh artifact.

The CAD stack (``cad`` + ``build123d``/OCP) is optional, like torch:
install ``pc/requirements-cad.txt``. Without a working runtime the caller
answers an honest 503. The generated script runs in its own Python
process, so a native OCP crash cannot take the server down.
"""
from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

# build123d exporters we can write, mapped to file extensions.
FORMATS = {
    "glb": ".glb",
    "stl": ".stl",
    "step": ".step",
    "obj": ".obj",
}

SCRIPT_PROMPT = """You write build123d (Python CAD) scripts.

Rules:
- Use millimetres.
- Define the final result in a variable named `part` (a build123d Shape).
- Only import from build123d and the standard library (math).
- Never write files or run commands; the caller exports the model.
- Keep it parametric with named dimensions at the top.

User request: {prompt}

Return ONLY the Python script, no explanation."""


def runtime_error() -> str | None:
    """None when the CAD stack imports, otherwise a user-facing reason."""
    try:
        import build123d  # noqa: F401
    except Exception as exc:  # noqa: BLE001 - any import failure means unusable
        return (
            f"CAD runtime unavailable: {exc}. Install the optional CAD stack: "
            "pip install -r pc/requirements-cad.txt"
        )
    return None


def build_prompt(user_prompt: str) -> str:
    return SCRIPT_PROMPT.format(prompt=user_prompt.strip())


_FENCE = re.compile(r"```(?:python)?\s*(.*?)```", re.S)


def extract_code(reply: str) -> str | None:
    """Pull a build123d script out of an LLM reply; None when it is not one."""
    match = _FENCE.search(reply or "")
    code = (match.group(1) if match else (reply or "")).strip()
    if not code or "part" not in code:
        return None
    return code


_WRAPPER = """
import sys
ns = {{}}
exec(compile({code!r}, "<model>", "exec"), ns)
part = ns.get("part")
if part is None:
    raise SystemExit("the script did not define `part`")
out, fmt = {out!r}, {fmt!r}
from build123d import export_gltf, export_obj, export_step, export_stl
if fmt == "glb":
    export_gltf(part, out)
elif fmt == "stl":
    export_stl(part, out)
elif fmt == "step":
    export_step(part, out)
elif fmt == "obj":
    export_obj(part, out)
else:
    raise SystemExit(f"unsupported format: {{fmt}}")
print("OK")
"""


def run_script(code: str, out: Path, fmt: str, timeout: int = 300) -> tuple[bool, str]:
    """Execute the model script in a separate process and export `out`."""
    wrapper = _WRAPPER.format(code=code, out=str(out), fmt=fmt)
    try:
        proc = subprocess.run(
            [sys.executable, "-c", wrapper],
            capture_output=True, text=True, timeout=timeout,
        )
    except subprocess.TimeoutExpired:
        return False, f"CAD script timed out after {timeout}s"
    ok = proc.returncode == 0 and out.exists()
    detail = ((proc.stdout or "") + (proc.stderr or "")).strip()[-1500:]
    return ok, detail
