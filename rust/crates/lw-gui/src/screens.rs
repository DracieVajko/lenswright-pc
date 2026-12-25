//! All tab screens, styled after the WebUI (`pc/webui_unified.html`).

use std::path::PathBuf;

use egui::{RichText, TextureHandle, Ui};
use serde_json::Value;

use crate::app::{unix_now, App, EditMode};
use crate::theme::{self, BtnKind, Palette};

// ---------- small shared helpers ----------

/// One settings row: label on the left, control on the right.
fn param_row<R>(ui: &mut Ui, pal: &Palette, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0).color(pal.muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add)
            .inner
    })
    .inner
}

fn error_line(ui: &mut Ui, pal: &Palette, msg: &str) {
    ui.label(RichText::new(format!("⚠ {msg}")).size(12.0).color(pal.red));
}

pub fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

pub fn open_path(path: &std::path::Path) {
    let s = path.display().to_string();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(&s).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(&s).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(&s).spawn();
}

fn pick_file(title: &str, filter_name: &str, exts: &[&str]) -> Option<PathBuf> {
    native_dialog::FileDialogBuilder::default()
        .set_title(title)
        .add_filter(filter_name, exts)
        .open_single_file()
        .show()
        .ok()
        .flatten()
}

fn pick_audio() -> Option<PathBuf> {
    pick_file(
        "Pick an audio file",
        "Audio",
        &[
            "wav", "mp3", "m4a", "flac", "ogg", "opus", "aac", "mp4", "webm",
        ],
    )
}

fn pick_image() -> Option<PathBuf> {
    pick_file(
        "Pick an image",
        "Images",
        &["png", "jpg", "jpeg", "webp", "bmp"],
    )
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_string()
}

fn fmt_size(bytes: u64) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1000 {
        format!("{:.0} KB", bytes as f64 / 1000.0)
    } else {
        format!("{bytes} B")
    }
}

/// Human generation time: "37.2 s" under a minute, "1m 24s" above.
pub fn fmt_elapsed(secs: f64) -> String {
    if secs.is_nan() || secs <= 0.0 {
        return String::new();
    }
    if secs < 60.0 {
        format!("{secs:.1} s")
    } else {
        let total = secs.round() as u64;
        format!("{}m {:02}s", total / 60, total % 60)
    }
}

fn image_result_ui(ui: &mut Ui, pal: &Palette, tex: &TextureHandle, info: &str, b64: &str) -> bool {
    let size = tex.size_vec2();
    let avail_w = ui.available_width().min(512.0);
    let mut w = avail_w;
    let mut h = w * size.y / size.x.max(1.0);
    if h > 512.0 {
        h = 512.0;
        w = h * size.x / size.y.max(1.0);
    }
    ui.add(egui::Image::new((tex.id(), egui::vec2(w, h))).rounding(egui::Rounding::same(4.0)));
    ui.add_space(6.0);
    theme::hint(ui, pal, info);
    ui.add_space(4.0);
    let _ = b64;
    theme::btn(ui, pal, "Save image", BtnKind::Dl).clicked()
}

// ---------- Overview ----------

