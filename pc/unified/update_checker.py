"""Auto-update checker for Lenswright PC.

Compares the local git checkout with the GitHub repository and can pull the
latest commit from the tracked branch. Both actions are explicit: nothing is
fetched or merged in the background. The server keeps running the old code
until it is restarted, so every apply result says that clearly.

Works from a normal clone. A zip/copy without .git is reported as such instead
of pretending an update happened.
"""
import json
import logging
import os
import subprocess
import urllib.request
from pathlib import Path

logger = logging.getLogger(__name__)

REPO_SLUG = "DracieVajko/lenswright-pc"
REPO_URL = f"https://api.github.com/repos/{REPO_SLUG}"
# pc/unified/update_checker.py -> pc/unified -> pc -> repository root
LOCAL_REPO = Path(__file__).resolve().parents[2]


def _git(*args, cwd=None):
    """Run a git command and return (returncode, stdout, stderr)."""
    try:
        r = subprocess.run(
            ["git", *args],
            cwd=cwd or str(LOCAL_REPO),
            capture_output=True, text=True, timeout=60,
        )
        return r.returncode, r.stdout.strip(), r.stderr.strip()
    except Exception as e:
        return -1, "", str(e)


def is_git_checkout() -> bool:
    rc, out, _ = _git("rev-parse", "--is-inside-work-tree")
    return rc == 0 and out == "true"


def current_branch() -> str:
    wanted = os.environ.get("LENSWRIGHT_UPDATE_BRANCH", "").strip()
    if wanted:
        return wanted
    rc, out, _ = _git("rev-parse", "--abbrev-ref", "HEAD")
    return out if rc == 0 and out and out != "HEAD" else "main"


def get_current_sha() -> str:
    rc, out, _ = _git("rev-parse", "HEAD")
    return out if rc == 0 else ""


def get_latest_sha(branch: str = "") -> str:
    """Latest commit SHA on GitHub for the branch (empty when offline)."""
    branch = branch or current_branch()
    try:
        url = f"{REPO_URL}/commits/{branch}"
        req = urllib.request.Request(
            url, headers={"Accept": "application/vnd.github.v3+json"})
        with urllib.request.urlopen(req, timeout=10) as r:
            return json.load(r).get("sha", "")
    except Exception as e:
        logger.warning("Failed to check GitHub for updates: %s", e)
        return ""


def _counts(branch: str) -> tuple[int, int]:
    """(commits behind origin, commits ahead of origin)."""
    rc1, behind, _ = _git("rev-list", "--count", f"HEAD..origin/{branch}")
    rc2, ahead, _ = _git("rev-list", "--count", f"origin/{branch}..HEAD")
    try:
        return (int(behind) if rc1 == 0 else 0, int(ahead) if rc2 == 0 else 0)
    except ValueError:
        return 0, 0


def is_dirty() -> bool:
    rc, out, _ = _git("status", "--porcelain")
    return rc == 0 and bool(out)


def check_update() -> dict:
    """Report whether GitHub has a newer commit than this checkout."""
    branch = current_branch()
    if not is_git_checkout():
        return {
            "update_available": False, "git": False, "branch": branch,
            "commits_behind": 0, "commits_ahead": 0, "changelog": [],
            "error": "This copy is not a git checkout; reinstall from a clone to update.",
        }
    rc_remote, _, _ = _git("remote", "get-url", "origin")
    if rc_remote != 0:
        return {
            "update_available": False, "git": True, "branch": branch,
            "commits_behind": 0, "commits_ahead": 0, "changelog": [],
            "error": "No 'origin' remote is configured; nothing to update from.",
        }
    _git("fetch", "origin", branch)
    current = get_current_sha()
    rc, remote, _ = _git("rev-parse", f"origin/{branch}")
    latest = remote if rc == 0 else get_latest_sha(branch)
    behind, ahead = _counts(branch)
    if not current or not latest:
        return {
            "current_sha": current, "latest_sha": latest, "git": True,
            "branch": branch, "update_available": False, "commits_behind": 0,
            "commits_ahead": ahead, "changelog": [],
            "error": "Could not determine update status (offline?)",
        }
    rc, out, _ = _git("log", "--oneline", f"HEAD..origin/{branch}")
    changelog = [line.strip() for line in out.splitlines() if line.strip()]
    return {
        "current_sha": current[:8],
        "latest_sha": latest[:8],
        "git": True,
        "branch": branch,
        "update_available": current != latest,
        "commits_behind": behind,
        "commits_ahead": ahead,
        "dirty": is_dirty(),
        "changelog": changelog[:20],
    }


def apply_update() -> dict:
    """Fast-forward this checkout to origin/<branch>, keeping local changes."""
    branch = current_branch()
    if not is_git_checkout():
        return {"success": False,
                "message": "This copy is not a git checkout; update by cloning again."}
    _git("fetch", "origin", branch)
    behind, ahead = _counts(branch)
    if behind == 0:
        message = "Already up to date."
        if ahead > 0:
            message = (f"Already up to date with origin/{branch}; "
                       f"the local branch has {ahead} unpushed commit(s).")
        return {"success": True, "message": message, "restart_required": False}
    if ahead > 0:
        return {"success": False,
                "message": f"Local branch has {ahead} commit(s) not on origin/{branch}; "
                           "refusing to overwrite them. Push or rebase first."}

    stashed = False
    if is_dirty():
        rc, _, err = _git("stash", "push", "--include-untracked",
                          "-m", "lenswright auto-update")
        if rc != 0:
            return {"success": False, "message": f"Could not stash local changes: {err}"}
        stashed = True

    rc, out, err = _git("merge", "--ff-only", f"origin/{branch}")
    if rc != 0:
        if stashed:
            _git("stash", "pop")
        return {"success": False, "message": f"Update failed: {err or out}"}

    stash_note = ""
    if stashed:
        rc2, _, err2 = _git("stash", "pop")
        if rc2 != 0:
            stash_note = (f" Local changes are still in the stash ({err2}). "
                          "Resolve with 'git stash pop'.")
    new_sha = get_current_sha()
    return {
        "success": True,
        "message": f"Updated to {new_sha[:8]} on {branch}. Restart the server to apply it.{stash_note}",
        "new_sha": new_sha[:8],
        "restart_required": True,
    }
