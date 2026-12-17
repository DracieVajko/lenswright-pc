"""Update checker against real throw-away git repositories (no network)."""
import subprocess

import pytest

from unified.runtime import update_checker as uc


def _has_git() -> bool:
    try:
        return subprocess.run(["git", "--version"], capture_output=True).returncode == 0
    except Exception:
        return False


pytestmark = pytest.mark.skipif(not _has_git(), reason="git is not installed")


def git(cwd, *args) -> str:
    out = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True)
    assert out.returncode == 0, out.stderr
    return out.stdout.strip()


def make_repo(path, branch="main"):
    path.mkdir(parents=True, exist_ok=True)
    git(path, "init", "-b", branch)
    git(path, "config", "user.email", "test@example.com")
    git(path, "config", "user.name", "Test")
    (path / "file.txt").write_text("one", encoding="utf-8")
    git(path, "add", ".")
    git(path, "commit", "-m", "first")
    return path


@pytest.fixture
def repo(tmp_path, monkeypatch):
    root = make_repo(tmp_path / "repo")
    monkeypatch.setattr(uc, "LOCAL_REPO", root)
    monkeypatch.setattr(uc, "get_latest_sha", lambda branch="": "")
    monkeypatch.delenv("LENSWRIGHT_UPDATE_BRANCH", raising=False)
    return root


def test_not_a_git_checkout_is_reported(tmp_path, monkeypatch):
    plain = tmp_path / "plain"
    plain.mkdir()
    monkeypatch.setattr(uc, "LOCAL_REPO", plain)
    assert uc.is_git_checkout() is False
    result = uc.check_update()
    assert result["update_available"] is False
    assert "not a git checkout" in result["error"]
    applied = uc.apply_update()
    assert applied["success"] is False
    assert "not a git checkout" in applied["message"]


def test_branch_and_sha_are_read_from_the_checkout(repo):
    assert uc.current_branch() == "main"
    assert len(uc.get_current_sha()) == 40


def test_dirty_worktree_is_detected(repo):
    assert uc.is_dirty() is False
    (repo / "file.txt").write_text("changed", encoding="utf-8")
    assert uc.is_dirty() is True


def test_offline_check_is_honest(repo, tmp_path):
    git(repo, "remote", "add", "origin", str(tmp_path / "does-not-exist.git"))
    result = uc.check_update()
    assert result["update_available"] is False
    assert "Could not determine update status" in result["error"]


def test_missing_origin_is_reported(repo):
    result = uc.check_update()
    assert result["update_available"] is False
    assert "No 'origin' remote" in result["error"]


def test_fast_forward_from_a_local_origin(repo, tmp_path):
    origin = tmp_path / "origin.git"
    git(tmp_path, "init", "--bare", "-b", "main", str(origin))
    git(repo, "remote", "add", "origin", str(origin))
    git(repo, "push", "-u", "origin", "main")

    # A second clone adds a commit and pushes it.
    other = tmp_path / "other"
    git(tmp_path, "clone", str(origin), str(other))
    git(other, "config", "user.email", "test@example.com")
    git(other, "config", "user.name", "Test")
    (other / "file.txt").write_text("two", encoding="utf-8")
    git(other, "add", ".")
    git(other, "commit", "-m", "second")
    git(other, "push", "origin", "main")

    result = uc.check_update()
    assert result["update_available"] is True
    assert result["commits_behind"] == 1
    assert result["changelog"]

    applied = uc.apply_update()
    assert applied["success"] is True
    assert applied["restart_required"] is True
    assert (repo / "file.txt").read_text(encoding="utf-8") == "two"


def test_local_commits_are_never_overwritten(repo, tmp_path):
    origin = tmp_path / "origin.git"
    git(tmp_path, "init", "--bare", "-b", "main", str(origin))
    git(repo, "remote", "add", "origin", str(origin))
    git(repo, "push", "-u", "origin", "main")

    (repo / "local.txt").write_text("mine", encoding="utf-8")
    git(repo, "add", ".")
    git(repo, "commit", "-m", "local work")

    applied = uc.apply_update()
    assert (repo / "local.txt").read_text(encoding="utf-8") == "mine"
    assert not applied.get("restart_required")
    assert "unpushed" in applied["message"] or "up to date" in applied["message"].lower()
