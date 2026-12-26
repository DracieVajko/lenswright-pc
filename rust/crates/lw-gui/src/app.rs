//! State of the window and everything it asks the built-in server to do.
//!
//! One process: `lw-server` runs in background threads on this PC only and
//! this window is its first client. The pages are in `screens/`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use egui::TextureHandle;
use serde_json::{json, Value};

use crate::api::{Answer, Api, Problem};
use crate::i18n::{self, tr, trf};
use crate::native_settings::NativeSettings;
use crate::theme::{self, Icon};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Overview,
    Generate,
    Edit,
    Upscale,
    Caption,
    Transcribe,
    Voice,
    Chat,
    Outputs,
    Models,
    Tasks,
    Settings,
}

impl Tab {
    /// Side bar order; an empty group name continues the group above.
    pub const ALL: [(&'static str, Tab); 12] = [
        ("", Tab::Overview),
        ("Pictures", Tab::Generate),
        ("", Tab::Edit),
        ("", Tab::Upscale),
        ("", Tab::Caption),
        ("Sound and text", Tab::Transcribe),
        ("", Tab::Voice),
        ("", Tab::Chat),
        ("Library", Tab::Outputs),
        ("", Tab::Models),
        ("", Tab::Tasks),
        ("", Tab::Settings),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tab::Overview => "Overview",
            Tab::Generate => "Generate",
            Tab::Edit => "Edit",
            Tab::Upscale => "Upscale",
            Tab::Caption => "Describe",
            Tab::Transcribe => "Transcribe",
            Tab::Voice => "Voice",
            Tab::Chat => "Chat",
            Tab::Outputs => "Outputs",
            Tab::Models => "Models",
            Tab::Tasks => "Tasks",
            Tab::Settings => "Settings",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Tab::Overview => "What is ready and what you made last",
            Tab::Generate => "Make a picture from a description",
            Tab::Edit => "Change, fill in, extend or repair a picture",
            Tab::Upscale => "Make a picture two to four times larger",
            Tab::Caption => "Get a description or the text of a picture",
            Tab::Transcribe => "Turn speech into text",
            Tab::Voice => "Have a text read aloud and saved as sound",
            Tab::Chat => "Talk to a model on this computer",
            Tab::Outputs => "Everything you have made, newest first",
            Tab::Models => "Download and remove models and engines",
            Tab::Tasks => "Transcribe a folder by itself on a schedule",
            Tab::Settings => "Look, start, network, keys and updates",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Tab::Overview => Icon::Overview,
            Tab::Generate => Icon::Image,
            Tab::Edit => Icon::Edit,
            Tab::Upscale => Icon::Upscale,
            Tab::Caption => Icon::Caption,
            Tab::Transcribe => Icon::Transcribe,
            Tab::Voice => Icon::Voice,
            Tab::Chat => Icon::Chat,
            Tab::Outputs => Icon::Outputs,
            Tab::Models => Icon::Models,
            Tab::Tasks => Icon::Tasks,
            Tab::Settings => Icon::Settings,
        }
    }
}

/// Something the window waits for. The result of the last run stays visible
/// while the next one works.
pub struct Job<T> {
    pub result: Option<T>,
    pub problem: Option<Problem>,
    running: Option<(Instant, tokio::task::AbortHandle)>,
}

impl<T> Default for Job<T> {
    fn default() -> Self {
        Self {
            result: None,
            problem: None,
            running: None,
        }
    }
}

impl<T> Job<T> {
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    pub fn seconds(&self) -> u64 {
        self.running
            .as_ref()
            .map_or(0, |(since, _)| since.elapsed().as_secs())
    }

    /// Stop waiting. The server ends the engine when the connection closes.
    pub fn cancel(&mut self) {
        if let Some((_, handle)) = self.running.take() {
            handle.abort();
        }
    }
}

/// A finished picture.
pub struct Picture {
    pub texture: TextureHandle,
    pub png: Vec<u8>,
    pub info: String,
}

/// A model on its way to the disk.
pub struct Download {
    pub label: String,
    /// Id the server gave it; empty until the download is registered.
    pub id: String,
    pub percent: u64,
    pub problem: Option<Problem>,
}

/// The form for a new task.
#[derive(Clone)]
pub struct NewTask {
    pub open: bool,
    pub name: String,
    pub folder: String,
    pub save_to: String,
    pub language: String,
    pub clean_up: bool,
    pub instruction: String,
    pub delete_source: bool,
    pub schedule: String,
    pub hour: u32,
    pub minute: u32,
    pub every: u32,
}

impl Default for NewTask {
    fn default() -> Self {
        Self {
            open: false,
            name: String::new(),
            folder: String::new(),
            save_to: String::new(),
            language: "auto".into(),
            clean_up: false,
            instruction: String::new(),
            delete_source: false,
            schedule: "daily".into(),
            hour: 2,
            minute: 0,
            every: 60,
        }
    }
}

/// The key fields of the Settings page.
#[derive(Clone, Default, PartialEq)]
pub struct Keys {
    pub api_token: String,
    pub hf_token: String,
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub api_key: String,
}

type Event = Box<dyn FnOnce(&mut App, &egui::Context) + Send>;

/// Lets background work report to the window.
#[derive(Clone)]
pub struct Remote {
    tx: Sender<Event>,
    ctx: egui::Context,
}

impl Remote {
    pub fn send(&self, event: impl FnOnce(&mut App, &egui::Context) + Send + 'static) {
        let _ = self.tx.send(Box::new(event));
        self.ctx.request_repaint();
    }
}

