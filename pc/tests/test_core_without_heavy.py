"""The Core must start without Torch, Diffusers or Transformers installed."""
import subprocess
import sys
from pathlib import Path

PC = Path(__file__).resolve().parents[1]


def test_core_imports_with_heavy_runtimes_blocked():
    code = (
        "import sys\n"
        "BLOCKED = {'torch', 'diffusers', 'transformers'}\n"
        "class Blocker:\n"
        "    def find_spec(self, fullname, path=None, target=None):\n"
        "        if fullname.split('.')[0] in BLOCKED:\n"
        "            raise ImportError('blocked ' + fullname)\n"
        "        return None\n"
        "sys.meta_path.insert(0, Blocker())\n"
        "import unified_server\n"
        "print('CORE_OK')\n"
    )
    result = subprocess.run(
        [sys.executable, "-c", code], cwd=PC, capture_output=True, text=True,
        timeout=120,
    )
    assert result.returncode == 0, result.stderr[-2000:]
    assert "CORE_OK" in result.stdout
