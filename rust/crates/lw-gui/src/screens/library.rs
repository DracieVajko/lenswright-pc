//! Overview, outputs, models with engines, and scheduled tasks.

use egui::{Align, Layout, RichText, Ui};
use serde_json::Value;

use super::{folder_field, run_button, sound::language_options, Press};
use crate::app::{
    engine_name, fmt_elapsed, fmt_size, progress_text, App, Question, Readiness, Tab, AUDIO_KINDS,
    IMAGE_KINDS, VISION_KINDS,
};
use crate::i18n::{tr, trf};
use crate::theme::{self, Icon};

/// Kinds of the ready models, as shown in the filter.
const KINDS: [(&str, &str); 7] = [
    ("", "All"),
    ("audio", "Speech to text"),
    ("tts", "Text to speech"),
    ("image", "Making pictures"),
    ("vlm", "Describing pictures"),
    ("ocr", "Reading text"),
    ("upscale", "Enlarging"),
];

fn kind_name(kind: &str) -> &'static str {
    match kind {
        "les" => "Describing pictures",
        "restoration" => "Repairing photos",
        _ => KINDS
            .iter()
            .skip(1)
            .find(|(id, _)| *id == kind)
            .map_or("Other", |(_, name)| name),
    }
}

impl App {
    // --------------------------------------------------------- overview ---