pub struct App {
    rt: tokio::runtime::Handle,
    pub api: Api,
    pub remote: Remote,
    rx: Receiver<Event>,
    pub server: crate::server::ServerInfo,
    pub data_dir: PathBuf,
    /// What the user set, and what this run started with. When the server
    /// part differs, a restart is offered.
    pub native: NativeSettings,
    pub started: NativeSettings,
    pub look_dark: bool,
    pub tab: Tab,
    pub tab_since: Instant,
    /// When to hide the window after a quiet start.
    pub minimize_at: Option<Instant>,
    pub tray: Option<crate::tray::Tray>,
    pub toast: Option<(String, Instant)>,
    pub log: VecDeque<String>,
    pub ask: Option<Question>,

    pub online: bool,
    pub settings: Value,
    pub models: Vec<Value>,
    pub catalogue: Vec<Value>,
    pub engines: Vec<Value>,
    pub outputs: Vec<Value>,
    pub resident: Vec<Value>,
    pub autostart: Value,
    pub tasks: Vec<Value>,
    pub voices: Vec<(String, String)>,
    pub keys: Keys,
    pub saved_keys: Keys,
    pub token_set: bool,
    pub thumbs: HashMap<String, TextureHandle>,
    thumbs_asked: HashSet<String>,

    pub image_model: String,
    pub prompt: String,
    pub negative: String,
    pub size: String,
    pub steps: u32,
    pub guidance: f32,
    pub seed: i64,
    pub generate: Job<Picture>,

    pub edit_mode: String,
    pub edit_file: Option<PathBuf>,
    pub edit_mask: Option<PathBuf>,
    pub edit_prompt: String,
    pub edit_strength: f32,
    pub edit: Job<Picture>,

    pub up_file: Option<PathBuf>,
    pub up_scale: String,
    pub upscale: Job<Picture>,

    pub cap_mode: String,
    pub cap_file: Option<PathBuf>,
    pub cap_prompt: String,
    pub vision_model: String,
    pub caption: Job<String>,

    pub tr_file: Option<PathBuf>,
    pub tr_language: String,
    pub audio_model: String,
    pub transcribe: Job<String>,

    pub voice_text: String,
    pub voice_name: String,
    pub voice_speed: f32,
    pub voice: Job<PathBuf>,

    pub chat_model: String,
    pub chat_input: String,
    pub chat_file: Option<(String, String)>,
    pub chat_tokens: u32,
    pub chat_temperature: f32,
    pub chat_log: Vec<(bool, String)>,
    pub chat: Job<()>,
    pub attach: Job<()>,

    pub models_view: String,
    pub category: String,
    pub output_kind: String,
    /// Chosen version of an engine, by engine id.
    pub engine_choice: HashMap<String, String>,
    pub add_address: String,
    pub add_kind: String,
    pub hub_query: String,
    pub hub: Job<Vec<Value>>,
    pub downloads: BTreeMap<String, Download>,
    pub engine_jobs: BTreeMap<String, Job<()>>,

    pub new_task: NewTask,
    pub create_task: Job<()>,
    pub running_task: Option<String>,

    pub update: Job<Value>,
    pub install: Job<Value>,
    pub test_llm: Job<String>,
    pub test_hf: Job<String>,
}

/// Something that needs a yes first.
pub struct Question {
    pub title: String,
    pub text: String,
    pub yes: &'static str,
    pub action: Box<dyn FnOnce(&mut App)>,
}

impl App {
    pub fn new(
        ctx: &egui::Context,
        server: crate::server::ServerInfo,
        rt: tokio::runtime::Handle,
        start_minimized: bool,
        native: NativeSettings,
        data_dir: PathBuf,
        tray: Option<crate::tray::Tray>,
    ) -> Self {
        let (tx, rx) = channel();
        let mut app = Self {
            rt,
            api: Api::new(server.base.clone(), server.auth.clone()),
            remote: Remote {
                tx,
                ctx: ctx.clone(),
            },
            rx,
            token_set: server.auth.effective_token().is_some(),
            server,
            data_dir,
            started: native.clone(),
            native,
            look_dark: true,
            tab: Tab::Overview,
            tab_since: Instant::now(),
            minimize_at: start_minimized.then(|| Instant::now() + Duration::from_millis(250)),
            tray,
            toast: None,
            log: VecDeque::new(),
            ask: None,
            online: true,
            settings: Value::Null,
            models: Vec::new(),
            catalogue: Vec::new(),
            engines: Vec::new(),
            outputs: Vec::new(),
            resident: Vec::new(),
            autostart: Value::Null,
            tasks: Vec::new(),
            voices: Vec::new(),
            keys: Keys::default(),
            saved_keys: Keys::default(),
            thumbs: HashMap::new(),
            thumbs_asked: HashSet::new(),
            image_model: String::new(),
            prompt: String::new(),
            negative: String::new(),
            size: "512x512".into(),
            steps: 20,
            guidance: 7.0,
            seed: 42,
            generate: Job::default(),
            edit_mode: "edits".into(),
            edit_file: None,
            edit_mask: None,
            edit_prompt: String::new(),
            edit_strength: 0.75,
            edit: Job::default(),
            up_file: None,
            up_scale: "2".into(),
            upscale: Job::default(),
            cap_mode: "caption".into(),
            cap_file: None,
            cap_prompt: String::new(),
            vision_model: String::new(),
            caption: Job::default(),
            tr_file: None,
            tr_language: "auto".into(),
            audio_model: String::new(),
            transcribe: Job::default(),
            voice_text: String::new(),
            voice_name: "system".into(),
            voice_speed: 1.0,
            voice: Job::default(),
            chat_model: String::new(),
            chat_input: String::new(),
            chat_file: None,
            chat_tokens: 512,
            chat_temperature: 0.7,
            chat_log: Vec::new(),
            chat: Job::default(),
            attach: Job::default(),
            models_view: "installed".into(),
            category: String::new(),
            output_kind: String::new(),
            engine_choice: HashMap::new(),
            add_address: String::new(),
            add_kind: "image".into(),
            hub_query: String::new(),
            hub: Job::default(),
            downloads: BTreeMap::new(),
            engine_jobs: BTreeMap::new(),
            new_task: NewTask::default(),
            create_task: Job::default(),
            running_task: None,
            update: Job::default(),
            install: Job::default(),
            test_llm: Job::default(),
            test_hf: Job::default(),
        };
        theme::install(ctx);
        app.apply_look(ctx);
        app.refresh();
        let today = today();
        if app.native.check_updates && app.native.last_update_check != today && !cfg!(test) {
            app.native.last_update_check = today;
            let _ = app.native.save(&app.data_dir);
            app.check_for_update();
        }
        app
    }

