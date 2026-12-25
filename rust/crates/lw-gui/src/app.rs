//! Lenswright native desktop app (egui), mirroring the WebUI.
//!
//! One Rust process: the embedded `lw-server` runs on loopback in a background
//! thread and this window is the UI. No WebView, no browser.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use base64::Engine as _;
use egui::{Color32, TextureHandle};
use serde_json::Value;

use crate::api::{Api, Msg};
use crate::native_settings::NativeSettings;
use crate::theme::{self, Palette};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Overview,
    Generate,
    Transcribe,
    Upscale,
    Caption,
    Edit,
    Tools,
    Voice,
    Outputs,
    Models,
    Settings,
    Tasks,
}

impl Tab {
    pub const ALL: [Tab; 12] = [
        Tab::Overview,
        Tab::Generate,
        Tab::Transcribe,
        Tab::Upscale,
        Tab::Caption,
        Tab::Edit,
        Tab::Tools,
        Tab::Voice,
        Tab::Outputs,
        Tab::Models,
        Tab::Settings,
        Tab::Tasks,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Generate => "Generate",
            Tab::Transcribe => "Transcribe",
            Tab::Upscale => "Upscale",
            Tab::Caption => "Caption",
            Tab::Edit => "Edit & Inpaint",
            Tab::Tools => "Tools",
            Tab::Voice => "Voice",
            Tab::Outputs => "Outputs",
            Tab::Models => "Models",
            Tab::Settings => "Settings",
            Tab::Tasks => "Tasks",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Tab::Overview => "🏠",
            Tab::Generate => "🎨",
            Tab::Transcribe => "🎤",
            Tab::Upscale => "↗",
            Tab::Caption => "📝",
            Tab::Edit => "🖼",
            Tab::Tools => "🔧",
            Tab::Voice => "🎤",
            Tab::Outputs => "📁",
            Tab::Models => "📦",
            Tab::Settings => "⚙",
            Tab::Tasks => "⏱",
        }
    }
}

pub struct ImageOut {
    pub tex: TextureHandle,
    pub info: String,
    pub b64: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditMode {
    Edit,
    Inpaint,
}

pub struct App {
    pub rt: tokio::runtime::Handle,
    pub api: Api,
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub server: crate::server::ServerInfo,
    /// Whether an API token is configured (environment or Settings).
    pub token_set: bool,
    pub tab: Tab,
    pub dark: bool,
    pub pal: Palette,
    /// When the current tab was entered (drives the fade animation).
    pub tab_started: Instant,
    /// When to minimize the window (login autostart / start-minimized).
    pub minimize_at: Option<Instant>,
    /// System tray icon (None when the platform has no tray).
    pub tray: Option<crate::tray::Tray>,
    /// Desktop preferences edited on the Settings screen.
    pub native: NativeSettings,
    pub data_dir: PathBuf,
    /// Console lines (the WebUI "CONSOLE · EVERY ACTION" panel).
    pub log_lines: Vec<String>,

    // overview
    pub settings: Option<Value>,
    pub server_ok: bool,

    // lists
    pub models: Vec<Value>,
    pub catalogue: Vec<Value>,
    pub outputs: Vec<Value>,
    /// `/v1/models/resident` response: what is loaded right now (or none).
    pub resident: Option<Value>,
    /// `/v1/autostart` state: login autostart enabled and where it is stored.
    pub autostart: Option<Value>,
    /// `/v1/settings/secrets` masked view and the editable fields.
    pub secrets: Option<Value>,
    pub api_token_input: String,
    pub hf_token_input: String,
    pub llm_provider_input: String,
    pub llm_base_input: String,
    pub llm_model_input: String,
    pub llm_key_input: String,
    /// Image preview thumbnails keyed by output rel path (e.g. "image/x.png").
    pub thumbs: HashMap<String, TextureHandle>,
    /// Thumbnail fetches already in flight so a refresh never duplicates them.
    pub thumb_pending: HashSet<String>,
    pub tasks: Vec<Value>,

    // generate
    pub gen_model: String,
    pub gen_prompt: String,
    pub gen_negative: String,
    pub gen_size: String,
    pub gen_steps: u32,
    pub gen_cfg: f32,
    pub gen_seed: i64,
    pub gen_busy: bool,
    pub gen_result: Option<ImageOut>,
    pub gen_error: Option<String>,

    // chat (Tools tab)
    pub chat_model: String,
    pub chat_input: String,
    pub chat_max_tokens: u32,
    pub chat_temperature: f32,
    pub chat_busy: bool,
    pub chat_log: Vec<(bool, String)>,
    pub chat_error: Option<String>,

    // transcribe
    pub tr_model: String,
    pub tr_lang: String,
    pub tr_file: Option<PathBuf>,
    pub tr_busy: bool,
    pub tr_result: String,
    pub tr_error: Option<String>,

    // upscale
    pub up_file: Option<PathBuf>,
    pub up_dims: Option<(u32, u32)>,
    pub up_scale: u32,
    pub up_model: String,
    pub up_busy: bool,
    pub up_result: Option<ImageOut>,
    pub up_error: Option<String>,

    // caption
    pub cap_file: Option<PathBuf>,
    pub cap_prompt: String,
    pub cap_model: String,
    pub cap_busy: bool,
    pub cap_result: Option<String>,
    pub cap_error: Option<String>,

    // edit & inpaint
    pub edit_mode: EditMode,
    pub edit_file: Option<PathBuf>,
    pub edit_mask: Option<PathBuf>,
    pub edit_prompt: String,
    pub edit_strength: f32,
    pub edit_size: String,
    pub edit_busy: bool,
    pub edit_result: Option<ImageOut>,
    pub edit_error: Option<String>,

    // models
    pub cat_filter: String,
    pub cat_tier: String,
    pub cat_category: String,
    pub add_repo: String,
    pub add_kind: String,
    pub progress: HashMap<String, Value>,
    /// Catalogue download status by catalogue id (e.g. "queued", "downloading 45%").
    pub cat_status: HashMap<String, String>,
    /// Hugging Face search results (/v1/models/find).
    pub hf_query: String,
    pub hf_results: Vec<Value>,
    pub hf_busy: bool,

