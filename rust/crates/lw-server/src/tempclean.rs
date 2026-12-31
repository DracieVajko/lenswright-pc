//! Lenswright's own temporary files.
//!
//! Everything the app puts in the system temp folder starts with
//! `lenswright` (the Python engines keep theirs in `lenswright-tmp`). Older
//! builds used `lw-…` names; only the exact ones they made are matched, never
//! a bare `lw-`, which other software may use too. Only those top-level
//! entries are measured or removed: never models, settings,
//! outputs or anything else. Links and junctions are never followed, and a
//! file another program holds open is skipped, not an error.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Name prefix of entries in the temp folder that belong to Lenswright.
pub const PREFIX: &str = "lenswright";

/// Exact name starts that older builds used in the temp folder, each followed
/// by a number (time stamp or process id). Nothing else starting with `lw-`
/// is touched.
pub const LEGACY: &[&str] = &[
    "lw-up-",
    "lw-out-",
    "lw-pass-",
    "lw-asr-",
    "lw-tts-",
    "lw-sd-",
    "lw-les-",
    "lw-vision-",
    "lw-img-",
    "lw-img-out-",
    "lw-img-x4-",
    "lw-img-pad-",
    "lw-mask-",
    "lw-3d-",
    "lw-blender-",
    "lw-cad-",
    "lw-video-",
    "lw-video-upload-",
];

/// Leftovers this old are removed when the app starts.
pub const STARTUP_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// The button skips what was touched in the last minutes: another running
/// copy of Lenswright may still use it.
pub const MANUAL_AGE: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    /// Entries found (measure) or removed (clean).
    pub items: u64,
    pub bytes: u64,
    /// Entries left because they were in use or could not be removed.
    pub skipped: u64,
}

