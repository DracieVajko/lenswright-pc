//! All tab screens for the native app.

use std::path::PathBuf;

use egui::{Color32, RichText, TextureHandle, Ui};
use serde_json::Value;

use crate::app::{unix_now, App, EditMode};
use crate::theme::{self, BtnKind, Palette};

// ---------- small shared helpers ----------

fn error_box(ui: &mut Ui, pal: &Palette, msg: &str) {
    let text_color = if pal.dark {
        Color32::from_rgb(255, 190, 190)
    } else {
        pal.red
    };
    egui::Frame::none()
        .fill(theme::mix(pal.red, pal.bg, 0.85))
        .stroke(egui::Stroke::new(1.0_f32, pal.red))
        .rounding(egui::Rounding::same(10.0))
        .inner_margin(egui::Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(msg).size(13.0).color(text_color));
        });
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

fn image_result_ui(ui: &mut Ui, pal: &Palette, tex: &TextureHandle, info: &str, b64: &str) -> bool {
    let size = tex.size_vec2();
    let avail_w = ui.available_width().min(520.0);
    let mut w = avail_w;
    let mut h = w * size.y / size.x.max(1.0);
    if h > 520.0 {
        h = 520.0;
        w = h * size.x / size.y.max(1.0);
    }
    ui.add(egui::Image::new((tex.id(), egui::vec2(w, h))).rounding(egui::Rounding::same(12.0)));
    ui.add_space(4.0);
    theme::hint(ui, pal, info);
    ui.add_space(4.0);
    let _ = b64;
    theme::btn(ui, pal, "Save PNG…", BtnKind::Outlined).clicked()
}

// ---------- Overview ----------

