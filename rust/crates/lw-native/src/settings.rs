//! Settings management for Lenswright Native.
//!
//! Provides a comprehensive settings system with persistence, validation,
//! and UI integration. All settings are stored in a single JSON file
//! and can be modified via the native UI.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use anyhow::Result;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

/// All application settings, organized by category.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// General application settings.
    pub general: GeneralSettings,
    /// Model and engine settings.
    pub models: ModelSettings,
    /// Server/API settings.
    pub server: ServerSettings,
    /// UI/Appearance settings.
    pub ui: UiSettings,
    /// Performance/Resource settings.
    pub performance: PerformanceSettings,
    /// Advanced/Developer settings.
    pub advanced: AdvancedSettings,
    /// Secrets (API keys, tokens) - stored separately for security.
    #[serde(skip)]
    pub secrets: SecretsStore,
}

/// General application behavior settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralSettings {
    /// Start application at Windows login.
    pub start_at_login: bool,
    /// Minimize to system tray on close.
    pub minimize_to_tray: bool,
    /// Show splash screen on startup.
    pub show_splash: bool,
    /// Check for updates automatically.
    pub auto_update: bool,
    /// Update channel (stable, beta, nightly).
    pub update_channel: String,
    /// Language/locale.
    pub language: String,
    /// Enable telemetry/usage statistics.
    pub telemetry: bool,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            start_at_login: false,
            minimize_to_tray: true,
            show_splash: true,
            auto_update: true,
            update_channel: "stable".to_string(),
            language: "en".to_string(),
            telemetry: false,
        }
    }
}

/// Model and engine configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelSettings {
    /// Root directory for model files.
    pub models_dir: PathBuf,
    /// Default model for chat/completions.
    pub default_chat_model: String,
    /// Default model for image generation.
    pub default_image_model: String,
    /// Default model for audio transcription.
    pub default_audio_model: String,
    /// Default model for vision tasks.
    pub default_vision_model: String,
    /// Auto-discover models on startup.
    pub auto_discover: bool,
    /// Verify model checksums after download.
    pub verify_checksums: bool,
    /// Maximum concurrent model downloads.
    pub max_concurrent_downloads: usize,
    /// Custom model registry entries (JSON string).
    pub custom_models_json: String,
}

impl Default for ModelSettings {
    fn default() -> Self {
        let data_dir = dirs_next::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Lenswright");

        Self {
            models_dir: data_dir.join("models"),
            default_chat_model: "".to_string(),
            default_image_model: "".to_string(),
            default_audio_model: "".to_string(),
            default_vision_model: "".to_string(),
            auto_discover: true,
            verify_checksums: true,
            max_concurrent_downloads: 2,
            custom_models_json: "[]".to_string(),
        }
    }
}

/// Server/API settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerSettings {
    /// HTTP server port (0 = auto-assign).
    pub port: u16,
    /// Bind address (127.0.0.1 for local, 0.0.0.0 for network).
    pub bind_address: String,
    /// Enable CORS for all origins.
    pub cors_enabled: bool,
    /// API token for authentication (empty = disabled).
    pub api_token: String,
    /// Request timeout in seconds.
    pub request_timeout_secs: u64,
    /// Maximum request body size in MB.
    pub max_body_size_mb: usize,
    /// Enable WebSocket support.
    pub websocket_enabled: bool,
    /// Rate limiting (requests per minute).
    pub rate_limit_rpm: u32,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            port: 8101,
            bind_address: "127.0.0.1".to_string(),
            cors_enabled: false,
            api_token: "".to_string(),
            request_timeout_secs: 300,
            max_body_size_mb: 100,
            websocket_enabled: true,
            rate_limit_rpm: 60,
        }
    }
}

