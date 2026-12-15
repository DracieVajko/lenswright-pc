//! Lenswright native desktop app (egui).
//!
//! One Rust process: the embedded `lw-server` runs on loopback in a background
//! thread and this window is the UI. No WebView, no browser.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use base64::Engine as _;
use egui::TextureHandle;
use serde_json::Value;

use crate::api::{Api, Msg};
use crate::theme::{self, Palette};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Overview,
    Generate,
    Chat,
    Transcribe,
    Upscale,
    Caption,
    Edit,
    Models,
    Tasks,
    Outputs,
    Settings,
}

impl Tab {
    pub const ALL: [Tab; 11] = [
        Tab::Overview,
        Tab::Generate,
        Tab::Chat,
        Tab::Transcribe,
        Tab::Upscale,
        Tab::Caption,
        Tab::Edit,
        Tab::Models,
        Tab::Tasks,
        Tab::Outputs,
        Tab::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Generate => "Generate",
            Tab::Chat => "Chat",
            Tab::Transcribe => "Transcribe",
            Tab::Upscale => "Upscale",
            Tab::Caption => "Caption",
            Tab::Edit => "Edit & Inpaint",
            Tab::Models => "Models",
            Tab::Tasks => "Tasks",
            Tab::Outputs => "Outputs",
            Tab::Settings => "Settings",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Tab::Overview => "System snapshot",
            Tab::Generate => "Generate images",
            Tab::Chat => "Chat with a local model",
            Tab::Transcribe => "Transcribe audio",
            Tab::Upscale => "Upscale images",
            Tab::Caption => "Caption images",
            Tab::Edit => "Edit and inpaint",
            Tab::Models => "Installed and available models",
            Tab::Tasks => "Scheduled tasks",
            Tab::Outputs => "Generated files",
            Tab::Settings => "Theme and server info",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Tab::Overview => "🏠",
            Tab::Generate => "🎨",
            Tab::Chat => "💬",
            Tab::Transcribe => "🎤",
            Tab::Upscale => "↗",
            Tab::Caption => "📝",
            Tab::Edit => "🖼",
            Tab::Models => "📦",
            Tab::Tasks => "⏱",
            Tab::Outputs => "📁",
            Tab::Settings => "⚙",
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
    pub base: String,
    pub tab: Tab,
    pub dark: bool,
    pub pal: Palette,
    /// When the current tab was entered (drives the fade/slide animation).
    pub tab_started: Instant,

    // overview / settings
    pub settings: Option<Value>,
    pub server_ok: bool,

    // lists
    pub models: Vec<Value>,
    pub catalogue: Vec<Value>,
    pub outputs: Vec<Value>,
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

    // chat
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
    pub add_repo: String,
    pub add_kind: String,
    pub progress: HashMap<String, Value>,

    // toast
    pub toast: Option<(String, Instant)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, base: String, rt: tokio::runtime::Handle) -> Self {
        let dark = cc
            .storage
            .and_then(|s| s.get_string("theme"))
            .map(|t| t != "light")
            .unwrap_or(true);
        let pal = theme::palette(dark);
        theme::apply(&cc.egui_ctx, &pal);
        let (tx, rx) = channel();
        let api = Api::new(base.clone());
        let app = Self {
            rt,
            api,
            tx,
            rx,
            base,
            tab: Tab::Overview,
            dark,
            pal,
            tab_started: Instant::now(),
            settings: None,
            server_ok: true,
            models: Vec::new(),
            catalogue: Vec::new(),
            outputs: Vec::new(),
            tasks: Vec::new(),
            gen_model: String::new(),
            gen_prompt: String::new(),
            gen_negative: String::new(),
            gen_size: "512x512".into(),
            gen_steps: 20,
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
            add_repo: String::new(),
            add_kind: "image".into(),
            progress: HashMap::new(),
            toast: None,
        };
        app.refresh();
        app
    }