impl App {
    pub fn overview_ui(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let on_accent = pal.on_brand;
        let on_accent_dim = theme::mix(pal.brand_panel, pal.on_brand, 0.72);
        theme::hero(ui, &pal, |ui| {
            theme::eyebrow_color(ui, on_accent_dim, "System at a glance");
            ui.label(RichText::new("Overview").size(28.0).color(on_accent));
            ui.label(
                RichText::new("Live status read from this server on load and refresh.")
                    .size(13.0)
                    .color(on_accent_dim),
            );
        });
        ui.add_space(16.0);

        let image_models = self.models_of_kind(&["image"]);
        let installed = self
            .models
            .iter()
            .filter(|m| m["installed"].as_bool().unwrap_or(false))
            .count();
        // "Loaded now" comes from /v1/models/resident: what the lazy loader
        // holds right now, or None.
        let resident_rows: Vec<Value> = self
            .resident
            .as_ref()
            .and_then(|r| r["resident"].as_array().cloned())
            .unwrap_or_default();
        let (loaded_name, loaded_detail) = match resident_rows.first() {
            Some(r) => {
                let mut name = r["model"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| r["id"].as_str())
                    .unwrap_or("model")
                    .to_string();
                if resident_rows.len() > 1 {
                    name.push_str(&format!(" (+{})", resident_rows.len() - 1));
                }
                let mb = r["memory_mb"].as_u64().unwrap_or(0);
                let detail = if mb > 0 {
                    format!("Resident · ~{mb} MB")
                } else {
                    "Resident".to_string()
                };
                (name, detail)
            }
            None => ("None".to_string(), "No model loaded".to_string()),
        };

        theme::status_block(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                theme::eyebrow(ui, &pal, "Server status");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.server_ok {
                        theme::state_badge(ui, &pal, "Online", pal.ok);
                    } else {
                        theme::state_badge(ui, &pal, "Offline", pal.red);
                    }
                });
            });
            ui.add_space(6.0);
            let msg = if self.server_ok {
                format!(
                    "Server is online. {} image models are ready. A model is chosen when the render starts.",
                    image_models.len(),
                )
            } else {
                "Server is offline.".to_string()
            };
            ui.label(RichText::new(msg).size(14.0).color(pal.text));
        });
        ui.add_space(16.0);

        // 2x2 stat cards (same order and copy as the WebUI).
        let address = self.server.address.clone();
        let reach = if self.server.open_to_lan {
            "For other apps and the phone"
        } else {
            "For apps on this PC only"
        };
        let cards: [(&str, String, String); 4] = [
            (
                "Image models available",
                image_models.len().to_string(),
                "Ready to generate images".to_string(),
            ),
            (
                "Model for the next render",
                "On demand".to_string(),
                "Loaded when a job starts".to_string(),
            ),
            ("Loaded now", loaded_name, loaded_detail),
            ("API address", address, reach.to_string()),
        ];
        for pair in cards.chunks(2) {
            ui.columns(2, |cols| {
                for (i, (k, v, d)) in pair.iter().enumerate() {
                    let col = &mut cols[i];
                    theme::card(col, &pal, |ui| {
                        theme::eyebrow(ui, &pal, k);
                        ui.label(RichText::new(v).size(22.0).color(pal.text));
                        theme::hint(ui, &pal, d);
                    });
                }
            });
            ui.add_space(8.0);
        }
        ui.add_space(4.0);
        theme::hint(
            ui,
            &pal,
            "This panel explains what is ready to use. Other tabs keep the header clear.",
        );
        let _ = installed;
    }

    // ---------- Generate ----------

    pub fn generate_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = self.pal;
        let image_models = self.models_of_kind(&["image"]);
        // Catalogue image models that are not installed yet, so the picker
        // offers something to download instead of only an empty list.
        let installed_ids: Vec<String> = image_models.iter().map(|(id, _)| id.clone()).collect();
        let catalogue_image: Vec<(String, String)> = self
            .catalogue
            .iter()
            .filter(|c| c["category"].as_str().unwrap_or("").starts_with("image"))
            .filter_map(|c| {
                let id = c["id"].as_str()?.to_string();
                if installed_ids.contains(&id) {
                    return None;
                }
                let name = c["name"].as_str().unwrap_or(&id).to_string();
                let size = c["download_gb"]
                    .as_f64()
                    .map(|g| format!(" · {g} GB"))
                    .unwrap_or_default();
                Some((id, format!("{name}{size}")))
            })
            .collect();
        let mut pending_download: Option<String> = None;
        let gen_busy = self.gen_busy;
        let on_brand_dim = theme::mix(pal.brand_panel, pal.on_brand, 0.68);

        // Hero: identity first, no metrics wall.
        theme::hero(ui, &pal, |ui| {
            ui.label(
                RichText::new("Lenswright")
                    .size(22.0)
                    .strong()
                    .color(pal.on_brand),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("Create stunning images locally with AI")
                    .size(26.0)
                    .color(pal.on_brand),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new("Lenswright · local diffusion, restoration and transcription")
                    .size(13.0)
                    .color(on_brand_dim),
            );
        });
        ui.add_space(16.0);

        // Prompt card: the one thing to do on this screen.
        egui::Frame::none()
            .fill(pal.panel)
            .stroke(egui::Stroke::new(1.0_f32, pal.border))
            .rounding(egui::Rounding::same(theme::R_MD))
            .inner_margin(egui::Margin::same(16.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::TextEdit::multiline(&mut self.gen_prompt)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .frame(false)
                        .hint_text(
                            "A neon sign reading OPEN LATE reflected in a rain puddle…",
                        ),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if theme::btn(ui, &pal, "Sample prompts", BtnKind::Dl).clicked() {
                        const SAMPLES: &[&str] = &[
                            "a neon sign reading OPEN LATE reflected in a rain puddle on a city street at night",
                            "a cat in a moss garden, soft morning light, ceramic textures",
                            "a tiny moss garden on a windowsill, rain on the glass, warm film photography",
                            "a red fox curled beneath paper lanterns, ink wash style, gentle shadows",
                            "a glass terrarium city at night, miniature streets, glowing storefronts",
                        ];
                        let pick = SAMPLES[(unix_now() as usize) % SAMPLES.len()];
                        self.gen_prompt = pick.to_string();
                        self.log("BTN", "generate", "sample prompt inserted");
                    }
                    if theme::btn(ui, &pal, "Add styles", BtnKind::Dl).clicked() {
                        const STYLES: &[&str] = &[
                            "cinematic lighting",
                            "golden hour",
                            "high contrast",
                            "monochrome",
                            "pastel",
                            "vibrant",
                        ];
                        let pick = STYLES[(unix_now() as usize) % STYLES.len()];
                        if !self.gen_prompt.trim().is_empty() {
                            self.gen_prompt = format!("{}, {}", self.gen_prompt.trim(), pick);
                        }
                        self.log("BTN", "generate", "style added");
                    }
                });
                ui.add_space(12.0);
                if gen_busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        theme::hint(ui, &pal, "Generating…");
                    });
                } else if theme::wide(ui, &pal, "Generate", BtnKind::GoSage).clicked() {
                    self.run_generate();
                }
            });
        if let Some(err) = &self.gen_error {
            ui.add_space(8.0);
            error_line(ui, &pal, err);
        }
        ui.add_space(16.0);

        // Parameters: label on the left, control on the right, one card.
        theme::eyebrow(ui, &pal, "Parameters");
        ui.add_space(4.0);
        egui::Frame::none()
            .fill(pal.panel)
            .stroke(egui::Stroke::new(1.0_f32, pal.border))
            .rounding(egui::Rounding::same(theme::R_MD))
            .inner_margin(egui::Margin::same(16.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                param_row(ui, &pal, "Model", |ui| {
                    let selected = if self.gen_model.is_empty() {
                        "(no image model installed)".to_string()
                    } else {
                        self.gen_model.clone()
                    };
                    egui::ComboBox::from_id_salt("gen_model")
                        .selected_text(selected)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            if image_models.is_empty() && catalogue_image.is_empty() {
                                ui.label("Install an image model in Models");
                            }
                            for (id, label) in &image_models {
                                ui.selectable_value(&mut self.gen_model, id.clone(), label);
                            }
                            if !catalogue_image.is_empty() {
                                ui.separator();
                                ui.label(RichText::new("Download").size(11.0).color(pal.muted));
                                for (id, label) in &catalogue_image {
                                    if ui.selectable_label(false, label).clicked() {
                                        pending_download = Some(id.clone());
                                    }
                                }
                            }
                        });
                });
                ui.separator();
                param_row(ui, &pal, "Size", |ui| {
                    egui::ComboBox::from_id_salt("gen_size")
                        .selected_text(self.gen_size.clone())
                        .show_ui(ui, |ui| {
                            for s in ["512x512", "512x768", "768x512", "768x768", "1024x1024"] {
                                ui.selectable_value(&mut self.gen_size, s.to_string(), s);
                            }
                        });
                });
                ui.separator();
                param_row(ui, &pal, "Seed", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.gen_seed)
                            .range(0..=i64::MAX)
                            .speed(1.0),
                    );
                });
                ui.separator();
                param_row(ui, &pal, "Steps", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.gen_steps)
                            .range(1..=50)
                            .speed(1.0),
                    );
                });
                ui.separator();
                param_row(ui, &pal, "Guidance", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.gen_cfg)
                            .range(1.0..=20.0)
                            .speed(0.5)
                            .fixed_decimals(1),
                    );
                });
            });
        ui.add_space(12.0);

        theme::field_label(ui, &pal, "Negative prompt");
        ui.add(
            egui::TextEdit::multiline(&mut self.gen_negative)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("blurry, low quality, distorted, watermark"),
        );

        if let Some(id) = pending_download.take() {
            self.download_catalogue(id);
        }

        if let Some(res) = &self.gen_result {
            let b64 = res.b64.clone();
            let info = res.info.clone();
            let tex = res.tex.clone();
            ui.add_space(16.0);
            let save = theme::card(ui, &pal, |ui| {
                ui.label(RichText::new("Generated Image").size(18.0).strong());
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for part in info.split('·') {
                        let part = part.trim();
                        if !part.is_empty() {
                            theme::meta_pill(ui, &pal, part);
                        }
                    }
                });
                ui.add_space(10.0);
                image_result_ui(ui, &pal, &tex, &info, &b64)
            });
            if save {
                self.save_b64_png(&b64, &format!("lenswright-{}.png", unix_now()));
            }
        }
        let _ = ctx;
    }

    // ---------- Transcribe ----------

    pub fn transcribe_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = self.pal;
        let models = self.models_of_kind(&["audio"]);
        theme::eyebrow(ui, &pal, "Whisper model");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let selected = if self.tr_model.is_empty() {
                "(no audio model installed)".to_string()
            } else {
                self.tr_model.clone()
            };
            egui::ComboBox::from_id_salt("tr_model")
                .selected_text(selected)
                .width(320.0)
                .show_ui(ui, |ui| {
                    if models.is_empty() {
                        ui.label("Install a Whisper model in Models");
                    }
                    for (id, label) in &models {
                        ui.selectable_value(&mut self.tr_model, id.clone(), label);
                    }
                });
        });
        theme::field_label(ui, &pal, "Language");
        egui::ComboBox::from_id_salt("tr_lang")
            .selected_text(self.tr_lang.clone())
            .width(120.0)
            .show_ui(ui, |ui| {
                for l in [
                    "auto", "en", "sk", "cs", "de", "fr", "es", "it", "pl", "ru", "uk", "hu",
                ] {
                    ui.selectable_value(&mut self.tr_lang, l.to_string(), l);
                }
            });
        theme::field_label(ui, &pal, "Audio file");
        ui.horizontal(|ui| {
            if theme::btn(ui, &pal, "Open audio file", BtnKind::Dl).clicked() {
                if let Some(p) = pick_audio() {
                    self.tr_file = Some(p);
                    self.tr_error = None;
                }
            }
            match &self.tr_file {
                Some(p) => ui.label(RichText::new(file_name(p)).size(13.0).color(pal.text)),
                None => ui.label(
                    RichText::new("No file selected")
                        .size(12.0)
                        .color(pal.muted),
                ),
            };
        });
        ui.add_space(10.0);
        if self.tr_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                theme::hint(ui, &pal, "Transcribing…");
            });
        } else if theme::wide(ui, &pal, "🎤  Transcribe", BtnKind::Go).clicked() {
            self.run_transcribe();
        }
        if let Some(err) = &self.tr_error {
            ui.add_space(6.0);
            error_line(ui, &pal, err);
        }
        if !self.tr_result.is_empty() {
            theme::field_label(ui, &pal, "Transcript");
            let mut text = self.tr_result.clone();
            ui.add(
                egui::TextEdit::multiline(&mut text)
                    .desired_rows(8)
                    .desired_width(f32::INFINITY)
                    .interactive(false),
            );
            ui.add_space(6.0);
            if theme::btn(ui, &pal, "Copy", BtnKind::Dl).clicked() {
                ctx.copy_text(self.tr_result.clone());
                self.toast("Copied to clipboard");
            }
        } else {
            ui.add_space(8.0);
            theme::hint(
                ui,
                &pal,
                "Drop an audio file on the window or use Open audio file.",
            );
        }
    }

    // ---------- Upscale ----------

    pub fn upscale_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        theme::field_label(ui, &pal, "Image to upscale");
        ui.horizontal(|ui| {
            if theme::btn(ui, &pal, "Open image file", BtnKind::Dl).clicked() {
                if let Some(p) = pick_image() {
                    self.pick_upscale_file(p);
                }
            }
            match (&self.up_file, self.up_dims) {
                (Some(p), Some((w, h))) => ui.label(
                    RichText::new(format!("{} · {}×{}", file_name(p), w, h))
                        .size(13.0)
                        .color(pal.text),
                ),
                (Some(p), None) => ui.label(RichText::new(file_name(p)).size(13.0).color(pal.text)),
                _ => ui.label(
                    RichText::new("No image selected")
                        .size(12.0)
                        .color(pal.muted),
                ),
            };
        });
        theme::field_label(ui, &pal, "Scale");
        ui.horizontal(|ui| {
            for s in [2u32, 3, 4] {
                let label = format!("{s}×");
                let kind = if self.up_scale == s {
                    BtnKind::Go
                } else {
                    BtnKind::Dl
                };
                if theme::btn(ui, &pal, &label, kind).clicked() {
                    self.up_scale = s;
                }
            }
        });
        theme::field_label(ui, &pal, "Model");
        let models = self.models_of_kind(&["image"]);
        let selected = if self.up_model.is_empty() {
            "(default)".to_string()
        } else {
            self.up_model.clone()
        };
        egui::ComboBox::from_id_salt("up_model")
            .selected_text(selected)
            .width(300.0)
            .show_ui(ui, |ui| {
                for (id, label) in &models {
                    ui.selectable_value(&mut self.up_model, id.clone(), label);
                }
            });
        ui.add_space(12.0);
        if self.up_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                theme::hint(ui, &pal, "Upscaling…");
            });
        } else if theme::wide(ui, &pal, "↗  Upscale", BtnKind::Go).clicked() {
            self.run_upscale();
        }
        if let Some(err) = &self.up_error {
            ui.add_space(6.0);
            error_line(ui, &pal, err);
        }
        if let Some(res) = &self.up_result {
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            let b64 = res.b64.clone();
            if image_result_ui(ui, &pal, &res.tex, &res.info, &b64) {
                self.save_b64_png(&b64, &format!("lenswright-up-{}.png", unix_now()));
            }
        }
    }

    // ---------- Caption ----------

    pub fn caption_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        theme::field_label(ui, &pal, "Image to describe");
        ui.horizontal(|ui| {
            if theme::btn(ui, &pal, "Open image file", BtnKind::Dl).clicked() {
                if let Some(p) = pick_image() {
                    self.cap_file = Some(p);
                    self.cap_error = None;
                }
            }
            match &self.cap_file {
                Some(p) => ui.label(RichText::new(file_name(p)).size(13.0).color(pal.text)),
                None => ui.label(
                    RichText::new("No image selected")
                        .size(12.0)
                        .color(pal.muted),
                ),
            };
        });
        theme::field_label(ui, &pal, "Prompt");
        ui.add(
            egui::TextEdit::singleline(&mut self.cap_prompt)
                .desired_width(f32::INFINITY)
                .hint_text("Describe the image in detail."),
        );
        theme::field_label(ui, &pal, "Model");
        let models = self.models_of_kind(&["les", "vlm", "ocr"]);
        let selected = if self.cap_model.is_empty() {
            "(default vision model)".to_string()
        } else {
            self.cap_model.clone()
        };
        egui::ComboBox::from_id_salt("cap_model")
            .selected_text(selected)
            .width(300.0)
            .show_ui(ui, |ui| {
                for (id, label) in &models {
                    ui.selectable_value(&mut self.cap_model, id.clone(), label);
                }
            });
        ui.add_space(12.0);
        if self.cap_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                theme::hint(ui, &pal, "Captioning…");
            });
        } else if theme::wide(ui, &pal, "📝  Caption", BtnKind::Go).clicked() {
            self.run_caption();
        }
        if let Some(err) = &self.cap_error {
            ui.add_space(6.0);
            error_line(ui, &pal, err);
        }
        if let Some(text) = &self.cap_result {
            theme::field_label(ui, &pal, "Caption");
            let mut t = text.clone();
            ui.add(
                egui::TextEdit::multiline(&mut t)
                    .desired_rows(6)
                    .desired_width(f32::INFINITY)
                    .interactive(false),
            );
        }
    }

    // ---------- Voice (TTS) ----------

    pub fn voice_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        self.load_voices();
        theme::field_label(ui, &pal, "Text to speak");
        ui.add(
            egui::TextEdit::multiline(&mut self.voice_text)
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("Hello from Lenswright"),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            theme::field_label(ui, &pal, "Voice");
            let selected = if self.voice_name.is_empty() {
                "(default)".to_string()
            } else {
                self.voice_name.clone()
            };
            egui::ComboBox::from_id_salt("voice_name")
                .selected_text(selected)
                .width(180.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.voice_name, String::new(), "(default)");
                    let list = self.voice_list.clone();
                    for v in list {
                        ui.selectable_value(&mut self.voice_name, v.clone(), &v);
                    }
                });
            ui.add_space(12.0);
            theme::field_label(ui, &pal, "Speed");
            ui.add(egui::Slider::new(&mut self.voice_speed, 0.5..=2.0).show_value(true));
        });
        ui.add_space(10.0);
        if self.voice_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                theme::hint(ui, &pal, "Speaking…");
            });
        } else if theme::wide(ui, &pal, "🎤  Speak", BtnKind::Go).clicked() {
            self.run_voice();
        }
        if let Some(err) = &self.voice_error {
            ui.add_space(6.0);
            error_line(ui, &pal, err);
        }
        if let Some(text) = &self.voice_result {
            ui.add_space(6.0);
            theme::hint(ui, &pal, text);
            if let Some(path) = &self.voice_saved {
                if theme::btn(ui, &pal, "Open audio", BtnKind::Small).clicked() {
                    open_path(path);
                }
            }
        }
    }

    // ---------- Edit & Inpaint ----------

    pub fn edit_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        ui.horizontal(|ui| {
            let edit_kind = if self.edit_mode == EditMode::Edit {
                BtnKind::Go
            } else {
                BtnKind::Dl
            };
            let inpaint_kind = if self.edit_mode == EditMode::Inpaint {
                BtnKind::Go
            } else {
                BtnKind::Dl
            };
            if theme::btn(ui, &pal, "Edit image", edit_kind).clicked() {
                self.edit_mode = EditMode::Edit;
            }
            if theme::btn(ui, &pal, "Inpaint / outpaint", inpaint_kind).clicked() {
                self.edit_mode = EditMode::Inpaint;
            }
        });
        theme::field_label(ui, &pal, "Image");
        ui.horizontal(|ui| {
            if theme::btn(ui, &pal, "Open image file", BtnKind::Dl).clicked() {
                if let Some(p) = pick_image() {
                    self.edit_file = Some(p);
                }
            }
            match &self.edit_file {
                Some(p) => ui.label(RichText::new(file_name(p)).size(13.0).color(pal.text)),
                None => ui.label(
                    RichText::new("No image selected")
                        .size(12.0)
                        .color(pal.muted),
                ),
            };
            if self.edit_mode == EditMode::Inpaint {
                ui.add_space(8.0);
                if theme::btn(ui, &pal, "Open mask file", BtnKind::Dl).clicked() {
                    if let Some(p) = pick_image() {
                        self.edit_mask = Some(p);
                    }
                }
                match &self.edit_mask {
                    Some(p) => ui.label(RichText::new(file_name(p)).size(13.0).color(pal.text)),
                    None => ui.label(RichText::new("(no mask)").size(12.0).color(pal.muted)),
                };
            }
        });
        theme::field_label(ui, &pal, "Prompt (what should be there)");
        ui.add(
            egui::TextEdit::multiline(&mut self.edit_prompt)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("replace the sky with sunset clouds"),
        );
        theme::field_label(ui, &pal, "Strength");
        ui.add(egui::Slider::new(&mut self.edit_strength, 0.05..=1.0).show_value(true));
        theme::field_label(ui, &pal, "Size");
        egui::ComboBox::from_id_salt("edit_size")
            .selected_text(self.edit_size.clone())
            .show_ui(ui, |ui| {
                for s in ["512x512", "512x768", "768x512", "768x768"] {
                    ui.selectable_value(&mut self.edit_size, s.to_string(), s);
                }
            });
        ui.add_space(12.0);
        if self.edit_busy {
            ui.horizontal(|ui| {
                ui.spinner();
                theme::hint(ui, &pal, "Working…");
            });
        } else if theme::wide(
            ui,
            &pal,
            if self.edit_mode == EditMode::Inpaint {
                "Run inpaint"
            } else {
                "Run edit"
            },
            BtnKind::Go,
        )
        .clicked()
        {
            self.run_edit();
        }
        if let Some(err) = &self.edit_error {
            ui.add_space(6.0);
            error_line(ui, &pal, err);
        }
        if let Some(res) = &self.edit_result {
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(10.0);
            let b64 = res.b64.clone();
            if image_result_ui(ui, &pal, &res.tex, &res.info, &b64) {
                self.save_b64_png(&b64, &format!("lenswright-edit-{}.png", unix_now()));
            }
        }
    }

    // ---------- Tools (local chat + documents) ----------

    pub fn tools_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        theme::eyebrow(ui, &pal, "Local AI");
        ui.add_space(2.0);
        ui.label(
            RichText::new("Chat with a GGUF model, attach documents, PDFs or screenshots, and save answers as TXT, Markdown, DOCX or PDF.")
                .size(13.0)
                .color(pal.muted),
        );
        ui.add_space(8.0);

        let models = self.models_of_kind(&["les", "vlm", "ocr", "chat", "llm"]);
        ui.horizontal(|ui| {
            let selected = if self.chat_model.is_empty() {
                "(no chat model installed)".to_string()
            } else {
                self.chat_model.clone()
            };
            egui::ComboBox::from_id_salt("chat_model")
                .selected_text(selected)
                .width(260.0)
                .show_ui(ui, |ui| {
                    if models.is_empty() {
                        ui.label("Install a GGUF model in Models");
                    }
                    for (id, label) in &models {
                        ui.selectable_value(&mut self.chat_model, id.clone(), label);
                    }
                });
            ui.add_space(8.0);
            ui.label(RichText::new("Tokens").size(12.0).color(pal.muted));
            ui.add(
                egui::DragValue::new(&mut self.chat_max_tokens)
                    .range(16..=8192)
                    .speed(8.0),
            );
            ui.add_space(8.0);
            ui.label(RichText::new("Temp").size(12.0).color(pal.muted));
            ui.add(
                egui::DragValue::new(&mut self.chat_temperature)
                    .range(0.0..=2.0)
                    .speed(0.05)
                    .fixed_decimals(2),
            );
        });
        ui.add_space(8.0);

        egui::ScrollArea::vertical()
            .id_salt("chat_scroll")
            .max_height(320.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.chat_log.is_empty() {
                    theme::hint(
                        ui,
                        &pal,
                        "Ask anything. The answer comes from your local model.",
                    );
                }
                for (is_user, text) in &self.chat_log {
                    let fill = if *is_user {
                        theme::mix(pal.bg, pal.accent, 0.12)
                    } else {
                        pal.panel2
                    };
                    ui.with_layout(
                        if *is_user {
                            egui::Layout::right_to_left(egui::Align::TOP)
                        } else {
                            egui::Layout::left_to_right(egui::Align::TOP)
                        },
                        |ui| {
                            egui::Frame::none()
                                .fill(fill)
                                .stroke(egui::Stroke::new(1.0_f32, pal.border))
                                .rounding(egui::Rounding::same(theme::R_SM))
                                .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                                .show(ui, |ui| {
                                    ui.set_max_width(ui.available_width() * 0.78);
                                    ui.label(RichText::new(text).size(14.0).color(pal.text));
                                });
                        },
                    );
                    ui.add_space(6.0);
                }
                if self.chat_busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        theme::hint(ui, &pal, "Generating…");
                    });
                }
            });

        theme::field_label(ui, &pal, "Message");
        ui.add(
            egui::TextEdit::multiline(&mut self.chat_input)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Type a message…"),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if self.chat_busy {
                ui.spinner();
            } else if theme::btn(ui, &pal, "Send", BtnKind::Go).clicked() {
                self.run_chat();
            }
            if theme::btn(ui, &pal, "Clear", BtnKind::Dl).clicked() {
                self.chat_log.clear();
                self.chat_error = None;
            }
        });
        if let Some(err) = &self.chat_error {
            error_line(ui, &pal, err);
        }
    }

    // ---------- Models ----------

    pub fn models_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        let mut pending: Vec<(String, &'static str)> = Vec::new();
        let mut to_download: Vec<String> = Vec::new();

        // --- Installed / available models ---
        ui.horizontal(|ui| {
            theme::eyebrow(ui, &pal, "Installed / available models");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::btn(ui, &pal, "Refresh catalog", BtnKind::Dl).clicked() {
                    self.refresh();
                    self.log("BTN", "models", "refresh catalog");
                }
            });
        });
        ui.add_space(6.0);
        let installed: Vec<Value> = self
            .models
            .iter()
            .filter(|m| m["installed"].as_bool().unwrap_or(false))
            .cloned()
            .collect();
        if installed.is_empty() {
            theme::hint(ui, &pal, "No models installed yet.");
        }
        for m in &installed {
            let id = m["id"].as_str().unwrap_or("").to_string();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(id.clone())
                            .size(14.0)
                            .strong()
                            .color(pal.text),
                    );
                    theme::hint(
                        ui,
                        &pal,
                        &format!(
                            "{} · {} MB · {}",
                            m["kind"].as_str().unwrap_or("model"),
                            m["size_mb"].as_u64().unwrap_or(0),
                            m["engine"].as_str().unwrap_or("")
                        ),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::btn(ui, &pal, "Uninstall", BtnKind::Small).clicked() {
                        pending.push((id.clone(), "uninstall"));
                    }
                });
            });
            ui.separator();
        }
        // Custom entries not installed yet + active downloads.
        let custom: Vec<Value> = self
            .models
            .iter()
            .filter(|m| {
                !m["installed"].as_bool().unwrap_or(false)
                    && m.get("custom").and_then(|c| c.as_bool()).unwrap_or(false)
            })
            .cloned()
            .collect();
        for m in &custom {
            let id = m["id"].as_str().unwrap_or("").to_string();
            let state = m["install_state"].as_str().unwrap_or("idle").to_string();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(id.clone())
                            .size(14.0)
                            .strong()
                            .color(pal.text),
                    );
                    theme::hint(
                        ui,
                        &pal,
                        &format!(
                            "{} · {} MB · {}",
                            m["kind"].as_str().unwrap_or("model"),
                            m["size_mb"].as_u64().unwrap_or(0),
                            state
                        ),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if state == "downloading" || state == "queued" {
                        if theme::btn(ui, &pal, "Stop", BtnKind::Small).clicked() {
                            pending.push((id.clone(), "cancel"));
                        }
                    } else if theme::btn(ui, &pal, "Install", BtnKind::Small).clicked() {
                        pending.push((id.clone(), "install"));
                    }
                });
            });
        }
        if !self.progress.is_empty() {
            ui.add_space(4.0);
            for (id, v) in &self.progress {
                let state = v["state"].as_str().unwrap_or("idle");
                if state == "done" || state == "cancelled" {
                    continue;
                }
                let pct = v["percent"].as_u64().unwrap_or(0) as f32 / 100.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(id.clone()).size(12.0).color(pal.text));
                    ui.add(
                        egui::ProgressBar::new(pct)
                            .desired_width(220.0)
                            .text(format!("{:.0}% {state}", pct * 100.0)),
                    );
                });
                if let Some(err) = v["error"].as_str().filter(|e| !e.is_empty()) {
                    error_line(ui, &pal, err);
                }
            }
        }
        ui.add_space(12.0);

        // --- Curated catalogue ---
        ui.horizontal(|ui| {
            theme::eyebrow(ui, &pal, "Curated catalogue");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                theme::hint(ui, &pal, &format!("{} models", self.catalogue.len()));
            });
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.cat_filter)
                    .desired_width(220.0)
                    .hint_text("Search name, task, licence"),
            );
            egui::ComboBox::from_id_salt("cat_tier")
                .selected_text(if self.cat_tier.is_empty() {
                    "All tiers".into()
                } else {
                    self.cat_tier.clone()
                })
                .width(90.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.cat_tier, String::new(), "All tiers");
                    for t in ["S", "A", "B", "C"] {
                        ui.selectable_value(&mut self.cat_tier, t.to_string(), t);
                    }
                });
            egui::ComboBox::from_id_salt("cat_category")
                .selected_text(if self.cat_category.is_empty() {
                    "All categories".into()
                } else {
                    self.cat_category.clone()
                })
                .width(180.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.cat_category, String::new(), "All categories");
                    let mut cats: Vec<String> = self
                        .catalogue
                        .iter()
                        .filter_map(|c| c["category"].as_str().map(str::to_string))
                        .collect();
                    cats.sort();
                    cats.dedup();
                    for c in cats {
                        ui.selectable_value(&mut self.cat_category, c.clone(), &c);
                    }
                });
        });
        ui.add_space(6.0);

        let filter = self
            .cat_filter
            .trim()
            .to_lowercase()
            .replace(['-', '_'], " ");
        let rows: Vec<Value> = self
            .catalogue
            .iter()
            .filter(|c| {
                if !self.cat_tier.is_empty() && c["tier"].as_str() != Some(self.cat_tier.as_str()) {
                    return false;
                }
                if !self.cat_category.is_empty()
                    && c["category"].as_str() != Some(self.cat_category.as_str())
                {
                    return false;
                }
                if filter.is_empty() {
                    return true;
                }
                let hay = format!(
                    "{} {} {} {} {}",
                    c["id"].as_str().unwrap_or(""),
                    c["name"].as_str().unwrap_or(""),
                    c["category"].as_str().unwrap_or(""),
                    c["license"].as_str().unwrap_or(""),
                    c["runtime"].as_str().unwrap_or("")
                )
                .to_lowercase()
                .replace(['-', '_'], " ");
                filter.split_whitespace().all(|term| hay.contains(term))
            })
            .cloned()
            .collect();
        if rows.is_empty() {
            theme::hint(ui, &pal, "No catalogue models match those filters.");
        }
        for c in &rows {
            let cat_id = c["id"].as_str().unwrap_or("").to_string();
            let name = c["name"]
                .as_str()
                .unwrap_or(c["id"].as_str().unwrap_or(""))
                .to_string();
            let tier = c["tier"].as_str().unwrap_or("?");
            let tier_color = if tier == "S" { pal.ok } else { pal.muted };
            let size = c["download_gb"]
                .as_f64()
                .map(|g| format!("{g} GB"))
                .unwrap_or_else(|| "size unknown".into());
            let ram = c["ram_min_gb"]
                .as_f64()
                .map(|g| format!(" · RAM {g} GB+"))
                .unwrap_or_default();
            let runtime = c["runtime"].as_str().unwrap_or("runtime unknown");
            let license = c["license"].as_str().unwrap_or("licence unknown");
            let category = c["category"].as_str().unwrap_or("");
            let status = self.cat_status.get(&cat_id).cloned();
            let download_url = c["download_url"].as_str().map(str::to_string);
            let repo = crate::app::hf_repo(c);
            let compat_status = c["compatibility"]["status"].as_str().unwrap_or("");

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        theme::state_badge(ui, &pal, tier, tier_color);
                        ui.label(
                            RichText::new(name.clone())
                                .size(14.0)
                                .strong()
                                .color(pal.text),
                        );
                    });
                    theme::hint(
                        ui,
                        &pal,
                        &format!("{category} · {size}{ram} · {license} · {runtime}"),
                    );
                    // Per-device fit info (from the server compatibility profile).
                    let fit_note = match compat_status {
                        "READY" => c["compatibility"]["warnings"][0]
                            .as_str()
                            .map(str::to_string),
                        "INSUFFICIENT_MEMORY" => Some(format!(
                            "needs {} GB RAM · {:.1} GB free",
                            c["free_ram_target_gb"]
                                .as_f64()
                                .or_else(|| c["ram_min_gb"].as_f64())
                                .unwrap_or(0.0),
                            c["compatibility"]["evidence"]["free_ram_gb"]
                                .as_f64()
                                .unwrap_or(0.0)
                        )),
                        "INSUFFICIENT_DISK" => Some("not enough free disk".to_string()),
                        "RUNTIME_MISSING" => Some("runtime missing".to_string()),
                        _ => None,
                    };
                    if let Some(note) = fit_note {
                        let color = if compat_status == "READY" {
                            pal.ok
                        } else {
                            pal.warn
                        };
                        ui.label(RichText::new(format!("⚠ {note}")).size(11.0).color(color));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    match &status {
                        Some(st) if st.starts_with("failed:") => {
                            ui.label(RichText::new(st).size(11.0).color(pal.red));
                        }
                        Some(st) => {
                            // "state pct%|model_id"
                            let shown = st.split('|').next().unwrap_or(st);
                            ui.label(RichText::new(shown).size(11.0).color(pal.muted));
                        }
                        None => {
                            if let Some(url) = &download_url {
                                if theme::btn(ui, &pal, "Source", BtnKind::Small).clicked() {
                                    open_url(url);
                                }
                            }
                            if repo.is_some()
                                && theme::btn(ui, &pal, "Download", BtnKind::Dl).clicked()
                            {
                                to_download.push(cat_id.clone());
                            }
                        }
                    }
                });
            });
            ui.separator();
        }
        ui.add_space(10.0);

        // --- Add a direct download ---
        theme::eyebrow(ui, &pal, "Add a direct download");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.add_repo)
                    .desired_width(300.0)
                    .hint_text("Hugging Face repo id (owner/repo) or direct URL"),
            );
            egui::ComboBox::from_id_salt("add_kind")
                .selected_text(self.add_kind.clone())
                .width(90.0)
                .show_ui(ui, |ui| {
                    for k in ["image", "audio", "upscale", "ocr", "vlm", "custom"] {
                        ui.selectable_value(&mut self.add_kind, k.to_string(), k);
                    }
                });
            if theme::btn(ui, &pal, "Add URL", BtnKind::Dl).clicked() {
                self.add_model();
            }
        });
        ui.add_space(10.0);

        // --- Search Hugging Face ---
        theme::eyebrow(ui, &pal, "Find models on HuggingFace");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.hf_query)
                    .desired_width(300.0)
                    .hint_text("Search models on HuggingFace"),
            );
            if self.hf_busy {
                ui.spinner();
            } else if theme::btn(ui, &pal, "Search", BtnKind::Dl).clicked() {
                self.search_hf();
            }
        });
        let hf_rows: Vec<(String, String)> = self
            .hf_results
            .iter()
            .take(8)
            .map(|r| {
                (
                    r["id"].as_str().unwrap_or("").to_string(),
                    format!(
                        "{} · downloads {} · likes {}",
                        r["pipeline_tag"].as_str().unwrap_or("model"),
                        r["downloads"].as_u64().unwrap_or(0),
                        r["likes"].as_u64().unwrap_or(0)
                    ),
                )
            })
            .collect();
        let mut to_add: Vec<String> = Vec::new();
        for (id, meta) in &hf_rows {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(id.clone())
                            .size(13.0)
                            .strong()
                            .color(pal.text),
                    );
                    theme::hint(ui, &pal, meta);
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::btn(ui, &pal, "Add", BtnKind::Small).clicked() {
                        to_add.push(id.clone());
                    }
                });
            });
        }
        for id in to_add {
            self.add_repo = id;
            self.add_model();
        }

        for (id, action) in pending {
            self.model_action(id, action);
        }
        for id in to_download {
            self.download_catalogue(id);
        }
    }

    // ---------- Outputs ----------

    pub fn outputs_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        let mut pending: Vec<(String, &'static str)> = Vec::new();
        ui.horizontal(|ui| {
            theme::eyebrow(ui, &pal, "Generated files");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::btn(ui, &pal, "Refresh", BtnKind::Dl).clicked() {
                    self.refresh_outputs();
                }
            });
        });
        ui.add_space(6.0);
        if self.outputs.is_empty() {
            theme::hint(ui, &pal, "No outputs yet.");
        }
        for o in &self.outputs {
            let path = o["path"].as_str().unwrap_or("").to_string();
            let name = o["name"].as_str().unwrap_or("").to_string();
            let kind = o["kind"].as_str().unwrap_or("").to_string();
            let size = o["size"].as_u64().unwrap_or(0);
            let elapsed = fmt_elapsed(o["elapsed"].as_f64().unwrap_or(0.0));
            let prompt = o["prompt"].as_str().unwrap_or("").to_string();
            let meta_txt = if elapsed.is_empty() {
                fmt_size(size)
            } else {
                format!("{} · {}", fmt_size(size), elapsed)
            };
            let tex = self.thumbs.get(&path);
            ui.horizontal(|ui| {
                theme::output_tile(ui, &pal, tex, &kind, 44.0);
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(kind.to_uppercase())
                            .size(10.0)
                            .family(egui::FontFamily::Monospace)
                            .color(pal.muted),
                    );
                    let label = ui.label(RichText::new(name).size(13.0).color(pal.text));
                    if !prompt.is_empty() {
                        label.on_hover_text(&prompt);
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::btn(ui, &pal, "Delete", BtnKind::Small).clicked() {
                        pending.push((path.clone(), "delete"));
                    }
                    if theme::btn(ui, &pal, "Open", BtnKind::Small).clicked() {
                        pending.push((path.clone(), "open"));
                    }
                    theme::hint(ui, &pal, &meta_txt);
                });
            });
            ui.separator();
        }
        for (path, action) in pending {
            self.output_action(path, action);
        }
    }

    // ---------- Settings ----------

    pub fn settings_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = self.pal;
        let mut set_dark: Option<bool> = None;
        let mut save_native = false;
        theme::eyebrow(ui, &pal, "General");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let dark_kind = if self.dark { BtnKind::Go } else { BtnKind::Dl };
            let light_kind = if self.dark { BtnKind::Dl } else { BtnKind::Go };
            if theme::btn(ui, &pal, "🌙 Dark", dark_kind).clicked() {
                set_dark = Some(true);
            }
            if theme::btn(ui, &pal, "☀ Light", light_kind).clicked() {
                set_dark = Some(false);
            }
        });
        theme::hint(ui, &pal, "Theme is remembered between sessions.");
        ui.add_space(12.0);

        theme::eyebrow(ui, &pal, "Startup");
        ui.add_space(4.0);
        if let Some(a) = self.autostart.clone() {
            let enabled = a["enabled"].as_bool().unwrap_or(false);
            // `current` is false when an entry exists but points at a
            // different exe/arguments (older build path, the other binary).
            let current = a["current"].as_bool().unwrap_or(true);
            let off_in_system = a["disabled_by_system"].as_bool().unwrap_or(false);
            ui.horizontal(|ui| {
                let (label, kind) = if enabled && current {
                    ("Disable autostart", BtnKind::Dl)
                } else if enabled {
                    ("Repair autostart entry", BtnKind::Go)
                } else {
                    ("Enable autostart", BtnKind::Go)
                };
                if theme::btn(ui, &pal, label, kind).clicked() {
                    // Repairing keeps autostart on but repoints the entry.
                    self.set_autostart(!enabled || !current);
                }
                if enabled && !current {
                    theme::state_badge(ui, &pal, "Outdated entry", pal.warn);
                } else {
                    theme::state_badge(
                        ui,
                        &pal,
                        if enabled {
                            "Enabled"
                        } else if off_in_system {
                            "Off in Task Manager"
                        } else {
                            "Off"
                        },
                        if enabled { pal.ok } else { pal.muted },
                    );
                }
            });
            if off_in_system {
                theme::hint(
                    ui,
                    &pal,
                    "Windows has this entry switched off (Task Manager > Startup apps), so \
                     Lenswright does not start at sign-in. Enabling it here switches it back on.",
                );
            }
            if enabled && !current {
                theme::hint(
                    ui,
                    &pal,
                    "The login entry points to a different build. Repair it so sign-in \
                     starts this app instead of a stale copy.",
                );
            }
            if let Some(cmd) = a["registered_command"].as_str().filter(|s| !s.is_empty()) {
                ui.label(
                    RichText::new(format!("Login command: {cmd}"))
                        .family(egui::FontFamily::Monospace)
                        .size(11.0)
                        .color(pal.muted),
                );
            }
            if enabled && !current {
                if let Some(cmd) = a["expected_command"].as_str().filter(|s| !s.is_empty()) {
                    ui.label(
                        RichText::new(format!("This build: {cmd}"))
                            .family(egui::FontFamily::Monospace)
                            .size(11.0)
                            .color(pal.muted),
                    );
                }
            }
            if let Some(loc) = a["location"].as_str() {
                theme::hint(
                    ui,
                    &pal,
                    &format!("Starts at sign-in, minimized · stored in {loc}"),
                );
            }
            // Search / launcher registration (separate from login autostart):
            // this is the entry Windows search, Spotlight and Linux launchers
            // find by typing "Lenswright".
            let launcher = &a["launcher"];
            let launcher_registered = launcher["registered"].as_bool().unwrap_or(false);
            let launcher_path = launcher["path"].as_str().unwrap_or("").to_string();
            ui.horizontal(|ui| {
                theme::hint(
                    ui,
                    &pal,
                    &format!(
                        "Search / app launcher: {}",
                        if launcher_registered {
                            "registered — typing “Lenswright” finds this app"
                        } else {
                            "not registered yet (created when the desktop app starts)"
                        }
                    ),
                );
                if !launcher_path.is_empty()
                    && theme::btn(ui, &pal, "Open folder", BtnKind::Small).clicked()
                {
                    if let Some(parent) = PathBuf::from(&launcher_path).parent() {
                        open_path(parent);
                    }
                }
            });
            if !launcher_path.is_empty() {
                ui.label(
                    RichText::new(&launcher_path)
                        .family(egui::FontFamily::Monospace)
                        .size(11.0)
                        .color(pal.muted),
                );
            }
        } else {
            theme::hint(ui, &pal, "Checking autostart…");
        }
        let mut minimized = self.native.start_minimized;
        if ui
            .checkbox(
                &mut minimized,
                RichText::new("Start in the tray (background)").size(13.0),
            )
            .changed()
        {
            self.native.start_minimized = minimized;
            save_native = true;
        }
        theme::hint(
            ui,
            &pal,
            "Starts silently in the system tray; closing the window also hides it to the tray. \
             Applies to autostart and manual launches.",
        );
        ui.add_space(12.0);

        theme::eyebrow(ui, &pal, "Server");
        ui.add_space(4.0);
        let mut lan = self.native.listen_lan;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Listen on").size(13.0).color(pal.muted));
            if ui.radio_value(&mut lan, false, "This PC only").changed()
                || ui.radio_value(&mut lan, true, "Local network").changed()
            {
                self.native.listen_lan = lan;
                save_native = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Port").size(13.0).color(pal.muted));
            let mut port = self.native.port;
            if ui
                .add(
                    egui::DragValue::new(&mut port)
                        .range(1024..=65535)
                        .speed(1.0),
                )
                .changed()
            {
                self.native.port = port;
                save_native = true;
            }
            theme::hint(ui, &pal, "applies after restart");
        });
        if !self.native.listen_lan {
            theme::hint(
                ui,
                &pal,
                "Only this computer can reach the API and WebUI (127.0.0.1).",
            );
        } else if self.token_set && self.server.open_to_lan {
            theme::hint(
                ui,
                &pal,
                "Other devices on this network can connect with the API token below.",
            );
        }
        if self.native.listen_lan && !self.token_set {
            theme::state_badge(ui, &pal, "API token needed", pal.warn);
            theme::hint(
                ui,
                &pal,
                "Local network access stays off until you save an API token below and restart \
                 Lenswright. Until then only this computer can connect.",
            );
        } else if self.native.listen_lan && !self.server.open_to_lan {
            theme::state_badge(ui, &pal, "Restart needed", pal.warn);
            theme::hint(
                ui,
                &pal,
                "An API token is set. Quit Lenswright from the tray and open it again to \
                 allow other devices.",
            );
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("Device role").size(13.0).color(pal.muted));
            let roles = [
                ("server", "Server (hosts the API)"),
                ("client", "Client (uses another server)"),
                ("slave", "Slave (follows another device)"),
                ("acceptor", "Acceptor (accepts connections)"),
            ];
            let current = self.native.device_role.clone();
            let label = roles
                .iter()
                .find(|(id, _)| *id == current)
                .map(|(_, l)| *l)
                .unwrap_or("Server (hosts the API)");
            egui::ComboBox::from_id_salt("device_role")
                .selected_text(label)
                .width(220.0)
                .show_ui(ui, |ui| {
                    for (id, l) in roles {
                        if ui
                            .selectable_value(&mut self.native.device_role, id.to_string(), l)
                            .changed()
                        {
                            save_native = true;
                        }
                    }
                });
        });
        ui.add_space(12.0);

        theme::eyebrow(ui, &pal, "Credentials");
        ui.add_space(4.0);
        let mut save_secrets = false;
        egui::Grid::new("secrets_grid")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(RichText::new("API token").size(13.0).color(pal.muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.api_token_input)
                        .password(true)
                        .desired_width(260.0)
                        .hint_text("needed for local network access"),
                );
                ui.end_row();
                ui.label(RichText::new("HF token").size(13.0).color(pal.muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.hf_token_input)
                        .password(true)
                        .desired_width(260.0)
                        .hint_text("optional, for gated downloads"),
                );
                ui.end_row();
                ui.label(RichText::new("LLM provider").size(13.0).color(pal.muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.llm_provider_input)
                        .desired_width(260.0)
                        .hint_text("openai / ollama / lmstudio / gemini …"),
                );
                ui.end_row();
                ui.label(RichText::new("LLM base URL").size(13.0).color(pal.muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.llm_base_input)
                        .desired_width(260.0)
                        .hint_text("http://localhost:11434"),
                );
                ui.end_row();
                ui.label(RichText::new("LLM model").size(13.0).color(pal.muted));
                ui.add(egui::TextEdit::singleline(&mut self.llm_model_input).desired_width(260.0));
                ui.end_row();
                ui.label(RichText::new("LLM API key").size(13.0).color(pal.muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.llm_key_input)
                        .password(true)
                        .desired_width(260.0),
                );
                ui.end_row();
            });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if theme::btn(ui, &pal, "Save keys", BtnKind::Go).clicked() {
                save_secrets = true;
            }
            theme::hint(
                ui,
                &pal,
                "Stored in secrets.json; masked values are kept unchanged.",
            );
        });
        if save_secrets {
            self.save_secrets();
        }
        ui.add_space(12.0);
        if let Some(s) = &self.settings {
            let rows = [
                ("engine", s["engine"].as_str().unwrap_or("").to_string()),
                ("version", s["version"].as_str().unwrap_or("").to_string()),
                ("port", s["port"].to_string()),
                (
                    "models_dir",
                    s["models_dir"].as_str().unwrap_or("").to_string(),
                ),
                ("data_dir", s["data_dir"].as_str().unwrap_or("").to_string()),
                (
                    "outputs_dir",
                    s["outputs_dir"].as_str().unwrap_or("").to_string(),
                ),
                (
                    "whisper_mode",
                    s["whisper_mode"].as_str().unwrap_or("").to_string(),
                ),
            ];
            for (k, v) in rows {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{k:<13}"))
                            .family(egui::FontFamily::Monospace)
                            .size(12.0)
                            .color(pal.muted),
                    );
                    ui.label(
                        RichText::new(v)
                            .family(egui::FontFamily::Monospace)
                            .size(12.0)
                            .color(pal.text),
                    );
                });
            }
        } else {
            theme::hint(ui, &pal, "Waiting for the server…");
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if theme::btn(ui, &pal, "Open WebUI", BtnKind::Dl).clicked() {
                open_url(&format!("{}/webui", self.server.base));
            }
            if let Some(dir) = self
                .settings
                .as_ref()
                .and_then(|s| s["data_dir"].as_str())
                .map(PathBuf::from)
            {
                if theme::btn(ui, &pal, "Open data folder", BtnKind::Dl).clicked() {
                    open_path(&dir);
                }
            }
        });
        if let Some(dark) = set_dark {
            self.set_theme(dark, ctx);
        }
        if save_native {
            match self.native.save(&self.data_dir) {
                Ok(()) => self.toast("Settings saved"),
                Err(e) => self.toast(format!("Settings not saved: {e}")),
            }
        }
    }

    // ---------- Tasks ----------

    pub fn tasks_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        let mut pending: Vec<(String, &'static str)> = Vec::new();
        ui.horizontal(|ui| {
            theme::eyebrow(ui, &pal, "Scheduled tasks");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::btn(ui, &pal, "Refresh", BtnKind::Dl).clicked() {
                    self.refresh_tasks();
                }
            });
        });
        ui.add_space(6.0);
        if self.tasks.is_empty() {
            theme::hint(
                ui,
                &pal,
                "No tasks yet. Tasks created through the WebUI or API (interval / daily / hourly) appear here.",
            );
        }
        let now = unix_now() as f64;
        for t in &self.tasks {
            let id = t["id"].as_str().unwrap_or("").to_string();
            let name = t["name"].as_str().unwrap_or(&id).to_string();
            let enabled = t["enabled"].as_bool().unwrap_or(true);
            let schedule = t["schedule"]["type"].as_str().unwrap_or("manual");
            let next = t["next_run"].as_f64().unwrap_or(0.0);
            let next_text = if next > now {
                format!("in {}m", ((next - now) / 60.0).ceil() as u64)
            } else {
                "—".to_string()
            };
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(name.clone())
                            .size(14.0)
                            .strong()
                            .color(pal.text),
                    );
                    theme::hint(
                        ui,
                        &pal,
                        &format!(
                            "{id} · {schedule} · {} · next {next_text}",
                            if enabled { "enabled" } else { "disabled" }
                        ),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::btn(ui, &pal, "Delete", BtnKind::Small).clicked() {
                        pending.push((id.clone(), "delete"));
                    }
                    if theme::btn(ui, &pal, "Run now", BtnKind::Small).clicked() {
                        pending.push((id.clone(), "run"));
                    }
                });
            });
            ui.separator();
        }
        for (id, action) in pending {
            match action {
                "run" => self.run_task(id),
                "delete" => self.delete_task(id),
                _ => {}
            }
        }
    }
}