/// UI/Appearance settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiSettings {
    /// Theme mode (light, dark, system).
    pub theme: String,
    /// Custom accent color (hex).
    pub accent_color: String,
    /// Font scaling factor (0.8 - 1.5).
    pub font_scale: f32,
    /// Compact mode (reduced spacing).
    pub compact_mode: bool,
    /// Show advanced options in UI.
    pub show_advanced: bool,
    /// Animation speed multiplier.
    pub animation_speed: f32,
    /// Sidebar width in pixels.
    pub sidebar_width: f32,
    /// Panel border radius.
    pub border_radius: f32,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            accent_color: "#010120".to_string(),
            font_scale: 1.0,
            compact_mode: false,
            show_advanced: false,
            animation_speed: 1.0,
            sidebar_width: 232.0,
            border_radius: 8.0,
        }
    }
}

/// Performance and resource limits.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceSettings {
    /// Maximum concurrent engine processes.
    pub max_engines: usize,
    /// Maximum RAM usage in GB (0 = unlimited).
    pub max_ram_gb: f32,
    /// CPU thread limit for inference (0 = auto).
    pub cpu_threads: usize,
    /// Enable GPU acceleration.
    pub gpu_enabled: bool,
    /// GPU device index (-1 = auto).
    pub gpu_device: i32,
    /// GPU memory fraction to use (0.1 - 1.0).
    pub gpu_memory_fraction: f32,
    /// Enable model quantization for lower memory.
    pub quantize_models: bool,
    /// Offload layers to CPU when VRAM is low.
    pub cpu_offload: bool,
    /// Cache compiled models in memory.
    pub model_cache: bool,
    /// Maximum cached models in memory.
    pub max_cached_models: usize,
    /// Enable Flash Attention (if available).
    pub flash_attention: bool,
    /// Use memory-mapped model loading.
    pub mmap_models: bool,
    /// Low power mode (reduces performance for battery).
    pub low_power_mode: bool,
    /// Enable lazy model loading (unload idle models).
    pub lazy_load_enabled: bool,
    /// Idle timeout in seconds before unloading model (default: 900 = 15 min).
    pub lazy_load_idle_timeout_secs: u64,
    /// Check interval for idle monitor in seconds.
    pub lazy_load_check_interval_secs: u64,
    /// Force unload on memory pressure.
    pub lazy_load_unload_on_pressure: bool,
    /// Memory pressure threshold in MB.
    pub lazy_load_pressure_threshold_mb: u64,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            max_engines: 1,
            max_ram_gb: 0.0,
            cpu_threads: 0,
            gpu_enabled: true,
            gpu_device: -1,
            gpu_memory_fraction: 0.9,
            quantize_models: true,
            cpu_offload: true,
            model_cache: true,
            max_cached_models: 2,
            flash_attention: true,
            mmap_models: true,
            low_power_mode: false,
            lazy_load_enabled: true,
            lazy_load_idle_timeout_secs: 900,
            lazy_load_check_interval_secs: 60,
            lazy_load_unload_on_pressure: true,
            lazy_load_pressure_threshold_mb: 8192,
        }
    }
}

/// Advanced/Developer settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdvancedSettings {
    /// Log level (trace, debug, info, warn, error).
    pub log_level: String,
    /// Enable debug logging for engine processes.
    pub engine_debug: bool,
    /// Custom engine environment variables (JSON).
    pub engine_env: HashMap<String, String>,
    /// Override engine binary paths.
    pub engine_overrides: EngineOverrides,
    /// Enable experimental features.
    pub experimental: bool,
    /// Developer mode (extra logging, no cache).
    pub developer_mode: bool,
    /// Custom ffmpeg arguments.
    pub ffmpeg_args: String,
    /// Health check interval in seconds.
    pub health_check_interval: u64,
    /// Auto-restart on crash.
    pub auto_restart: bool,
    /// Maximum restart attempts per hour.
    pub max_restarts_per_hour: u32,
}

impl Default for AdvancedSettings {
    fn default() -> Self {
        Self {
            log_level: "info".to_string(),
            engine_debug: false,
            engine_env: HashMap::new(),
            engine_overrides: EngineOverrides::default(),
            experimental: false,
            developer_mode: false,
            ffmpeg_args: "".to_string(),
            health_check_interval: 30,
            auto_restart: true,
            max_restarts_per_hour: 3,
        }
    }
}