    // voice (TTS)
    pub voice_text: String,
    pub voice_name: String,
    pub voice_speed: f32,
    pub voice_list: Vec<String>,
    pub voice_busy: bool,
    pub voice_result: Option<String>,
    pub voice_saved: Option<PathBuf>,
    pub voice_error: Option<String>,

    // toast
    pub toast: Option<(String, Instant)>,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        server: crate::server::ServerInfo,
        rt: tokio::runtime::Handle,
        start_minimized: bool,
        native: NativeSettings,
        data_dir: PathBuf,
        tray: Option<crate::tray::Tray>,
    ) -> Self {
        // The app opens in the dark theme (the reference look); light stays a toggle.
        let dark = cc
            .storage
            .and_then(|s| s.get_string("theme_v2"))
            .map(|t| t == "dark")
            .unwrap_or(true);
        let pal = theme::palette(dark);
        theme::apply(&cc.egui_ctx, &pal);
        let (tx, rx) = channel();
        let api = Api::new(server.base.clone(), server.auth.clone());
        let token_set = server.auth.effective_token().is_some();
        let mut app = Self {
            rt,
            api,
            tx,
            rx,
            server,
            token_set,
            tab: Tab::Overview,
            dark,
            pal,
            tab_started: Instant::now(),
            minimize_at: if start_minimized {
                Some(Instant::now() + Duration::from_millis(250))
            } else {
                None
            },
            tray,
            native,
            data_dir,
            log_lines: Vec::new(),
            settings: None,
            server_ok: true,
            models: Vec::new(),
            catalogue: Vec::new(),
            outputs: Vec::new(),
            resident: None,
            autostart: None,
            secrets: None,
            api_token_input: String::new(),
            hf_token_input: String::new(),
            llm_provider_input: String::new(),
            llm_base_input: String::new(),
            llm_model_input: String::new(),
            llm_key_input: String::new(),
            thumbs: HashMap::new(),
            thumb_pending: HashSet::new(),
            tasks: Vec::new(),
            gen_model: String::new(),
            gen_prompt: String::new(),
            gen_negative: String::new(),
            gen_size: "512x512".into(),
            gen_steps: 6,
            gen_cfg: 7.0,
            gen_seed: 42,
            gen_busy: false,
            gen_result: None,
            gen_error: None,
            chat_model: String::new(),
            chat_input: String::new(),
            chat_max_tokens: 512,
            chat_temperature: 0.7,
            chat_busy: false,
            chat_log: Vec::new(),
            chat_error: None,
            tr_model: String::new(),
            tr_lang: "auto".into(),
            tr_file: None,
            tr_busy: false,
            tr_result: String::new(),
            tr_error: None,
            up_file: None,
            up_dims: None,
            up_scale: 2,
            up_model: String::new(),
            up_busy: false,
            up_result: None,
            up_error: None,
            cap_file: None,
            cap_prompt: "Describe the image in detail.".into(),
            cap_model: String::new(),
            cap_busy: false,
            cap_result: None,
            cap_error: None,
            edit_mode: EditMode::Edit,
            edit_file: None,
            edit_mask: None,
            edit_prompt: String::new(),
            edit_strength: 0.75,
            edit_size: "512x512".into(),
            edit_busy: false,
            edit_result: None,
            edit_error: None,
            cat_filter: String::new(),
            cat_tier: String::new(),
            cat_category: String::new(),
            add_repo: String::new(),
            add_kind: "image".into(),
            progress: HashMap::new(),
            cat_status: HashMap::new(),
            hf_query: String::new(),
            hf_results: Vec::new(),
            hf_busy: false,
            voice_text: String::new(),
            voice_name: String::new(),
            voice_speed: 1.0,
            voice_list: Vec::new(),
            voice_busy: false,
            voice_result: None,
            voice_saved: None,
            voice_error: None,
            toast: None,
        };
        app.log("INFO", "app", "WebUI loaded (native)");
        app.refresh();
        app
    }

