//! Where models are looked for. The desktop app and the headless server use
//! the same order, so both see the same models.

use std::path::{Path, PathBuf};

/// A path that keeps its meaning whatever folder the program starts in.
pub fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The models folder: what was asked for, `LENS_MODELS_DIR`, the saved one,
/// a `models` folder next to the program (portable copy), one in the current
/// folder (source checkout), and otherwise one in the data folder, which
/// always exists and is always writable.
pub fn models_dir(requested: Option<&Path>, saved: Option<&Path>, data_dir: &Path) -> PathBuf {
    if let Some(requested) = requested {
        return absolute(requested);
    }
    if let Some(dir) = std::env::var_os("LENS_MODELS_DIR").filter(|dir| !dir.is_empty()) {
        return absolute(Path::new(&dir));
    }
    if let Some(saved) = saved.filter(|dir| dir.is_dir()) {
        return saved.to_path_buf();
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("models")));
    if let Some(beside) = beside.filter(|dir| dir.is_dir()) {
        return beside;
    }
    let here = absolute(Path::new("models"));
    if here.is_dir() {
        return here;
    }
    absolute(&data_dir.join("models"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_copy_keeps_models_in_the_data_folder() {
        let data = std::env::temp_dir().join(format!("lenswright-paths-{}", std::process::id()));
        std::fs::create_dir_all(data.join("saved")).unwrap();
        if std::env::var_os("LENS_MODELS_DIR").is_none() {
            assert_eq!(models_dir(None, None, &data), data.join("models"));
            let saved = data.join("saved");
            assert_eq!(models_dir(None, Some(&saved), &data), saved);
            // An unplugged disk must not leave the app without a folder.
            let gone = data.join("gone");
            assert_eq!(models_dir(None, Some(&gone), &data), data.join("models"));
        }
        assert!(models_dir(Some(Path::new("x")), None, &data).is_absolute());
        std::fs::remove_dir_all(data).unwrap();
    }
}