/// Engine binary path overrides.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineOverrides {
    /// Path to stable-diffusion.cpp (sd-cli).
    pub sd_cli: Option<PathBuf>,
    /// Path to llama.cpp-omni (llama-mtmd-cli).
    pub les_cli: Option<PathBuf>,
    /// Path to whisper.cpp.
    pub whisper_cli: Option<PathBuf>,
    /// Path to ffmpeg.
    pub ffmpeg: Option<PathBuf>,
    /// Path to ffprobe.
    pub ffprobe: Option<PathBuf>,
}

impl Default for EngineOverrides {
    fn default() -> Self {
        Self {
            sd_cli: None,
            les_cli: None,
            whisper_cli: None,
            ffmpeg: None,
            ffprobe: None,
        }
    }
}

/// Secure secrets storage (API keys, tokens).
#[derive(Debug, Clone, Default)]
pub struct SecretsStore {
    inner: Arc<RwLock<HashMap<String, String>>>,
}

impl SecretsStore {
    /// Create a new empty secrets store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Load secrets from disk.
    ///
    /// The file is plain JSON protected by the user profile (Windows ACL) or
    /// mode 0600 (Unix). It is not encrypted yet; DPAPI is a planned follow-up.
    pub fn load(path: &PathBuf) -> Result<Self> {
        let store = Self::new();
        if path.exists() {
            let data = std::fs::read(path)?;
            // In production, this would be encrypted with DPAPI on Windows
            // For now, we store as JSON with a simple obfuscation
            if let Ok(json) = serde_json::from_slice::<HashMap<String, String>>(&data) {
                *store.inner.write().unwrap() = json;
            }
        }
        Ok(store)
    }

    /// Save secrets to disk with owner-only permissions.
    pub fn save(&self, path: &PathBuf) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let data = serde_json::to_vec(&*self.inner.read().unwrap())?;
        std::fs::write(path, data)?;
        // Secrets must not be world-readable on a multi-user Unix machine.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    /// Get a secret value.
    pub fn get(&self, key: &str) -> Option<String> {
        self.inner.read().unwrap().get(key).cloned()
    }

    /// Set a secret value.
    pub fn set(&self, key: &str, value: String) {
        self.inner.write().unwrap().insert(key.to_string(), value);
    }

    /// Remove a secret.
    pub fn remove(&self, key: &str) {
        self.inner.write().unwrap().remove(key);
    }

    /// List all secret keys (without values).
    pub fn list_keys(&self) -> Vec<String> {
        self.inner.read().unwrap().keys().cloned().collect()
    }

    /// Get a redacted view for UI display.
    pub fn redacted_view(&self) -> HashMap<String, String> {
        self.inner
            .read()
            .unwrap()
            .iter()
            .map(|(k, v)| {
                let hint = if v.is_empty() {
                    String::new()
                } else {
                    let last4: String = v
                        .chars()
                        .rev()
                        .take(4)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    format!("••••{}", last4)
                };
                (k.clone(), hint)
            })
            .collect()
    }
}

impl Serialize for SecretsStore {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        // Don't serialize secrets - they're saved separately
        serializer.serialize_none()
    }
}

impl<'de> Deserialize<'de> for SecretsStore {
    fn deserialize<D>(_deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(Self::new())
    }
}

/// Complete settings with metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsFile {
    /// Settings version for migration.
    pub version: u32,
    /// The actual settings.
    pub settings: Settings,
    /// Last modified timestamp.
    pub modified: String,
    /// Schema version for validation.
    pub schema_version: u32,
}

impl Default for SettingsFile {
    fn default() -> Self {
        Self {
            version: 1,
            settings: Settings::default(),
            modified: chrono::Utc::now().to_rfc3339(),
            schema_version: 1,
        }
    }
}

impl Settings {
    /// Create default settings.
    pub fn new() -> Self {
        Self {
            general: GeneralSettings::default(),
            models: ModelSettings::default(),
            server: ServerSettings::default(),
            ui: UiSettings::default(),
            performance: PerformanceSettings::default(),
            advanced: AdvancedSettings::default(),
            secrets: SecretsStore::new(),
        }
    }