    pub fn switch_tab(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.tab_started = Instant::now();
            if tab == Tab::Outputs {
                self.refresh_outputs();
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
        self.toast = Some((msg.into(), Instant::now()));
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
            if let Ok(v) = api.get_json("/v1/tasks").await {
                let rows = v["tasks"].as_array().cloned().unwrap_or_default();
                let _ = tx.send(Msg::Tasks(rows));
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

    /// Models of a given kind (e.g. "image", "audio", "les").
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
                self.settings = Some(v);
            }
            Msg::Models(rows) => {
                self.models = rows;
                // Pick sensible defaults for the model pickers.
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
                if self.gen_model.is_empty()
                    || !self
                        .models
                        .iter()
                        .any(|m| m["id"] == self.gen_model.as_str())
                {
                    self.gen_model = first(&["image"]);
                }
                if self.chat_model.is_empty()
                    || !self
                        .models
                        .iter()
                        .any(|m| m["id"] == self.chat_model.as_str())
                {
                    self.chat_model = first(&["les", "vlm", "chat"]);
                }
                if self.tr_model.is_empty()
                    || !self
                        .models
                        .iter()
                        .any(|m| m["id"] == self.tr_model.as_str())
                {
                    self.tr_model = first(&["audio"]);
                }
                if self.up_model.is_empty()
                    || !self
                        .models
                        .iter()
                        .any(|m| m["id"] == self.up_model.as_str())
                {
                    self.up_model = first(&["image"]);
                }
            }
            Msg::Catalogue(rows) => self.catalogue = rows,
            Msg::Outputs(rows) => self.outputs = rows,
            Msg::Tasks(rows) => self.tasks = rows,
            Msg::Image { tag, image, info } => {
                match decode_texture(ctx, &format!("img-{tag}"), &image) {
                    Some(tex) => {
                        let out = ImageOut {
                            tex,
                            info,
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
                    }
                    None => {
                        let err = "server returned an image that could not be decoded".to_string();
                        match tag {
                            "generate" => {
                                self.gen_busy = false;
                                self.gen_error = Some(err);
                            }
                            "upscale" => {
                                self.up_busy = false;
                                self.up_error = Some(err);
                            }
                            "edit" => {
                                self.edit_busy = false;
                                self.edit_error = Some(err);
                            }
                            _ => {}
                        }
                    }
                }
                self.refresh_outputs();
            }
            Msg::ImageErr { tag, error } => match tag {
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
            },
            Msg::Text { tag, text } => match tag {
                "chat" => {
                    self.chat_busy = false;
                    self.chat_log.push((false, text));
                }
                "transcribe" => {
                    self.tr_busy = false;
                    self.tr_result = text;
                }
                "caption" => {
                    self.cap_busy = false;
                    self.cap_result = Some(text);
                }
                _ => {}
            },
            Msg::TextErr { tag, error } => match tag {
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
                _ => {}
            },
            Msg::Progress { id, value } => {
                let state = value["state"].as_str().unwrap_or("").to_string();
                self.progress.insert(id.clone(), value.clone());
                if state == "done" || state == "error" || state == "cancelled" {
                    self.refresh_models();
                    self.refresh();
                }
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
        self.chat_log.push((true, text.clone()));
        self.chat_input.clear();
        self.chat_busy = true;
        self.chat_error = None;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let mut messages: Vec<Value> = Vec::new();
        for (is_user, text) in &self.chat_log {
            if text.starts_with("Error: ") && !*is_user {
                continue;
            }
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
        self.up_dims = image::image_dimensions(&path).ok().map(|(w, h)| (w, h));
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
        rt.spawn(async move {
            match api.post_json("/v1/models/add", &body).await {
                Ok(v) => {
                    let id = v["id"].as_str().unwrap_or("").to_string();
                    let _ = tx.send(Msg::Toast(format!("Added {id}; starting download")));
                    // Start the download (repo flow may already have started it).
                    let _ = api
                        .post_json("/v1/models/install", &serde_json::json!({"id": id}))
                        .await;
                    poll_progress(api, tx, id).await;
                }
                Err(e) => {
                    let _ = tx.send(Msg::Toast(e));
                }
            }
        });
        self.refresh_models();
    }

    pub fn model_action(&mut self, id: String, action: &'static str) {
        let api = self.api.clone();
        let tx = self.tx.clone();
        let rt = self.rt.clone();
        match action {
            "install" => {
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
                        .post_json("/v1/outputs/open", &serde_json::json!({"path": path}))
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
            .add_filter("PNG image", &["png"])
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
