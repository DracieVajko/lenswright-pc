//! Git-based in-app updates for the Rust server and the desktop app.
//!
//! The server is usually a git checkout, so an update is a fast-forward of the
//! tracked branch. Nothing happens in the background: check and apply are
//! explicit calls, and local changes are stashed and restored around the merge.
//! A copy without `.git` is reported honestly instead of pretending to update.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

/// Repository root: `LW_REPO_DIR`, else the nearest parent of the current
/// directory that contains `.git`.
pub fn repo_root() -> Option<PathBuf> {
    if let Some(raw) = std::env::var_os("LW_REPO_DIR") {
        let path = PathBuf::from(raw);
        if path.join(".git").exists() {
            return Some(path);
        }
    }
    let mut dir = std::env::current_dir().ok()?;
    loop {
        if dir.join(".git").exists() {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("git not available: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn current_branch(root: &Path) -> String {
    if let Ok(branch) = std::env::var("LW_UPDATE_BRANCH") {
        if !branch.trim().is_empty() {
            return branch.trim().to_string();
        }
    }
    match git(root, &["rev-parse", "--abbrev-ref", "HEAD"]) {
        Ok(branch) if !branch.is_empty() && branch != "HEAD" => branch,
        _ => "main".to_string(),
    }
}

fn count(root: &Path, range: &str) -> usize {
    git(root, &["rev-list", "--count", range])
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn is_dirty(root: &Path) -> bool {
    git(root, &["status", "--porcelain"])
        .map(|s| !s.is_empty())
        .unwrap_or(false)
}

/// Compare the checkout with `origin/<branch>` after fetching it.
pub fn check() -> Value {
    check_at(repo_root())
}

pub fn check_at(root: Option<PathBuf>) -> Value {
    let Some(root) = root else {
        return json!({
            "git": false, "update_available": false, "commits_behind": 0,
            "commits_ahead": 0, "changelog": [],
            "error": "This copy is not a git checkout; reinstall from a clone to update.",
        });
    };
    let branch = current_branch(&root);
    if let Err(e) = git(&root, &["fetch", "origin", &branch]) {
        return json!({
            "git": true, "branch": branch, "update_available": false,
            "commits_behind": 0, "commits_ahead": 0, "changelog": [],
            "error": format!("git fetch failed: {e}"),
        });
    }
    let current = git(&root, &["rev-parse", "HEAD"]).unwrap_or_default();
    let latest = git(&root, &["rev-parse", &format!("origin/{branch}")]).unwrap_or_default();
    let behind = count(&root, &format!("HEAD..origin/{branch}"));
    let ahead = count(&root, &format!("origin/{branch}..HEAD"));
    let changelog: Vec<String> = git(
        &root,
        &["log", "--oneline", &format!("HEAD..origin/{branch}")],
    )
    .unwrap_or_default()
    .lines()
    .take(20)
    .map(|l| l.trim().to_string())
    .collect();
    let short = |sha: &str| sha.chars().take(8).collect::<String>();
    json!({
        "current_sha": short(&current),
        "latest_sha": short(&latest),
        "git": true,
        "branch": branch,
        "update_available": !current.is_empty() && current != latest,
        "commits_behind": behind,
        "commits_ahead": ahead,
        "dirty": is_dirty(&root),
        "changelog": changelog,
    })
}

/// Fast-forward to `origin/<branch>`, keeping local changes in a stash.
pub fn apply() -> (bool, Value) {
    apply_at(repo_root())
}

pub fn apply_at(root: Option<PathBuf>) -> (bool, Value) {
    let Some(root) = root else {
        return (
            false,
            json!({
                "success": false,
                "message": "This copy is not a git checkout; update by cloning again.",
            }),
        );
    };
    let branch = current_branch(&root);
    if let Err(e) = git(&root, &["fetch", "origin", &branch]) {
        return (
            false,
            json!({"success": false, "message": format!("git fetch failed: {e}")}),
        );
    }
    let behind = count(&root, &format!("HEAD..origin/{branch}"));
    let ahead = count(&root, &format!("origin/{branch}..HEAD"));
    if behind == 0 {
        let message = if ahead > 0 {
            format!("Already up to date with origin/{branch}; the local branch has {ahead} unpushed commit(s).")
        } else {
            "Already up to date.".to_string()
        };
        return (
            true,
            json!({"success": true, "message": message, "restart_required": false}),
        );
    }
    if ahead > 0 {
        return (
            false,
            json!({
                "success": false,
                "message": format!("Local branch has {ahead} commit(s) not on origin/{branch}; refusing to overwrite them."),
            }),
        );
    }
    let stashed = if is_dirty(&root) {
        match git(
            &root,
            &[
                "stash",
                "push",
                "--include-untracked",
                "-m",
                "lenswright auto-update",
            ],
        ) {
            Ok(_) => true,
            Err(e) => {
                return (
                    false,
                    json!({"success": false, "message": format!("Could not stash local changes: {e}")}),
                )
            }
        }
    } else {
        false
    };
    if let Err(e) = git(&root, &["merge", "--ff-only", &format!("origin/{branch}")]) {
        if stashed {
            let _ = git(&root, &["stash", "pop"]);
        }
        return (
            false,
            json!({"success": false, "message": format!("Update failed: {e}")}),
        );
    }
    let mut note = String::new();
    if stashed {
        if let Err(e) = git(&root, &["stash", "pop"]) {
            note = format!(
                " Local changes are still in the stash ({e}). Resolve with 'git stash pop'."
            );
        }
    }
    let new_sha = git(&root, &["rev-parse", "--short=8", "HEAD"]).unwrap_or_default();
    (
        true,
        json!({
            "success": true,
            "message": format!("Updated to {new_sha} on {branch}. Rebuild and restart to apply it (cargo build --release).{note}"),
            "new_sha": new_sha,
            "restart_required": true,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("lw-{tag}-{stamp}"))
    }

    fn git_in(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git is required for this test");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn make_repo(dir: &Path) {
        std::fs::create_dir_all(dir).unwrap();
        git_in(dir, &["init", "-b", "main"]);
        git_in(dir, &["config", "user.email", "test@example.com"]);
        git_in(dir, &["config", "user.name", "Test"]);
        std::fs::write(dir.join("file.txt"), "one").unwrap();
        git_in(dir, &["add", "."]);
        git_in(dir, &["commit", "-m", "first"]);
    }

    #[test]
    fn missing_repository_is_reported_honestly() {
        let result = check_at(None);
        assert_eq!(result["update_available"], false);
        assert!(result["error"]
            .as_str()
            .unwrap()
            .contains("not a git checkout"));
        let (ok, applied) = apply_at(None);
        assert!(!ok);
        assert!(applied["message"]
            .as_str()
            .unwrap()
            .contains("not a git checkout"));
    }

    #[test]
    fn fast_forwards_and_keeps_local_changes() {
        let tmp = temp_dir("update");
        std::fs::create_dir_all(&tmp).unwrap();
        let origin = tmp.join("origin.git");
        git_in(
            &tmp,
            &["init", "--bare", "-b", "main", origin.to_str().unwrap()],
        );

        let repo = tmp.join("repo");
        make_repo(&repo);
        git_in(
            &repo,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        git_in(&repo, &["push", "-u", "origin", "main"]);

        let other = tmp.join("other");
        git_in(
            &tmp,
            &["clone", origin.to_str().unwrap(), other.to_str().unwrap()],
        );
        git_in(&other, &["config", "user.email", "test@example.com"]);
        git_in(&other, &["config", "user.name", "Test"]);
        std::fs::write(other.join("file.txt"), "two").unwrap();
        git_in(&other, &["commit", "-am", "second"]);
        git_in(&other, &["push", "origin", "main"]);

        // An uncommitted local file must survive the update.
        std::fs::write(repo.join("local.txt"), "mine").unwrap();
        let checked = check_at(Some(repo.clone()));
        assert_eq!(checked["commits_behind"], 1);
        assert_eq!(checked["update_available"], true);
        assert_eq!(checked["changelog"].as_array().unwrap().len(), 1);

        let (ok, applied) = apply_at(Some(repo.clone()));
        assert!(ok, "{applied}");
        assert_eq!(
            std::fs::read_to_string(repo.join("file.txt")).unwrap(),
            "two"
        );
        assert_eq!(
            std::fs::read_to_string(repo.join("local.txt")).unwrap(),
            "mine"
        );
        std::fs::remove_dir_all(&tmp).ok();
    }
}