    /// Append a console line like the WebUI's `log(level, tag, msg)`.
    pub fn log(&mut self, level: &str, tag: &str, msg: &str) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let h = (now / 3600) % 24;
        let m = (now / 60) % 60;
        let s = now % 60;
        self.log_lines
            .push(format!("[{h:02}:{m:02}:{s:02} {level}] [{tag}] {msg}"));
        if self.log_lines.len() > 300 {
            let drop = self.log_lines.len() - 300;
            self.log_lines.drain(0..drop);
        }
    }

    pub fn switch_tab(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.tab_started = Instant::now();
            self.log("BTN", "tab", tab.label());
            if tab == Tab::Outputs {
                self.refresh_outputs();
            } else if tab == Tab::Overview {
                self.refresh_resident();
            } else if tab == Tab::Settings {
                self.refresh_autostart();
                self.refresh_secrets();
            } else if tab == Tab::Tasks {
                self.refresh_tasks();
            } else if tab == Tab::Models {
                self.refresh();
            }
        }
    }

    pub fn handle_dropped(&mut self, path: PathBuf) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let audio = ["wav", "mp3", "m4a", "flac", "ogg", "opus", "aac"];
        let image = ["png", "jpg", "jpeg", "webp", "bmp"];
        match self.tab {
            Tab::Transcribe => self.tr_file = Some(path),
            Tab::Upscale => self.pick_upscale_file(path),
            Tab::Caption => self.cap_file = Some(path),
            Tab::Edit => self.edit_file = Some(path),
            _ => {
                if audio.contains(&ext.as_str()) {
                    self.tr_file = Some(path);
                    self.switch_tab(Tab::Transcribe);
                } else if image.contains(&ext.as_str()) {
                    self.pick_upscale_file(path);
                    self.switch_tab(Tab::Upscale);
                }
            }
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        self.log("WARN", "app", &m);
        self.toast = Some((m, Instant::now()));
    }

    pub fn set_theme(&mut self, dark: bool, ctx: &egui::Context) {
        self.dark = dark;
        self.pal = theme::palette(dark);
        theme::apply(ctx, &self.pal);
    }

    /// Fetch settings, models, catalogue, outputs and tasks in the background.
    pub fn refresh(&self) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        let rt = self.rt.clone();
        rt.spawn(async move {
            match api.get_json("/v1/settings").await {
                Ok(v) => {
                    let _ = tx.send(Msg::Overview(v));
                }
                Err(e) => {
                    let _ = tx.send(Msg::Toast(format!("server unreachable: {e}")));
                }
            }
            if let Ok(v) = api.get_json("/v1/models").await {
                let rows = v["data"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Models(rows));
            }
            if let Ok(v) = api.get_json("/v1/catalogue/models").await {
                let rows = v["data"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Catalogue(rows));
            }
            if let Ok(v) = api.get_json("/v1/outputs?limit=100").await {
                let rows = v["outputs"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Outputs(rows));
            }
            if let Ok(v) = api.get_json("/v1/models/resident").await {
                let _ = tx.send(Msg::Resident(v));
            }
            if let Ok(v) = api.get_json("/v1/autostart").await {
                let _ = tx.send(Msg::Autostart(v));
            }
            if let Ok(v) = api.get_json("/v1/tasks").await {
                let rows = v["tasks"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Tasks(rows));
            }
        });
    }

    /// Fetch the masked secrets view (`/v1/settings/secrets`).
    pub fn refresh_secrets(&self) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            if let Ok(v) = api.get_json("/v1/settings/secrets").await {
                let _ = tx.send(Msg::Secrets(v));
            }
        });
    }

    /// Save the keys edited on the Settings screen. Masked placeholders
    /// (`****1234`) are ignored by the server, so untouched fields stay.
    pub fn save_secrets(&mut self) {
        let body = serde_json::json!({
            "api_token": self.api_token_input,
            "hf_token": self.hf_token_input,
            "llm": {
                "provider": self.llm_provider_input,
                "base_url": self.llm_base_input,
                "model": self.llm_model_input,
                "api_key": self.llm_key_input,
            }
        });
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            match api.put_json("/v1/settings/secrets", &body).await {
                Ok(v) => {
                    let _ = tx.send(Msg::Secrets(v));
                    let _ = tx.send(Msg::Toast("Keys saved".into()));
                }
                Err(e) => {
                    let _ = tx.send(Msg::Toast(format!("Keys not saved: {e}")));
                }
            }
        });
    }

    /// Refresh the login autostart state (`/v1/autostart`).
    pub fn refresh_autostart(&self) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            if let Ok(v) = api.get_json("/v1/autostart").await {
                let _ = tx.send(Msg::Autostart(v));
            }
        });
    }

    /// Enable or disable starting Lenswright at login.
    pub fn set_autostart(&mut self, enabled: bool) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.log(
            "BTN",
            "settings",
            if enabled {
                "autostart enable"
            } else {
                "autostart disable"
            },
        );
        self.rt.spawn(async move {
            match api
                .post_json("/v1/autostart", &serde_json::json!({"enabled": enabled}))
                .await
            {
                Ok(v) => {
                    let _ = tx.send(Msg::Autostart(v));
                }
                Err(e) => {
                    let _ = tx.send(Msg::Toast(format!("Autostart failed: {e}")));
                }
            }
        });
    }

    /// Refresh what is loaded right now (`/v1/models/resident`).
    pub fn refresh_resident(&self) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            if let Ok(v) = api.get_json("/v1/models/resident").await {
                let _ = tx.send(Msg::Resident(v));
            }
        });
    }

    pub fn refresh_outputs(&self) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            if let Ok(v) = api.get_json("/v1/outputs?limit=100").await {
                let rows = v["outputs"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Outputs(rows));
            }
        });
    }

    pub fn refresh_models(&self) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            if let Ok(v) = api.get_json("/v1/models").await {
                let rows = v["data"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Models(rows));
            }
        });
    }

    pub fn refresh_tasks(&self) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            if let Ok(v) = api.get_json("/v1/tasks").await {
                let rows = v["tasks"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Tasks(rows));
            }
        });
    }

    /// Installed models of the given kinds as (id, label).
    pub fn models_of_kind(&self, kinds: &[&str]) -> Vec<(String, String)> {
        self.models
            .iter()
            .filter(|m| {
                m["installed"].as_bool().unwrap_or(false)
                    && kinds.iter().any(|k| m["kind"].as_str() == Some(*k))
            })
            .map(|m| {
                let id = m["id"].as_str().unwrap_or("").to_string();
                let label = format!("{} · {} MB", id, m["size_mb"].as_u64().unwrap_or(0));
                (id, label)
            })
            .collect()
    }

    pub fn handle_msg(&mut self, ctx: &egui::Context, msg: Msg) {
        match msg {
            Msg::Overview(v) => {
                self.server_ok = true;
                self.log("INFO", "http", "GET /v1/settings -> 200");
                self.settings = Some(v);
            }
            Msg::Models(rows) => {
                self.log(
                    "INFO",
                    "http",
                    &format!("GET /v1/models -> {} model(s)", rows.len()),
                );
                self.models = rows;
                let first = |kinds: &[&str]| {
                    self.models
                        .iter()
                        .find(|m| {
                            m["installed"].as_bool().unwrap_or(false)
                                && kinds.iter().any(|k| m["kind"].as_str() == Some(*k))
                        })
                        .and_then(|m| m["id"].as_str().map(str::to_string))
                        .unwrap_or_default()
                };
                let still_exists =
                    |m: &str, models: &[Value]| models.iter().any(|x| x["id"].as_str() == Some(m));
                if self.gen_model.is_empty() || !still_exists(&self.gen_model, &self.models) {
                    self.gen_model = first(&["image"]);
                }
                if self.chat_model.is_empty() || !still_exists(&self.chat_model, &self.models) {
                    self.chat_model = first(&["les", "vlm", "ocr", "chat"]);
                }
                if self.tr_model.is_empty() || !still_exists(&self.tr_model, &self.models) {
                    self.tr_model = first(&["audio"]);
                }
                if self.up_model.is_empty() || !still_exists(&self.up_model, &self.models) {
                    self.up_model = first(&["image"]);
                }
            }
            Msg::Catalogue(rows) => {
                self.log(
                    "INFO",
                    "http",
                    &format!("GET /v1/catalogue/models -> {} model(s)", rows.len()),
                );
                self.catalogue = rows;
            }
            Msg::Outputs(rows) => {
                self.outputs = rows;
                // Drop stale thumbnails, then fetch previews for new images.
                let live: HashSet<String> = self
                    .outputs
                    .iter()
                    .filter_map(|o| o["path"].as_str().map(str::to_string))
                    .collect();
                self.thumbs.retain(|k, _| live.contains(k));
                self.thumb_pending.retain(|k| live.contains(k));
                let mut wanted: Vec<(String, String)> = Vec::new();
                for o in &self.outputs {
                    if o["kind"].as_str() != Some("image") {
                        continue;
                    }
                    let (Some(path), Some(url)) = (o["path"].as_str(), o["url"].as_str()) else {
                        continue;
                    };
                    if self.thumbs.contains_key(path) || self.thumb_pending.contains(path) {
                        continue;
                    }
                    wanted.push((path.to_string(), url.to_string()));
                    if wanted.len() >= 24 {
                        break;
                    }
                }
                for (path, url) in wanted {
                    self.thumb_pending.insert(path.clone());
                    let api = self.api.clone();
                    let tx = self.tx.clone();
                    self.rt.spawn(async move {
                        if let Ok(bytes) = api.get_bytes(&url).await {
                            let _ = tx.send(Msg::OutputThumb { path, bytes });
                        }
                    });
                }
            }
            Msg::OutputThumb { path, bytes } => {
                if let Some(tex) = decode_thumb_texture(ctx, &path, &bytes) {
                    self.thumbs.insert(path, tex);
                }
            }
            Msg::Resident(v) => self.resident = Some(v),
            Msg::Autostart(v) => {
                let state = if v["disabled_by_system"].as_bool().unwrap_or(false) {
                    "switched off in Task Manager"
                } else if v["enabled"].as_bool().unwrap_or(false) {
                    "enabled"
                } else {
                    "disabled"
                };
                self.log("INFO", "http", &format!("autostart is {state}"));
                self.autostart = Some(v);
            }
            Msg::Tasks(rows) => self.tasks = rows,
            Msg::Image { tag, image, info } => {
                match decode_texture(ctx, &format!("img-{tag}"), &image) {
                    Some(tex) => {
                        let out = ImageOut {
                            tex,
                            info: info.clone(),
                            b64: image,
                        };
                        match tag {
                            "generate" => {
                                self.gen_busy = false;
                                self.gen_result = Some(out);
                            }
                            "upscale" => {
                                self.up_busy = false;
                                self.up_result = Some(out);
                            }
                            "edit" => {
                                self.edit_busy = false;
                                self.edit_result = Some(out);
                            }
                            _ => {}
                        }
                        self.log("SUCCESS", "image", &format!("{tag} done · {info}"));
                    }
                    None => {
                        let err = "server returned an image that could not be decoded".to_string();
                        match tag {
                            "generate" => {
                                self.gen_busy = false;
                                self.gen_error = Some(err.clone());
                            }
                            "upscale" => {
                                self.up_busy = false;
                                self.up_error = Some(err.clone());
                            }
                            "edit" => {
                                self.edit_busy = false;
                                self.edit_error = Some(err.clone());
                            }
                            _ => {}
                        }
                        self.log("ERROR", tag, &err);
                    }
                }
                self.refresh_outputs();
                self.refresh_resident();
            }
            Msg::ImageErr { tag, error } => {
                self.log("ERROR", tag, &error);
                match tag {
                    "generate" => {
                        self.gen_busy = false;
                        self.gen_error = Some(error);
                    }
                    "upscale" => {
                        self.up_busy = false;
                        self.up_error = Some(error);
                    }
                    "edit" => {
                        self.edit_busy = false;
                        self.edit_error = Some(error);
                    }
                    _ => {}
                }
            }
            Msg::Text { tag, text } => match tag {
                "chat" => {
                    self.chat_busy = false;
                    self.log("SUCCESS", "chat", &format!("reply ({} chars)", text.len()));
                    self.chat_log.push((false, text));
                }
                "transcribe" => {
                    self.tr_busy = false;
                    self.log("SUCCESS", "transcribe", &format!("{} chars", text.len()));
                    self.tr_result = text;
                }
                "caption" => {
                    self.cap_busy = false;
                    self.log("SUCCESS", "caption", &format!("{} chars", text.len()));
                    self.cap_result = Some(text);
                }
                "voice" => {
                    self.voice_busy = false;
                    self.log("SUCCESS", "voice", &text);
                    self.voice_saved = Some(PathBuf::from(text.clone()));
                    self.voice_result = Some(text);
                }
                _ => {}
            },
            Msg::TextErr { tag, error } => {
                self.log("ERROR", tag, &error);
                match tag {
                    "chat" => {
                        self.chat_busy = false;
                        self.chat_log.push((false, format!("Error: {error}")));
                    }
                    "transcribe" => {
                        self.tr_busy = false;
                        self.tr_error = Some(error);
                    }
                    "caption" => {
                        self.cap_busy = false;
                        self.cap_error = Some(error);
                    }
                    "voice" => {
                        self.voice_busy = false;
                        self.voice_error = Some(error);
                    }
                    _ => {}
                }
            }
            Msg::Progress { id, value } => {
                let state = value["state"].as_str().unwrap_or("").to_string();
                let pct = value["percent"].as_u64().unwrap_or(0);
                // Update catalogue status rows that point at this download id.
                for st in self.cat_status.values_mut() {
                    if st.ends_with(&format!("|{id}")) || st == &id {
                        *st = format!("{state} {pct}%|{id}");
                    }
                }
                self.progress.insert(id.clone(), value.clone());
                if state == "error" {
                    let err = value["error"]
                        .as_str()
                        .unwrap_or("download failed")
                        .to_string();
                    self.log("ERROR", "models", &format!("{id} failed: {err}"));
                }
                if state == "done" || state == "error" || state == "cancelled" {
                    self.log("INFO", "models", &format!("{id} {state}"));
                    self.refresh_models();
                }
            }
            Msg::CatStarted { cat_id, model_id } => {
                self.log(
                    "INFO",
                    "models",
                    &format!("{cat_id} -> downloading {model_id}"),
                );
                self.cat_status.insert(cat_id, format!("queued|{model_id}"));
            }
            Msg::CatFailed { cat_id, error } => {
                self.log(
                    "ERROR",
                    "models",
                    &format!("{cat_id} download failed: {error}"),
                );
                self.cat_status.insert(cat_id, format!("failed: {error}"));
            }
            Msg::HfResults(rows) => {
                self.hf_busy = false;
                self.log(
                    "INFO",
                    "http",
                    &format!("GET /v1/models/find -> {} repo(s)", rows.len()),
                );
                self.hf_results = rows;
            }
            Msg::Voices(list) => {
                self.voice_list = list;
            }
            Msg::Secrets(view) => {
                self.token_set = self.server.auth.effective_token().is_some();
                self.api_token_input = view["api_token"].as_str().unwrap_or("").to_string();
                self.hf_token_input = view["hf_token"].as_str().unwrap_or("").to_string();
                self.llm_provider_input =
                    view["llm"]["provider"].as_str().unwrap_or("").to_string();
                self.llm_base_input = view["llm"]["base_url"].as_str().unwrap_or("").to_string();
                self.llm_model_input = view["llm"]["model"].as_str().unwrap_or("").to_string();
                self.llm_key_input = view["llm"]["api_key"].as_str().unwrap_or("").to_string();
                self.secrets = Some(view);
            }
            Msg::Toast(text) => self.toast(text),
        }
    }

    // ---------------- actions ----------------

    pub fn run_generate(&mut self) {
        if self.gen_busy {
            return;
        }
        if self.gen_prompt.trim().is_empty() {
            self.toast("Enter a prompt");
            return;
        }
        self.gen_busy = true;
        self.gen_error = None;
        self.log(
            "INFO",
            "generate",
            &format!(
                "POST /v1/images/generations model={} size={} steps={}",
                self.gen_model, self.gen_size, self.gen_steps
            ),
        );
        let api = self.api.clone();
        let tx = self.tx.clone();
        let body = serde_json::json!({
            "model": self.gen_model,
            "prompt": self.gen_prompt,
            "negative_prompt": self.gen_negative,
            "size": self.gen_size,
            "steps": self.gen_steps,
            "cfg_scale": self.gen_cfg,
            "seed": self.gen_seed,
        });
        self.rt.spawn(async move {
            match api.post_json("/v1/images/generations", &body).await {
                Ok(v) => {
                    let b64 = v["data"][0]["b64_json"].as_str().unwrap_or("").to_string();
                    if b64.is_empty() {
                        let _ = tx.send(Msg::ImageErr {
                            tag: "generate",
                            error: "server returned no image".into(),
                        });
                    } else {
                        let info = format!(
                            "{} · {} · seed {} · {} steps · {:.1}s",
                            v["model"].as_str().unwrap_or(""),
                            v["size"].as_str().unwrap_or(""),
                            v["seed"].as_i64().unwrap_or(0),
                            v["steps"].as_u64().unwrap_or(0),
                            v["elapsed"].as_f64().unwrap_or(0.0)
                        );
                        let _ = tx.send(Msg::Image {
                            tag: "generate",
                            image: b64,
                            info,
                        });
                    }
                }
                Err(e) => {
                    let _ = tx.send(Msg::ImageErr {
                        tag: "generate",
                        error: e,
                    });
                }
            }
        });
    }

    pub fn run_chat(&mut self) {
        if self.chat_busy || self.chat_input.trim().is_empty() {
            return;
        }
        let text = self.chat_input.trim().to_string();
        self.chat_log.push((true, text));
        self.chat_input.clear();
        self.chat_busy = true;
        self.chat_error = None;
        self.log(
            "INFO",
            "chat",
            &format!("POST /v1/chat/completions model={}", self.chat_model),
        );
        let api = self.api.clone();
        let tx = self.tx.clone();
        let mut messages: Vec<Value> = Vec::new();
        for (is_user, text) in &self.chat_log {
            messages.push(serde_json::json!({
                "role": if *is_user { "user" } else { "assistant" },
                "content": text,
            }));
        }
        let body = serde_json::json!({
            "model": self.chat_model,
            "messages": messages,
            "max_tokens": self.chat_max_tokens,
            "temperature": self.chat_temperature,
            "stream": false,
        });
        self.rt.spawn(async move {
            match api.post_json("/v1/chat/completions", &body).await {
                Ok(v) => {
                    let text = v["choices"][0]["message"]["content"]
                        .as_str()
                        .unwrap_or("(empty reply)")
                        .to_string();
                    let _ = tx.send(Msg::Text { tag: "chat", text });
                }
                Err(e) => {
                    let _ = tx.send(Msg::TextErr {
                        tag: "chat",
                        error: e,
                    });
                }
            }
        });
    }

    pub fn run_transcribe(&mut self) {
        if self.tr_busy {
            return;
        }
        let Some(file) = self.tr_file.clone() else {
            self.toast("Pick an audio file first");
            return;
        };
        self.tr_busy = true;
        self.tr_error = None;
        self.tr_result.clear();
        self.log(
            "INFO",
            "transcribe",
            &format!(
                "POST /v1/audio/transcriptions model={} lang={} file={}",
                self.tr_model,
                self.tr_lang,
                file.file_name().and_then(|n| n.to_str()).unwrap_or("")
            ),
        );
        let api = self.api.clone();
        let tx = self.tx.clone();
        let model = self.tr_model.clone();
        let lang = self.tr_lang.clone();
        self.rt.spawn(async move {
            match api.transcribe(&file, &model, &lang).await {
                Ok(v) => {
                    let text = v["text"].as_str().unwrap_or("").to_string();
                    let _ = tx.send(Msg::Text {
                        tag: "transcribe",
                        text,
                    });
                }
                Err(e) => {
                    let _ = tx.send(Msg::TextErr {
                        tag: "transcribe",
                        error: e,
                    });
                }
            }
        });
    }

    pub fn pick_upscale_file(&mut self, path: PathBuf) {
        self.up_dims = image::image_dimensions(&path).ok();
        self.up_file = Some(path);
        self.up_error = None;
    }

    pub fn run_upscale(&mut self) {
        if self.up_busy {
            return;
        }
        let Some(path) = self.up_file.clone() else {
            self.toast("Pick an image first");
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.toast("Cannot read the image file");
            return;
        };
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let (w, h) = self.up_dims.unwrap_or((512, 512));
        let out_w = (w * self.up_scale).clamp(256, 1024);
        let out_h = (h * self.up_scale).clamp(256, 1024);
        self.up_busy = true;
        self.up_error = None;
        self.log(
            "INFO",
            "upscale",
            &format!("POST /v1/images/upscale {}x{} → {}x{}", w, h, out_w, out_h),
        );
        let api = self.api.clone();
        let tx = self.tx.clone();
        let body = serde_json::json!({
            "image": b64,
            "size": format!("{out_w}x{out_h}"),
            "strength": 0.5,
            "model": self.up_model,
            "request_id": format!("gui-up-{}", unix_now()),
        });
        self.rt.spawn(async move {
            match api.post_json("/v1/images/upscale", &body).await {
                Ok(v) => {
                    let img = v["image"].as_str().unwrap_or("").to_string();
                    if img.is_empty() {
                        let _ = tx.send(Msg::ImageErr {
                            tag: "upscale",
                            error: "server returned no image".into(),
                        });
                    } else {
                        let info = format!(
                            "{} · {:.1}s",
                            v["engine"].as_str().unwrap_or("sd.cpp"),
                            v["elapsed"].as_f64().unwrap_or(0.0)
                        );
                        let _ = tx.send(Msg::Image {
                            tag: "upscale",
                            image: img,
                            info,
                        });
                    }
                }
                Err(e) => {
                    let _ = tx.send(Msg::ImageErr {
                        tag: "upscale",
                        error: e,
                    });
                }
            }
        });
    }

    /// Load TTS voice ids once (GET /v1/audio/voices).
    pub fn load_voices(&mut self) {
        if !self.voice_list.is_empty() {
            return;
        }
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            if let Ok(v) = api.get_json("/v1/audio/voices").await {
                let mut list = Vec::new();
                if let Some(rows) = v["voices"].as_array().or(v["data"].as_array()) {
                    for r in rows {
                        if let Some(s) = r.as_str() {
                            list.push(s.to_string());
                        } else if let Some(id) = r["id"].as_str().or(r["name"].as_str()) {
                            list.push(id.to_string());
                        }
                    }
                }
                let _ = tx.send(Msg::Voices(list));
            }
        });
    }

    /// Speak the text with the local TTS and save the audio under outputs/audio.
    pub fn run_voice(&mut self) {
        if self.voice_busy {
            return;
        }
        let text = self.voice_text.trim().to_string();
        if text.is_empty() {
            self.toast("Enter text to speak");
            return;
        }
        self.voice_busy = true;
        self.voice_error = None;
        self.log("INFO", "voice", "POST /v1/audio/speech");
        let api = self.api.clone();
        let tx = self.tx.clone();
        let voice = self.voice_name.clone();
        let speed = self.voice_speed;
        let body = serde_json::json!({
            "input": text,
            "voice": voice,
            "speed": speed,
        });
        let outputs = self.data_dir.join("outputs").join("audio");
        let stamp = unix_now();
        self.rt.spawn(async move {
            match api.post_bytes("/v1/audio/speech", &body).await {
                Ok(bytes) => {
                    let _ = std::fs::create_dir_all(&outputs);
                    let path = outputs.join(format!("voice-{stamp}.wav"));
                    match std::fs::write(&path, &bytes) {
                        Ok(()) => {
                            let _ = tx.send(Msg::Text {
                                tag: "voice",
                                text: format!("{} · {} KB", path.display(), bytes.len() / 1024),
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::TextErr {
                                tag: "voice",
                                error: format!("cannot save audio: {e}"),
                            });
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(Msg::TextErr {
                        tag: "voice",
                        error: e,
                    });
                }
            }
        });
    }

    pub fn run_caption(&mut self) {
        if self.cap_busy {
            return;
        }
        let Some(path) = self.cap_file.clone() else {
            self.toast("Pick an image first");
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.toast("Cannot read the image file");
            return;
        };
        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        self.cap_busy = true;
        self.cap_error = None;
        self.log("INFO", "caption", "POST /v1/images/caption");
        let api = self.api.clone();
        let tx = self.tx.clone();
        let body = serde_json::json!({
            "image": b64,
            "prompt": self.cap_prompt,
            "model": self.cap_model,
        });
        self.rt.spawn(async move {
            match api.post_json("/v1/images/caption", &body).await {
                Ok(v) => {
                    let text = v["text"].as_str().unwrap_or("").to_string();
                    let _ = tx.send(Msg::Text {
                        tag: "caption",
                        text,
                    });
                }
                Err(e) => {
                    let _ = tx.send(Msg::TextErr {
                        tag: "caption",
                        error: e,
                    });
                }
            }
        });
    }

    pub fn run_edit(&mut self) {
        if self.edit_busy {
            return;
        }
        let Some(path) = self.edit_file.clone() else {
            self.toast("Pick an image first");
            return;
        };
        let Ok(bytes) = std::fs::read(&path) else {
            self.toast("Cannot read the image file");
            return;
        };
        let image_b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let mask_b64 = self
            .edit_mask
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .map(|b| base64::engine::general_purpose::STANDARD.encode(b))
            .unwrap_or_default();
        let inpaint = self.edit_mode == EditMode::Inpaint;
        if inpaint && mask_b64.is_empty() {
            self.toast("Inpaint needs a mask image");
            return;
        }
        self.edit_busy = true;
        self.edit_error = None;
        self.log(
            "INFO",
            "edit",
            if inpaint {
                "POST /v1/images/inpaint"
            } else {
                "POST /v1/images/edits"
            },
        );
        let api = self.api.clone();
        let tx = self.tx.clone();
        let body = serde_json::json!({
            "image": image_b64,
            "mask": mask_b64,
            "prompt": self.edit_prompt,
            "strength": self.edit_strength,
            "size": self.edit_size,
            "steps": 20,
            "model": self.gen_model,
            "request_id": format!("gui-edit-{}", unix_now()),
        });
        let path = if inpaint {
            "/v1/images/inpaint"
        } else {
            "/v1/images/edits"
        };
        self.rt.spawn(async move {
            match api.post_json(path, &body).await {
                Ok(v) => {
                    let img = v["image"].as_str().unwrap_or("").to_string();
                    if img.is_empty() {
                        let _ = tx.send(Msg::ImageErr {
                            tag: "edit",
                            error: "server returned no image".into(),
                        });
                    } else {
                        let info = format!(
                            "{} · {:.1}s",
                            v["operation"].as_str().unwrap_or("edit"),
                            v["elapsed"].as_f64().unwrap_or(0.0)
                        );
                        let _ = tx.send(Msg::Image {
                            tag: "edit",
                            image: img,
                            info,
                        });
                    }
                }
                Err(e) => {
                    let _ = tx.send(Msg::ImageErr {
                        tag: "edit",
                        error: e,
                    });
                }
            }
        });
    }

    pub fn add_model(&mut self) {
        let input = self.add_repo.trim().to_string();
        if input.is_empty() {
            self.toast("Enter a Hugging Face repo id or a direct URL");
            return;
        }
        let kind = self.add_kind.clone();
        let body = if input.starts_with("http://") || input.starts_with("https://") {
            let name = input
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("model")
                .to_string();
            serde_json::json!({"name": name, "kind": kind, "url": input})
        } else {
            serde_json::json!({"repo_id": input, "kind": kind})
        };
        let api = self.api.clone();
        let tx = self.tx.clone();
        let rt = self.rt.clone();
        self.add_repo.clear();
        self.log(
            "INFO",
            "models",
            &format!(
                "POST /v1/models/add {}",
                serde_json::to_string(&body).unwrap_or_default()
            ),
        );
        rt.spawn(async move {
            match api.post_json("/v1/models/add", &body).await {
                Ok(v) => {
                    let id = v["id"].as_str().unwrap_or("").to_string();
                    let state = v["state"].as_str().unwrap_or("");
                    let _ = tx.send(Msg::Toast(format!("Added {id}; starting download")));
                    // The repo flow starts the download inside /add; only the
                    // URL flow needs a separate /install call.
                    if state != "queued" && state != "downloading" {
                        let _ = api
                            .post_json("/v1/models/install", &serde_json::json!({"id": id}))
                            .await;
                    }
                    poll_progress(api, tx, id).await;
                }
                Err(e) => {
                    let _ = tx.send(Msg::Toast(e));
                }
            }
        });
        self.refresh_models();
    }

    /// Search Hugging Face through the server's /v1/models/find proxy.
    pub fn search_hf(&mut self) {
        let q = self.hf_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.hf_busy = true;
        self.log("INFO", "models", &format!("GET /v1/models/find?q={q}"));
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            match api
                .get_json(&format!("/v1/models/find?q={}&limit=12", urlenc(&q)))
                .await
            {
                Ok(v) => {
                    let rows = v["models"].as_array().cloned().unwrap_or_default();
                    let _ = tx.send(Msg::HfResults(rows));
                }
                Err(e) => {
                    let _ = tx.send(Msg::Toast(e));
                }
            }
        });
    }

    /// Download a catalogue entry through /v1/models/add (HF repo derived from
    /// the catalogue's download_url).
    pub fn download_catalogue(&mut self, cat_id: String) {
        let Some(entry) = self
            .catalogue
            .iter()
            .find(|c| c["id"].as_str() == Some(cat_id.as_str()))
            .cloned()
        else {
            return;
        };
        let Some(repo) = hf_repo(&entry) else {
            self.toast("This catalogue entry has no Hugging Face repo to download; use Source");
            return;
        };
        let kind = cat_kind(entry["category"].as_str().unwrap_or(""));
        self.cat_status
            .insert(cat_id.clone(), format!("adding…|{repo}"));
        self.log(
            "INFO",
            "models",
            &format!("POST /v1/models/add repo={repo} kind={kind}"),
        );
        let api = self.api.clone();
        let tx = self.tx.clone();
        let cat_clone = cat_id.clone();
        self.rt.spawn(async move {
            match api
                .post_json(
                    "/v1/models/add",
                    &serde_json::json!({"repo_id": repo, "kind": kind}),
                )
                .await
            {
                Ok(v) => {
                    let id = v["id"].as_str().unwrap_or("").to_string();
                    let state = v["state"].as_str().unwrap_or("");
                    let _ = tx.send(Msg::CatStarted {
                        cat_id: cat_clone,
                        model_id: id.clone(),
                    });
                    if state != "queued" && state != "downloading" {
                        let _ = api
                            .post_json("/v1/models/install", &serde_json::json!({"id": id}))
                            .await;
                    }
                    poll_progress(api, tx, id).await;
                }
                Err(e) => {
                    let _ = tx.send(Msg::CatFailed {
                        cat_id: cat_id.clone(),
                        error: e,
                    });
                }
            }
        });
    }

    pub fn model_action(&mut self, id: String, action: &'static str) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        let rt = self.rt.clone();
        match action {
            "install" => {
                self.log(
                    "INFO",
                    "models",
                    &format!("POST /v1/models/install id={id}"),
                );
                rt.spawn(async move {
                    if let Err(e) = api
                        .post_json("/v1/models/install", &serde_json::json!({"id": id}))
                        .await
                    {
                        let _ = tx.send(Msg::Toast(e));
                    }
                    poll_progress(api, tx, id).await;
                });
            }
            "uninstall" => {
                self.log(
                    "INFO",
                    "models",
                    &format!("POST /v1/models/uninstall id={id}"),
                );
                rt.spawn(async move {
                    if let Err(e) = api
                        .post_json("/v1/models/uninstall", &serde_json::json!({"id": id}))
                        .await
                    {
                        let _ = tx.send(Msg::Toast(e));
                    }
                    if let Ok(v) = api.get_json("/v1/models").await {
                        let rows = v["data"].as_array().cloned().unwrap_or_default();
                        let _ = tx.send(Msg::Models(rows));
                    }
                });
            }
            "cancel" => {
                rt.spawn(async move {
                    let _ = api
                        .post_json("/v1/models/cancel", &serde_json::json!({"id": id}))
                        .await;
                });
            }
            _ => {}
        }
    }

    pub fn run_task(&mut self, id: String) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            match api.post_empty(&format!("/v1/tasks/{id}/run")).await {
                Ok(v) => {
                    let ok = v["ok"].as_bool().unwrap_or(false);
                    let _ = tx.send(Msg::Toast(format!(
                        "Task {id} {}",
                        if ok {
                            "finished"
                        } else {
                            "finished with errors"
                        }
                    )));
                }
                Err(e) => {
                    let _ = tx.send(Msg::Toast(e));
                }
            }
            if let Ok(v) = api.get_json("/v1/tasks").await {
                let rows = v["tasks"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Tasks(rows));
            }
        });
    }

    pub fn delete_task(&mut self, id: String) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            let _ = api.delete(&format!("/v1/tasks/{id}")).await;
            if let Ok(v) = api.get_json("/v1/tasks").await {
                let rows = v["tasks"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Tasks(rows));
            }
        });
    }

    pub fn output_action(&mut self, path: String, action: &'static str) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        self.rt.spawn(async move {
            match action {
                "open" => {
                    if let Err(e) = api
                        .post_json("/v1/outputs/open-file", &serde_json::json!({"path": path}))
                        .await
                    {
                        let _ = tx.send(Msg::Toast(e));
                    }
                }
                "delete" => {
                    let _ = api.delete(&format!("/v1/outputs/{path}")).await;
                }
                _ => {}
            }
            if let Ok(v) = api.get_json("/v1/outputs?limit=100").await {
                let rows = v["outputs"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Outputs(rows));
            }
        });
    }

    pub fn save_b64_png(&mut self, b64: &str, suggested: &str) {
        let bytes = match base64::engine::general_purpose::STANDARD.decode(b64) {
            Ok(b) => b,
            Err(e) => {
                self.toast(format!("Bad image data: {e}"));
                return;
            }
        };
        let res = native_dialog::FileDialogBuilder::default()
            .add_filter("PNG image", ["png"])
            .set_filename(suggested)
            .save_single_file()
            .show();
        match res {
            Ok(Some(path)) => match std::fs::write(&path, &bytes) {
                Ok(_) => self.toast(format!("Saved {}", path.display())),
                Err(e) => self.toast(format!("Save failed: {e}")),
            },
            Ok(None) => {}
            Err(e) => self.toast(format!("Save failed: {e}")),
        }
    }
}