    pub fn overview_page(&mut self, ui: &mut Ui) {
        theme::section(ui, "What you can do", "", |ui| {
            let mut open = None;
            // One of the two ways to a 3D model is enough.
            let sculta = self.settings["engines"]["sculta"]["available"] == true;
            let shape = if sculta { "sculta" } else { "sand3d" };
            for (tab, name, engine, kinds) in [
                (
                    Tab::Generate,
                    "Make and edit pictures",
                    "sd-cpp",
                    IMAGE_KINDS,
                ),
                (
                    Tab::Caption,
                    "Describe pictures and read their text",
                    "llama-cpp",
                    VISION_KINDS,
                ),
                (
                    Tab::Model3d,
                    "Make a 3D model from a description",
                    shape,
                    &[],
                ),
                (
                    Tab::Transcribe,
                    "Turn speech into text",
                    "whisper-cpp",
                    AUDIO_KINDS,
                ),
                (Tab::Voice, "Read text aloud", "", &[]),
            ] {
                let known = !self.settings.is_null();
                let state = self.readiness(engine, kinds);
                let ready = state == Readiness::Ready;
                ui.horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(24.0), egui::Sense::hover());
                    theme::paint_icon(
                        ui.painter(),
                        rect.shrink(2.0),
                        tab.icon(),
                        if ready {
                            theme::accent()
                        } else {
                            theme::muted()
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // The badge and the button take what they need first, the
                        // name wraps in the rest. Their texts have another
                        // length in every language.
                        if !known {
                            name_of_row(ui, name);
                            return;
                        }
                        let button = if ready { "Open" } else { "Set up" };
                        let answer = theme::secondary(ui, button);
                        answer.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                true,
                                format!("{}: {}", tr(button), tr(name)),
                            )
                        });
                        if answer.clicked() {
                            open = Some(tab);
                        }
                        match state {
                            Readiness::Ready => theme::badge(ui, "Ready", theme::ok()),
                            Readiness::Missing => {
                                theme::badge(ui, "Needs a download", theme::warn())
                            }
                            Readiness::Downloading(percent) => {
                                theme::badge(ui, &progress_text(percent), theme::accent())
                            }
                        }
                        name_of_row(ui, name);
                    });
                });
                theme::separator(ui);
            }
            if let Some(tab) = open {
                self.open(tab);
            }
        });
        if !self.resident.is_empty() {
            theme::section(ui, "Working now", "", |ui| {
                for row in &self.resident {
                    theme::kv(
                        ui,
                        row["engine"].as_str().unwrap_or(""),
                        row["model"].as_str().unwrap_or(""),
                    );
                }
            });
        }
        theme::section(ui, "Last results", "", |ui| {
            if self.outputs.is_empty() {
                theme::empty(
                    ui,
                    Icon::Outputs,
                    "Nothing yet. Your results will be kept here.",
                );
                return;
            }
            let rows: Vec<Value> = self.outputs.iter().take(5).cloned().collect();
            for row in &rows {
                self.output_row(ui, row);
            }
            if theme::secondary(ui, "Show all").clicked() {
                self.open(Tab::Outputs);
            }
        });
    }

    // ---------------------------------------------------------- outputs ---

    fn output_row(&mut self, ui: &mut Ui, row: &Value) {
        let path = row["path"].as_str().unwrap_or("").to_string();
        let name = row["name"].as_str().unwrap_or(&path).to_string();
        let kind = row["kind"].as_str().unwrap_or("");
        let mut facts = vec![tr(match kind {
            "image" => "Picture",
            "audio" => "Sound",
            "video" => "Video",
            "model" => "3D model",
            _ => "Text",
        })
        .to_string()];
        if let Some(size) = row["size_bytes"].as_u64().or(row["size"].as_u64()) {
            facts.push(fmt_size(size));
        }
        let elapsed = row["elapsed"].as_f64().unwrap_or(0.0);
        if elapsed > 0.0 {
            facts.push(trf("done in {}", &[&fmt_elapsed(elapsed)]));
        }
        ui.push_id(&path, |ui| {
            ui.horizontal(|ui| {
                theme::tile(ui, self.thumbs.get(&path), kind, 48.0);
                let width = (ui.available_width() - 170.0).max(80.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 44.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(RichText::new(&name).color(theme::ink())).truncate(),
                        )
                        .on_hover_text(&name);
                        theme::note(ui, &facts.join("  ·  "), theme::muted());
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, Icon::Close, "Delete").clicked() {
                        let target = path.clone();
                        self.ask = Some(Question {
                            title: tr("Delete this file?").into(),
                            text: trf("{} will be deleted from the disk.", &[&name]),
                            yes: "Delete",
                            action: Box::new(move |app| app.delete_output(target)),
                        });
                    }
                    if theme::secondary(ui, "Open").clicked() {
                        if kind == "model" {
                            self.open_in_blender(path.clone());
                        } else {
                            self.open_output(path.clone());
                        }
                    }
                });
            });
        });
        theme::separator(ui);
    }

    pub fn outputs_page(&mut self, ui: &mut Ui) {
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                theme::choice(
                    ui,
                    &mut self.output_kind,
                    &[
                        ("", "All"),
                        ("image", "Pictures"),
                        ("audio", "Sound"),
                        ("video", "Video"),
                        ("model", "3D models"),
                        ("text", "Text"),
                    ],
                );
                if theme::secondary(ui, "Open the folder").clicked() {
                    let folder = self.data_dir.join("outputs");
                    let _ = std::fs::create_dir_all(&folder);
                    if let Err(error) = lw_engine::open::path(&folder) {
                        self.say(error);
                    }
                }
            });
            theme::separator(ui);
            let wanted = self.output_kind.clone();
            let rows: Vec<Value> = self
                .outputs
                .iter()
                .filter(|row| {
                    let kind = row["kind"].as_str().unwrap_or("");
                    match wanted.as_str() {
                        "" => true,
                        "text" => !matches!(kind, "image" | "audio" | "video" | "model"),
                        other => kind == other,
                    }
                })
                .cloned()
                .collect();
            if rows.is_empty() {
                theme::empty(
                    ui,
                    Icon::Outputs,
                    "Nothing yet. Your results will be kept here.",
                );
            }
            for row in &rows {
                self.output_row(ui, row);
            }
        });
    }

    // ----------------------------------------------------------- models ---

    pub fn models_page(&mut self, ui: &mut Ui) {
        theme::choice(
            ui,
            &mut self.models_view,
            &[
                ("installed", "On this computer"),
                ("catalogue", "Catalogue"),
                ("engines", "Engines"),
                ("own", "Another model"),
            ],
        );
        ui.add_space(6.0);
        self.downloads_card(ui);
        match self.models_view.as_str() {
            "catalogue" => self.catalogue_view(ui),
            "engines" => self.engines_view(ui),
            "own" => self.own_view(ui),
            _ => self.installed_view(ui),
        }
    }

    fn downloads_card(&mut self, ui: &mut Ui) {
        if self.downloads.is_empty() {
            return;
        }
        let mut stop = None;
        theme::section(ui, "Downloading", "", |ui| {
            let rows: Vec<_> = self
                .downloads
                .iter()
                .map(|(key, d)| (key.clone(), d.label.clone(), d.percent, d.problem.clone()))
                .collect();
            for (key, label, percent, problem) in rows {
                ui.push_id(&key, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&label).color(theme::ink())).truncate(),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let name = if problem.is_some() { "Close" } else { "Stop" };
                            if theme::secondary(ui, name).clicked() {
                                stop = Some(key.clone());
                            }
                            if problem.is_none() {
                                ui.label(progress_text(percent));
                            }
                        });
                    });
                    if problem.is_none() {
                        ui.add(
                            egui::ProgressBar::new(percent as f32 / 100.0)
                                .desired_height(8.0)
                                .fill(theme::accent()),
                        );
                    }
                    self.problem(ui, problem.as_ref());
                });
            }
        });
        if let Some(key) = stop {
            self.cancel_download(&key);
        }
    }

    fn installed_view(&mut self, ui: &mut Ui) {
        theme::card(ui, |ui| {
            let rows: Vec<Value> = self
                .models
                .iter()
                .filter(|m| m["installed"] == true)
                .cloned()
                .collect();
            if rows.is_empty() {
                theme::empty(ui, Icon::Models, "No model on this computer yet.");
                ui.vertical_centered(|ui| {
                    if theme::primary(ui, "Open the catalogue").clicked() {
                        self.models_view = "catalogue".into();
                    }
                });
                return;
            }
            for row in &rows {
                let id = row["id"].as_str().unwrap_or("").to_string();
                let facts = [
                    tr(kind_name(row["kind"].as_str().unwrap_or(""))).to_string(),
                    fmt_size(row["size_bytes"].as_u64().unwrap_or(0)),
                ];
                ui.push_id(&id, |ui| {
                    two_lines(ui, &id, &facts.join("  ·  "), |ui| {
                        if theme::danger(ui, "Remove").clicked() {
                            let target = id.clone();
                            self.ask = Some(Question {
                                title: tr("Remove this model?").into(),
                                text: trf(
                                    "{} will be deleted from the disk. You can download it again later.",
                                    &[&id],
                                ),
                                yes: "Remove",
                                action: Box::new(move |app| app.remove_model(target)),
                            });
                        }
                    });
                });
                theme::separator(ui);
            }
            if theme::secondary(ui, "Open the folder").clicked() {
                if let Some(folder) = &self.started.models_dir {
                    if let Err(error) = lw_engine::open::path(folder) {
                        self.say(error);
                    }
                }
            }
        });
    }

    fn catalogue_view(&mut self, ui: &mut Ui) {
        theme::card(ui, |ui| {
            theme::hint(
                ui,
                "These models work in Lenswright as they are. Every download is checked against its published checksum.",
            );
            ui.add_space(4.0);
            theme::choice(ui, &mut self.category, &KINDS);
            theme::separator(ui);
            let rows: Vec<Value> = self
                .catalogue
                .iter()
                .filter(|m| self.category.is_empty() || m["kind"] == self.category.as_str())
                .cloned()
                .collect();
            if rows.is_empty() {
                theme::empty(ui, Icon::Models, "No model here.");
            }
            for row in &rows {
                let id = row["id"].as_str().unwrap_or("").to_string();
                let name = row["name"].as_str().unwrap_or(&id).to_string();
                let facts = [
                    tr(kind_name(row["kind"].as_str().unwrap_or(""))).to_string(),
                    fmt_size(row["size_bytes"].as_u64().unwrap_or(0)),
                    trf(
                        "needs {} GB of memory",
                        &[&row["ram_gb"].as_u64().unwrap_or(1).to_string()],
                    ),
                    row["license"].as_str().unwrap_or("").to_string(),
                ];
                ui.push_id(&id, |ui| {
                    two_lines(ui, &name, &facts.join("  ·  "), |ui| {
                        if row["installed"] == true {
                            theme::badge(ui, "Installed", theme::ok());
                        } else if let Some(percent) = self.model_progress(&id) {
                            ui.spinner();
                            ui.label(progress_text(percent));
                        } else if self.downloads.get(&id).is_some_and(|d| d.problem.is_none()) {
                            ui.spinner();
                        } else if theme::secondary(ui, "Download").clicked() {
                            self.download_ready(&id, &name);
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if row["recommended"] == true {
                            theme::badge(ui, "Recommended", theme::accent());
                        }
                        let note = row["note"]
                            .as_str()
                            .or_else(|| row["notes"].as_str())
                            .unwrap_or("");
                        if !note.is_empty() {
                            theme::hint(ui, note);
                        }
                    });
                    let description = row["description"].as_str().unwrap_or("").trim();
                    let use_for = row["use_for"].as_str().unwrap_or("").trim();
                    let languages = row["languages"].as_str().unwrap_or("").trim();
                    // The built-in list says the same in both; the note is translated.
                    if !description.is_empty() && row["note"] != description {
                        ui.label(
                            egui::RichText::new(description)
                                .size(theme::FS_XS)
                                .color(theme::ink()),
                        );
                    }
                    if !use_for.is_empty() {
                        theme::hint(ui, &format!("Good for: {use_for}"));
                    }
                    if !languages.is_empty() {
                        theme::hint(ui, &format!("Languages: {languages}"));
                    }
                });
                theme::separator(ui);
            }
        });
    }

    fn engines_view(&mut self, ui: &mut Ui) {
        theme::section(
            ui,
            "Engines",
            "Programs that run the models. Each is downloaded from its authors and checked before use.",
            |ui| {
                let rows = self.engines.clone();
                if rows.is_empty() {
                    theme::empty(ui, Icon::Models, "The list of engines is not available.");
                }
                for row in &rows {
                    self.engine_row(ui, row);
                    theme::separator(ui);
                }
            },
        );
    }

    fn engine_row(&mut self, ui: &mut Ui, row: &Value) {
        let id = row["id"].as_str().unwrap_or("").to_string();
        let installed = row["installed"] == true;
        let variants: Vec<(String, String)> = row["variants"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| {
                let id = v["id"].as_str().unwrap_or("").to_string();
                let label = format!(
                    "{}  ({})",
                    v["label"].as_str().unwrap_or(&id),
                    fmt_size(v["size_bytes"].as_u64().unwrap_or(0))
                );
                (id, label)
            })
            .collect();
        let progress = self.engine_progress(&id);
        let mut facts = vec![
            tr(engine_purpose(&id)).to_string(),
            row["version"].as_str().unwrap_or("").to_string(),
        ];
        if let Some(license) = row["license"].as_str() {
            facts.push(license.to_string());
        }
        ui.push_id(&id, |ui| {
            two_lines(ui, engine_name(&id), &facts.join("  ·  "), |ui| {
                if let Some(percent) = progress {
                    ui.spinner();
                    ui.label(progress_text(percent));
                } else if installed {
                    if theme::danger(ui, "Remove").clicked() {
                        let target = id.clone();
                        self.ask = Some(Question {
                            title: tr("Remove this engine?").into(),
                            text: tr(
                                "Pages that need it will not work until you download it again.",
                            )
                            .into(),
                            yes: "Remove",
                            action: Box::new(move |app| app.remove_engine(target)),
                        });
                    }
                } else if !variants.is_empty() && theme::secondary(ui, "Download").clicked() {
                    let variant = self.engine_choice.get(&id).cloned().unwrap_or_default();
                    self.install_engine(&id, variant);
                }
            });
            if installed {
                theme::badge(ui, "Installed", theme::ok());
            } else if variants.is_empty() {
                theme::hint(ui, "Its authors do not offer it for this system.");
            } else if variants.len() > 1 {
                // Usually the recommended one is right; the choice is there
                // for a different graphics card.
                let recommended = row["recommended_variant"].as_str().unwrap_or("");
                let value = self
                    .engine_choice
                    .entry(id.clone())
                    .or_insert_with(|| recommended.to_string());
                theme::dropdown(ui, "Version for", value, "Recommended", &variants);
            }
            let problem = self
                .engine_jobs
                .get(&id)
                .and_then(|job| job.problem.clone());
            self.problem(ui, problem.as_ref());
        });
    }

    fn own_view(&mut self, ui: &mut Ui) {
        theme::section(
            ui,
            "Add by address",
            "For people who know which model they want. It must be a file the engines can open (GGUF, safetensors or a Whisper .bin).",
            |ui| {
                theme::text_field(
                    ui,
                    "Web address of the file, or the Hugging Face name owner/model",
                    &mut self.add_address,
                    "https://…",
                    1,
                    false,
                );
                theme::field(ui, "What the model is for");
                theme::choice(
                    ui,
                    &mut self.add_kind,
                    &[
                        ("image", "Making pictures"),
                        ("audio", "Speech to text"),
                        ("vlm", "Describing pictures"),
                        ("upscale", "Enlarging"),
                    ],
                );
                ui.add_space(6.0);
                let ready = !self.add_address.trim().is_empty();
                if ui
                    .add_enabled_ui(ready, |ui| theme::primary(ui, "Download"))
                    .inner
                    .clicked()
                {
                    let address = std::mem::take(&mut self.add_address);
                    self.download_own(address);
                }
            },
        );
        theme::section(
            ui,
            "Search Hugging Face",
            "The words you search for are sent to huggingface.co.",
            |ui| {
                let field = theme::text_field(
                    ui,
                    "Name of the model",
                    &mut self.hub_query,
                    "whisper ggml",
                    1,
                    false,
                );
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                match run_button(ui, "Search", &self.hub) {
                    Press::Start => self.search_hub(),
                    Press::Stop => self.hub.cancel(),
                    Press::None if enter => self.search_hub(),
                    Press::None => {}
                }
                let problem = self.hub.problem.clone();
                self.problem(ui, problem.as_ref());
                let mut chosen = None;
                if let Some(rows) = &self.hub.result {
                    if rows.is_empty() {
                        theme::hint(ui, "Nothing was found.");
                    }
                    for row in rows {
                        let id = row["id"].as_str().unwrap_or("");
                        let facts = trf(
                            "downloaded {} times",
                            &[&row["downloads"].as_u64().unwrap_or(0).to_string()],
                        );
                        ui.push_id(id, |ui| {
                            two_lines(ui, id, &facts, |ui| {
                                if theme::secondary(ui, "Choose").clicked() {
                                    chosen = Some(id.to_string());
                                }
                            });
                        });
                        theme::separator(ui);
                    }
                }
                if let Some(id) = chosen {
                    self.add_address = id;
                    self.say(tr("Now choose what the model is for and download it."));
                }
            },
        );
    }

    // ------------------------------------------------------------ tasks ---

    pub fn tasks_page(&mut self, ui: &mut Ui) {
        self.setup(ui, "whisper-cpp", AUDIO_KINDS, "Whisper model");
        if self.new_task.open {
            self.task_form(ui);
        }
        theme::section(
            ui,
            "Your tasks",
            "A task looks into a folder and turns new recordings into text. It runs only while Lenswright is open or in the tray.",
            |ui| {
                let rows = self.tasks.clone();
                if rows.is_empty() {
                    theme::empty(ui, Icon::Tasks, "No task yet.");
                }
                for row in &rows {
                    self.task_row(ui, row);
                    theme::separator(ui);
                }
                if !self.new_task.open && theme::primary(ui, "New task").clicked() {
                    self.new_task.open = true;
                }
            },
        );
    }

    fn task_row(&mut self, ui: &mut Ui, row: &Value) {
        let id = row["id"].as_str().unwrap_or("").to_string();
        let name = row["name"].as_str().unwrap_or("").to_string();
        let mut enabled = row["enabled"] != false;
        let running = row["running"] == true || self.running_task.as_ref() == Some(&id);
        let mut facts = vec![schedule_text(&row["schedule"])];
        if let Some(time) = row["last_run"].as_f64().and_then(clock) {
            facts.push(trf("last run {}", &[&time]));
        }
        if let Some(time) = row["next_run"]
            .as_f64()
            .filter(|t| *t > 0.0)
            .and_then(clock)
        {
            if enabled {
                facts.push(trf("next run {}", &[&time]));
            }
        }
        ui.push_id(&id, |ui| {
            if theme::toggle(ui, &name, &facts.join("  ·  "), &mut enabled) {
                self.set_task_enabled(id.clone(), enabled);
            }
            if let Some(text) = crate::app::task_problem(&row["last_result"]) {
                theme::note(ui, &text, theme::err());
            }
            ui.horizontal(|ui| {
                if running {
                    ui.spinner();
                    ui.label(tr("Running…"));
                } else if theme::secondary(ui, "Run now").clicked() {
                    self.run_task(id.clone());
                }
                if theme::danger(ui, "Delete").clicked() {
                    let target = id.clone();
                    self.ask = Some(Question {
                        title: tr("Delete this task?").into(),
                        text: trf("{} will no longer run. Your files stay.", &[&name]),
                        yes: "Delete",
                        action: Box::new(move |app| app.delete_task(target)),
                    });
                }
            });
        });
    }

    fn task_form(&mut self, ui: &mut Ui) {
        theme::section(ui, "New task", "", |ui| {
            let form = &mut self.new_task;
            theme::text_field(ui, "Name (optional)", &mut form.name, "Meetings", 1, false);
            folder_field(
                ui,
                "Folder with recordings",
                &mut form.folder,
                "D:\\Recordings",
            );
            folder_field(
                ui,
                "Where to save the texts (empty: Outputs)",
                &mut form.save_to,
                "",
            );
            theme::dropdown(
                ui,
                "Language of the recording",
                &mut form.language,
                "",
                &language_options(),
            );
            theme::field(ui, "When");
            theme::choice(
                ui,
                &mut form.schedule,
                &[
                    ("daily", "Every day"),
                    ("interval", "Repeatedly"),
                    ("manual", "Only when I start it"),
                ],
            );
            match form.schedule.as_str() {
                "daily" => {
                    theme::number(ui, "Hour", "", &mut form.hour, 0..=23, 0.1);
                    theme::number(ui, "Minute", "", &mut form.minute, 0..=59, 0.2);
                }
                "interval" => {
                    theme::number(
                        ui,
                        "Every how many minutes",
                        "",
                        &mut form.every,
                        5..=1440,
                        1.0,
                    );
                }
                _ => {}
            }
            theme::toggle(
                ui,
                "Tidy the text with a language model",
                "Uses the text model from Settings. With an online service the text leaves this computer.",
                &mut form.clean_up,
            );
            if form.clean_up {
                theme::text_field(
                    ui,
                    "What to do with the text",
                    &mut form.instruction,
                    "Correct mistakes and write a short summary.",
                    2,
                    false,
                );
            }
            theme::toggle(
                ui,
                "Delete the recording afterwards",
                "Only after its text is saved. This cannot be undone.",
                &mut form.delete_source,
            );
            let problem = self.create_task.problem.clone();
            self.problem(ui, problem.as_ref());
            ui.horizontal(|ui| {
                if self.create_task.busy() {
                    ui.spinner();
                } else if theme::primary(ui, "Save the task").clicked() {
                    self.add_task();
                }
                if theme::secondary(ui, "Cancel").clicked() {
                    self.new_task = Default::default();
                    self.create_task = Default::default();
                }
            });
        });
    }
}

