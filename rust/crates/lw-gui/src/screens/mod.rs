//! The pages, and the pieces they share.

mod convert;
mod library;
mod model3d;
mod pictures;
mod settings;
mod sound;

use std::path::PathBuf;

use egui::{RichText, Ui};

use crate::api::Problem;
use crate::app::{engine_name, file_name, progress_text, App, Job, Picture, Tab};
use crate::i18n::{tr, tr_filled, trf};
use crate::theme::{self, Icon};

impl App {
    pub fn page(&mut self, ui: &mut Ui) {
        match self.tab {
            Tab::Overview => self.overview_page(ui),
            Tab::Generate => self.generate_page(ui),
            Tab::Edit => self.edit_page(ui),
            Tab::Upscale => self.upscale_page(ui),
            Tab::Caption => self.caption_page(ui),
            Tab::Transcribe => self.transcribe_page(ui),
            Tab::Voice => self.voice_page(ui),
            Tab::Convert => self.convert_page(ui),
            Tab::Model3d => self.model3d_page(ui),
            Tab::Outputs => self.outputs_page(ui),
            Tab::Models => self.models_page(ui),
            Tab::Tasks => self.tasks_page(ui),
            Tab::Settings => self.settings_page(ui),
        }
    }

    /// What has to be downloaded before a page can work, with the buttons to
    /// do it. Shows nothing when everything is there.
    fn setup(&mut self, ui: &mut Ui, engine: &str, kinds: &[&str], what: &str) {
        let has_engine = self.has_engine(engine);
        // Before the first answer nothing is known.
        let has_model =
            kinds.is_empty() || self.settings.is_null() || !self.models_of(kinds).is_empty();
        if has_engine && has_model {
            return;
        }
        theme::section(ui, "Download this first", "", |ui| {
            theme::hint(
                ui,
                "Lenswright works on this computer, so it needs a program (engine) and a model on the disk. You download each only once.",
            );
            ui.add_space(4.0);
            let job = self.engine_jobs.get(engine);
            let progress = self.engine_progress(engine);
            let problem = job.and_then(|job| job.problem.clone());
            let mut install = false;
            step(
                ui,
                has_engine,
                &trf("Engine {}", &[engine_name(engine)]),
                |ui| {
                    if let Some(percent) = progress {
                        ui.spinner();
                        ui.label(progress_text(percent));
                    } else if theme::primary(ui, "Download the engine").clicked() {
                        install = true;
                    }
                },
            );
            if install {
                self.install_engine(engine, String::new());
            }
            self.problem(ui, problem.as_ref());
            if !kinds.is_empty() {
                step(ui, has_model, tr(what), |ui| {
                    if theme::secondary(ui, "Choose a model").clicked() {
                        self.show_catalogue(kinds);
                    }
                });
            }
        });
    }

    /// Open the catalogue at models that fit a page.
    fn show_catalogue(&mut self, kinds: &[&str]) {
        self.models_view = "catalogue".into();
        self.category = match kinds.first().copied() {
            Some("image") => "image",
            Some("audio") => "audio",
            _ => "vlm",
        }
        .into();
        self.open(Tab::Models);
    }

    /// A problem in plain words, with the button that solves it when a
    /// download is what is missing.
    fn problem(&mut self, ui: &mut Ui, problem: Option<&Problem>) {
        let Some(problem) = problem else { return };
        egui::Frame::none()
            .fill(theme::mix(theme::surface(), theme::err(), 0.10))
            .stroke(egui::Stroke::new(
                1.0_f32,
                theme::mix(theme::surface(), theme::err(), 0.5),
            ))
            .rounding(theme::RADIUS_CTRL)
            .inner_margin(egui::Margin::symmetric(12.0, 10.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(18.0), egui::Sense::hover());
                    theme::paint_icon(ui.painter(), rect, Icon::Warning, theme::err());
                    ui.vertical(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(tr_filled(&problem.text)).color(theme::ink()),
                            )
                            .wrap(),
                        );
                        match &problem.missing {
                            Some((kind, id)) if kind == "engine" => {
                                let coming = self.engine_progress(id).is_some();
                                if coming {
                                    ui.spinner();
                                } else if theme::secondary(ui, "Download the engine").clicked() {
                                    self.install_engine(id, String::new());
                                }
                            }
                            Some((_, id)) => {
                                if theme::secondary(ui, "Choose a model").clicked() {
                                    let kinds: &[&str] = match id.as_str() {
                                        "image" => &["image"],
                                        "audio" => &["audio"],
                                        "tts" => &["tts"],
                                        _ => &["vlm"],
                                    };
                                    self.show_catalogue(kinds);
                                }
                            }
                            None => {}
                        }
                    });
                });
            });
        ui.add_space(6.0);
    }
}

/// A tick, what it is about, and what to do while it is not done.
fn step(ui: &mut Ui, done: bool, name: &str, action: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(22.0, 32.0), egui::Sense::hover());
        let c = rect.center();
        if done {
            ui.painter().circle_filled(c, 9.0, theme::ok());
            let line = egui::Stroke::new(2.0_f32, theme::surface());
            let points = vec![
                c + egui::vec2(-4.0, 0.0),
                c + egui::vec2(-1.0, 3.0),
                c + egui::vec2(4.5, -3.5),
            ];
            ui.painter().add(egui::Shape::line(points, line));
        } else {
            ui.painter()
                .circle_stroke(c, 8.5, egui::Stroke::new(1.5_f32, theme::border_strong()));
        }
        ui.label(RichText::new(name).color(theme::ink()));
        if done {
            ui.label(RichText::new(tr("Ready")).color(theme::ok()));
        } else {
            action(ui);
        }
    });
}

