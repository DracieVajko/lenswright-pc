//! Desktop app preferences that must be known before the window exists.
//!
//! The server address, the language and the look are decided before the first
//! frame, so they live in a small JSON file in the data folder. The Settings
//! page edits it. Unknown keys of older versions are ignored.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// What a picture was last made with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Making {
    pub model: String,
    pub size: String,
    pub steps: u32,
    pub guidance: f32,
    pub seed_new: bool,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NativeSettings {
    /// Listen on the local network (`0.0.0.0`) instead of this PC only.
    pub listen_lan: bool,
    /// Preferred HTTP port; falls back to a free port when it is taken.
    pub port: u16,
    /// Start hidden in the tray (or minimized where there is no tray).
    pub start_minimized: bool,
    /// Closing the window keeps the server running in the tray.
    pub keep_running: bool,
    /// Models folder last used, so autostart does not depend on the cwd.
    pub models_dir: Option<PathBuf>,
    /// Longest time for one job in minutes.
    pub job_minutes: u32,
    /// Ask GitHub once a day whether there is a newer version.
    pub check_updates: bool,
    /// Day of the last automatic check (days since 1970).
    pub last_update_check: u64,
    /// `system`, `light` or `dark`.
    pub theme: String,
    /// One of `theme::ACCENTS`.
    pub accent: String,
    /// `system`, `en` or `sk`.
    pub language: String,
    /// Text size in percent.
    pub text_size: u32,
    pub reduce_motion: bool,
    pub making: Option<Making>,
}

impl Default for NativeSettings {
    fn default() -> Self {
        Self {
            listen_lan: false,
            port: 8101,
            start_minimized: false,
            keep_running: true,
            models_dir: None,
            job_minutes: (lw_engine::DEFAULT_TIMEOUT_SECS / 60) as u32,
            check_updates: true,
            last_update_check: 0,
            theme: "system".into(),
            accent: "sage".into(),
            language: "system".into(),
            text_size: 100,
            reduce_motion: false,
            making: None,
        }
    }
}

impl NativeSettings {
    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join("native.json")
    }

    /// Missing or damaged files give the defaults; a damaged one is kept
    /// aside, so saving does not destroy what the user had.
    pub fn load(data_dir: &Path) -> Self {
        let path = Self::path(data_dir);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            tracing::warn!("{} is damaged ({error}); using defaults", path.display());
            let _ = std::fs::rename(&path, path.with_extension("damaged.json"));
            Self::default()
        })
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let path = Self::path(data_dir);
        std::fs::create_dir_all(data_dir).map_err(|e| format!("{}: {e}", data_dir.display()))?;
        let body = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        // Replace in one step: a crash must not leave half a file.
        let temporary = path.with_extension("tmp");
        std::fs::write(&temporary, body)
            .and_then(|()| std::fs::rename(&temporary, &path))
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("lenswright-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_setting_is_saved_and_loaded() {
        let dir = folder("round");
        assert_eq!(NativeSettings::load(&dir), NativeSettings::default());
        let changed = NativeSettings {
            making: Some(Making {
                model: "sd".into(),
                size: "512x768".into(),
                steps: 6,
                guidance: 1.5,
                seed_new: false,
                count: 2,
            }),
            listen_lan: true,
            port: 9000,
            start_minimized: true,
            keep_running: false,
            models_dir: Some(PathBuf::from("D:/models")),
            job_minutes: 5,
            check_updates: false,
            last_update_check: 7,
            theme: "light".into(),
            accent: "blue".into(),
            language: "sk".into(),
            text_size: 130,
            reduce_motion: true,
        };
        changed.save(&dir).unwrap();
        assert_eq!(NativeSettings::load(&dir), changed);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn older_and_damaged_files_do_not_stop_the_app() {
        let dir = folder("old");
        let file = NativeSettings::path(&dir);
        std::fs::write(&file, r#"{"port": 9100, "device_role": "slave"}"#).unwrap();
        let old = NativeSettings::load(&dir);
        assert_eq!((old.port, old.theme.as_str()), (9100, "system"));
        std::fs::write(&file, "{ broken").unwrap();
        assert_eq!(NativeSettings::load(&dir).port, 8101);
        assert!(dir.join("native.damaged.json").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
