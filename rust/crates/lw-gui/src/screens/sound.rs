//! Speech to text and text to speech.

use egui::{RichText, Ui};

use super::{file_or_folder_field, run_button, Press};
use crate::app::{
    file_name, source_name, speech_engine, speech_model_knows, App, Live, AUDIO_FILES, AUDIO_KINDS,
    COMPUTER_SOUND,
};
use crate::i18n::{tr, trf};
use crate::record::Source;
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

/// What is written so far.
fn live_text(ui: &mut Ui, live: &Live) {
    theme::section(ui, "Written so far", "", |ui| {
        if !live.name.is_empty() {
            theme::note(ui, &live.name, theme::muted());
        }
        ui.horizontal(|ui| {
            if live.percent == 0 {
                ui.label(tr("Preparing…"));
            } else {
                ui.label(format!("{} %", live.percent));
            }
            ui.add(
                egui::ProgressBar::new(live.percent as f32 / 100.0)
                    .desired_height(8.0)
                    .fill(theme::accent()),
            );
        });
        written(ui, &live.text);
    });
}

fn written(ui: &mut Ui, text: &str) {
    egui::ScrollArea::vertical()
        .id_salt("live")
        .max_height(420.0)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(text).size(theme::FS_MD).color(theme::ink())).wrap(),
            );
        });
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
                        egui::Label::new(
                            RichText::new(text).size(theme::FS_MD).color(theme::ink()),
                        )
                        .wrap(),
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
                    let formats = [
                        ("both", format!("{} + SRT", tr("Text"))),
                        ("txt", format!("{} (TXT)", tr("Text"))),
                        ("md", "Markdown (MD)".to_string()),
                        ("srt", format!("{} (SRT)", tr("Subtitles"))),
                        ("vtt", format!("{} (VTT)", tr("Subtitles"))),
                    ]
                    .map(|(id, name)| (id.to_string(), name));
                    theme::dropdown(ui, "Save as", &mut app.tr_format, "", &formats);
                    if !speech_model_knows(&app.audio_model, &app.tr_language) {
                        theme::note(
                            ui,
                            "Qwen3-ASR does not know this language and writes it in a similar one. Choose Whisper.",
                            theme::warn(),
                        );
                    }
                    match run_button(ui, "Write it down", &app.transcribe) {
                        Press::Start => app.run_transcribe(),
                        Press::Stop => app.stop_transcribe(),
                        Press::None => {}
                    }
                    let problem = app.transcribe.problem.clone();
                    app.problem(ui, problem.as_ref());
                });
                app.record_section(ui);
            },
            |ui| {
                let app = &mut **app.borrow_mut();
                if let Some(recording) = app.recording.as_ref().filter(|r| r.live) {
                    theme::section(ui, "Written so far", "", |ui| {
                        if recording.text.is_empty() {
                            theme::hint(ui, "A new part appears every few seconds.");
                        }
                        written(ui, &recording.text);
                    });
                    return;
                }
                if let Some(live) = app.tr_live.as_ref().filter(|_| app.transcribe.busy()) {
                    live_text(ui, live);
                    return;
                }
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

    fn record_section(&mut self, ui: &mut Ui) {
        let note =
            "The sound and the text are saved in Outputs. Record other people only if they agree.";
        theme::section(ui, "Record", note, |ui| {
            if let Some(recording) = &self.recording {
                let time = recording.ended.unwrap_or_else(|| recording.since.elapsed());
                let time = format!("{}:{:02}", time.as_secs() / 60, time.as_secs() % 60);
                let level = recording
                    .sources
                    .iter()
                    .map(|s| s.level.load(std::sync::atomic::Ordering::Relaxed))
                    .max()
                    .unwrap_or(0);
                let ended = recording.ended.is_some();
                let mut stop = false;
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(if ended {
                        tr("Writing down the rest…").to_string()
                    } else {
                        trf("Recording… {}", &[&time])
                    });
                    stop = theme::secondary(ui, "Stop").clicked();
                });
                if !ended {
                    // A square root, so that quiet speech is seen too.
                    let level = (level as f32 / 32_768.0).sqrt();
                    ui.add(
                        egui::ProgressBar::new(level)
                            .desired_height(8.0)
                            .fill(theme::accent()),
                    );
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
                if stop {
                    self.stop_recording();
                }
            } else {
                theme::toggle(
                    ui,
                    source_name(Source::Microphone),
                    "The one chosen in the system settings.",
                    &mut self.rec_microphone,
                );
                if COMPUTER_SOUND {
                    theme::toggle(
                        ui,
                        source_name(Source::Computer),
                        "What is being played, for example the others in a call.",
                        &mut self.rec_computer,
                    );
                }
                if self.can_write_live() {
                    theme::toggle(
                        ui,
                        "Write it down while recording",
                        "Uses the language and the model chosen above.",
                        &mut self.rec_live,
                    );
                } else {
                    theme::hint(
                        ui,
                        "Only the sound is saved: writing while recording needs a Whisper model.",
                    );
                }
                ui.add_space(6.0);
                if theme::primary(ui, "Record").clicked() {
                    self.start_recording();
                }
            }
            let problem = self.rec_problem.clone();
            self.problem(ui, problem.as_ref());
        });
    }

    pub fn voice_page(&mut self, ui: &mut Ui) {
        theme::section(
            ui,
            "Text",
            "The voices of your system work at once. More natural ones can be downloaded.",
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
                if theme::secondary(ui, "Get more voices").clicked() {
                    self.show_catalogue(&["tts"]);
                }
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
