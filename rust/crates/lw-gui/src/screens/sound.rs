//! Speech to text and text to speech.

use egui::{RichText, Ui};

use super::{file_or_folder_field, run_button, Press};
use crate::app::{file_name, speech_engine, speech_model_knows, App, AUDIO_FILES, AUDIO_KINDS};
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
        self.setup(
            ui,
            speech_engine(&self.audio_model),
            AUDIO_KINDS,
            "Whisper model",
        );
        let app = std::cell::RefCell::new(&mut *self);
        theme::two_columns(
            ui,
            |ui| {
                let app = &mut **app.borrow_mut();
                theme::section(ui, "Recording", "", |ui| {
                    if file_or_folder_field(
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
                    if !speech_model_knows(&app.audio_model, &app.tr_language) {
                        theme::note(
                            ui,
                            "Qwen3-ASR does not know this language and writes it in a similar one. Choose Whisper.",
                            theme::warn(),
                        );
                    }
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
}