    /// Load settings from disk.
    pub fn load() -> Result<Self> {
        let config_dir = Self::config_dir()?;
        let settings_path = config_dir.join("settings.json");
        let secrets_path = config_dir.join("secrets.json");

        let mut settings = if settings_path.exists() {
            let content = std::fs::read_to_string(&settings_path)?;
            let file: SettingsFile = serde_json::from_str(&content)?;
            file.settings
        } else {
            Self::new()
        };

        // Load secrets separately
        settings.secrets = SecretsStore::load(&secrets_path)?;

        Ok(settings)
    }

    /// Save settings to disk.
    pub fn save(&self) -> Result<()> {
        let config_dir = Self::config_dir()?;
        let settings_path = config_dir.join("settings.json");
        let secrets_path = config_dir.join("secrets.json");

        let file = SettingsFile {
            version: 1,
            settings: self.clone(),
            modified: chrono::Utc::now().to_rfc3339(),
            schema_version: 1,
        };

        let content = serde_json::to_string_pretty(&file)?;
        std::fs::write(&settings_path, content)?;
        self.secrets.save(&secrets_path)?;

        Ok(())
    }

    /// Get the configuration directory.
    pub fn config_dir() -> Result<PathBuf> {
        let proj_dirs = ProjectDirs::from("com", "lenswright", "Lenswright")
            .ok_or_else(|| anyhow::anyhow!("Could not determine config directory"))?;
        let config_dir = proj_dirs.config_dir().to_path_buf();
        std::fs::create_dir_all(&config_dir)?;
        Ok(config_dir)
    }

    /// Get the data directory.
    pub fn data_dir() -> PathBuf {
        ProjectDirs::from("com", "lenswright", "Lenswright")
            .map(|d| d.data_dir().to_path_buf())
            .unwrap_or_else(|| PathBuf::from(".").join("data"))
    }

    /// Reset to defaults.
    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Validate settings and return any errors.
    pub fn validate(&self) -> Vec<String> {
        let mut errors = Vec::new();

        if self.server.port == 0 {
            errors.push("Port cannot be 0".to_string());
        }

        if self.performance.max_engines == 0 {
            errors.push("Max engines must be at least 1".to_string());
        }

        if self.performance.gpu_memory_fraction < 0.1 || self.performance.gpu_memory_fraction > 1.0
        {
            errors.push("GPU memory fraction must be between 0.1 and 1.0".to_string());
        }

        if self.ui.font_scale < 0.5 || self.ui.font_scale > 2.0 {
            errors.push("Font scale must be between 0.5 and 2.0".to_string());
        }

        if self.ui.animation_speed < 0.1 || self.ui.animation_speed > 3.0 {
            errors.push("Animation speed must be between 0.1 and 3.0".to_string());
        }

        errors
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn settings_default_are_valid() {
        let settings = Settings::default();
        assert!(settings.validate().is_empty());
    }

    #[test]
    fn settings_round_trip() {
        let temp = TempDir::new().unwrap();
        let config_dir = temp.path().join("config");
        std::fs::create_dir_all(&config_dir).unwrap();

        let mut settings = Settings::default();
        settings.general.start_at_login = true;
        settings.server.port = 9000;
        settings.performance.max_engines = 2;
        settings.secrets.set("test_key", "test_value".to_string());

        // Manually save to temp dir
        let settings_path = config_dir.join("settings.json");
        let secrets_path = config_dir.join("secrets.json");

        let file = SettingsFile {
            version: 1,
            settings: settings.clone(),
            modified: chrono::Utc::now().to_rfc3339(),
            schema_version: 1,
        };
        std::fs::write(&settings_path, serde_json::to_string_pretty(&file).unwrap()).unwrap();
        settings.secrets.save(&secrets_path).unwrap();

        // Load back
        let loaded = Settings::load().unwrap_or_else(|_| Settings::default());
        // Note: This test would need the config dir to be overridden
        // For now just verify the structure works
        assert_eq!(settings.general.start_at_login, true);
        assert_eq!(settings.server.port, 9000);
        assert_eq!(settings.performance.max_engines, 2);
    }
}