/// A name with facts under it on the left, buttons on the right.
fn two_lines(ui: &mut Ui, name: &str, facts: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // First the right side, so the text knows how much room is left.
            add(ui);
            ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(egui::Label::new(RichText::new(name).color(theme::ink())).wrap());
                theme::note(ui, facts, theme::muted());
            });
        });
    });
}

/// The name in a row that is filled from the right.
fn name_of_row(ui: &mut Ui, name: &str) {
    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
        ui.add(egui::Label::new(RichText::new(tr(name)).color(theme::ink())).wrap());
    });
}

fn engine_purpose(id: &str) -> &'static str {
    match id {
        "sd-cpp" => "Pictures",
        "llama-cpp" => "Describing pictures",
        "whisper-cpp" => "Speech to text",
        "sand3d" => "3D models in Blender",
        "sculta" => "3D models without Blender",
        _ => "Sound and video files",
    }
}

fn schedule_text(schedule: &Value) -> String {
    match schedule["type"].as_str().unwrap_or("") {
        "daily" => {
            let hour = schedule["hour"].as_u64().unwrap_or(0);
            let minute = schedule["minute"].as_u64().unwrap_or(0);
            trf("every day at {}", &[&format!("{hour}:{minute:02}")])
        }
        "interval" => trf(
            "every {} min",
            &[&schedule["minutes"].as_u64().unwrap_or(0).to_string()],
        ),
        _ => tr("only by hand").to_string(),
    }
}

/// Local date and time of a Unix time.
fn clock(seconds: f64) -> Option<String> {
    let time = chrono::DateTime::from_timestamp(seconds as i64, 0)?;
    Some(
        time.with_timezone(&chrono::Local)
            .format("%d.%m. %H:%M")
            .to_string(),
    )
}