    /// Bring colours, language and text size in line with the settings.
    pub fn apply_look(&mut self, ctx: &egui::Context) {
        let dark = match self.native.theme.as_str() {
            "light" => false,
            "dark" => true,
            _ => ctx.system_theme().unwrap_or(egui::Theme::Dark) == egui::Theme::Dark,
        };
        i18n::select(&self.native.language);
        theme::select(dark, &self.native.accent, self.native.reduce_motion);
        theme::apply(ctx);
        ctx.set_zoom_factor((self.native.text_size as f32 / 100.0).clamp(0.8, 2.0));
        self.look_dark = dark;
    }

    /// Follow the system while the app is open.
    pub fn follow_system_theme(&mut self, ctx: &egui::Context) {
        if self.native.theme != "system" {
            return;
        }
        if let Some(system) = ctx.system_theme() {
            if (system == egui::Theme::Dark) != self.look_dark {
                self.apply_look(ctx);
            }
        }
    }

    pub fn save_native(&mut self) {
        if let Err(error) = self.native.save(&self.data_dir) {
            self.say(trf("The settings were not saved: {}", &[&error]));
        }
    }

    /// Whether saved server settings differ from the running ones.
    pub fn restart_needed(&self) -> bool {
        let part = |s: &NativeSettings| (s.listen_lan, s.port, s.models_dir.clone(), s.job_minutes);
        part(&self.native) != part(&self.started)
            || (self.native.listen_lan && self.token_set && !self.server.open_to_lan)
    }

    /// Short message in the corner, also kept in the log.
    pub fn say(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.note(&text);
        self.toast = Some((text, Instant::now()));
    }

    pub fn note(&mut self, text: &str) {
        let time = chrono::Local::now().format("%H:%M:%S");
        self.log.push_back(format!("{time}  {text}"));
        if self.log.len() > 300 {
            self.log.pop_front();
        }
    }