#[derive(PartialEq)]
enum Press {
    None,
    Start,
    Stop,
}

/// The main button of a page. While the job runs it shows the time and a way
/// to stop it.
fn run_button<T>(ui: &mut Ui, name: &str, job: &Job<T>) -> Press {
    // In a row this space would push the button to the right.
    let below = ui.layout().is_vertical();
    if below {
        ui.add_space(6.0);
    }
    let mut press = Press::None;
    if job.busy() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(trf("Working… {} s", &[&job.seconds().to_string()]));
            if theme::secondary(ui, "Stop").clicked() {
                press = Press::Stop;
            }
        });
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(500));
    } else if theme::primary(ui, name).clicked() {
        press = Press::Start;
    }
    if below {
        ui.add_space(2.0);
    }
    press
}

/// Choose a file; dropping it on the window does the same.
fn file_field(
    ui: &mut Ui,
    name: &str,
    file: &mut Option<PathBuf>,
    kind: &str,
    extensions: &[&str],
) -> bool {
    file_input_field(ui, name, file, kind, extensions, false)
}

/// Choose a file or a whole folder (all supported files inside are processed).
fn file_or_folder_field(
    ui: &mut Ui,
    name: &str,
    file: &mut Option<PathBuf>,
    kind: &str,
    extensions: &[&str],
) -> bool {
    file_input_field(ui, name, file, kind, extensions, true)
}

fn file_input_field(
    ui: &mut Ui,
    name: &str,
    file: &mut Option<PathBuf>,
    kind: &str,
    extensions: &[&str],
    allow_folder: bool,
) -> bool {
    let before = file.clone();
    theme::field(ui, name);
    ui.horizontal_wrapped(|ui| {
        if theme::secondary(ui, "Choose a file").clicked() {
            let chosen = native_dialog::FileDialogBuilder::default()
                .set_title(tr(name))
                .add_filter(tr(kind), extensions)
                .open_single_file()
                .show();
            if let Ok(Some(path)) = chosen {
                *file = Some(path);
            }
        }
        if allow_folder && theme::secondary(ui, "Choose a folder").clicked() {
            let chosen = native_dialog::FileDialogBuilder::default()
                .set_title(tr(name))
                .open_single_dir()
                .show();
            if let Ok(Some(path)) = chosen {
                *file = Some(path);
            }
        }
        match file.as_deref() {
            Some(path) => {
                let label = if path.is_dir() {
                    format!("{} ({})", file_name(path), tr("folder"))
                } else {
                    file_name(path)
                };
                ui.add(egui::Label::new(RichText::new(&label).color(theme::ink())).truncate());
                if theme::icon_button(ui, Icon::Close, "Remove the file").clicked() {
                    *file = None;
                }
            }
            None => theme::hint(ui, "or drop it on this window"),
        }
    });
    *file != before
}

/// Collect supported files from a file or folder selection.
pub(crate) fn collect_input_files(path: &PathBuf, extensions: &[&str]) -> Vec<PathBuf> {
    if path.is_file() {
        return vec![path.clone()];
    }
    let mut out = Vec::new();
    collect_files_rec(path, extensions, &mut out);
    out.sort();
    out
}

fn collect_files_rec(dir: &PathBuf, extensions: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_files_rec(&path, extensions, out);
        } else if path.is_file() && has_ext(&path, extensions) {
            out.push(path);
        }
    }
}

fn has_ext(path: &std::path::Path, extensions: &[&str]) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext))
}

/// Choose a folder. `value` can also be typed.
fn folder_field(ui: &mut Ui, name: &str, value: &mut String, placeholder: &str) -> bool {
    let mut changed = theme::text_field(ui, name, value, placeholder, 1, false).lost_focus();
    if theme::secondary(ui, "Choose a folder").clicked() {
        let chosen = native_dialog::FileDialogBuilder::default()
            .set_title(tr(name))
            .open_single_dir()
            .show();
        if let Ok(Some(path)) = chosen {
            *value = path.display().to_string();
            changed = true;
        }
    }
    changed
}

/// The finished picture. Returns whether it should be saved.
fn picture_result(ui: &mut Ui, job: &Job<Picture>) -> bool {
    let Some(picture) = &job.result else {
        theme::card(ui, |ui| {
            theme::empty(ui, Icon::Image, "The picture will appear here.");
        });
        return false;
    };
    theme::section(ui, "Result", "", |ui| {
        let width = ui.available_width();
        let size = picture.texture.size_vec2();
        let scale = (width / size.x).min(560.0 / size.y).min(1.0);
        ui.add(egui::Image::new((picture.texture.id(), size * scale)).rounding(theme::RADIUS_CTRL));
        theme::note(ui, &picture.info, theme::muted());
        ui.horizontal_wrapped(|ui| {
            for other in &picture.more {
                let size = other.size_vec2();
                let scale = (200.0 / size.x.max(size.y)).min(1.0);
                ui.add(egui::Image::new((other.id(), size * scale)).rounding(theme::RADIUS_CTRL));
            }
        });
        theme::hint(ui, "It is already kept in Outputs.");
        theme::secondary(ui, "Save a copy").clicked()
    })
}
