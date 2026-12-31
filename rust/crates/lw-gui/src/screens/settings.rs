//! Look, start, network, keys, updates and the activity log.

use egui::{RichText, Ui};

use super::{folder_field, run_button, Press};
use crate::app::{fmt_size, App, Question};
use crate::i18n::{tr, trf, LANGUAGES};
use crate::theme;

/// Programs on this computer first, then online services.
pub const PROVIDERS: [(&str, &str); 12] = [
    ("none", "Off"),
    ("unsloth", "Unsloth"),
    ("lmstudio", "LM Studio"),
    ("ollama", "Ollama"),
    ("llamacpp", "llama.cpp"),
    ("colibri", "Colibri"),
    ("strata", "Strata"),
    ("openai", "OpenAI"),
    ("anthropic", "Anthropic"),
    ("mistral", "Mistral"),
    ("gemini", "Google Gemini"),
    ("custom", "Another address"),
];

impl App {
    pub fn settings_page(&mut self, ui: &mut Ui) {
        if self.restart_needed() {
            theme::section(
                ui,
                "Restart to use the new settings",
                "Running work will be stopped.",
                |ui| {
                    if theme::primary(ui, "Restart now").clicked() {
                        let ctx = ui.ctx().clone();
                        self.restart(&ctx);
                    }
                },
            );
        }
        self.look_settings(ui);
        self.start_settings(ui);
        self.update_settings(ui);
        self.work_settings(ui);
        self.network_settings(ui);
        self.key_settings(ui);
        self.temp_settings(ui);
        self.activity(ui);
    }

    /// Work that may still write to the temp folder.
    fn work_running(&self) -> bool {
        self.generate.busy()
            || self.edit.busy()
            || self.upscale.busy()
            || self.caption.busy()
            || self.transcribe.busy()
            || self.convert.busy()
            || self.voice.busy()
            || self.object.busy()
            || self.install.busy()
            || self.running_task.is_some()
            || !self.downloads.is_empty()
            || self.engine_jobs.values().any(|j| j.busy())
    }