    pub fn open(&mut self, tab: Tab) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.tab_since = Instant::now();
        match tab {
            Tab::Outputs => self.refresh_outputs(),
            Tab::Tasks => self.refresh_tasks(),
            Tab::Voice if self.voices.is_empty() => self.load_voices(),
            Tab::Overview | Tab::Models => self.refresh(),
            Tab::Settings => self.refresh_settings(),
            _ => {}
        }
    }

    pub fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.rx.try_recv() {
            event(self, ctx);
        }
    }

    // ------------------------------------------------- background work ---

    fn spawn(&self, work: impl Future<Output = ()> + Send + 'static) -> tokio::task::AbortHandle {
        self.rt.spawn(work).abort_handle()
    }

    /// Run `work` for the job that `pick` selects.
    fn start<T: Send + 'static>(
        &mut self,
        pick: fn(&mut App) -> &mut Job<T>,
        work: impl Future<Output = Answer<T>> + Send + 'static,
    ) {
        let remote = self.remote.clone();
        let handle = self.spawn(async move {
            let answer = work.await;
            remote.send(move |app, _| {
                let failed = answer.as_ref().err().map(|p| p.text.clone());
                let job = pick(app);
                job.running = None;
                match answer {
                    Ok(value) => job.result = Some(value),
                    Err(problem) => job.problem = Some(problem),
                }
                if let Some(text) = failed {
                    app.note(tr(&text).to_string().as_str());
                }
                app.refresh_outputs();
            });
        });
        let job = pick(self);
        job.cancel();
        job.problem = None;
        job.running = Some((Instant::now(), handle));
    }

    /// Load `path` and hand the answer to `done`; problems only mark the
    /// server as offline, the next refresh tries again.
    fn load(&self, path: &'static str, done: fn(&mut App, Value)) {
        let (api, remote) = (self.api.clone(), self.remote.clone());
        self.spawn(async move {
            match api.get(path).await {
                Ok(value) => remote.send(move |app, _| {
                    app.online = true;
                    done(app, value);
                }),
                Err(problem) => remote.send(move |app, _| {
                    app.online = problem.status != 0;
                    app.note(&format!("{path}: {}", problem.text));
                }),
            }
        });
    }

    pub fn refresh(&self) {
        self.load("/v1/settings", |app, value| app.settings = value);
        self.load("/v1/models", |app, value| {
            app.set_models(rows(&value, "data"))
        });
        self.load("/v1/catalogue/models", |app, value| {
            app.catalogue = rows(&value, "ready");
        });
        self.load("/v1/runtime-catalog", |app, value| {
            app.engines = rows(&value, "packages");
        });
        self.load("/v1/models/resident", |app, value| {
            app.resident = rows(&value, "resident");
        });
        self.refresh_outputs();
    }

    pub fn refresh_outputs(&self) {
        self.load("/v1/outputs?limit=200", |app, value| {
            app.outputs = rows(&value, "outputs");
            app.load_thumbs();
        });
    }

    pub fn refresh_tasks(&self) {
        self.load("/v1/tasks", |app, value| {
            app.tasks = rows(&value, "tasks");
            app.tasks
                .sort_by_key(|task| task["created"].as_u64().unwrap_or(0));
        });
    }

    fn refresh_settings(&self) {
        self.load("/v1/autostart", |app, value| app.autostart = value);
        self.load("/v1/settings/secrets", |app, value| app.set_keys(&value));
    }

    fn load_voices(&self) {
        self.load("/v1/audio/voices", |app, value| {
            app.voices = rows(&value, "voices")
                .iter()
                .map(|voice| {
                    let part = |key: &str| voice[key].as_str().unwrap_or("").to_string();
                    let label = match part("language").as_str() {
                        "" => part("label"),
                        language => format!("{} ({language})", part("label")),
                    };
                    (part("id"), label)
                })
                .collect();
        });
    }

    fn set_models(&mut self, models: Vec<Value>) {
        self.models = models;
        for (field, kinds) in [
            (0, IMAGE_KINDS),
            (1, VISION_KINDS),
            (2, AUDIO_KINDS),
            (3, CHAT_KINDS),
        ] {
            let ids = self.models_of(kinds);
            let field = match field {
                0 => &mut self.image_model,
                1 => &mut self.vision_model,
                2 => &mut self.audio_model,
                _ => &mut self.chat_model,
            };
            if !ids.iter().any(|(id, _)| id == field) {
                *field = ids.first().map(|(id, _)| id.clone()).unwrap_or_default();
            }
        }
    }

    /// Installed models of these kinds as (id, text for the list).
    pub fn models_of(&self, kinds: &[&str]) -> Vec<(String, String)> {
        self.models
            .iter()
            .filter(|m| m["installed"] == true)
            .filter(|m| kinds.contains(&m["kind"].as_str().unwrap_or("")))
            .map(|m| {
                let id = m["id"].as_str().unwrap_or("").to_string();
                let size = fmt_size(m["size_bytes"].as_u64().unwrap_or(0));
                let label = format!("{id}  ({size})");
                (id, label)
            })
            .collect()
    }

    fn set_keys(&mut self, view: &Value) {
        let text = |value: &Value| value.as_str().unwrap_or("").to_string();
        self.keys = Keys {
            api_token: text(&view["api_token"]),
            hf_token: text(&view["hf_token"]),
            provider: text(&view["llm"]["provider"]),
            base_url: text(&view["llm"]["base_url"]),
            model: text(&view["llm"]["model"]),
            api_key: text(&view["llm"]["api_key"]),
        };
        if self.keys.provider.is_empty() {
            self.keys.provider = "none".into();
        }
        self.saved_keys = self.keys.clone();
        self.token_set = self.server.auth.effective_token().is_some();
    }

    fn load_thumbs(&mut self) {
        let wanted: Vec<(String, String)> = self
            .outputs
            .iter()
            .filter(|o| o["kind"] == "image")
            .filter_map(|o| {
                Some((
                    o["path"].as_str()?.to_string(),
                    o["url"].as_str()?.to_string(),
                ))
            })
            .take(60)
            .collect();
        let live: HashSet<&String> = wanted.iter().map(|(path, _)| path).collect();
        self.thumbs.retain(|path, _| live.contains(path));
        let new: Vec<_> = wanted
            .iter()
            .filter(|(path, _)| !self.thumbs_asked.contains(path))
            .cloned()
            .collect();
        if new.is_empty() {
            return;
        }
        self.thumbs_asked
            .extend(new.iter().map(|(path, _)| path.clone()));
        let (api, remote) = (self.api.clone(), self.remote.clone());
        self.spawn(async move {
            // One after the other: a gallery of large pictures must not fill
            // the memory.
            for (path, url) in new {
                let Ok(bytes) = api.get_bytes(&url).await else {
                    continue;
                };
                let Some(texture) = texture(&remote.ctx, &bytes, Some(160)) else {
                    continue;
                };
                remote.send(move |app, _| {
                    app.thumbs.insert(path, texture);
                });
            }
        });
    }

    // --------------------------------------------------------- pictures ---

    fn picture(
        &mut self,
        pick: fn(&mut App) -> &mut Job<Picture>,
        path: &'static str,
        file: Option<(PathBuf, Option<PathBuf>)>,
        mut body: Value,
    ) {
        let (api, ctx) = (self.api.clone(), self.remote.ctx.clone());
        self.start(pick, async move {
            if let Some((file, mask)) = file {
                body["image"] = json!(read_base64(&file).await?);
                if let Some(mask) = mask {
                    body["mask"] = json!(read_base64(&mask).await?);
                }
            }
            let answer = api.post(path, &body).await?;
            let encoded = answer["data"][0]["b64_json"].as_str().unwrap_or("");
            let png = BASE64.decode(encoded).unwrap_or_default();
            let texture = texture(&ctx, &png, None)
                .ok_or_else(|| Problem::new("The engine returned no picture."))?;
            let mut info = vec![format!("{} × {}", texture.size()[0], texture.size()[1])];
            let seconds = answer["elapsed"].as_f64().unwrap_or(0.0);
            if seconds > 0.0 {
                info.push(fmt_elapsed(seconds));
            }
            match answer["engine"].as_str() {
                Some("real-esrgan") => info.push("Real-ESRGAN".into()),
                Some("ffmpeg-lanczos") => info.push(tr("without AI").into()),
                _ => {}
            }
            if let Some(seed) = answer["seed"].as_i64() {
                info.push(format!("{} {seed}", tr("Seed")));
            }
            Ok(Picture {
                texture,
                png,
                info: info.join("  ·  "),
            })
        });
    }

    pub fn run_generate(&mut self) {
        if self.prompt.trim().is_empty() {
            self.generate.problem = Some(Problem::new("Describe the picture first."));
            return;
        }
        let body = json!({
            "model": self.image_model,
            "prompt": self.prompt.trim(),
            "negative_prompt": self.negative.trim(),
            "size": self.size,
            "steps": self.steps,
            "cfg_scale": self.guidance,
            "seed": self.seed,
        });
        self.picture(
            |app| &mut app.generate,
            "/v1/images/generations",
            None,
            body,
        );
    }

    pub fn run_edit(&mut self) {
        let Some(file) = self.edit_file.clone() else {
            self.edit.problem = Some(Problem::new("Choose a picture first."));
            return;
        };
        let (path, needs_text) = match self.edit_mode.as_str() {
            "inpaint" => ("/v1/images/inpaint", true),
            "outpaint" => ("/v1/images/outpaint", true),
            "restore" => ("/v1/images/restore", false),
            "colorize" => ("/v1/images/colorize", false),
            _ => ("/v1/images/edits", true),
        };
        let mask = self
            .edit_mask
            .clone()
            .filter(|_| self.edit_mode == "inpaint");
        if self.edit_mode == "inpaint" && mask.is_none() {
            self.edit.problem = Some(Problem::new(
                "Choose a mask: a picture of the same size where white marks what to change.",
            ));
            return;
        }
        if needs_text && self.edit_prompt.trim().is_empty() {
            self.edit.problem = Some(Problem::new("Write what should be in the picture."));
            return;
        }
        let body = json!({
            "prompt": self.edit_prompt.trim(),
            "strength": self.edit_strength,
            "size": self.size,
            "steps": self.steps,
            "seed": self.seed,
            "model": self.image_model,
        });
        self.picture(|app| &mut app.edit, path, Some((file, mask)), body);
    }

    pub fn run_upscale(&mut self) {
        let Some(file) = self.up_file.clone() else {
            self.upscale.problem = Some(Problem::new("Choose a picture first."));
            return;
        };
        let body = json!({"scale": self.up_scale.parse::<u32>().unwrap_or(2)});
        self.picture(
            |app| &mut app.upscale,
            "/v1/images/upscale",
            Some((file, None)),
            body,
        );
    }

    // ----------------------------------------------------- text and sound ---

    pub fn run_caption(&mut self) {
        let Some(file) = self.cap_file.clone() else {
            self.caption.problem = Some(Problem::new("Choose a picture first."));
            return;
        };
        let path = if self.cap_mode == "ocr" {
            "/v1/images/ocr"
        } else {
            "/v1/images/caption"
        };
        let api = self.api.clone();
        let mut body = json!({"prompt": self.cap_prompt.trim(), "model": self.vision_model});
        self.start(|app| &mut app.caption, async move {
            body["image"] = json!(read_base64(&file).await?);
            text_of(&api.post(path, &body).await?["text"])
        });
    }

    pub fn run_transcribe(&mut self) {
        let Some(file) = self.tr_file.clone() else {
            self.transcribe.problem = Some(Problem::new("Choose a recording first."));
            return;
        };
        let api = self.api.clone();
        let (model, language) = (self.audio_model.clone(), self.tr_language.clone());
        self.start(|app| &mut app.transcribe, async move {
            text_of(&api.transcribe(&file, &model, &language).await?["text"])
        });
    }

    pub fn run_voice(&mut self) {
        let text = self.voice_text.trim().to_string();
        if text.is_empty() {
            self.voice.problem = Some(Problem::new("Write the text to read."));
            return;
        }
        let api = self.api.clone();
        let body = json!({"input": text, "voice": self.voice_name, "speed": self.voice_speed});
        let folder = self.data_dir.join("outputs").join("audio");
        self.start(|app| &mut app.voice, async move {
            let bytes = api.post_for_bytes("/v1/audio/speech", &body).await?;
            let name = chrono::Local::now().format("voice-%Y%m%d-%H%M%S.wav");
            let file = folder.join(name.to_string());
            std::fs::create_dir_all(&folder)
                .and_then(|()| std::fs::write(&file, bytes))
                .map_err(|e| Problem::new(format!("{}: {e}", file.display())))?;
            Ok(file)
        });
    }

    pub fn attach_document(&mut self, file: PathBuf) {
        let api = self.api.clone();
        let remote = self.remote.clone();
        self.start(|app| &mut app.attach, async move {
            let answer = api.extract(&file).await?;
            let text = text_of(&answer["text"])?;
            let name = file_name(&file);
            remote.send(move |app, _| app.chat_file = Some((name, text)));
            Ok(())
        });
    }

    pub fn run_chat(&mut self) {
        let mut text = self.chat_input.trim().to_string();
        if self.chat.busy() || text.is_empty() {
            return;
        }
        if let Some((name, content)) = self.chat_file.take() {
            text = format!("{text}\n\n[{name}]\n{content}");
        }
        self.chat_input.clear();
        self.chat_log.push((true, text));
        self.ask_chat();
    }

    /// Send the conversation; also used to try again after a problem.
    pub fn ask_chat(&mut self) {
        let messages: Vec<Value> = self
            .chat_log
            .iter()
            .map(|(user, text)| {
                json!({"role": if *user { "user" } else { "assistant" }, "content": text})
            })
            .collect();
        let body = json!({
            "model": self.chat_model,
            "messages": messages,
            "max_tokens": self.chat_tokens,
            "temperature": self.chat_temperature,
            "stream": false,
        });
        let (api, remote) = (self.api.clone(), self.remote.clone());
        self.start(|app| &mut app.chat, async move {
            let answer = api.post("/v1/chat/completions", &body).await?;
            let text = text_of(&answer["choices"][0]["message"]["content"])?;
            remote.send(move |app, _| app.chat_log.push((false, text)));
            Ok(())
        });
    }

    // ---------------------------------------------- models and engines ---

    /// Download a model; `key` identifies its row on the page.
    pub fn download(&mut self, key: String, label: String, body: Value) {
        self.downloads.insert(
            key.clone(),
            Download {
                label,
                id: String::new(),
                percent: 0,
                problem: None,
            },
        );
        let (api, remote) = (self.api.clone(), self.remote.clone());
        self.spawn(async move {
            let result = follow_download(&api, &remote, &key, &body).await;
            remote.send(move |app, _| {
                let Some(download) = app.downloads.get_mut(&key) else {
                    return;
                };
                match result {
                    Ok(true) => {
                        let text = trf("{} is installed", &[&download.label]);
                        app.downloads.remove(&key);
                        app.say(text);
                    }
                    Ok(false) => {
                        app.downloads.remove(&key);
                    }
                    Err(problem) => download.problem = Some(problem),
                }
                app.refresh();
            });
        });
    }

    /// Download a model of the catalogue.
    pub fn download_ready(&mut self, id: &str, name: &str) {
        self.download(id.into(), name.into(), json!({"ready_id": id}));
    }

    /// Download from an address or a Hugging Face `owner/name`.
    pub fn download_own(&mut self, address: String) {
        let address = address.trim().trim_end_matches('/').to_string();
        let name = address.rsplit('/').next().unwrap_or("").to_string();
        let body = if address.starts_with("https://") {
            json!({"name": name, "kind": self.add_kind, "url": address})
        } else {
            json!({"repo_id": address, "kind": self.add_kind})
        };
        self.download(address, name, body);
    }

    pub fn cancel_download(&mut self, key: &str) {
        let Some(download) = self.downloads.get(key) else {
            return;
        };
        if download.problem.is_some() || download.id.is_empty() {
            self.downloads.remove(key);
            return;
        }
        let (api, body) = (self.api.clone(), json!({"id": download.id}));
        self.spawn(async move {
            let _ = api.post("/v1/models/cancel", &body).await;
        });
    }

    /// Post something small, tell the outcome and load the lists again.
    fn quick(
        &self,
        work: impl Future<Output = Answer<Value>> + Send + 'static,
        done: String,
        after: fn(&App),
    ) {
        let remote = self.remote.clone();
        self.spawn(async move {
            let answer = work.await;
            remote.send(move |app, _| {
                match answer {
                    Ok(_) if done.is_empty() => {}
                    Ok(_) => app.say(done),
                    Err(problem) => app.say(tr(&problem.text).to_string()),
                }
                after(app);
            });
        });
    }

    pub fn remove_model(&self, id: String) {
        let (api, done) = (self.api.clone(), trf("{} was removed", &[&id]));
        self.quick(
            async move { api.post("/v1/models/uninstall", &json!({"id": id})).await },
            done,
            App::refresh,
        );
    }

    pub fn install_engine(&mut self, id: &str, variant: String) {
        let (api, remote, id) = (self.api.clone(), self.remote.clone(), id.to_string());
        let name = id.clone();
        let handle = self.spawn(async move {
            let path = format!("/v1/runtime-catalog/{id}/install");
            let body = json!({"variant_id": variant, "confirm": true});
            let answer = api.post(&path, &body).await;
            remote.send(move |app, _| {
                let job = app.engine_jobs.entry(id.clone()).or_default();
                job.running = None;
                match answer {
                    Ok(_) => {
                        job.result = Some(());
                        app.say(trf("{} is installed", &[engine_name(&id)]));
                    }
                    Err(problem) => job.problem = Some(problem),
                }
                app.refresh();
            });
        });
        let job = self.engine_jobs.entry(name).or_default();
        job.problem = None;
        job.running = Some((Instant::now(), handle));
    }

    pub fn remove_engine(&self, id: String) {
        let api = self.api.clone();
        let done = trf("{} was removed", &[engine_name(&id)]);
        self.quick(
            async move { api.delete(&format!("/v1/runtime-packages/{id}")).await },
            done,
            App::refresh,
        );
    }

    /// Whether an engine can be used, from the list or already on this PC.
    pub fn has_engine(&self, id: &str) -> bool {
        let key = match id {
            "sd-cpp" => "sd",
            "llama-cpp" => "les",
            "whisper-cpp" => "whisper",
            _ => return true,
        };
        // Unknown until the first answer: do not flash a warning.
        self.settings["engines"][key]["available"] != false
    }

    pub fn search_hub(&mut self) {
        let query = self.hub_query.trim().to_string();
        if query.is_empty() {
            return;
        }
        let api = self.api.clone();
        self.start(|app| &mut app.hub, async move {
            let path = format!("/v1/models/find?q={}&limit=12", percent_encode(&query));
            Ok(rows(&api.get(&path).await?, "models"))
        });
    }

    // --------------------------------------------- outputs and tasks ---

    pub fn open_output(&self, path: String) {
        let api = self.api.clone();
        self.quick(
            async move {
                api.post("/v1/outputs/open-file", &json!({"path": path}))
                    .await
            },
            String::new(),
            |_| {},
        );
    }

    pub fn delete_output(&self, path: String) {
        let api = self.api.clone();
        let encoded: Vec<String> = path.split('/').map(percent_encode).collect();
        self.quick(
            async move {
                api.delete(&format!("/v1/outputs/{}", encoded.join("/")))
                    .await
            },
            tr("Deleted").to_string(),
            App::refresh_outputs,
        );
    }

    pub fn add_task(&mut self) {
        let form = self.new_task.clone();
        let folder = PathBuf::from(form.folder.trim());
        if !folder.is_dir() {
            self.create_task.problem = Some(Problem::new("Choose the folder with recordings."));
            return;
        }
        let mut steps = vec![
            json!({"type": "check_folder", "folder": folder,
                "extensions": AUDIO_FILES.iter().map(|e| format!(".{e}")).collect::<Vec<_>>()}),
            json!({"type": "transcribe", "language": form.language}),
        ];
        if form.clean_up {
            steps.push(json!({"type": "llm_process", "prompt": form.instruction.trim()}));
        }
        steps.push(json!({"type": "save_output", "folder": form.save_to.trim()}));
        if form.delete_source {
            steps.push(json!({"type": "delete_source"}));
        }
        let schedule = match form.schedule.as_str() {
            "interval" => json!({"type": "interval", "minutes": form.every}),
            "daily" => json!({"type": "daily", "hour": form.hour, "minute": form.minute}),
            other => json!({"type": other}),
        };
        let name = match form.name.trim() {
            "" => file_name(&folder),
            name => name.to_string(),
        };
        let api = self.api.clone();
        let remote = self.remote.clone();
        let body = json!({"name": name, "enabled": true, "schedule": schedule, "steps": steps});
        self.start(|app| &mut app.create_task, async move {
            api.post("/v1/tasks", &body).await?;
            remote.send(|app, _| {
                app.new_task = NewTask::default();
                app.say(tr("The task is saved").to_string());
                app.refresh_tasks();
            });
            Ok(())
        });
    }

    pub fn run_task(&mut self, id: String) {
        self.running_task = Some(id.clone());
        let (api, remote) = (self.api.clone(), self.remote.clone());
        self.spawn(async move {
            let answer = api.post(&format!("/v1/tasks/{id}/run"), &json!({})).await;
            remote.send(move |app, _| {
                app.running_task = None;
                let text = match answer {
                    Ok(value) if value["ok"] == true => tr("The task is done").to_string(),
                    Ok(value) => task_problem(&value)
                        .unwrap_or_else(|| tr("The task did not finish").to_string()),
                    Err(problem) => tr(&problem.text).to_string(),
                };
                app.say(text);
                app.refresh_tasks();
                app.refresh_outputs();
            });
        });
    }

    pub fn set_task_enabled(&self, id: String, enabled: bool) {
        let api = self.api.clone();
        self.quick(
            async move {
                api.put(&format!("/v1/tasks/{id}"), &json!({"enabled": enabled}))
                    .await
            },
            String::new(),
            App::refresh_tasks,
        );
    }

    pub fn delete_task(&self, id: String) {
        let api = self.api.clone();
        self.quick(
            async move { api.delete(&format!("/v1/tasks/{id}")).await },
            tr("Deleted").to_string(),
            App::refresh_tasks,
        );
    }

    // --------------------------------------------------------- settings ---

    pub fn save_keys(&mut self) {
        let keys = &self.keys;
        // Values shown as dots (****1234) are left as they are by the server.
        let body = json!({
            "api_token": keys.api_token,
            "hf_token": keys.hf_token,
            "llm": {
                "provider": keys.provider,
                "base_url": keys.base_url,
                "model": keys.model,
                "api_key": keys.api_key,
            }
        });
        let (api, remote) = (self.api.clone(), self.remote.clone());
        self.spawn(async move {
            let answer = api.put("/v1/settings/secrets", &body).await;
            remote.send(move |app, _| match answer {
                Ok(view) => {
                    app.set_keys(&view);
                    app.say(tr("Saved").to_string());
                }
                Err(problem) => app.say(tr(&problem.text).to_string()),
            });
        });
    }

    pub fn set_autostart(&self, enabled: bool) {
        let (api, remote) = (self.api.clone(), self.remote.clone());
        self.spawn(async move {
            let answer = api
                .post("/v1/autostart", &json!({"enabled": enabled}))
                .await;
            remote.send(move |app, _| match answer {
                Ok(value) => app.autostart = value,
                Err(problem) => app.say(tr(&problem.text).to_string()),
            });
        });
    }

    fn test(&mut self, pick: fn(&mut App) -> &mut Job<String>, path: &'static str) {
        let api = self.api.clone();
        self.start(pick, async move {
            let answer = api.post(path, &json!({})).await?;
            if answer["ok"] == true {
                let who = answer["user"].as_str().or(answer["model"].as_str());
                Ok(who.unwrap_or("").to_string())
            } else {
                Err(Problem::new(answer["error"].as_str().unwrap_or("")))
            }
        });
    }

    pub fn test_text_model(&mut self) {
        self.test(|app| &mut app.test_llm, "/v1/settings/secrets/test/llm");
    }

    pub fn test_hugging_face(&mut self) {
        self.test(|app| &mut app.test_hf, "/v1/settings/secrets/test/hf");
    }

    pub fn check_for_update(&mut self) {
        let api = self.api.clone();
        self.start(|app| &mut app.update, async move {
            let answer = api.get("/v1/update/check").await?;
            match answer["error"].as_str() {
                Some(error) => Err(Problem::new(error)),
                None => Ok(answer),
            }
        });
    }

    pub fn install_update(&mut self) {
        let api = self.api.clone();
        let remote = self.remote.clone();
        self.start(|app| &mut app.install, async move {
            let answer = api.post("/v1/update/apply", &json!({})).await?;
            if answer["closing"] == true {
                // The installer replaces the files, so nothing may run.
                tokio::time::sleep(Duration::from_millis(1200)).await;
                remote.send(|app, ctx| app.quit(ctx));
            }
            Ok(answer)
        });
    }

    /// Back to the look of a new installation.
    pub fn reset_look(&mut self) {
        let fresh = NativeSettings::default();
        self.native.theme = fresh.theme;
        self.native.accent = fresh.accent;
        self.native.language = fresh.language;
        self.native.text_size = fresh.text_size;
        self.native.reduce_motion = fresh.reduce_motion;
        self.save_native();
        let ctx = self.remote.ctx.clone();
        self.apply_look(&ctx);
    }

    /// Close completely, not to the tray.
    pub fn quit(&self, ctx: &egui::Context) {
        crate::desktop::begin_quit();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Close completely and open again.
    pub fn restart(&self, ctx: &egui::Context) {
        crate::desktop::request_restart();
        self.quit(ctx);
    }

    pub fn handle_dropped(&mut self, path: PathBuf) {
        let ext = extension(&path);
        match self.tab {
            Tab::Chat => self.attach_document(path),
            _ if AUDIO_FILES.contains(&ext.as_str()) => {
                self.tr_file = Some(path);
                self.open(Tab::Transcribe);
            }
            _ if IMAGE_FILES.contains(&ext.as_str()) => match self.tab {
                Tab::Caption => self.cap_file = Some(path),
                Tab::Edit => self.edit_file = Some(path),
                _ => {
                    self.up_file = Some(path);
                    self.open(Tab::Upscale);
                }
            },
            _ => self.say(tr("This type of file is not supported here.").to_string()),
        }
    }

    pub fn save_file(&mut self, bytes: &[u8], name: &str, kind: &str) {
        let extension = name.rsplit('.').next().unwrap_or("png").to_string();
        let chosen = native_dialog::FileDialogBuilder::default()
            .add_filter(tr(kind), [extension])
            .set_filename(name)
            .save_single_file()
            .show();
        match chosen {
            Ok(Some(path)) => match std::fs::write(&path, bytes) {
                Ok(()) => self.say(trf("Saved as {}", &[&path.display().to_string()])),
                Err(e) => self.say(trf("The file was not saved: {}", &[&e.to_string()])),
            },
            Ok(None) => {}
            Err(e) => self.say(trf("The file was not saved: {}", &[&e.to_string()])),
        }
    }
}

