#!/usr/bin/env python3
"""Compare the PC and Android HTTP route surfaces.

Usage (from either repo root or the dev workspace):

    python shared/tools/parity_check.py            # check, exit 1 on drift
    python shared/tools/parity_check.py --write     # also write PARITY.md
    python shared/tools/parity_check.py --init-allowlist  # declare the current diff

Routes are extracted from source (axum `.route("...")` on PC, Ktor
`get("...")` / `post("...")` / `route("...")` on Android), normalised to path
patterns with `{}` placeholders, then compared. Anything not implemented on
the other side must be listed in `shared/parity/allowlist.json` with a reason.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path


def find_root(start: Path) -> Path:
    for p in [start, *start.parents]:
        if (p / "pc").is_dir() and (p / "android").is_dir():
            return p
    # A standalone clone: the current repo is one side, the other is given by
    # LENS_PC_REPO / LENS_ANDROID_REPO or --pc / --android.
    return start


def repo_roots(root: Path, pc_arg: Path | None, android_arg: Path | None) -> tuple[Path, Path]:
    import os
    pc = pc_arg or (root / "pc" if (root / "pc").is_dir() else None) or (
        Path(os.environ["LENS_PC_REPO"]) if os.environ.get("LENS_PC_REPO") else None)
    android = android_arg or (root / "android" if (root / "android").is_dir() else None) or (
        Path(os.environ["LENS_ANDROID_REPO"]) if os.environ.get("LENS_ANDROID_REPO") else None)
    if pc is None or android is None:
        raise SystemExit(
            "need both repos: run in the workspace, or pass --pc/--android "
            "(or set LENS_PC_REPO/LENS_ANDROID_REPO)")
    return pc.resolve(), android.resolve()


def normalise(path: str) -> str:
    path = path.split("?", 1)[0].split("#", 1)[0].strip()
    if not path.startswith("/"):
        path = "/" + path
    path = path.replace("{...}", "\x00TAIL\x00")
    path = re.sub(r"\{[^}]*\}|:[A-Za-z_][A-Za-z0-9_]*|<[^>]*>", "{}", path)
    path = path.replace("\x00TAIL\x00", "{...}")
    path = re.sub(r"/{2,}", "/", path)
    if len(path) > 1:
        path = path.rstrip("/")
    return path


def pc_routes(root: Path) -> set[str]:
    src = root / "rust" / "crates" / "lw-server" / "src"
    found: set[str] = set()
    for f in src.rglob("*.rs"):
        if "target" in f.parts:
            continue
        text = f.read_text(encoding="utf-8", errors="replace")
        for m in re.finditer(r'\.route\(\s*"([^"]+)"', text):
            found.add(normalise(m.group(1)))
    # Python unified server (FastAPI) exposes extra routes too.
    py = root / "pc" / "unified"
    for f in py.rglob("*.py"):
        text = f.read_text(encoding="utf-8", errors="replace")
        for m in re.finditer(r'@(?:app|router)\.(?:get|post|put|delete|patch)\(\s*["\']([^"\']+)["\']', text):
            found.add(normalise(m.group(1)))
    return found


def android_routes(root: Path) -> set[str]:
    f = root / "android" / "app" / "src" / "main" / "java" / "eu" / "dracievajko" / "lenswright" / "ApiServer.kt"
    if not f.is_file():
        raise SystemExit(f"missing Android API server: {f}")
    text = f.read_text(encoding="utf-8", errors="replace")
    found: set[str] = set()
    # Routes start with "/"; json.get("sid") and headers.get("x") do not.
    for m in re.finditer(r'\b(?:get|post|put|delete|patch|webSocket|route)\(\s*"(/[^"]*)"', text):
        route = normalise(m.group(1))
        if route == "/{...}":  # the parity fallback itself, not an endpoint
            continue
        found.add(route)
    return found


def match_pattern(pattern: str, path: str) -> bool:
    """Segment-wise match supporting `{}` single and `{...}` tail wildcards."""
    pp = pattern.strip("/").split("/") if pattern != "/" else []
    sp = path.strip("/").split("/") if path != "/" else []
    for i, seg in enumerate(pp):
        if seg == "{...}":
            return len(sp) > i
        if i >= len(sp):
            return False
        if seg != "{}" and seg != sp[i]:
            return False
    return len(pp) == len(sp)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    ap.add_argument("--pc", type=Path, help="path to the lenswright-pc repo")
    ap.add_argument("--android", type=Path, help="path to the Android lenswright repo")
    ap.add_argument("--out", type=Path, help="where to write PARITY.md with --write")
    ap.add_argument("--write", action="store_true", help="write PARITY.md")
    ap.add_argument("--init-allowlist", action="store_true", help="declare the current differences")
    ap.add_argument("--allowlist", type=Path)
    args = ap.parse_args()
    root = find_root(args.root.resolve())
    pc_root, android_root = repo_roots(root, args.pc, args.android)
    allow_path = args.allowlist or next(
        (p for p in (root / "shared" / "parity" / "allowlist.json",
                     pc_root / "shared" / "parity" / "allowlist.json",
                     android_root / "shared" / "parity" / "allowlist.json") if p.is_file()),
        root / "shared" / "parity" / "allowlist.json")
    out_md = args.out or (root / "shared" / "PARITY.md" if (root / "shared").is_dir()
                          else pc_root / "shared" / "PARITY.md")

    pc = pc_routes(pc_root)
    android = android_routes(android_root)
    both = pc & android
    pc_only = sorted(pc - android)
    android_only = sorted(android - pc)

    allow = {"version": 1, "pc_only": {}, "android_only": {}}
    if allow_path.is_file():
        allow.update(json.loads(allow_path.read_text(encoding="utf-8")))

    if args.init_allowlist:
        for path in pc_only:
            allow["pc_only"].setdefault(path, {
                "action": "503",
                "reason": "Not implemented on Android; the Android server answers 503 with this reason.",
            })
        for path in android_only:
            allow["android_only"].setdefault(path, {
                "action": "503",
                "reason": "Android-specific endpoint; the PC server answers 503 with this reason.",
            })
        allow_path.parent.mkdir(parents=True, exist_ok=True)
        allow_path.write_text(json.dumps(allow, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        print(f"declared {len(pc_only)} PC-only and {len(android_only)} Android-only route patterns in {allow_path}")

    undeclared_pc = [p for p in pc_only if p not in allow.get("pc_only", {})]
    undeclared_android = [p for p in android_only if p not in allow.get("android_only", {})]
    stale = [p for p in allow.get("pc_only", {}) if p not in pc_only] + \
            [p for p in allow.get("android_only", {}) if p not in android_only]

    lines = [
        "# PC / Android parity audit",
        "",
        f"- PC route patterns: {len(pc)}",
        f"- Android route patterns: {len(android)}",
        f"- Shared: {len(both)}",
        f"- PC-only (declared): {len(pc_only) - len(undeclared_pc)}",
        f"- Android-only (declared): {len(android_only) - len(undeclared_android)}",
        f"- Undeclared drift: {len(undeclared_pc) + len(undeclared_android)}",
        f"- Stale allowlist entries: {len(stale)}",
        "",
        "## Declared platform differences",
        "",
        "| Side | Pattern | Behaviour | Reason |",
        "|---|---|---|---|",
    ]
    for side, key in (("PC", "pc_only"), ("Android", "android_only")):
        for path in sorted(allow.get(key, {})):
            entry = allow[key][path]
            lines.append(f"| {side} | `{path}` | {entry.get('action', '503')} | {entry.get('reason', '')} |")
    if undeclared_pc or undeclared_android:
        lines += ["", "## Undeclared drift", ""]
        lines += [f"- PC-only: `{p}`" for p in undeclared_pc]
        lines += [f"- Android-only: `{p}`" for p in undeclared_android]
    if stale:
        lines += ["", "## Stale allowlist entries (route no longer exists)", ""]
        lines += [f"- `{p}`" for p in stale]
    lines.append("")

    if args.write:
        out_md.write_text("\n".join(lines), encoding="utf-8")
        print(f"wrote {out_md}")

    print(f"PC {len(pc)} / Android {len(android)} / shared {len(both)} / "
          f"undeclared drift {len(undeclared_pc) + len(undeclared_android)}")
    if undeclared_pc or undeclared_android:
        for p in undeclared_pc:
            print(f"  undeclared PC-only: {p}")
        for p in undeclared_android:
            print(f"  undeclared Android-only: {p}")
        return 1
    if stale:
        print(f"  warning: {len(stale)} stale allowlist entries")
    print("parity check: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