/// Derive a Hugging Face `owner/repo` from a catalogue entry's download_url.
pub fn hf_repo(entry: &Value) -> Option<String> {
    let url = entry["download_url"].as_str()?.trim();
    let rest = url
        .strip_prefix("https://huggingface.co/")
        .or_else(|| url.strip_prefix("http://huggingface.co/"))?;
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

/// Map a catalogue category to a server model kind.
pub fn cat_kind(category: &str) -> &'static str {
    match category {
        c if c.starts_with("image") => "image",
        "transcription" | "text_to_speech" => "audio",
        "upscaling_restoration" => "upscale",
        "ocr" | "ocr_document_ai" => "ocr",
        "colorization" | "face_restoration" | "background_removal" | "segmentation" => {
            "restoration"
        }
        c if c.starts_with("vision_language") => "vlm",
        _ => "custom",
    }
}

pub async fn poll_progress(api: Api, tx: Sender<Msg>, id: String) {
    loop {
        match api.get_json(&format!("/v1/models/progress/{id}")).await {
            Ok(v) => {
                let state = v["state"].as_str().unwrap_or("").to_string();
                let _ = tx.send(Msg::Progress {
                    id: id.clone(),
                    value: v,
                });
                if state == "done" || state == "error" || state == "cancelled" {
                    break;
                }
            }
            Err(_) => break,
        }
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
    if let Ok(v) = api.get_json("/v1/models").await {
        let rows = v["data"].as_array().cloned().unwrap_or_default();
        let _ = tx.send(Msg::Models(rows));
    }
}

fn urlenc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn decode_texture(ctx: &egui::Context, name: &str, b64: &str) -> Option<TextureHandle> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
    Some(ctx.load_texture(
        format!("{name}-{}", unix_now()),
        color,
        egui::TextureOptions::LINEAR,
    ))
}

/// Decode a small square preview (<= 96 px) from raw image bytes.
pub fn decode_thumb_texture(
    ctx: &egui::Context,
    path: &str,
    bytes: &[u8],
) -> Option<TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?;
    let thumb = img.thumbnail(96, 96);
    let rgba = thumb.to_rgba8();
    let (w, h) = rgba.dimensions();
    let color = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
    Some(ctx.load_texture(format!("thumb-{path}"), color, egui::TextureOptions::LINEAR))
}

#[allow(dead_code)]
pub fn accent_text(pal: &Palette) -> Color32 {
    pal.accent
}