pub const IMAGE_KINDS: &[&str] = &["image"];
pub const VISION_KINDS: &[&str] = &["les", "vlm", "ocr"];
pub const AUDIO_KINDS: &[&str] = &["audio"];
pub const CHAT_KINDS: &[&str] = &["les", "vlm", "ocr", "chat", "llm"];
pub const AUDIO_FILES: &[&str] = &[
    "wav", "mp3", "m4a", "flac", "ogg", "opus", "aac", "mp4", "webm", "mkv", "mov",
];
pub const IMAGE_FILES: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp"];

/// Register the download, then report progress until it ends. `Ok(false)`
/// means it was cancelled.
async fn follow_download(
    api: &Api,
    remote: &Remote,
    key: &str,
    body: &Value,
) -> Result<bool, Problem> {
    let added = api.post("/v1/models/add", body).await?;
    let id = added["id"].as_str().unwrap_or("").to_string();
    if !matches!(added["state"].as_str(), Some("queued" | "downloading")) {
        api.post("/v1/models/install", &json!({"id": id})).await?;
    }
    loop {
        let state = api
            .get(&format!("/v1/models/progress/{}", percent_encode(&id)))
            .await?;
        match state["state"].as_str().unwrap_or("") {
            "done" => return Ok(true),
            "cancelled" => return Ok(false),
            "error" => {
                return Err(Problem::new(
                    state["error"].as_str().unwrap_or("The download failed."),
                ))
            }
            _ => {}
        }
        let (key, id, percent) = (
            key.to_string(),
            id.clone(),
            state["percent"].as_u64().unwrap_or(0),
        );
        remote.send(move |app, _| {
            if let Some(download) = app.downloads.get_mut(&key) {
                download.id = id;
                download.percent = percent;
            }
        });
        tokio::time::sleep(Duration::from_millis(700)).await;
    }
}

