//! State of the window and everything it asks the built-in server to do.
//!
//! One process: `lw-server` runs in background threads on this PC only and
//! this window is its first client. The pages are in `screens/`.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use egui::TextureHandle;
use serde_json::{json, Value};

use crate::api::{Answer, Api, Problem};
use crate::i18n::{self, tr, tr_filled, trf};
use crate::native_settings::{Making, NativeSettings};
use crate::record::{self, Source};
use crate::theme::{self, Icon};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Overview,
    Generate,
    Edit,
    Upscale,
    Caption,
    Model3d,
    Transcribe,
    Voice,
    Convert,
    Outputs,
    Models,
    Tasks,
    Settings,
}

impl Tab {
    /// Side bar order; an empty group name continues the group above.
    pub const ALL: [(&'static str, Tab); 13] = [
        ("", Tab::Overview),
        ("Pictures", Tab::Generate),
        ("", Tab::Edit),
        ("", Tab::Upscale),
        ("", Tab::Caption),
        ("", Tab::Model3d),
        ("Sound and text", Tab::Transcribe),
        ("", Tab::Voice),
        ("", Tab::Convert),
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
            Tab::Convert => "Convert",
            Tab::Model3d => "3D model",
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
            Tab::Convert => "Another file format, a part of a recording, facts about a file",
            Tab::Voice => "Have a text read aloud and saved as sound",
            Tab::Model3d => "Make an object from a description and open it in Blender",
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
            Tab::Convert => Icon::Video,
            Tab::Model3d => Icon::Shape,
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
    /// The others, when more than one was asked for.
    pub more: Vec<TextureHandle>,
}

/// A transcription that runs: how far it is and what is written.
#[derive(Default)]
pub struct Live {
    /// Which recording, when there are more.
    pub name: String,
    pub percent: u64,
    pub text: String,
}

/// A recording that runs.
pub struct Recording {
    pub sources: Vec<Arc<record::Shared>>,
    pub since: Instant,
    /// Stopped after this time; the rest is still being written down.
    pub ended: Option<Duration>,
    pub live: bool,
    pub text: String,
}

/// A finished 3D model.
pub struct Object {
    pub picture: Picture,
    /// Its .glb file in the outputs.
    pub path: String,
    pub program: String,
    /// Made in Blender, so there is a Blender file too.
    pub blend: bool,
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
        // A hidden window cannot repaint and would try without a pause; its
        // timer looks for events every second.
        if !crate::desktop::hidden() {
            self.ctx.request_repaint();
        }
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
    /// A new seed for each picture.
    pub seed_new: bool,
    /// How many pictures at once.
    pub count: u32,
    pub generate: Job<Picture>,

    pub edit_mode: String,
    pub edit_file: Option<PathBuf>,
    pub edit_mask: Option<PathBuf>,
    pub edit_prompt: String,
    pub edit_strength: f32,
    pub edit_colour: [u8; 3],
    /// How much is added on each side, in percent of the picture.
    pub edit_margin: u32,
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
    pub tr_format: String,
    pub tr_live: Option<Live>,
    pub rec_microphone: bool,
    pub rec_computer: bool,
    pub rec_live: bool,
    pub recording: Option<Recording>,
    pub rec_problem: Option<Problem>,

    pub conv_mode: String,
    pub conv_file: Option<PathBuf>,
    pub conv_format: String,
    pub conv_from: f64,
    pub conv_to: f64,
    /// Text for the user and the file in the outputs, if there is one.
    pub convert: Job<(String, String)>,

    pub voice_text: String,
    pub voice_name: String,
    pub voice_speed: f32,
    pub voice: Job<PathBuf>,

    pub obj_prompt: String,
    /// "blender" or "sculta".
    pub obj_engine: String,
    /// Longest side in millimetres; 0 leaves it to the model.
    pub obj_size: u32,
    pub object: Job<Object>,
    /// What 3D needs and what it does right now.
    pub state3d: Value,
    asked_3d: Instant,
    /// Other programs with text models that run on this PC.
    pub connections: Value,
    pub connecting: Job<()>,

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
    /// When the state of engines and models was last asked for.
    checked: Instant,

    pub new_task: NewTask,
    pub create_task: Job<()>,
    pub running_task: Option<String>,

    pub update: Job<Value>,
    pub install: Job<Value>,
    pub test_llm: Job<String>,
    pub test_hf: Job<String>,
    pub temp: TempFiles,
}

/// Settings > Remove temporary files: the size found, what was freed, and
/// the answer of the thread that measures or removes.
#[derive(Default)]
pub struct TempFiles {
    pub size: Option<lw_server::tempclean::Report>,
    pub freed: Option<lw_server::tempclean::Report>,
    pub waiting: Option<std::sync::mpsc::Receiver<(bool, lw_server::tempclean::Report)>>,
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
            seed_new: true,
            count: 1,
            generate: Job::default(),
            edit_mode: "edits".into(),
            edit_file: None,
            edit_mask: None,
            edit_prompt: String::new(),
            edit_strength: 0.75,
            edit_colour: [0, 102, 255],
            edit_margin: 25,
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
            tr_format: "both".into(),
            tr_live: None,
            rec_microphone: true,
            rec_computer: false,
            rec_live: true,
            recording: None,
            rec_problem: None,
            conv_mode: "audio".into(),
            conv_file: None,
            conv_format: "mp3-128".into(),
            conv_from: 0.0,
            conv_to: 60.0,
            convert: Job::default(),
            voice_text: String::new(),
            voice_name: "system".into(),
            voice_speed: 1.0,
            voice: Job::default(),
            obj_prompt: String::new(),
            obj_engine: "blender".into(),
            obj_size: 0,
            object: Job::default(),
            state3d: Value::Null,
            asked_3d: Instant::now(),
            connections: Value::Null,
            connecting: Job::default(),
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
            checked: Instant::now(),
            test_llm: Job::default(),
            test_hf: Job::default(),
            temp: TempFiles::default(),
        };
        if let Some(making) = app.native.making.clone() {
            app.image_model = making.model;
            app.size = making.size;
            app.steps = making.steps.clamp(1, 50);
            app.guidance = making.guidance.clamp(1.0, 20.0);
            app.seed_new = making.seed_new;
            app.count = making.count.clamp(1, 4);
        }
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
            // A voice model may have been downloaded or deleted since.
            Tab::Voice => self.load_voices(),
            Tab::Overview | Tab::Models => self.refresh(),
            Tab::Settings => {
                self.server.refresh_addresses();
                self.refresh_settings();
                self.find_programs();
            }
            Tab::Model3d => {
                self.refresh();
                self.refresh_settings();
                self.find_programs();
                self.refresh_3d();
            }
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
                let missing_engine = match &answer {
                    Err(p) => p
                        .missing
                        .clone()
                        .filter(|(k, _)| k == "engine")
                        .map(|(_, id)| id),
                    _ => None,
                };
                let job = pick(app);
                job.running = None;
                match answer {
                    Ok(value) => job.result = Some(value),
                    Err(problem) => job.problem = Some(problem),
                }
                if !app.transcribe.busy() {
                    app.tr_live = None;
                }
                if let Some(id) = missing_engine {
                    if !app.has_engine(&id) && !app.engine_jobs.get(&id).is_some_and(Job::busy) {
                        app.say(trf("Installing engine {}…", &[engine_name(&id)]));
                        app.install_engine(&id, String::new());
                    }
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
            let ready = rows(&value, "ready");
            let data = rows(&value, "data");
            let mut list = Vec::new();
            let mut seen = std::collections::HashSet::new();
            // Prefer ready entries (known-good download wiring).
            for m in &ready {
                if let Some(id) = m["id"].as_str() {
                    if seen.insert(id.to_string()) {
                        list.push(m.clone());
                    }
                }
            }
            // Add catalogue entries that are directly downloadable as a single file.
            for m in &data {
                let id = m["id"].as_str().unwrap_or("");
                if id.is_empty() || !seen.insert(id.to_string()) {
                    continue;
                }
                let url = m["download_url"].as_str().unwrap_or("");
                let direct = [
                    ".gguf",
                    ".bin",
                    ".onnx",
                    ".zip",
                    ".tar",
                    ".pth",
                    ".safetensors",
                    ".msix",
                    ".exe",
                ]
                .iter()
                .any(|ext| url.to_ascii_lowercase().ends_with(ext));
                if m["installable"] == true && direct {
                    list.push(m.clone());
                }
            }
            if list.is_empty() {
                list = ready;
            }
            app.catalogue = list;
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
        for (field, kinds) in [(0, IMAGE_KINDS), (1, VISION_KINDS), (2, AUDIO_KINDS)] {
            let ids = self.models_of(kinds);
            let field = match field {
                0 => &mut self.image_model,
                1 => &mut self.vision_model,
                _ => &mut self.audio_model,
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
            .filter_map(|o| {
                let url = o["url"].as_str()?;
                let picture = match o["kind"].as_str()? {
                    "image" => url.to_string(),
                    "model" => format!("{}.png", url.strip_suffix(".glb")?),
                    _ => return None,
                };
                Some((o["path"].as_str()?.to_string(), picture))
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
            let others = answer["data"].as_array().into_iter().flatten().skip(1);
            let more = others
                .filter_map(|one| BASE64.decode(one["b64_json"].as_str()?).ok())
                .filter_map(|png| self::texture(&ctx, &png, None))
                .collect();
            Ok(Picture {
                texture,
                png,
                info: info.join("  ·  "),
                more,
            })
        });
    }

    fn wanted_seed(&self) -> Option<i64> {
        (!self.seed_new).then_some(self.seed)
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
            "seed": self.wanted_seed(),
            "n": self.count,
        });
        let making = Making {
            model: self.image_model.clone(),
            size: self.size.clone(),
            steps: self.steps,
            guidance: self.guidance,
            seed_new: self.seed_new,
            count: self.count,
        };
        if self.native.making.as_ref() != Some(&making) {
            self.native.making = Some(making);
            self.save_native();
        }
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
            "remove" | "color" => ("/v1/images/inpaint", false),
            "outpaint" => ("/v1/images/outpaint", true),
            "restore" => ("/v1/images/restore", false),
            "colorize" => ("/v1/images/colorize", false),
            _ => ("/v1/images/edits", true),
        };
        let [r, g, b] = self.edit_colour;
        let needs_mask = path == "/v1/images/inpaint";
        let mask = self.edit_mask.clone().filter(|_| needs_mask);
        if needs_mask && mask.is_none() {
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
            "seed": self.wanted_seed(),
            "model": self.image_model,
            "mode": match self.edit_mode.as_str() {
                "remove" => "remove",
                "color" => "color",
                _ => "add",
            },
            "color": format!("#{r:02X}{g:02X}{b:02X}"),
            "margin": if self.edit_mode == "outpaint" {
                f64::from(self.edit_margin) / 100.0
            } else {
                0.0
            },
        });
        self.picture(|app| &mut app.edit, path, Some((file, mask)), body);
    }

    pub fn run_upscale(&mut self) {
        let Some(file) = self.up_file.clone() else {
            self.upscale.problem = Some(Problem::new("Choose a picture first."));
            return;
        };
        let files = crate::screens::collect_input_files(&file, IMAGE_FILES);
        if files.is_empty() {
            self.upscale.problem = Some(Problem::new(
                "No supported image files found in that folder.",
            ));
            return;
        }
        let (api, ctx) = (self.api.clone(), self.remote.ctx.clone());
        let scale = self.up_scale.parse::<u32>().unwrap_or(2);
        self.start(|app| &mut app.upscale, async move {
            let mut last: Option<Picture> = None;
            let mut failed = Vec::new();
            let total = files.len();
            for (i, f) in files.iter().enumerate() {
                let mut body = json!({"scale": scale});
                let answer = match read_base64(f).await {
                    Ok(image) => {
                        body["image"] = json!(image);
                        api.post("/v1/images/upscale", &body).await
                    }
                    Err(problem) => Err(problem),
                };
                let answer = match answer {
                    Ok(answer) => answer,
                    Err(problem) if total == 1 || problem.missing.is_some() => return Err(problem),
                    // One damaged picture must not cost the others.
                    Err(problem) => {
                        failed.push(format!("{}: {}", file_name(f), problem.text));
                        continue;
                    }
                };
                let encoded = answer["data"][0]["b64_json"].as_str().unwrap_or("");
                let png = BASE64.decode(encoded).unwrap_or_default();
                let texture = texture(&ctx, &png, None)
                    .ok_or_else(|| Problem::new("The engine returned no picture."))?;
                let mut info = vec![format!("{} x {}", texture.size()[0], texture.size()[1])];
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
                let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("image");
                if total > 1 {
                    info.push(format!("{}/{}  {}", i + 1, total, name));
                }
                last = Some(Picture {
                    texture,
                    png,
                    info: info.join("  ·  "),
                    more: Vec::new(),
                });
            }
            if let (Some(last), false) = (&mut last, failed.is_empty()) {
                last.info.push_str(&format!("\n{}", failed.join("\n")));
            }
            last.ok_or_else(|| Problem::new("No images were processed."))
        });
    }

    // ----------------------------------------------------- text and sound ---

    pub fn run_caption(&mut self) {
        let Some(file) = self.cap_file.clone() else {
            self.caption.problem = Some(Problem::new("Choose a picture first."));
            return;
        };
        let files = crate::screens::collect_input_files(&file, IMAGE_FILES);
        if files.is_empty() {
            self.caption.problem = Some(Problem::new(
                "No supported image files found in that folder.",
            ));
            return;
        }
        let path = if self.cap_mode == "ocr" {
            "/v1/images/ocr"
        } else {
            "/v1/images/caption"
        };
        let api = self.api.clone();
        let prompt = self.cap_prompt.trim().to_string();
        let model = self.vision_model.clone();
        self.start(|app| &mut app.caption, async move {
            if files.len() == 1 {
                let mut body = json!({"prompt": prompt, "model": model});
                body["image"] = json!(read_base64(&files[0]).await?);
                return text_of(&api.post(path, &body).await?["text"]);
            }
            let mut out = String::new();
            for (i, f) in files.iter().enumerate() {
                let mut body = json!({"prompt": prompt, "model": model});
                let answer = match read_base64(f).await {
                    Ok(image) => {
                        body["image"] = json!(image);
                        api.post(path, &body).await
                    }
                    Err(problem) => Err(problem),
                };
                let text = match answer {
                    Ok(answer) => text_of(&answer["text"]).unwrap_or_default(),
                    Err(problem) if problem.missing.is_some() => return Err(problem),
                    // One damaged picture must not cost the others.
                    Err(problem) => problem.text,
                };
                let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("image");
                if i > 0 {
                    out.push_str("\n\n");
                }
                out.push_str(&format!("## {name}\n\n{}", text.trim()));
            }
            Ok(out)
        });
    }

    pub fn run_transcribe(&mut self) {
        let Some(file) = self.tr_file.clone() else {
            self.transcribe.problem = Some(Problem::new("Choose a recording first."));
            return;
        };
        let files = crate::screens::collect_input_files(&file, AUDIO_FILES);
        if files.is_empty() {
            self.transcribe.problem = Some(Problem::new(
                "No supported audio/video files found in that folder.",
            ));
            return;
        }
        let api = self.api.clone();
        let (model, language) = (self.audio_model.clone(), self.tr_language.clone());
        let (format, remote) = (self.tr_format.clone(), self.remote.clone());
        self.tr_live = Some(Live::default());
        let many = files.len() > 1;
        let total = files.len();
        let listen = move |at: usize, name: &str, job: &Value| {
            let live = Live {
                name: if many {
                    format!("{}/{total}  {name}", at + 1)
                } else {
                    String::new()
                },
                percent: job["percent"].as_u64().unwrap_or(0),
                text: job["text"].as_str().unwrap_or("").to_string(),
            };
            remote.send(move |app, _| {
                // The last news may come after the end.
                if app.transcribe.busy() {
                    app.tr_live = Some(live);
                }
            });
        };
        let (rt, after) = (self.rt.clone(), self.remote.clone());
        self.start(|app| &mut app.transcribe, async move {
            let run = |at: usize| {
                let file = files[at].clone();
                let (api, listen, name) = (&api, &listen, file_name(&files[at]));
                let stop = StopJob {
                    api: api.clone(),
                    rt: rt.clone(),
                    remote: after.clone(),
                    id: None,
                };
                let fields = [
                    ("model", model.as_str()),
                    ("language", language.as_str()),
                    ("output_format", format.as_str()),
                    ("background", "true"),
                ];
                async move { transcribe(api, stop, &file, &fields, |job| listen(at, &name, job)).await }
            };
            if files.len() == 1 {
                return run(0).await;
            }
            let mut out = String::new();
            let mut failed = 0;
            for (i, f) in files.iter().enumerate() {
                let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("file");
                // One unreadable recording must not cost the others.
                let text = match run(i).await {
                    Ok(text) => text,
                    Err(problem) if problem.missing.is_some() => return Err(problem),
                    Err(problem) => {
                        failed += 1;
                        problem.text
                    }
                };
                if i > 0 {
                    out.push_str("\n\n");
                }
                out.push_str(&format!("## {name}\n\n{}", text.trim()));
            }
            if failed == files.len() {
                return Err(Problem::new(out));
            }
            Ok(out)
        });
    }

    /// Stop, and keep on the screen what is written.
    pub fn stop_transcribe(&mut self) {
        self.transcribe.cancel();
        if let Some(live) = self.tr_live.take().filter(|live| !live.text.is_empty()) {
            self.transcribe.result = Some(live.text);
            self.say(tr("Stopped. The part written so far is kept in Outputs."));
        }
    }

    /// Whether the chosen model can write while recording.
    pub fn can_write_live(&self) -> bool {
        speech_engine(&self.audio_model) == "whisper-cpp"
            && self.has_engine("whisper-cpp")
            && !self.models_of(AUDIO_KINDS).is_empty()
    }

    pub fn start_recording(&mut self) {
        if self.recording.is_some() {
            return;
        }
        self.rec_problem = None;
        let mut chosen = Vec::new();
        if self.rec_microphone {
            chosen.push(Source::Microphone);
        }
        if self.rec_computer && COMPUTER_SOUND {
            chosen.push(Source::Computer);
        }
        if chosen.is_empty() {
            self.rec_problem = Some(Problem::new(
                "Turn on the microphone, the sound of the computer, or both.",
            ));
            return;
        }
        let live = self.rec_live && self.can_write_live();
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let folder = self.data_dir.join("outputs").join("audio");
        let several = chosen.len() > 1;
        let mut sources = Vec::new();
        let mut parts = Vec::new();
        for source in chosen {
            let name = match source {
                Source::Microphone => format!("{stamp}-recording.wav"),
                Source::Computer => format!("{stamp}-recording-computer.wav"),
            };
            let path = folder.join(name);
            let shared = Arc::new(record::Shared::default());
            sources.push(shared.clone());
            let (speech, sound) = tokio::sync::mpsc::unbounded_channel();
            let speech = live.then_some(speech);
            let (ready, started) = tokio::sync::oneshot::channel();
            let file = path.clone();
            let state = shared.clone();
            let (over, end) = tokio::sync::oneshot::channel();
            // Not a thread of the runtime: that one would hold up the end of
            // the app until Stop.
            std::thread::spawn(move || {
                let _ = over.send(record::record(source, &file, &state, speech, ready));
            });
            parts.push((source, path, shared, sound, started, end));
        }
        let (api, remote) = (self.api.clone(), self.remote.clone());
        let (model, language) = (self.audio_model.clone(), self.tr_language.clone());
        self.spawn(async move {
            let trouble = |problem: Problem| {
                remote.send(move |app, _| {
                    app.note(tr(&problem.text).to_string().as_str());
                    app.rec_problem = Some(problem);
                });
            };
            let mut running = Vec::new();
            for (source, path, shared, sound, started, end) in parts {
                if started.await.is_ok() {
                    running.push((source, path, shared, sound, end));
                } else if let Ok(Err(problem)) = end.await {
                    // The other source, if there is one, goes on.
                    trouble(problem);
                }
            }
            let mut session = Value::Null;
            if live && !running.is_empty() {
                let body = json!({"language": language, "model": model, "label": "recording"});
                match api.post("/v1/live/sessions", &body).await {
                    Ok(answer) => session = answer,
                    Err(problem) => trouble(problem),
                }
            }
            let id = session["id"].as_str().unwrap_or("").to_string();
            let mut work = Vec::new();
            for (source, path, shared, sound, end) in running {
                let (api, remote, trouble, id) = (&api, &remote, &trouble, &id);
                let how = (model.as_str(), language.as_str());
                work.push(async move {
                    if !id.is_empty() {
                        let line = |words: String| {
                            remote.send(move |app, _| {
                                if let Some(recording) = &mut app.recording {
                                    if several {
                                        recording.text += tr(source_name(source));
                                        recording.text += ": ";
                                    }
                                    recording.text += &words;
                                    recording.text += "\n";
                                }
                            });
                        };
                        let work = record::write_down(api, id, source, how, sound, line, trouble);
                        tokio::select! {
                            answer = work => if let Err(problem) = answer {
                                trouble(problem);
                            },
                            () = shared.hurry.notified() => {}
                        }
                    }
                    if let Ok(Err(problem)) = end.await {
                        trouble(problem);
                    }
                    let loud = shared.loudest.load(Ordering::Relaxed);
                    (path, loud)
                });
            }
            let files = futures_util::future::join_all(work).await;
            if !id.is_empty() {
                let _ = api
                    .post(&format!("/v1/live/sessions/{id}/close"), &Value::Null)
                    .await;
                clear_empty(&api, &id).await;
            }
            remote.send(move |app, _| app.recording_done(files));
        });
        self.recording = Some(Recording {
            sources,
            since: Instant::now(),
            ended: None,
            live,
            text: String::new(),
        });
    }

    /// The first Stop ends the recording and waits for the rest of the text,
    /// the second one does not wait.
    pub fn stop_recording(&mut self) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        for shared in &recording.sources {
            shared.stop.store(true, Ordering::Relaxed);
        }
        if recording.ended.is_none() {
            recording.ended = Some(recording.since.elapsed());
        } else {
            for shared in &recording.sources {
                shared.hurry.notify_one();
            }
        }
    }

    fn recording_done(&mut self, files: Vec<(PathBuf, u32)>) {
        let text = self.recording.take().map(|r| r.text).unwrap_or_default();
        let saved: Vec<_> = files
            .into_iter()
            .filter(|(file, _)| file.exists())
            .collect();
        if let Some((file, _)) = saved.first() {
            if saved.iter().all(|(_, loud)| *loud < 30) {
                self.rec_problem.get_or_insert(Problem::new(
                    "Only silence was recorded. Check the microphone in the system settings.",
                ));
            }
            // Ready to be written down again, with another model for example.
            self.tr_file = Some(file.clone());
            self.say(tr("The recording is in Outputs."));
        }
        if !text.is_empty() {
            self.transcribe.result = Some(text);
            self.transcribe.problem = None;
        } else if !saved.is_empty() {
            // The text on the screen would belong to another recording.
            self.transcribe.result = None;
        }
        self.refresh_outputs();
    }

    pub fn run_convert(&mut self) {
        let Some(file) = self.conv_file.clone() else {
            self.convert.problem = Some(Problem::new("Choose a file first."));
            return;
        };
        if self.conv_mode == "trim" && self.conv_to <= self.conv_from {
            self.convert.problem = Some(Problem::new("The end must be after the beginning."));
            return;
        }
        let path = match self.conv_mode.as_str() {
            "audio" => "/v1/ffmpeg/convert-audio",
            "video" => "/v1/ffmpeg/convert-video",
            "image" => "/v1/ffmpeg/convert-image",
            "extract" => "/v1/ffmpeg/extract-audio",
            "trim" => "/v1/ffmpeg/trim",
            _ => "/v1/ffmpeg/info",
        };
        let api = self.api.clone();
        let preset = self.conv_format.clone();
        let (from, to) = (self.conv_from.to_string(), self.conv_to.to_string());
        self.start(|app| &mut app.convert, async move {
            let fields = match path {
                "/v1/ffmpeg/trim" => vec![("start", from.as_str()), ("end", to.as_str())],
                "/v1/ffmpeg/info" => Vec::new(),
                _ => vec![("preset", preset.as_str())],
            };
            let answer = api.upload(path, &file, &fields).await?;
            let output = &answer["outputs"][0];
            if let Some(path) = output["path"].as_str() {
                let size = output["size_bytes"].as_u64().or(output["size"].as_u64());
                let name = output["name"].as_str().unwrap_or(path);
                let text = format!("{name}  ·  {}", fmt_size(size.unwrap_or(0)));
                return Ok((text, path.to_string()));
            }
            Ok((facts(&answer["info"]), String::new()))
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

    // ------------------------------------------- 3D and other programs ---

    pub fn refresh_3d(&self) {
        self.load("/v1/3d/status", |app, value| app.state3d = value);
    }

    /// Ask which programs with text models are running.
    pub fn find_programs(&mut self) {
        if self.connecting.busy() {
            return;
        }
        let (api, remote) = (self.api.clone(), self.remote.clone());
        self.start(|app| &mut app.connecting, async move {
            let answer = api.get("/v1/connections").await?;
            remote.send(move |app, _| app.connections = answer);
            Ok(())
        });
    }

    /// Models of a program, when it runs.
    pub fn program_models(&self, program: &str) -> Vec<(String, String)> {
        rows(&self.connections, "programs")
            .iter()
            .filter(|row| row["id"] == program)
            .flat_map(|row| row["models"].as_array().cloned().unwrap_or_default())
            .filter_map(|model| Some((model.as_str()?.to_string(), model.as_str()?.to_string())))
            .collect()
    }

    /// Use this program and model from now on.
    pub fn choose_text_model(&mut self, program: &str, model: &str) {
        if self.keys.provider != program {
            // The key must not go to a different service.
            self.keys.base_url.clear();
            self.keys.api_key.clear();
        }
        self.keys.provider = program.into();
        self.keys.model = model.into();
        self.save_keys();
    }

    pub fn run_3d(&mut self) {
        let prompt = self.obj_prompt.trim().to_string();
        if prompt.is_empty() {
            self.object.problem = Some(Problem::new("Describe the object first."));
            return;
        }
        let body = json!({
            "prompt": prompt,
            "largest_mm": self.obj_size,
            "engine": self.obj_engine,
        });
        let (api, ctx) = (self.api.clone(), self.remote.ctx.clone());
        self.start(|app| &mut app.object, async move {
            let answer = api.post("/v1/3d/generate", &body).await?;
            let row = &answer["output"];
            let png = api.get_bytes(row["picture"].as_str().unwrap_or("")).await?;
            let texture = texture(&ctx, &png, None)
                .ok_or_else(|| Problem::new("The engine returned no picture."))?;
            let mut info = Vec::new();
            if let Some(size) = row["size_mm"].as_array() {
                let size: Vec<String> = size
                    .iter()
                    .map(|mm| format!("{:.0}", mm.as_f64().unwrap_or(0.0)))
                    .collect();
                info.push(format!("{} mm", size.join(" × ")));
            }
            info.push(fmt_elapsed(row["elapsed"].as_f64().unwrap_or(0.0)));
            info.push(row["model"].as_str().unwrap_or("").to_string());
            Ok(Object {
                picture: Picture {
                    more: Vec::new(),
                    texture,
                    png,
                    info: info.join("  ·  "),
                },
                path: row["path"].as_str().unwrap_or("").to_string(),
                program: answer["program"].as_str().unwrap_or("").to_string(),
                blend: row["engine"] != "Sculta",
            })
        });
    }

    pub fn open_in_blender(&self, path: String) {
        let api = self.api.clone();
        self.quick(
            async move { api.post("/v1/3d/open", &json!({"path": path})).await },
            tr("Blender is starting").to_string(),
            |_| {},
        );
    }

    pub fn send_to_blender(&self, path: String) {
        let api = self.api.clone();
        self.quick(
            async move { api.post("/v1/3d/send", &json!({"path": path})).await },
            tr("The object is in Blender").to_string(),
            |_| {},
        );
    }

    /// Save a file of the outputs somewhere else.
    pub fn save_output(&self, url: String, name: String, kind: &'static str) {
        let (api, remote) = (self.api.clone(), self.remote.clone());
        self.spawn(async move {
            let answer = api.get_bytes(&url).await;
            remote.send(move |app, _| match answer {
                Ok(bytes) => app.save_file(&bytes, &name, kind),
                Err(problem) => app.say(tr(&problem.text).to_string()),
            });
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
                        let finished_key = key.clone();
                        app.downloads.remove(&key);
                        app.say(text);
                        app.ensure_engine_for_model(&finished_key);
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
        let entry = self
            .catalogue
            .iter()
            .find(|m| m["id"].as_str() == Some(id))
            .cloned();
        let kind = entry
            .as_ref()
            .and_then(|m| m["kind"].as_str())
            .unwrap_or("custom")
            .to_string();
        let url = entry
            .as_ref()
            .and_then(|m| m["download_url"].as_str())
            .unwrap_or("")
            .to_string();
        // Prefer ready_id (server knows exact files); fall back to Hugging Face repo.
        let body = if self.is_ready_model(id) {
            json!({"ready_id": id})
        } else if let Some(repo) = hf_repo_id(&url) {
            json!({"repo_id": repo, "kind": kind, "name": name})
        } else if !url.is_empty() {
            json!({"url": url, "kind": kind, "name": name})
        } else {
            json!({"ready_id": id})
        };
        self.download(id.into(), name.into(), body);
    }

    fn is_ready_model(&self, id: &str) -> bool {
        // ready models came from ready.json; server accepts ready_id for them.
        // We don't keep the ready list separately, but known ready ids are stable.
        matches!(
            id,
            "whisper-large-v3-turbo"
                | "whisper-small"
                | "whisper-base"
                | "stable-diffusion-1.5"
                | "stable-diffusion-xl"
                | "qwen3-vl-2b"
                | "qwen3-vl-4b"
                | "granite-docling"
                | "realesrgan-x4plus"
                | "realesrgan-anime"
        )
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

    /// After a model is installed, make sure its engine is installed too.
    pub fn ensure_engine_for_model(&mut self, model_key: &str) {
        let kind = self
            .catalogue
            .iter()
            .find(|m| m["id"].as_str() == Some(model_key))
            .and_then(|m| m["kind"].as_str())
            .or_else(|| {
                self.models
                    .iter()
                    .find(|m| m["id"].as_str() == Some(model_key))
                    .and_then(|m| m["kind"].as_str())
            })
            .unwrap_or("");
        let engine = match kind {
            "audio" => speech_engine(model_key),
            "image" => "sd-cpp",
            "les" | "vlm" | "ocr" | "tts" => "llama-cpp",
            _ => return,
        };
        if self.has_engine(engine) || self.engine_jobs.get(engine).is_some_and(Job::busy) {
            return;
        }
        self.say(trf("Installing engine {}…", &[engine_name(engine)]));
        self.install_engine(engine, String::new());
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
                    // Someone else started it; its progress is shown instead.
                    Err(problem) if problem.text == ENGINE_BUSY => {}
                    Err(problem) => {
                        // Also said aloud: on the Overview nothing else would
                        // show why the row says "Needs a download" again.
                        let name = engine_name(&id);
                        let text = format!("{name}: {}", tr_filled(&problem.text));
                        job.problem = Some(problem);
                        app.say(text);
                    }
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

    /// Keep the state of engines and models true while it is on the screen or
    /// changing, also when another window or program installs something.
    pub fn keep_current(&mut self, ctx: &egui::Context) {
        if self.tab == Tab::Model3d && self.asked_3d.elapsed() >= Duration::from_secs(3) {
            // What is being done now, and whether Blender was opened meanwhile.
            self.asked_3d = Instant::now();
            self.refresh_3d();
        }
        if self.tab == Tab::Model3d {
            ctx.request_repaint_after(Duration::from_secs(3));
        }
        let working = self.engines.iter().any(|e| e["installing"].is_u64())
            || self.engine_jobs.values().any(Job::busy)
            || self.models.iter().any(model_downloading);
        if !working && !matches!(self.tab, Tab::Overview | Tab::Models) {
            return;
        }
        let pause = Duration::from_secs(if working { 2 } else { 5 });
        let since = self.checked.elapsed();
        if since < pause {
            ctx.request_repaint_after(pause - since);
            return;
        }
        self.checked = Instant::now();
        ctx.request_repaint_after(pause);
        self.load("/v1/runtime-catalog", |app, value| {
            let engines = rows(&value, "packages");
            let changed = installed_ids(&app.engines) != installed_ids(&engines);
            app.engines = engines;
            if changed {
                app.refresh();
            }
        });
        self.load("/v1/models", |app, value| {
            let models = rows(&value, "data");
            let changed = installed_ids(&app.models) != installed_ids(&models);
            app.set_models(models);
            if changed {
                app.refresh();
            }
        });
        self.load("/v1/models/resident", |app, value| {
            app.resident = rows(&value, "resident");
        });
        self.refresh_outputs();
    }

    /// Percent of an engine that is being installed, whoever started it. 0 means
    /// that nothing has arrived yet; see [`progress_text`].
    pub fn engine_progress(&self, id: &str) -> Option<u64> {
        self.engines
            .iter()
            .find(|e| e["id"] == id)
            .and_then(|e| e["installing"].as_u64())
            .or_else(|| self.engine_jobs.get(id).is_some_and(Job::busy).then_some(0))
    }

    /// Percent of a model that is being downloaded, whoever started it.
    pub fn model_progress(&self, id: &str) -> Option<u64> {
        self.models
            .iter()
            .find(|m| m["id"] == id && model_downloading(m))
            .map(|m| m["install_progress"].as_u64().unwrap_or(0))
    }

    /// Whether a page can work: an engine and a model that fit each other.
    pub fn readiness(&self, engine: &str, kinds: &[&str]) -> Readiness {
        let engine_for = |model: &str| {
            if kinds == AUDIO_KINDS {
                speech_engine(model)
            } else {
                engine
            }
        };
        let models = self.models_of(kinds);
        let ready = if kinds.is_empty() {
            // Needs no model of its own.
            self.has_engine(engine)
        } else {
            models.iter().any(|(id, _)| self.has_engine(engine_for(id)))
        };
        if ready {
            return Readiness::Ready;
        }
        let engine = models.first().map_or(engine, |(id, _)| engine_for(id));
        let coming = (!self.has_engine(engine))
            .then(|| self.engine_progress(engine))
            .flatten();
        let model = self
            .models
            .iter()
            .filter(|m| kinds.contains(&m["kind"].as_str().unwrap_or("")))
            .find_map(|m| self.model_progress(m["id"].as_str().unwrap_or("")));
        coming
            .or(model)
            .map_or(Readiness::Missing, Readiness::Downloading)
    }

    /// Whether an engine can be used, from the list or already on this PC.
    pub fn has_engine(&self, id: &str) -> bool {
        let key = match id {
            "sd-cpp" => "sd",
            "llama-cpp" => "les",
            "whisper-cpp" => "whisper",
            "sand3d" => "sand3d",
            "sculta" => "sculta",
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
                    app.find_programs();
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
        if path.is_dir() {
            let has_audio = !crate::screens::collect_input_files(&path, AUDIO_FILES).is_empty();
            let has_images = !crate::screens::collect_input_files(&path, IMAGE_FILES).is_empty();
            match self.tab {
                Tab::Transcribe if has_audio => {
                    self.tr_file = Some(path);
                }
                Tab::Caption if has_images => {
                    self.cap_file = Some(path);
                }
                Tab::Upscale if has_images => {
                    self.up_file = Some(path);
                }
                Tab::Edit => self.say(
                    tr("For Edit, choose a single picture (and an optional mask).").to_string(),
                ),
                _ if has_audio => {
                    self.tr_file = Some(path);
                    self.open(Tab::Transcribe);
                }
                _ if has_images => {
                    self.up_file = Some(path);
                    self.open(Tab::Upscale);
                }
                _ => self.say(tr("No supported files were found in that folder.").to_string()),
            }
            return;
        }
        let ext = extension(&path);
        match self.tab {
            Tab::Convert
                if AUDIO_FILES.contains(&ext.as_str()) || IMAGE_FILES.contains(&ext.as_str()) =>
            {
                self.conv_file = Some(path);
            }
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

/// What the server answers when an engine is being installed already.
const ENGINE_BUSY: &str = "This engine is already being installed.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    /// Percent of what is being downloaded now.
    Downloading(u64),
    Missing,
}

fn model_downloading(model: &Value) -> bool {
    matches!(
        model["install_state"].as_str(),
        Some("queued" | "downloading")
    )
}

fn installed_ids(list: &[Value]) -> Vec<&str> {
    let mut ids: Vec<&str> = list
        .iter()
        .filter(|row| row["installed"] == true)
        .filter_map(|row| row["id"].as_str())
        .collect();
    ids.sort_unstable();
    ids
}

pub const IMAGE_KINDS: &[&str] = &["image"];
pub const VISION_KINDS: &[&str] = &["les", "vlm", "ocr"];
/// The engine that runs a speech model.
pub fn speech_engine(model: &str) -> &'static str {
    if model.to_ascii_lowercase().contains("qwen3-asr") {
        "llama-cpp"
    } else {
        "whisper-cpp"
    }
}

/// Qwen3-ASR writes a language it does not know in a similar one.
pub fn speech_model_knows(model: &str, language: &str) -> bool {
    speech_engine(model) == "whisper-cpp" || !matches!(language, "sk" | "uk")
}

pub const AUDIO_KINDS: &[&str] = &["audio"];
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
    if !matches!(
        added["state"].as_str(),
        Some("queued" | "downloading" | "done")
    ) {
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
        "sand3d" => "Sand3D",
        "sculta" => "Sculta",
        _ => "FFmpeg",
    }
}

/// Recording what is played needs help from the system; only Windows gives it.
pub const COMPUTER_SOUND: bool = cfg!(windows);

pub fn source_name(source: Source) -> &'static str {
    match source {
        Source::Microphone => "Microphone",
        Source::Computer => "Sound of the computer",
    }
}

/// A live session makes a file for each source; remove those without a line.
async fn clear_empty(api: &Api, session: &str) {
    let Ok(state) = api.get(&format!("/v1/live/sessions/{session}")).await else {
        return;
    };
    for source in [Source::Microphone, Source::Computer] {
        if state["lines"][source.id()] == 0 {
            if let Some(url) = state["descriptors"][source.id()]["url"].as_str() {
                let _ = api.delete(url).await;
            }
        }
    }
}

/// Stops the job on the server when the window stops waiting for it.
struct StopJob {
    api: Api,
    rt: tokio::runtime::Handle,
    remote: Remote,
    id: Option<String>,
}

impl Drop for StopJob {
    fn drop(&mut self) {
        let Some(id) = self.id.take() else { return };
        let (api, remote) = (self.api.clone(), self.remote.clone());
        self.rt.spawn(async move {
            let path = format!("/v1/jobs/{}/cancel", percent_encode(&id));
            let _ = api.post(&path, &Value::Null).await;
            // The server saves the part that is ready first.
            tokio::time::sleep(Duration::from_millis(500)).await;
            remote.send(|app, _| app.refresh_outputs());
        });
    }
}

/// Transcribe one file as a job and report how far it is.
async fn transcribe(
    api: &Api,
    mut stop: StopJob,
    file: &Path,
    fields: &[(&'static str, &str)],
    listen: impl Fn(&Value),
) -> Answer<String> {
    let started = api.upload("/v1/audio/transcriptions", file, fields).await?;
    let id = started["id"].as_str().unwrap_or("").to_string();
    let path = format!("/v1/jobs/{}", percent_encode(&id));
    stop.id = Some(id);
    loop {
        let job = api.get(&path).await?;
        match job["state"].as_str() {
            Some("running" | "queued") => listen(&job),
            Some("done") => {
                stop.id = None;
                return text_of(&job["text"]);
            }
            _ => {
                stop.id = None;
                let why = job["error"].as_str().unwrap_or("");
                return Err(Problem::new(if why.is_empty() {
                    tr("The work was stopped.")
                } else {
                    why
                }));
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// What ffprobe knows, in a few lines.
fn facts(info: &Value) -> String {
    let mut lines = Vec::new();
    if let Some(name) = info["format_name"].as_str() {
        lines.push(name.to_string());
    }
    let seconds = info["duration_s"].as_f64().unwrap_or(0.0);
    if seconds > 0.0 {
        lines.push(fmt_elapsed(seconds));
    }
    if let Some(size) = info["size_bytes"].as_u64() {
        lines.push(fmt_size(size));
    }
    for stream in info["streams"].as_array().into_iter().flatten() {
        let mut line = vec![stream["codec_name"].as_str().unwrap_or("?").to_string()];
        if let (Some(w), Some(h)) = (stream["width"].as_u64(), stream["height"].as_u64()) {
            line.push(format!("{w} × {h}"));
        }
        if let Some(rate) = stream["sample_rate"].as_str() {
            line.push(format!("{rate} Hz"));
        }
        lines.push(line.join("  ·  "));
    }
    lines.join("\n")
}

/// How far a download is. Before the first bytes there is no percentage that
/// would mean anything.
pub fn progress_text(percent: u64) -> String {
    if percent == 0 {
        tr("Preparing…").to_string()
    } else {
        format!("{} {percent} %", tr("Downloading…"))
    }
}

/// Extract "owner/repo" from a Hugging Face model URL.
fn hf_repo_id(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://huggingface.co/")
        .or_else(|| url.strip_prefix("http://huggingface.co/"))?;
    let parts: Vec<&str> = rest.trim_matches('/').split('/').collect();
    if parts.len() >= 2 {
        let owner = parts[0];
        let repo = parts[1];
        if !owner.is_empty() && !repo.is_empty() && owner != "datasets" && owner != "spaces" {
            return Some(format!("{owner}/{repo}"));
        }
    }
    None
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
