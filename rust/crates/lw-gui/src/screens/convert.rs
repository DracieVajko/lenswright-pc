//! Another file format, a part of a recording, facts about a file.

use egui::Ui;

use super::{file_field, run_button, Press};
use crate::app::{App, AUDIO_FILES, IMAGE_FILES};
use crate::theme::{self, Icon};

impl App {
    pub fn convert_page(&mut self, ui: &mut Ui) {
        self.setup(ui, "ffmpeg", &[], "");
        let app = std::cell::RefCell::new(&mut *self);
        theme::two_columns(
            ui,
            |ui| {
                let app = &mut **app.borrow_mut();
                theme::section(ui, "What to do", "", |ui| {
                    theme::choice(
                        ui,
                        &mut app.conv_mode,
                        &[
                            ("audio", "Sound"),
                            ("video", "Video"),
                            ("image", "Picture"),
                            ("extract", "Take the sound out"),
                            ("trim", "Cut out a part"),
                            ("info", "About the file"),
                        ],
                    );
                    let files: Vec<&str> = if app.conv_mode == "image" {
                        IMAGE_FILES.to_vec()
                    } else if app.conv_mode == "info" {
                        [AUDIO_FILES, IMAGE_FILES].concat()
                    } else {
                        AUDIO_FILES.to_vec()
                    };
                    if file_field(ui, "File", &mut app.conv_file, "Supported files", &files) {
                        app.convert.problem = None;
                    }
                    let formats = formats_of(&app.conv_mode);
                    if !formats.is_empty() {
                        if !formats.iter().any(|(id, _)| *id == app.conv_format) {
                            app.conv_format = formats[0].0.into();
                        }
                        let options: Vec<(String, String)> = formats
                            .iter()
                            .map(|(id, name)| (id.to_string(), name.to_string()))
                            .collect();
                        theme::dropdown(ui, "Format", &mut app.conv_format, "", &options);
                    }
                    if app.conv_mode == "trim" {
                        theme::number(
                            ui,
                            "From second",
                            "",
                            &mut app.conv_from,
                            0.0..=86_400.0,
                            1.0,
                        );
                        theme::number(ui, "To second", "", &mut app.conv_to, 0.0..=86_400.0, 1.0);
                    }
                    match run_button(ui, "Start", &app.convert) {
                        Press::Start => app.run_convert(),
                        Press::Stop => app.convert.cancel(),
                        Press::None => {}
                    }
                    let problem = app.convert.problem.clone();
                    app.problem(ui, problem.as_ref());
                });
            },
            |ui| {
                let app = &mut **app.borrow_mut();
                let Some((text, path)) = app.convert.result.clone() else {
                    theme::card(ui, |ui| {
                        theme::empty(ui, Icon::File, "The result will appear here.");
                    });
                    return;
                };
                theme::section(ui, "Result", "", |ui| {
                    theme::body(ui, &text);
                    if !path.is_empty() {
                        theme::hint(ui, "It is already kept in Outputs.");
                        if theme::secondary(ui, "Open").clicked() {
                            app.open_output(path);
                        }
                    }
                });
            },
        );
    }
}

/// Presets of the server with names that are the same in every language.
fn formats_of(mode: &str) -> &'static [(&'static str, &'static str)] {
    match mode {
        "audio" | "extract" => &[
            ("mp3-128", "MP3 128 kbps"),
            ("mp3-192", "MP3 192 kbps"),
            ("mp3-320", "MP3 320 kbps"),
            ("aac-192", "M4A (AAC) 192 kbps"),
            ("wav-16k", "WAV 16 kHz"),
            ("opus", "Opus"),
            ("flac", "FLAC"),
        ],
        "video" => &[
            ("mp4-h264", "MP4 (H.264)"),
            ("mp4-h265", "MP4 (H.265)"),
            ("mp4-small", "MP4 (H.264), min."),
            ("webm", "WebM"),
            ("gif", "GIF"),
        ],
        "image" => &[
            ("jpg-95", "JPG 95 %"),
            ("jpg-85", "JPG 85 %"),
            ("png", "PNG"),
            ("webp", "WebP"),
        ],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_knows_every_offered_format() {
        let known = lw_engine::ffmpeg::presets_json();
        for (mode, group) in [
            ("audio", "audio"),
            ("extract", "audio"),
            ("video", "video"),
            ("image", "image"),
        ] {
            for (id, _) in formats_of(mode) {
                let group = known[group].as_array().unwrap();
                assert!(group.iter().any(|p| p["id"] == *id), "{mode} {id}");
            }
        }
    }
}