fn rows(value: &Value, key: &str) -> Vec<Value> {
    value[key].as_array().cloned().unwrap_or_default()
}

fn text_of(value: &Value) -> Answer<String> {
    match value.as_str().map(str::trim) {
        Some(text) if !text.is_empty() => Ok(text.to_string()),
        _ => Err(Problem::new("The model returned no text.")),
    }
}

async fn read_base64(file: &Path) -> Answer<String> {
    let bytes = tokio::fs::read(file)
        .await
        .map_err(|e| Problem::new(format!("{}: {e}", file.display())))?;
    Ok(BASE64.encode(bytes))
}

/// First error of a finished task.
pub fn task_problem(result: &Value) -> Option<String> {
    let steps = result["steps"].as_array()?;
    let error = steps.iter().find_map(|step| step["error"].as_str())?;
    Some(tr(error).to_string())
}

pub fn engine_name(id: &str) -> &'static str {
    match id {
        "sd-cpp" => "stable-diffusion.cpp",
        "llama-cpp" => "llama.cpp",
        "whisper-cpp" => "whisper.cpp",
        _ => "FFmpeg",
    }
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// "340 MB", "2.1 GB".
pub fn fmt_size(bytes: u64) -> String {
    let bytes = bytes as f64;
    if bytes >= 1e9 {
        format!("{:.1} GB", bytes / 1e9)
    } else if bytes >= 1e6 {
        format!("{:.0} MB", bytes / 1e6)
    } else {
        format!("{:.0} KB", (bytes / 1e3).ceil())
    }
}

