//! Speech to text, text to speech and chat.

use egui::{RichText, Ui};

use super::{file_field, run_button, Press};
use crate::app::{file_name, App, AUDIO_FILES, AUDIO_KINDS, CHAT_KINDS};
use crate::i18n::tr;
use crate::theme::{self, Icon};

/// Languages of recordings, named in themselves.
pub const LANGUAGES: [(&str, &str); 12] = [
    ("auto", ""),
    ("sk", "Slovenčina"),
    ("cs", "Čeština"),
    ("en", "English"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pl", "Polski"),
    ("hu", "Magyar"),
    ("uk", "Українська"),
    ("ru", "Русский"),
];

pub fn language_options() -> Vec<(String, String)> {
    LANGUAGES
        .iter()
        .map(|(id, name)| {
            let name = if *id == "auto" {
                tr("Recognise by itself")
            } else {
                name
            };
            (id.to_string(), name.to_string())
        })
        .collect()
}

impl App {
    /// Finished text with copy and save.
    pub fn text_result(&mut self, ui: &mut Ui, text: Option<&str>, file: &str) {
        let Some(text) = text else {
            theme::card(ui, |ui| {
                theme::empty(ui, Icon::File, "The text will appear here.");
            });
            return;
        };
        theme::section(ui, "Result", "", |ui| {
            egui::ScrollArea::vertical()
                .id_salt("result")
                .max_height(420.0)
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(text).size(15.0).color(theme::ink())).wrap(),
                    );
                });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if theme::secondary(ui, "Copy").clicked() {
                    ui.output_mut(|out| out.copied_text = text.to_string());
                    self.say(tr("Copied"));
                }
                if theme::secondary(ui, "Save as text").clicked() {
                    self.save_file(text.as_bytes(), file, "Text");
                }
            });
        });
    }

    pub fn transcribe_page(&mut self, ui: &mut Ui) {
        self.setup(ui, "whisper-cpp", AUDIO_KINDS, "Whisper model");
        let app = std::cell::RefCell::new(&mut *self);
        theme::two_columns(
            ui,
            |ui| {
                let app = &mut **app.borrow_mut();
                theme::section(ui, "Recording", "", |ui| {
                    if file_field(
                        ui,
                        "Sound or video",
                        &mut app.tr_file,
                        "Sound and video",
                        AUDIO_FILES,
                    ) {
                        app.transcribe.problem = None;
                    }
                    theme::dropdown(
                        ui,
                        "Language of the recording",
                        &mut app.tr_language,
                        "",
                        &language_options(),
                    );
                    let models = app.models_of(AUDIO_KINDS);
                    theme::dropdown(
                        ui,
                        "Model",
                        &mut app.audio_model,
                        "No Whisper model yet",
                        &models,
                    );
                    match run_button(ui, "Write it down", &app.transcribe) {
                        Press::Start => app.run_transcribe(),
                        Press::Stop => app.transcribe.cancel(),
                        Press::None => {}
                    }
                    let problem = app.transcribe.problem.clone();
                    app.problem(ui, problem.as_ref());
                });
            },
            |ui| {
                let app = &mut **app.borrow_mut();
                let text = app.transcribe.result.clone();
                let name = app
                    .tr_file
                    .as_ref()
                    .and_then(|file| file.file_stem())
                    .map_or("transcript".into(), |stem| {
                        stem.to_string_lossy().into_owned()
                    });
                app.text_result(ui, text.as_deref(), &format!("{name}.txt"));
            },
        );
    }

    pub fn voice_page(&mut self, ui: &mut Ui) {
        theme::section(
            ui,
            "Text",
            "The voices of your system are used. Add more in the system settings.",
            |ui| {
                theme::text_field(
                    ui,
                    "Text to read",
                    &mut self.voice_text,
                    "Good morning, this is a test.",
                    5,
                    false,
                );
                let voices: Vec<(String, String)> = self
                    .voices
                    .iter()
                    .map(|(id, label)| (id.clone(), tr(label).to_string()))
                    .collect();
                theme::dropdown(ui, "Voice", &mut self.voice_name, "System voice", &voices);
                ui.add_space(6.0);
                theme::number(
                    ui,
                    "Speed",
                    "1 is the normal speed.",
                    &mut self.voice_speed,
                    0.5..=2.0,
                    0.05,
                );
                match run_button(ui, "Read aloud", &self.voice) {
                    Press::Start => self.run_voice(),
                    Press::Stop => self.voice.cancel(),
                    Press::None => {}
                }
                let problem = self.voice.problem.clone();
                self.problem(ui, problem.as_ref());
                if let Some(file) = self.voice.result.clone() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(file_name(&file)).color(theme::ink()));
                        if theme::secondary(ui, "Play").clicked() {
                            if let Err(error) = lw_engine::open::path(&file) {
                                self.say(error);
                            }
                        }
                    });
                }
            },
        );
    }

    pub fn chat_page(&mut self, ui: &mut Ui) {
        self.setup(ui, "llama-cpp", CHAT_KINDS, "Language model");
        theme::card(ui, |ui| {
            if self.chat_log.is_empty() {
                theme::empty(
                    ui,
                    Icon::Chat,
                    "Ask anything. The answer is made on this computer.",
                );
            }
            let mut save = None;
            egui::ScrollArea::vertical()
                .id_salt("chat")
                .max_height((ui.ctx().screen_rect().height() - 430.0).max(160.0))
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for (index, (user, text)) in self.chat_log.iter().enumerate() {
                        if message(ui, *user, text, index) {
                            save = Some(text.clone());
                        }
                    }
                });
            if let Some(text) = save {
                ui.output_mut(|out| out.copied_text = text);
                self.say(tr("Copied"));
            }
            let problem = self.chat.problem.clone().or(self.attach.problem.clone());
            self.problem(ui, problem.as_ref());
            if self.chat.problem.is_some() && theme::secondary(ui, "Try again").clicked() {
                self.ask_chat();
            }
            let field = theme::text_field(
                ui,
                "Message",
                &mut self.chat_input,
                "Write a message. Ctrl + Enter sends it.",
                3,
                false,
            );
            let send = field.has_focus()
                && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter));
            if let Some((name, _)) = self.chat_file.clone() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).color(theme::ink_soft()));
                    if theme::icon_button(ui, Icon::Close, "Remove the file").clicked() {
                        self.chat_file = None;
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                match run_button(ui, "Send", &self.chat) {
                    Press::Start => self.run_chat(),
                    Press::Stop => self.chat.cancel(),
                    Press::None if send => self.run_chat(),
                    Press::None => {}
                }
                if self.attach.busy() {
                    ui.spinner();
                } else if theme::secondary(ui, "Attach a document").clicked() {
                    let chosen = native_dialog::FileDialogBuilder::default()
                        .add_filter(tr("Documents"), ["pdf", "docx", "txt", "md", "csv", "json"])
                        .open_single_file()
                        .show();
                    if let Ok(Some(file)) = chosen {
                        self.attach_document(file);
                    }
                }
                if !self.chat_log.is_empty() && theme::secondary(ui, "New conversation").clicked() {
                    self.chat.cancel();
                    self.chat = Default::default();
                    self.chat_log.clear();
                }
            });
        });
        theme::section(ui, "Options", "", |ui| {
            let models = self.models_of(CHAT_KINDS);
            theme::dropdown(
                ui,
                "Model",
                &mut self.chat_model,
                "No language model yet",
                &models,
            );
            ui.add_space(6.0);
            theme::number(
                ui,
                "Longest answer",
                "In tokens. 100 tokens are about 60 words.",
                &mut self.chat_tokens,
                16..=8192,
                8.0,
            );
            theme::number(
                ui,
                "Creativity",
                "0 is matter-of-fact, 1 and more is freer.",
                &mut self.chat_temperature,
                0.0..=2.0,
                0.05,
            );
        });
    }
}

/// One message. Returns whether it should be copied.
fn message(ui: &mut Ui, user: bool, text: &str, index: usize) -> bool {
    let mut copy = false;
    egui::Frame::none()
        .fill(if user {
            theme::accent_bg()
        } else {
            theme::surface_alt()
        })
        .rounding(theme::RADIUS_CTRL)
        .inner_margin(egui::Margin::symmetric(12.0, 9.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.push_id(index, |ui| {
                ui.horizontal(|ui| {
                    let name = if user { "You" } else { "Model" };
                    ui.label(RichText::new(tr(name)).size(13.0).color(theme::muted()));
                    if !user {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            copy = theme::icon_button(ui, Icon::File, "Copy").clicked();
                        });
                    }
                });
                ui.add(egui::Label::new(RichText::new(text).color(theme::ink())).wrap());
            });
        });
    ui.add_space(4.0);
    copy
}
