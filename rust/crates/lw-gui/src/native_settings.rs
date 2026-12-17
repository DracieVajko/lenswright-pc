//! Desktop app preferences that must be known before the window exists.
//!
//! eframe storage is only available after the window is created, but the
//! embedded server (bind address, port) and the startup behavior have to be
//! decided in `main`. This small JSON file in the data directory is that
//! earlier layer; the Settings screen edits it directly.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct NativeSettings {
    /// Listen on the local network (`0.0.0.0`) instead of this PC only.
    pub listen_lan: bool,
    /// Preferred HTTP port; falls back to a free port when it is taken.
    pub port: u16,
    /// Open the window minimized (login autostart and manual launches).
    pub start_minimized: bool,
    /// Models root last used, so autostart does not depend on the cwd.
    pub models_dir: Option<PathBuf>,
    /// Device role: "server" (hosts API), "client" (connects to remote),
    /// "slave" (follows another device), "acceptor" (accepts connections).
    pub device_role: String,
}

impl Default for NativeSettings {
    fn default() -> Self {
        Self {
            listen_lan: false,
            port: 8101,
            start_minimized: false,
            models_dir: None,
            device_role: "server".to_string(),
        }
    }
}

impl NativeSettings {
    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join("native.json")
    }

    pub fn load(data_dir: &Path) -> Self {
        std::fs::read_to_string(Self::path(data_dir))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        let path = Self::path(data_dir);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let body = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, body).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Whether the server binds to the LAN or loopback. Used by tests and
    /// callers that need the effective bind address.
    #[allow(dead_code)]
    pub fn bind_ip(&self) -> &'static str {
        if self.listen_lan {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_the_data_dir() {
        let dir = std::env::temp_dir().join(format!("lw-native-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = NativeSettings {
            listen_lan: true,
            port: 9000,
            start_minimized: true,
            models_dir: Some(PathBuf::from("D:/models")),
            device_role: "client".to_string(),
        };
        s.save(&dir).unwrap();
        let back = NativeSettings::load(&dir);
        assert!(back.listen_lan);
        assert_eq!(back.port, 9000);
        assert!(back.start_minimized);
        assert_eq!(back.models_dir.as_deref(), Some(Path::new("D:/models")));
        assert_eq!(back.device_role, "client");
        assert_eq!(back.bind_ip(), "0.0.0.0");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_is_default() {
        let s = NativeSettings::load(Path::new("does-not-exist-lw"));
        assert!(!s.listen_lan);
        assert_eq!(s.port, 8101);
        assert_eq!(s.bind_ip(), "127.0.0.1");
        assert_eq!(s.device_role, "server");
    }
}