/// "37.2 s" under a minute, "1 min 24 s" above.
pub fn fmt_elapsed(seconds: f64) -> String {
    if seconds < 60.0 {
        format!("{seconds:.1} s")
    } else {
        let whole = seconds.round() as u64;
        format!("{} min {:02} s", whole / 60, whole % 60)
    }
}

/// Days since 1970.
fn today() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400)
}

/// Decode a picture for painting, made smaller than `limit` when given.
fn texture(ctx: &egui::Context, bytes: &[u8], limit: Option<u32>) -> Option<TextureHandle> {
    let picture = image::load_from_memory(bytes).ok()?;
    // Graphics cards refuse larger textures; the saved file keeps its size.
    let limit = limit.unwrap_or(2048);
    let picture = if picture.width().max(picture.height()) > limit {
        picture.thumbnail(limit, limit)
    } else {
        picture
    };
    let rgba = picture.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
    Some(ctx.load_texture("picture", pixels, egui::TextureOptions::LINEAR))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_readable() {
        assert_eq!(fmt_size(2_100_000_000), "2.1 GB");
        assert_eq!(fmt_size(340_000_000), "340 MB");
        assert_eq!(fmt_elapsed(37.24), "37.2 s");
        assert_eq!(fmt_elapsed(84.0), "1 min 24 s");
    }

    #[test]
    fn names_are_safe_in_addresses() {
        assert_eq!(percent_encode("a b/č"), "a%20b%2F%C4%8D");
    }
}