/// The system temp folder, or `LENSWRIGHT_TEMP_ROOT` for tests.
pub fn default_root() -> PathBuf {
    std::env::var_os("LENSWRIGHT_TEMP_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

fn owned(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with(PREFIX) {
        return true;
    }
    // A legacy name must go on after its start: `lw-out-123.png`, never `lw-` alone.
    LEGACY
        .iter()
        .any(|p| lower.strip_prefix(p).is_some_and(|rest| !rest.is_empty()))
}

/// Own entries directly in `root` that are older than `min_age`. Links are
/// left out: removing one would be surprising, following one dangerous.
fn candidates(root: &Path, min_age: Duration) -> Vec<(PathBuf, fs::Metadata)> {
    let now = SystemTime::now();
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| owned(&e.file_name().to_string_lossy()))
        .filter_map(|e| {
            let meta = fs::symlink_metadata(e.path()).ok()?;
            if meta.file_type().is_symlink() {
                return None;
            }
            let modified = meta.modified().unwrap_or(now);
            let age = now.duration_since(modified).unwrap_or_default();
            (age >= min_age).then(|| (e.path(), meta))
        })
        .collect()
}

/// Size of a file or folder, without following links.
fn size_of(path: &Path, meta: &fs::Metadata) -> u64 {
    if meta.file_type().is_symlink() {
        return 0;
    }
    if meta.is_file() {
        return meta.len();
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|e| fs::symlink_metadata(e.path()).ok().map(|m| (e.path(), m)))
        .map(|(p, m)| size_of(&p, &m))
        .sum()
}

/// What [`clean`] would remove.
pub fn measure(root: &Path, min_age: Duration) -> Report {
    let mut report = Report::default();
    for (path, meta) in candidates(root, min_age) {
        report.items += 1;
        report.bytes += size_of(&path, &meta);
    }
    report
}

/// Remove the app's own temp entries older than `min_age`. A folder that is
/// only partly removed (a file in use) counts as skipped, with the freed part
/// still counted in `bytes`.
pub fn clean(root: &Path, min_age: Duration) -> Report {
    let mut report = Report::default();
    for (path, meta) in candidates(root, min_age) {
        let before = size_of(&path, &meta);
        // remove_dir_all does not follow links or junctions inside.
        let result = if meta.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        match result {
            Ok(()) => {
                report.items += 1;
                report.bytes += before;
            }
            Err(_) => {
                report.skipped += 1;
                let left = fs::symlink_metadata(&path)
                    .map(|m| size_of(&path, &m))
                    .unwrap_or(0);
                report.bytes += before.saturating_sub(left);
            }
        }
    }
    report
}

/// Remove leftovers older than a day, in the background.
pub fn sweep_at_start() {
    std::thread::spawn(|| {
        clean(&default_root(), STARTUP_AGE);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_root(name: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("tempclean-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn removes_own_and_keeps_the_rest() {
        let root = fake_root("own");
        fs::write(root.join("lw-out-1.png"), vec![0u8; 1000]).unwrap();
        fs::create_dir_all(root.join("lenswright-tmp/sub")).unwrap();
        fs::write(root.join("lenswright-tmp/sub/a.wav"), vec![0u8; 500]).unwrap();
        // Not ours: models, settings, outputs, user files, other apps.
        fs::create_dir_all(root.join("models")).unwrap();
        fs::write(root.join("models/m.gguf"), b"model").unwrap();
        fs::write(root.join("settings.json"), b"{}").unwrap();
        fs::create_dir_all(root.join("outputs")).unwrap();
        fs::write(root.join("outputs/pic.png"), b"x").unwrap();
        fs::write(root.join("my-notes.txt"), b"x").unwrap();
        fs::write(root.join("tmp1234"), b"x").unwrap();
        // Other software's `lw-` names, and a bare `lw-`.
        fs::write(root.join("lw-other-tool.log"), b"x").unwrap();
        fs::write(root.join("lw-out-"), b"x").unwrap();
        fs::write(root.join("lw-"), b"x").unwrap();

        let seen = measure(&root, Duration::ZERO);
        assert_eq!(
            seen,
            Report {
                items: 2,
                bytes: 1500,
                skipped: 0
            }
        );
        let done = clean(&root, Duration::ZERO);
        assert_eq!(done, seen);
        assert!(!root.join("lw-out-1.png").exists());
        assert!(!root.join("lenswright-tmp").exists());
        for kept in [
            "models/m.gguf",
            "settings.json",
            "outputs/pic.png",
            "my-notes.txt",
            "tmp1234",
            "lw-other-tool.log",
            "lw-out-",
            "lw-",
        ] {
            assert!(root.join(kept).exists(), "{kept} was removed");
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn young_entries_stay() {
        let root = fake_root("young");
        fs::write(root.join("lenswright-now.txt"), b"x").unwrap();
        assert_eq!(clean(&root, STARTUP_AGE).items, 0);
        assert!(root.join("lenswright-now.txt").exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn missing_root_is_fine() {
        let root = std::env::temp_dir().join("tempclean-test-does-not-exist-xyz");
        assert_eq!(clean(&root, Duration::ZERO), Report::default());
    }

    #[cfg(windows)]
    #[test]
    fn file_in_use_is_skipped() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = fake_root("locked");
        let path = root.join("lenswright-locked.bin");
        fs::write(&path, vec![0u8; 10]).unwrap();
        // No sharing: delete fails while this handle is open.
        let handle = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        let done = clean(&root, Duration::ZERO);
        assert_eq!(done.skipped, 1);
        assert!(path.exists());
        drop(handle);
        assert_eq!(clean(&root, Duration::ZERO).items, 1);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn links_are_not_followed() {
        let root = fake_root("links");
        let outside = fake_root("links-outside");
        fs::write(outside.join("precious.txt"), b"keep").unwrap();
        // A link inside an own folder, and an own-named link at the top.
        fs::create_dir_all(root.join("lenswright-work")).unwrap();
        let made = link_dir(&outside, &root.join("lenswright-work/link"))
            && link_dir(&outside, &root.join("lenswright-top-link"));
        if !made {
            eprintln!("no permission to make links; skipped");
            return;
        }
        let done = clean(&root, Duration::ZERO);
        assert_eq!(done.items, 1, "only the real folder is removed");
        assert!(outside.join("precious.txt").exists());
        let _ = fs::remove_dir_all(&root);
        fs::remove_dir_all(&outside).unwrap();
    }

    #[cfg(windows)]
    fn link_dir(target: &Path, link: &Path) -> bool {
        // A junction needs no special right, unlike a symlink.
        lw_engine::quiet("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .status()
            .is_ok_and(|s| s.success())
    }

    #[cfg(unix)]
    fn link_dir(target: &Path, link: &Path) -> bool {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
}