    /// Measure or remove in the background; the answer comes on a channel.
    fn temp_start(&mut self, remove: bool) {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use lw_server::tempclean;
            let root = tempclean::default_root();
            let report = if remove {
                tempclean::clean(&root, tempclean::MANUAL_AGE)
            } else {
                tempclean::measure(&root, tempclean::MANUAL_AGE)
            };
            let _ = tx.send((remove, report));
        });
        self.temp.waiting = Some(rx);
    }

    fn temp_settings(&mut self, ui: &mut Ui) {
        if let Some(rx) = &self.temp.waiting {
            match rx.try_recv() {
                Ok((removed, report)) => {
                    self.temp.waiting = None;
                    if removed {
                        self.temp.freed = Some(report);
                        self.temp_start(false);
                    } else {
                        self.temp.size = Some(report);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint(),
                Err(_) => self.temp.waiting = None,
            }
        } else if self.temp.size.is_none() {
            self.temp_start(false);
        }
        let busy = self.work_running();
        theme::section(
            ui,
            "Temporary files",
            "Only Lenswright's own temporary files. Models, settings, outputs and your files stay.",
            |ui| {
                match self.temp.size {
                    Some(size) => theme::note(
                        ui,
                        &trf("Temporary files take {}.", &[&fmt_size(size.bytes)]),
                        theme::ink_soft(),
                    ),
                    None => theme::note(ui, tr("Measuring…"), theme::ink_soft()),
                }
                if let Some(freed) = self.temp.freed {
                    let mut text = trf("Freed {}.", &[&fmt_size(freed.bytes)]);
                    if freed.skipped > 0 {
                        text.push(' ');
                        text.push_str(tr("Some files are in use and stayed."));
                    }
                    theme::note(ui, &text, theme::ok());
                }
                if busy {
                    theme::note(
                        ui,
                        tr("Wait until the running work ends."),
                        theme::ink_soft(),
                    );
                }
                let ready = !busy
                    && self.temp.waiting.is_none()
                    && self.temp.size.is_some_and(|s| s.items > 0);
                let pressed = ui
                    .add_enabled_ui(ready, |ui| theme::secondary(ui, "Remove temporary files"))
                    .inner
                    .clicked();
                if pressed {
                    let size = fmt_size(self.temp.size.map_or(0, |s| s.bytes));
                    self.ask = Some(Question {
                        title: tr("Remove temporary files?").into(),
                        text: trf("{} will be freed. This cannot be undone.", &[&size]),
                        yes: "Remove",
                        action: Box::new(|app| app.temp_start(true)),
                    });
                }
            },
        );
    }

    fn look_settings(&mut self, ui: &mut Ui) {
        let before = self.native.clone();
        theme::section(ui, "Look", "", |ui| {
            theme::field(ui, "Theme");
            theme::choice(
                ui,
                &mut self.native.theme,
                &[
                    ("system", "Like the system"),
                    ("light", "Light"),
                    ("dark", "Dark"),
                ],
            );
            theme::field(ui, "Colour");
            ui.horizontal(|ui| {
                for (id, name, _, _) in theme::ACCENTS {
                    if theme::swatch(ui, id, name, self.native.accent == *id).clicked() {
                        self.native.accent = (*id).to_string();
                    }
                }
            });
            let mut languages = vec![("system".to_string(), tr("Like the system").to_string())];
            languages.extend(
                LANGUAGES
                    .iter()
                    .map(|(code, name, _)| ((*code).to_string(), (*name).to_string())),
            );
            theme::dropdown(
                ui,
                "Language",
                &mut self.native.language,
                "English",
                &languages,
            );
            theme::field(ui, "Text size");
            let mut size = self.native.text_size.to_string();
            theme::choice(
                ui,
                &mut size,
                &[
                    ("90", "90 %"),
                    ("100", "100 %"),
                    ("115", "115 %"),
                    ("130", "130 %"),
                    ("150", "150 %"),
                ],
            );
            self.native.text_size = size.parse().unwrap_or(100);
            ui.add_space(4.0);
            theme::toggle(
                ui,
                "Less motion",
                "Pages and switches change without animation.",
                &mut self.native.reduce_motion,
            );
        });
        if self.native != before {
            self.save_native();
            let ctx = ui.ctx().clone();
            self.apply_look(&ctx);
        }
    }

    fn start_settings(&mut self, ui: &mut Ui) {
        let before = self.native.clone();
        theme::section(ui, "Start and closing", "", |ui| {
            let mut enabled = self.autostart["enabled"] == true;
            if theme::toggle(
                ui,
                "Start when I sign in",
                "Lenswright starts quietly in the background.",
                &mut enabled,
            ) {
                self.set_autostart(enabled);
            }
            if self.autostart["disabled_by_system"] == true {
                theme::note(
                    ui,
                    tr("It is switched off in Task Manager. Switch it on here to allow it again."),
                    theme::warn(),
                );
            } else if enabled && self.autostart["current"] == false {
                theme::note(
                    ui,
                    tr("The start entry belongs to another copy of Lenswright. Switch it off and on to use this one."),
                    theme::warn(),
                );
            }
            theme::toggle(
                ui,
                "Always start hidden",
                "The window stays hidden until you open it from the tray.",
                &mut self.native.start_minimized,
            );
            theme::toggle(
                ui,
                "Keep running after closing the window",
                "Tasks and other devices keep working. Quit from the tray icon.",
                &mut self.native.keep_running,
            );
        });
        if self.native != before {
            crate::desktop::keep_running(self.native.keep_running);
            self.save_native();
        }
    }

    fn update_settings(&mut self, ui: &mut Ui) {
        let before = self.native.clone();
        theme::section(ui, "Updates", "", |ui| {
            theme::kv(ui, "This version", env!("CARGO_PKG_VERSION"));
            theme::toggle(
                ui,
                "Look for updates once a day",
                "Only asks GitHub for the newest version. Nothing is installed by itself.",
                &mut self.native.check_updates,
            );
            self.update_card(ui);
        });
        if self.native != before {
            self.save_native();
        }
    }

    fn update_card(&mut self, ui: &mut Ui) {
        let installed = self
            .install
            .result
            .as_ref()
            .filter(|answer| answer["success"] == true)
            .cloned();
        if let Some(answer) = installed {
            // A source checkout says what happened to its branch.
            let text = if answer["closing"] == true {
                "The installer is starting. Lenswright closes and opens again by itself."
            } else if self
                .update
                .result
                .as_ref()
                .is_some_and(|i| i["git"] == true)
            {
                answer["message"].as_str().unwrap_or("")
            } else {
                "The update is installed. Restart to use it."
            };
            theme::body(ui, text);
            if answer["restart_required"] == true && theme::primary(ui, "Restart now").clicked() {
                let ctx = ui.ctx().clone();
                self.restart(&ctx);
            }
            return;
        }
        let info = self.update.result.clone().unwrap_or_default();
        if info["update_available"] == true {
            let version = info["latest_version"].as_str().unwrap_or("");
            theme::badge(
                ui,
                &trf("Version {} is available", &[version]),
                theme::accent(),
            );
            if let Some(notes) = info["notes"].as_str().filter(|n| !n.trim().is_empty()) {
                egui::CollapsingHeader::new(tr("What is new"))
                    .id_salt("notes")
                    .show(ui, |ui| {
                        theme::note(ui, notes, theme::ink_soft());
                    });
            }
            if let Some(reason) = info["reason"].as_str() {
                theme::hint(ui, reason);
            }
            ui.horizontal_wrapped(|ui| {
                if self.install.busy() {
                    ui.spinner();
                    ui.label(tr("Downloading and checking the update…"));
                } else if info["can_install"] == true {
                    if theme::primary(ui, "Install the update").clicked() {
                        self.install_update();
                    }
                    if let Some(size) = info["size_bytes"].as_u64() {
                        theme::note(ui, &fmt_size(size), theme::muted());
                    }
                }
                if theme::secondary(ui, "Open the download page").clicked() {
                    if let Err(error) = lw_engine::open::url(info["page"].as_str().unwrap_or("")) {
                        self.say(error);
                    }
                }
            });
        } else {
            if self.update.result.is_some() && !self.update.busy() {
                theme::note(ui, tr("You have the newest version."), theme::ok());
            }
            match run_button(ui, "Look for updates now", &self.update) {
                Press::Start => self.check_for_update(),
                Press::Stop => self.update.cancel(),
                Press::None => {}
            }
        }
        let problem = self.update.problem.clone().or(self.install.problem.clone());
        self.problem(ui, problem.as_ref());
    }

    fn work_settings(&mut self, ui: &mut Ui) {
        let before = self.native.clone();
        theme::section(ui, "Models and long work", "", |ui| {
            let mut folder = self
                .native
                .models_dir
                .as_ref()
                .map(|f| f.display().to_string())
                .unwrap_or_default();
            // Typing is kept until the field is left.
            let id = ui.id().with("models folder");
            if let Some(typed) = ui.data(|d| d.get_temp::<String>(id)) {
                folder = typed;
            }
            if folder_field(ui, "Folder with models", &mut folder, "") {
                ui.data_mut(|d| d.remove::<String>(id));
                let path = std::path::PathBuf::from(folder.trim());
                if path.is_dir() {
                    self.native.models_dir = Some(lw_server::paths::absolute(&path));
                } else {
                    self.say(tr("This folder does not exist.").to_string());
                }
            } else {
                ui.data_mut(|d| d.insert_temp(id, folder));
            }
            theme::hint(ui, "Models already downloaded are not moved.");
            ui.add_space(4.0);
            theme::number(
                ui,
                "Stop a job after (minutes)",
                "Protects the computer from work that never ends.",
                &mut self.native.job_minutes,
                1..=600,
                1.0,
            );
        });
        if self.native != before {
            self.save_native();
        }
    }

    fn network_settings(&mut self, ui: &mut Ui) {
        let before = self.native.clone();
        theme::section(ui, "Other devices", "", |ui| {
            for (address, card) in &self.server.addresses {
                let card = if card.is_empty() {
                    String::new()
                } else {
                    format!("  ({card})")
                };
                theme::kv(ui, "Address", &format!("http://{address}{card}"));
            }
            if self.server.addresses.len() > 1 {
                theme::hint(
                    ui,
                    "This computer is in more networks. Use the address of the one the other device is in.",
                );
            }
            if theme::secondary(ui, "Open in the browser").clicked() {
                // The password is not put into the address, it would stay in
                // the browser history.
                if let Err(error) = lw_engine::open::url(&self.server.base) {
                    self.say(error);
                }
            }
            ui.add_space(4.0);
            theme::toggle(
                ui,
                "Allow devices on my network",
                "Phones and computers at home can then use this address with the password below.",
                &mut self.native.listen_lan,
            );
            if self.native.listen_lan && !self.token_set {
                theme::note(
                    ui,
                    tr("Set a password first; until then only this computer can connect."),
                    theme::warn(),
                );
            }
            theme::text_field(
                ui,
                "Password for other devices (API token)",
                &mut self.keys.api_token,
                "at least 12 characters",
                1,
                true,
            );
            self.save_keys_button(ui, "password");
            theme::number(
                ui,
                "Port",
                "Change it only when another program uses the same one.",
                &mut self.native.port,
                1024..=65535,
                1.0,
            );
        });
        if self.native != before {
            self.save_native();
        }
    }

    fn save_keys_button(&mut self, ui: &mut Ui, id: &str) {
        ui.push_id(id, |ui| {
            let changed = self.keys != self.saved_keys;
            if ui
                .add_enabled_ui(changed, |ui| theme::secondary(ui, "Save"))
                .inner
                .clicked()
            {
                self.save_keys();
            }
        });
        ui.add_space(6.0);
    }

    fn key_settings(&mut self, ui: &mut Ui) {
        theme::section(
            ui,
            "Text model",
            "Lenswright does not write text itself. Another program does it, for 3D models and for tidying transcripts. A program on this computer keeps the text here; an online service receives it.",
            |ui| {
                let running: Vec<String> = self.connections["programs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|row| row["running"] == true)
                    .filter_map(|row| row["id"].as_str().map(str::to_string))
                    .collect();
                let providers: Vec<(String, String)> = PROVIDERS
                    .iter()
                    .map(|(id, name)| {
                        let name = tr(name).to_string();
                        let on = running.iter().any(|r| r == id);
                        let name = if on { format!("{name}  ·  {}", tr("running")) } else { name };
                        (id.to_string(), name)
                    })
                    .collect();
                if theme::dropdown(ui, "Service", &mut self.keys.provider, "Off", &providers) {
                    // The key must not go to a different service.
                    self.keys.base_url.clear();
                    self.keys.model.clear();
                    self.keys.api_key.clear();
                }
                let provider = self.keys.provider.clone();
                if provider != "none" {
                    let local = matches!(
                        provider.as_str(),
                        "unsloth" | "lmstudio" | "ollama" | "llamacpp" | "colibri" | "strata"
                    );
                    theme::text_field(
                        ui,
                        if provider == "custom" {
                            "Address"
                        } else {
                            "Address (empty: the usual one)"
                        },
                        &mut self.keys.base_url,
                        "https://…/v1",
                        1,
                        false,
                    );
                    let models = self.program_models(&provider);
                    if models.is_empty() {
                        theme::text_field(ui, "Name of the model", &mut self.keys.model, "", 1, false);
                    } else {
                        let model = &mut self.keys.model;
                        theme::dropdown(ui, "Name of the model", model, "Choose a model", &models);
                    }
                    let key = if local {
                        "API key (only when the program asks for one)"
                    } else {
                        "API key"
                    };
                    theme::text_field(ui, key, &mut self.keys.api_key, "", 1, true);
                }
                self.save_keys_button(ui, "service");
                if provider != "none" && self.keys == self.saved_keys {
                    match run_button(ui, "Try it", &self.test_llm) {
                        Press::Start => self.test_text_model(),
                        Press::Stop => self.test_llm.cancel(),
                        Press::None => {}
                    }
                    if let Some(model) = &self.test_llm.result {
                        theme::note(ui, &trf("It works: {}", &[model]), theme::ok());
                    }
                    let problem = self.test_llm.problem.clone();
                    self.problem(ui, problem.as_ref());
                }
            },
        );
        theme::section(
            ui,
            "Hugging Face",
            "Needed only for models that ask you to accept their terms on huggingface.co.",
            |ui| {
                theme::text_field(ui, "Access token", &mut self.keys.hf_token, "hf_…", 1, true);
                self.save_keys_button(ui, "hugging face");
                if !self.keys.hf_token.is_empty() && self.keys == self.saved_keys {
                    match run_button(ui, "Try it", &self.test_hf) {
                        Press::Start => self.test_hugging_face(),
                        Press::Stop => self.test_hf.cancel(),
                        Press::None => {}
                    }
                    if let Some(user) = &self.test_hf.result {
                        theme::note(ui, &trf("Signed in as {}", &[user]), theme::ok());
                    }
                    let problem = self.test_hf.problem.clone();
                    self.problem(ui, problem.as_ref());
                }
            },
        );
    }

    fn activity(&mut self, ui: &mut Ui) {
        theme::section(ui, "Activity", "What happened since the start.", |ui| {
            if self.log.is_empty() {
                theme::hint(ui, "Nothing yet.");
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt("log")
                .max_height(180.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for line in &self.log {
                        ui.add(
                            egui::Label::new(
                                RichText::new(line).monospace().color(theme::ink_soft()),
                            )
                            .wrap(),
                        );
                    }
                });
            ui.horizontal(|ui| {
                if theme::secondary(ui, "Copy").clicked() {
                    let text: Vec<&str> = self.log.iter().map(String::as_str).collect();
                    let text = text.join("\n");
                    ui.output_mut(|out| out.copied_text = text);
                    self.say(tr("Copied"));
                }
                if theme::secondary(ui, "Clear").clicked() {
                    self.log.clear();
                }
            });
        });
        theme::section(ui, "Folder with my data", "", |ui| {
            theme::note(ui, &self.data_dir.display().to_string(), theme::ink_soft());
            ui.horizontal(|ui| {
                if theme::secondary(ui, "Open the folder").clicked() {
                    if let Err(error) = lw_engine::open::path(&self.data_dir) {
                        self.say(error);
                    }
                }
                if theme::secondary(ui, "Reset the look").clicked() {
                    self.ask = Some(Question {
                        title: tr("Reset the look?").into(),
                        text: tr("Theme, colour, language, text size and motion go back to the start values.").into(),
                        yes: "Reset",
                        action: Box::new(|app| app.reset_look()),
                    });
                }
            });
        });
    }
}