impl App {
    pub fn overview_ui(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "System at a glance");
            ui.label(
                RichText::new("Overview")
                    .size(24.0)
                    .strong()
                    .color(pal.text),
            );
            ui.label(
                RichText::new("Diffusion · restoration · transcription on one local API")
                    .size(13.0)
                    .color(pal.muted),
            );
        });
        ui.add_space(12.0);

        let installed = self
            .models
            .iter()
            .filter(|m| m["installed"].as_bool().unwrap_or(false))
            .count();
        let catalogue = self.catalogue.len();
        let port = self
            .settings
            .as_ref()
            .and_then(|s| s["port"].as_u64())
            .unwrap_or(0);
        let base = self.base.clone();

        // Stat cards
        ui.columns(4, |cols| {
            let stats = [
                ("MODELS INSTALLED", installed.to_string(), "ready to use"),
                ("CATALOGUE", catalogue.to_string(), "pc + android"),
                ("LAZY LOADING", "15 min".to_string(), "idle models unload"),
                ("API PORT", port.to_string(), "localhost"),
            ];
            for (i, (k, v, d)) in stats.iter().enumerate() {
                let ui = &mut cols[i];
                theme::card(ui, &pal, |ui| {
                    theme::eyebrow(ui, &pal, k);
                    ui.label(RichText::new(v).size(22.0).strong().color(pal.text));
                    theme::hint(ui, &pal, d);
                });
            }
        });
        ui.add_space(12.0);

        // Server status
        theme::card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                let dot_color = if self.server_ok {
                    theme::ok_green()
                } else {
                    pal.red
                };
                ui.label(RichText::new("•").size(16.0).color(dot_color));
                ui.label(
                    RichText::new(if self.server_ok {
                        "Server running"
                    } else {
                        "Server offline"
                    })
                    .size(16.0)
                    .strong()
                    .color(pal.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::btn(ui, &pal, "Open WebUI", BtnKind::Tonal).clicked() {
                        open_url(&format!("{base}/webui"));
                    }
                });
            });
            ui.add_space(6.0);
            let line = |ui: &mut Ui, k: &str, v: &str| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{k:<14}"))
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
            };
            line(ui, "api", &base);
            if let Some(s) = &self.settings {
                line(ui, "engine", s["engine"].as_str().unwrap_or("lw-server"));
                line(ui, "version", s["version"].as_str().unwrap_or(""));
                line(ui, "models_dir", s["models_dir"].as_str().unwrap_or(""));
                line(ui, "data_dir", s["data_dir"].as_str().unwrap_or(""));
                line(ui, "outputs_dir", s["outputs_dir"].as_str().unwrap_or(""));
            }
        });
        ui.add_space(12.0);

        // Engines
        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "Engines");
            ui.add_space(4.0);
            let available = |v: &Value| v.as_bool().unwrap_or(false);
            let rows: Vec<(&str, bool)> = if let Some(s) = &self.settings {
                let e = &s["engines"];
                vec![
                    (
                        "stable-diffusion.cpp (sd-cli)",
                        available(&e["sd"]["available"]),
                    ),
                    (
                        "llama.cpp-omni (les-cli)",
                        available(&e["les"]["available"]),
                    ),
                    (
                        "whisper.cpp (whisper-cli)",
                        available(&e["whisper"]["available"]),
                    ),
                    (
                        "ffmpeg",
                        e["ffmpeg"].as_str().map(|x| !x.is_empty()).unwrap_or(false),
                    ),
                ]
            } else {
                Vec::new()
            };
            if rows.is_empty() {
                theme::hint(ui, &pal, "Waiting for the server…");
            }
            for (name, ok) in rows {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("•").size(16.0).color(if ok {
                        theme::ok_green()
                    } else {
                        pal.muted
                    }));
                    ui.label(RichText::new(name).size(14.0).color(pal.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        theme::hint(ui, &pal, if ok { "available" } else { "not configured" });
                    });
                });
            }
        });
    }

    // ---------- Generate ----------

    pub fn generate_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = self.pal;
        let mut save_clicked = false;
        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "Image generation");
            ui.add_space(6.0);

            theme::field_label(ui, &pal, "Model");
            let image_models = self.models_of_kind(&["image"]);
            let selected_text = if self.gen_model.is_empty() {
                "(no image model installed)".to_string()
            } else {
                self.gen_model.clone()
            };
            egui::ComboBox::from_id_salt("gen_model")
                .selected_text(selected_text)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    if image_models.is_empty() {
                        ui.label("Install an image model in Models");
                    }
                    for (id, label) in &image_models {
                        ui.selectable_value(&mut self.gen_model, id.clone(), label);
                    }
                });
            ui.add_space(6.0);

            theme::field_label(ui, &pal, "Prompt");
            ui.add(
                egui::TextEdit::multiline(&mut self.gen_prompt)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text("a cozy mountain cabin at sunset, pine forest, detailed"),
            );
            ui.add_space(6.0);

            theme::field_label(ui, &pal, "Negative prompt");
            ui.add(
                egui::TextEdit::multiline(&mut self.gen_negative)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("blurry, low quality, distorted, watermark"),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new("Size").size(12.0).color(pal.muted));
                egui::ComboBox::from_id_salt("gen_size")
                    .selected_text(self.gen_size.clone())
                    .show_ui(ui, |ui| {
                        for s in ["512x512", "512x768", "768x512", "768x768", "1024x1024"] {
                            ui.selectable_value(&mut self.gen_size, s.to_string(), s);
                        }
                    });
                ui.add_space(10.0);
                ui.label(RichText::new("Steps").size(12.0).color(pal.muted));
                ui.add(
                    egui::DragValue::new(&mut self.gen_steps)
                        .range(1..=50)
                        .speed(1.0),
                );
                ui.add_space(10.0);
                ui.label(RichText::new("CFG").size(12.0).color(pal.muted));
                ui.add(
                    egui::DragValue::new(&mut self.gen_cfg)
                        .range(1.0..=20.0)
                        .speed(0.5)
                        .fixed_decimals(1),
                );
                ui.add_space(10.0);
                ui.label(RichText::new("Seed").size(12.0).color(pal.muted));
                ui.add(
                    egui::DragValue::new(&mut self.gen_seed)
                        .range(0..=i64::MAX)
                        .speed(1.0),
                );
            });
            ui.add_space(10.0);

            if self.gen_busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    theme::hint(ui, &pal, "Generating… (a model loads on first run)");
                });
            } else if theme::wide(ui, &pal, "🎨  Generate", BtnKind::Primary).clicked() {
                self.run_generate();
            }
            if let Some(err) = &self.gen_error {
                ui.add_space(8.0);
                error_box(ui, &pal, err);
            }
            if let Some(res) = &self.gen_result {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                let b64 = res.b64.clone();
                save_clicked = image_result_ui(ui, &pal, &res.tex, &res.info, &b64);
                if save_clicked {
                    self.save_b64_png(&b64, &format!("lenswright-{}.png", unix_now()));
                }
            }
            let _ = ctx;
        });
        ui.add_space(8.0);
        theme::hint(
            ui,
            &pal,
            "A model loads on the first request and is unloaded after 15 minutes idle (lazy loading).",
        );
    }

    // ---------- Chat ----------

    pub fn chat_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = self.pal;
        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "Chat");
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let models = self.models_of_kind(&["les", "vlm", "chat", "llm"]);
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

            // Messages
            egui::ScrollArea::vertical()
                .id_salt("chat_scroll")
                .max_height(360.0)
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
                        let (fill, fg) = if *is_user {
                            (theme::mix(pal.bg, pal.accent, 0.30), pal.text)
                        } else {
                            (pal.panel2, pal.text)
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
                                    .rounding(egui::Rounding::same(12.0))
                                    .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                                    .show(ui, |ui| {
                                        ui.set_max_width(ui.available_width() * 0.78);
                                        ui.label(RichText::new(text).size(14.0).color(fg));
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

            ui.add_space(8.0);
            ui.add(
                egui::TextEdit::multiline(&mut self.chat_input)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("Type a message…"),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if self.chat_busy {
                    theme::btn(ui, &pal, "…", BtnKind::Tonal);
                } else if theme::btn(ui, &pal, "Send", BtnKind::Primary).clicked() {
                    self.run_chat();
                }
                if theme::btn(ui, &pal, "Clear", BtnKind::Outlined).clicked() {
                    self.chat_log.clear();
                    self.chat_error = None;
                }
                if let Some(err) = &self.chat_error {
                    theme::hint(ui, &pal, err);
                }
            });
            let _ = ctx;
        });
    }

    // ---------- Transcribe ----------

    pub fn transcribe_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = self.pal;
        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "Transcribe audio");
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                theme::field_label(ui, &pal, "Model");
                ui.add_space(6.0);
                let models = self.models_of_kind(&["audio"]);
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
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                theme::field_label(ui, &pal, "Language");
                ui.add_space(6.0);
                egui::ComboBox::from_id_salt("tr_lang")
                    .selected_text(self.tr_lang.clone())
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for l in [
                            "auto", "en", "sk", "cs", "de", "fr", "es", "it", "pl", "ru", "uk",
                            "hu",
                        ] {
                            ui.selectable_value(&mut self.tr_lang, l.to_string(), l);
                        }
                    });
            });
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if theme::btn(ui, &pal, "Open audio file…", BtnKind::Outlined).clicked() {
                    if let Some(p) = pick_audio() {
                        self.tr_file = Some(p);
                        self.tr_error = None;
                    }
                }
                match &self.tr_file {
                    Some(p) => ui.label(RichText::new(file_name(p)).size(13.0).color(pal.text)),
                    None => ui.label(
                        RichText::new("No file selected")
                            .size(13.0)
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
            } else if theme::wide(ui, &pal, "🎤  Transcribe", BtnKind::Primary).clicked() {
                self.run_transcribe();
            }

            if let Some(err) = &self.tr_error {
                ui.add_space(8.0);
                error_box(ui, &pal, err);
            }
            if !self.tr_result.is_empty() {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                let mut text = self.tr_result.clone();
                ui.add(
                    egui::TextEdit::multiline(&mut text)
                        .desired_rows(8)
                        .desired_width(f32::INFINITY)
                        .interactive(false),
                );
                ui.add_space(4.0);
                if theme::btn(ui, &pal, "Copy", BtnKind::Outlined).clicked() {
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
        });
    }

    // ---------- Upscale ----------

    pub fn upscale_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = self.pal;
        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "Upscale image");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::btn(ui, &pal, "Open image file…", BtnKind::Outlined).clicked() {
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
                    (Some(p), None) => {
                        ui.label(RichText::new(file_name(p)).size(13.0).color(pal.text))
                    }
                    _ => ui.label(
                        RichText::new("No image selected")
                            .size(13.0)
                            .color(pal.muted),
                    ),
                };
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                theme::field_label(ui, &pal, "Scale");
                ui.add_space(4.0);
                for s in [2u32, 3, 4] {
                    let label = format!("{s}×");
                    let kind = if self.up_scale == s {
                        BtnKind::Tonal
                    } else {
                        BtnKind::Outlined
                    };
                    if theme::btn(ui, &pal, &label, kind).clicked() {
                        self.up_scale = s;
                    }
                }
                ui.add_space(12.0);
                theme::field_label(ui, &pal, "Model");
                ui.add_space(4.0);
                let models = self.models_of_kind(&["image"]);
                let selected = if self.up_model.is_empty() {
                    "(default)".to_string()
                } else {
                    self.up_model.clone()
                };
                egui::ComboBox::from_id_salt("up_model")
                    .selected_text(selected)
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        for (id, label) in &models {
                            ui.selectable_value(&mut self.up_model, id.clone(), label);
                        }
                    });
            });
            ui.add_space(10.0);
            if self.up_busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    theme::hint(ui, &pal, "Upscaling…");
                });
            } else if theme::wide(ui, &pal, "↗  Upscale", BtnKind::Primary).clicked() {
                self.run_upscale();
            }
            if let Some(err) = &self.up_error {
                ui.add_space(8.0);
                error_box(ui, &pal, err);
            }
            if let Some(res) = &self.up_result {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                let b64 = res.b64.clone();
                if image_result_ui(ui, &pal, &res.tex, &res.info, &b64) {
                    self.save_b64_png(&b64, &format!("lenswright-up-{}.png", unix_now()));
                }
            }
            let _ = ctx;
        });
    }

    // ---------- Caption ----------

    pub fn caption_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "Caption image");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::btn(ui, &pal, "Open image file…", BtnKind::Outlined).clicked() {
                    if let Some(p) = pick_image() {
                        self.cap_file = Some(p);
                        self.cap_error = None;
                    }
                }
                match &self.cap_file {
                    Some(p) => ui.label(RichText::new(file_name(p)).size(13.0).color(pal.text)),
                    None => ui.label(
                        RichText::new("No image selected")
                            .size(13.0)
                            .color(pal.muted),
                    ),
                };
            });
            ui.add_space(6.0);
            theme::field_label(ui, &pal, "Prompt");
            ui.add(
                egui::TextEdit::singleline(&mut self.cap_prompt)
                    .desired_width(f32::INFINITY)
                    .hint_text("Describe the image in detail."),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                theme::field_label(ui, &pal, "Model");
                ui.add_space(4.0);
                let models = self.models_of_kind(&["les", "vlm"]);
                let selected = if self.cap_model.is_empty() {
                    "(default vision model)".to_string()
                } else {
                    self.cap_model.clone()
                };
                egui::ComboBox::from_id_salt("cap_model")
                    .selected_text(selected)
                    .width(260.0)
                    .show_ui(ui, |ui| {
                        for (id, label) in &models {
                            ui.selectable_value(&mut self.cap_model, id.clone(), label);
                        }
                    });
            });
            ui.add_space(10.0);
            if self.cap_busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    theme::hint(ui, &pal, "Captioning… (loads the model on first use)");
                });
            } else if theme::wide(ui, &pal, "📝  Caption", BtnKind::Primary).clicked() {
                self.run_caption();
            }
            if let Some(err) = &self.cap_error {
                ui.add_space(8.0);
                error_box(ui, &pal, err);
            }
            if let Some(text) = &self.cap_result {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                let mut t = text.clone();
                ui.add(
                    egui::TextEdit::multiline(&mut t)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY)
                        .interactive(false),
                );
            }
        });
    }

    // ---------- Edit & Inpaint ----------

    pub fn edit_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "Edit & inpaint");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let edit_kind = if self.edit_mode == EditMode::Edit {
                    BtnKind::Tonal
                } else {
                    BtnKind::Outlined
                };
                let inpaint_kind = if self.edit_mode == EditMode::Inpaint {
                    BtnKind::Tonal
                } else {
                    BtnKind::Outlined
                };
                if theme::btn(ui, &pal, "Edit image", edit_kind).clicked() {
                    self.edit_mode = EditMode::Edit;
                }
                if theme::btn(ui, &pal, "Inpaint / outpaint", inpaint_kind).clicked() {
                    self.edit_mode = EditMode::Inpaint;
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if theme::btn(ui, &pal, "Open image file…", BtnKind::Outlined).clicked() {
                    if let Some(p) = pick_image() {
                        self.edit_file = Some(p);
                    }
                }
                match &self.edit_file {
                    Some(p) => ui.label(RichText::new(file_name(p)).size(13.0).color(pal.text)),
                    None => ui.label(
                        RichText::new("No image selected")
                            .size(13.0)
                            .color(pal.muted),
                    ),
                };
                ui.add_space(10.0);
                if self.edit_mode == EditMode::Inpaint {
                    if theme::btn(ui, &pal, "Open mask file…", BtnKind::Outlined).clicked() {
                        if let Some(p) = pick_image() {
                            self.edit_mask = Some(p);
                        }
                    }
                    match &self.edit_mask {
                        Some(p) => ui.label(RichText::new(file_name(p)).size(13.0).color(pal.text)),
                        None => ui.label(RichText::new("(no mask)").size(13.0).color(pal.muted)),
                    };
                }
            });
            ui.add_space(6.0);
            theme::field_label(ui, &pal, "Prompt (what should be there)");
            ui.add(
                egui::TextEdit::multiline(&mut self.edit_prompt)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("replace the sky with sunset clouds"),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                theme::field_label(ui, &pal, "Strength");
                ui.add(egui::Slider::new(&mut self.edit_strength, 0.05..=1.0).show_value(true));
                ui.add_space(10.0);
                theme::field_label(ui, &pal, "Size");
                egui::ComboBox::from_id_salt("edit_size")
                    .selected_text(self.edit_size.clone())
                    .show_ui(ui, |ui| {
                        for s in ["512x512", "512x768", "768x512", "768x768"] {
                            ui.selectable_value(&mut self.edit_size, s.to_string(), s);
                        }
                    });
            });
            ui.add_space(10.0);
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
                BtnKind::Primary,
            )
            .clicked()
            {
                self.run_edit();
            }
            if let Some(err) = &self.edit_error {
                ui.add_space(8.0);
                error_box(ui, &pal, err);
            }
            if let Some(res) = &self.edit_result {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);
                let b64 = res.b64.clone();
                if image_result_ui(ui, &pal, &res.tex, &res.info, &b64) {
                    self.save_b64_png(&b64, &format!("lenswright-edit-{}.png", unix_now()));
                }
            }
        });
        ui.add_space(8.0);
        theme::hint(
            ui,
            &pal,
            "Edit and inpaint need a diffusion model and sd-cli configured on the server.",
        );
    }

    // ---------- Models ----------

    pub fn models_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        let mut pending: Vec<(String, &'static str)> = Vec::new();

        theme::card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                theme::eyebrow(ui, &pal, "Installed models");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::btn(ui, &pal, "Refresh", BtnKind::Small).clicked() {
                        self.refresh();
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
                theme::hint(
                    ui,
                    &pal,
                    "No models installed yet. Add one below or install a file into the models folder.",
                );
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
            // Custom entries that are not installed yet.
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
                ui.add_space(4.0);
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
        });
        ui.add_space(12.0);

        // Add model
        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "Add model");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.add_repo)
                        .desired_width(260.0)
                        .hint_text("Hugging Face repo id (owner/repo) or direct URL"),
                );
                egui::ComboBox::from_id_salt("add_kind")
                    .selected_text(self.add_kind.clone())
                    .width(90.0)
                    .show_ui(ui, |ui| {
                        for k in ["image", "audio", "vlm", "upscale", "custom"] {
                            ui.selectable_value(&mut self.add_kind, k.to_string(), k);
                        }
                    });
                if theme::btn(ui, &pal, "Add & download", BtnKind::Tonal).clicked() {
                    self.add_model();
                }
            });
            if !self.progress.is_empty() {
                ui.add_space(8.0);
                for (id, v) in &self.progress {
                    let state = v["state"].as_str().unwrap_or("idle");
                    let pct = v["percent"].as_u64().unwrap_or(0) as f32 / 100.0;
                    let err = v["error"].as_str().unwrap_or("");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(id.clone()).size(13.0).color(pal.text));
                        ui.add(
                            egui::ProgressBar::new(pct)
                                .desired_width(220.0)
                                .text(format!("{:.0}% {state}", pct * 100.0)),
                        );
                        if !err.is_empty() {
                            ui.label(RichText::new(err).size(12.0).color(pal.red));
                        }
                    });
                }
            }
            ui.add_space(4.0);
            theme::hint(
                ui,
                &pal,
                "single-file GGUF/Safetensors artifacts and direct URLs are supported",
            );
        });
        ui.add_space(12.0);

        // Catalogue
        theme::card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                theme::eyebrow(
                    ui,
                    &pal,
                    &format!("Catalogue ({} models)", self.catalogue.len()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cat_filter)
                            .desired_width(180.0)
                            .hint_text("Filter…"),
                    );
                });
            });
            ui.add_space(4.0);
            let filter = self.cat_filter.trim().to_lowercase();
            let rows: Vec<Value> = self
                .catalogue
                .iter()
                .filter(|c| {
                    if filter.is_empty() {
                        return true;
                    }
                    let hay = format!(
                        "{} {} {} {}",
                        c["id"].as_str().unwrap_or(""),
                        c["name"].as_str().unwrap_or(""),
                        c["category"].as_str().unwrap_or(""),
                        c["platforms"].to_string()
                    )
                    .to_lowercase();
                    hay.contains(&filter)
                })
                .cloned()
                .collect();
            let mut show = 0usize;
            for c in &rows {
                if show >= 40 {
                    theme::hint(ui, &pal, "… refine the filter to see more");
                    break;
                }
                show += 1;
                let compat = c["compatibility"]["status"].as_str().unwrap_or("");
                let (c_ok, c_color) = match compat {
                    "READY" => (true, theme::ok_green()),
                    "INSUFFICIENT_MEMORY" | "INSUFFICIENT_DISK" => (true, pal.warn),
                    _ => (true, pal.muted),
                };
                let _ = c_ok;
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        let title = c["name"].as_str().unwrap_or(c["id"].as_str().unwrap_or(""));
                        ui.label(RichText::new(title).size(14.0).strong().color(pal.text));
                        let size = c["download_gb"]
                            .as_f64()
                            .map(|g| format!("{g:.1} GB"))
                            .unwrap_or_else(|| "? GB".into());
                        theme::hint(
                            ui,
                            &pal,
                            &format!(
                                "{} · {} · {} · {}",
                                c["tier"].as_str().unwrap_or(""),
                                c["category"].as_str().unwrap_or(""),
                                size,
                                c["platforms"]
                                    .as_array()
                                    .map(|a| a
                                        .iter()
                                        .filter_map(|x| x.as_str())
                                        .collect::<Vec<_>>()
                                        .join("+"))
                                    .unwrap_or_default()
                            ),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(url) = c["download_url"].as_str() {
                            if theme::btn(ui, &pal, "Open page", BtnKind::Small).clicked() {
                                open_url(url);
                            }
                        }
                        let text = match compat {
                            "READY" => "fits this device",
                            "INSUFFICIENT_MEMORY" => "too much memory",
                            "INSUFFICIENT_DISK" => "not enough disk",
                            "RUNTIME_MISSING" => "runtime missing",
                            other => other,
                        };
                        if !text.is_empty() {
                            ui.label(RichText::new(text).size(11.0).color(c_color));
                        }
                    });
                });
                ui.separator();
            }
            if rows.is_empty() {
                theme::hint(ui, &pal, "No catalogue entries match.");
            }
        });

        for (id, action) in pending {
            self.model_action(id, action);
        }
    }

    // ---------- Tasks ----------

    pub fn tasks_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        let mut pending: Vec<(String, &'static str)> = Vec::new();
        theme::card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                theme::eyebrow(ui, &pal, "Scheduled tasks");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::btn(ui, &pal, "Refresh", BtnKind::Small).clicked() {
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
        });
        for (id, action) in pending {
            match action {
                "run" => self.run_task(id),
                "delete" => self.delete_task(id),
                _ => {}
            }
        }
    }

    // ---------- Outputs ----------

    pub fn outputs_ui(&mut self, ui: &mut Ui, _ctx: &egui::Context) {
        let pal = self.pal;
        let mut pending: Vec<(String, &'static str)> = Vec::new();
        theme::card(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                theme::eyebrow(ui, &pal, &format!("Outputs ({})", self.outputs.len()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::btn(ui, &pal, "Refresh", BtnKind::Small).clicked() {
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
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(kind.to_uppercase())
                            .size(10.0)
                            .family(egui::FontFamily::Monospace)
                            .color(pal.muted),
                    );
                    ui.label(RichText::new(name).size(13.0).color(pal.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::btn(ui, &pal, "Delete", BtnKind::Small).clicked() {
                            pending.push((path.clone(), "delete"));
                        }
                        if theme::btn(ui, &pal, "Open", BtnKind::Small).clicked() {
                            pending.push((path.clone(), "open"));
                        }
                        theme::hint(ui, &pal, &fmt_size(size));
                    });
                });
                ui.separator();
            }
        });
        for (path, action) in pending {
            self.output_action(path, action);
        }
    }

    // ---------- Settings ----------

    pub fn settings_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = self.pal;
        let mut set_dark: Option<bool> = None;
        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "Appearance");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let dark_kind = if self.dark {
                    BtnKind::Tonal
                } else {
                    BtnKind::Outlined
                };
                let light_kind = if self.dark {
                    BtnKind::Outlined
                } else {
                    BtnKind::Tonal
                };
                if theme::btn(ui, &pal, "🌙 Dark", dark_kind).clicked() {
                    set_dark = Some(true);
                }
                if theme::btn(ui, &pal, "☀ Light", light_kind).clicked() {
                    set_dark = Some(false);
                }
            });
            theme::hint(
                ui,
                &pal,
                "Dark is the default: midnight blue surface, lavender accent.",
            );
        });
        ui.add_space(12.0);

        theme::card(ui, &pal, |ui| {
            theme::eyebrow(ui, &pal, "Server");
            ui.add_space(6.0);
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
                ];
                for (k, v) in rows {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{k:<14}"))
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
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if theme::btn(ui, &pal, "Open WebUI", BtnKind::Tonal).clicked() {
                    open_url(&format!("{}/webui", self.base));
                }
                if let Some(dir) = self
                    .settings
                    .as_ref()
                    .and_then(|s| s["data_dir"].as_str())
                    .map(PathBuf::from)
                {
                    if theme::btn(ui, &pal, "Open data folder", BtnKind::Outlined).clicked() {
                        open_path(&dir);
                    }
                }
            });
        });
        if let Some(dark) = set_dark {
            self.set_theme(dark, ctx);
        }
    }
}
