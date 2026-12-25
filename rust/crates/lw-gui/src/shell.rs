//! eframe shell mirroring the WebUI layout: top bar, sidebar, main panel with
//! the tab content, the dark console panel and the recent-outputs panel.

use std::time::Instant;

use egui::{RichText, Ui};

use crate::app::{App, Tab};
use crate::screens::fmt_elapsed;
use crate::theme::{self, BtnKind};

impl App {
    fn console_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let pal = self.pal;
        let on_accent = pal.on_brand;
        let eyebrow_color = theme::mix(pal.brand_panel, pal.on_brand, 0.55);
        let box_fill = theme::mix(pal.brand_panel, pal.on_brand, 0.06);
        let box_border = theme::mix(pal.brand_panel, pal.on_brand, 0.12);
        egui::Frame::none()
            .fill(pal.brand_panel)
            .rounding(egui::Rounding::same(theme::R_MD))
            .inner_margin(egui::Margin::same(20.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    theme::eyebrow_color(ui, eyebrow_color, "Console · every action");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::btn(ui, &pal, "clear", BtnKind::Small).clicked() {
                            self.log_lines.clear();
                        }
                        if theme::btn(ui, &pal, "copy", BtnKind::Small).clicked() {
                            ctx.copy_text(self.log_lines.join("\n"));
                            self.toast("Console copied");
                        }
                    });
                });
                ui.add_space(4.0);
                egui::Frame::none()
                    .fill(box_fill)
                    .stroke(egui::Stroke::new(1.0_f32, box_border))
                    .rounding(egui::Rounding::same(theme::R_SM))
                    .inner_margin(egui::Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical()
                            .id_salt("console_scroll")
                            .max_height(160.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                if self.log_lines.is_empty() {
                                    ui.label(
                                        RichText::new("No activity yet. Actions and their results appear here.")
                                            .size(11.0)
                                            .family(egui::FontFamily::Monospace)
                                            .color(theme::mix(pal.brand_panel, on_accent, 0.55)),
                                    );
                                }
                                for line in &self.log_lines {
                                    ui.label(
                                        RichText::new(line)
                                            .size(11.0)
                                            .family(egui::FontFamily::Monospace)
                                            .color(on_accent),
                                    );
                                }
                            });
                    });
            });
    }

    fn recent_outputs_ui(&mut self, ui: &mut Ui) {
        let pal = self.pal;
        let count = self.outputs.len();
        theme::panel(ui, &pal, |ui| {
            ui.horizontal(|ui| {
                theme::eyebrow(ui, &pal, "Recent outputs");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::btn(ui, &pal, "View all", BtnKind::Small).clicked() {
                        self.switch_tab(Tab::Outputs);
                    }
                    theme::hint(ui, &pal, &format!("{count} file(s)"));
                });
            });
            ui.add_space(6.0);
            if self.outputs.is_empty() {
                theme::hint(
                    ui,
                    &pal,
                    "No outputs yet. Generate an image or run a job to see results here.",
                );
            } else {
                for o in self.outputs.iter().take(4) {
                    let name = o["name"].as_str().unwrap_or("").to_string();
                    let kind = o["kind"].as_str().unwrap_or("").to_string();
                    let path = o["path"].as_str().unwrap_or("");
                    let elapsed = fmt_elapsed(o["elapsed"].as_f64().unwrap_or(0.0));
                    let tex = self.thumbs.get(path);
                    ui.horizontal(|ui| {
                        theme::output_tile(ui, &pal, tex, &kind, 28.0);
                        ui.label(
                            RichText::new(kind.to_uppercase())
                                .size(10.0)
                                .family(egui::FontFamily::Monospace)
                                .color(pal.muted),
                        );
                        ui.label(RichText::new(name).size(13.0).color(pal.text));
                        if !elapsed.is_empty() {
                            theme::hint(ui, &pal, &elapsed);
                        }
                    });
                }
            }
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let has_tray = self.tray.is_some();
        if let Some(at) = self.minimize_at {
            // The window is shown after its first painted frame; minimizing
            // before that is undone by winit's show. Wait briefly instead.
            if Instant::now() >= at {
                self.minimize_at = None;
                if has_tray {
                    // Silent start: only the tray icon stays, no taskbar entry.
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                } else {
                    crate::desktop::minimize_own_window(ctx);
                }
            } else {
                ctx.request_repaint_after(at - Instant::now());
            }
        }
        while let Ok(msg) = self.rx.try_recv() {
            self.handle_msg(ctx, msg);
        }

        // Tray menu / icon clicks. Windows handles them in `Tray::create`.
        #[cfg(not(windows))]
        if let Some(tray) = &self.tray {
            if let Some(event) = tray.poll() {
                match event {
                    crate::tray::TrayEvent::Show => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    crate::tray::TrayEvent::Hide => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    }
                    crate::tray::TrayEvent::Quit => {
                        crate::desktop::begin_quit();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
            // The tray is polled, so keep the loop awake to notice its clicks.
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }

        // Closing the window keeps the server alive: hide to the tray when we
        // have one, otherwise minimize. Cancel the close so eframe keeps the
        // window (and the process) alive. On Windows `native_window` normally
        // handles this first, because a minimized window gets no update.
        if ctx.input(|i| i.viewport().close_requested()) && !crate::desktop::is_quitting() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if has_tray {
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else {
                crate::desktop::minimize_own_window(ctx);
            }
        }
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if let Some(path) = dropped.first() {
            self.handle_dropped(path.clone());
        }

        let pal = self.pal;
        let on_accent = pal.on_brand;

        // ---------- Top bar (eyebrow + brand left, actions right) ----------
        egui::TopBottomPanel::top("topbar")
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .inner_margin(egui::Margin {
                        left: 24.0,
                        right: 24.0,
                        top: 12.0,
                        bottom: 12.0,
                    }),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("LENSWRIGHT  LOCAL AI")
                            .size(10.0)
                            .family(egui::FontFamily::Monospace)
                            .color(pal.muted),
                    );
                    ui.add_space(4.0);
                    ui.label(RichText::new("lenswright").size(22.0).color(pal.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let theme_label = if self.dark { "☀ Light" } else { "🌙 Dark" };
                        if theme::btn(ui, &pal, theme_label, BtnKind::Dl).clicked() {
                            let dark = !self.dark;
                            self.set_theme(dark, ctx);
                        }
                        if theme::btn(ui, &pal, "⟳ Refresh", BtnKind::Dl).clicked() {
                            self.refresh();
                            self.log("BTN", "topbar", "refresh");
                            self.toast("Refreshed");
                        }
                    });
                });
                // Bottom hairline of the topbar.
                let r = ui.max_rect();
                ui.painter().hline(
                    r.x_range().expand(24.0),
                    r.bottom() + 12.0,
                    egui::Stroke::new(1.0_f32, pal.border),
                );
            });

        // ---------- Sidebar ----------
        egui::SidePanel::left("sidebar")
            .exact_width(232.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(pal.panel)
                    .inner_margin(egui::Margin {
                        left: 12.0,
                        right: 12.0,
                        top: 20.0,
                        bottom: 14.0,
                    }),
            )
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(RichText::new("lenswright").size(22.0).color(pal.text));
                theme::eyebrow(ui, &pal, "Local AI workbench");
                ui.add_space(14.0);

                for tab in Tab::ALL {
                    let label = format!("{}  {}", tab.icon(), tab.label());
                    if theme::nav(ui, &pal, &label, tab == self.tab).clicked() {
                        self.switch_tab(tab);
                    }
                    ui.add_space(2.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(2.0);
                    theme::eyebrow(ui, &pal, "10 tools · one local API");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("•").size(16.0).color(if self.server_ok {
                            pal.ok
                        } else {
                            pal.red
                        }));
                        theme::hint(
                            ui,
                            &pal,
                            if self.server_ok {
                                "Server connected"
                            } else {
                                "Server offline"
                            },
                        );
                    });
                });

                // Right hairline of the sidebar.
                let r = ui.max_rect();
                let clip = ui.clip_rect();
                ui.painter().vline(
                    r.right() + 12.0,
                    clip.y_range(),
                    egui::Stroke::new(1.0_f32, pal.border),
                );
            });

        // ---------- Main column ----------
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(pal.bg).inner_margin(egui::Margin {
                left: 24.0,
                right: 24.0,
                top: 18.0,
                bottom: 18.0,
            }))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let t = (self.tab_started.elapsed().as_secs_f32() / 0.16).clamp(0.0, 1.0);
                        if t < 1.0 {
                            ctx.request_repaint();
                        }
                        let ease = 1.0 - (1.0 - t).powi(3);

                        ui.scope(|ui| {
                            ui.set_opacity(ease);
                            // Main panel with the active tab's content.
                            theme::panel(ui, &pal, |ui| match self.tab {
                                Tab::Overview => self.overview_ui(ui),
                                Tab::Generate => self.generate_ui(ui, ctx),
                                Tab::Transcribe => self.transcribe_ui(ui, ctx),
                                Tab::Upscale => self.upscale_ui(ui, ctx),
                                Tab::Caption => self.caption_ui(ui, ctx),
                                Tab::Edit => self.edit_ui(ui, ctx),
                                Tab::Tools => self.tools_ui(ui, ctx),
                                Tab::Voice => self.voice_ui(ui, ctx),
                                Tab::Outputs => self.outputs_ui(ui, ctx),
                                Tab::Models => self.models_ui(ui, ctx),
                                Tab::Settings => self.settings_ui(ui, ctx),
                                Tab::Tasks => self.tasks_ui(ui, ctx),
                            });
                            ui.add_space(16.0);
                            self.console_ui(ui, ctx);
                            ui.add_space(16.0);
                            self.recent_outputs_ui(ui);
                        });
                    });
            });

        // ---------- Toast ----------
        let expired = self
            .toast
            .as_ref()
            .map(|(_, at)| at.elapsed().as_secs_f32() > 3.0)
            .unwrap_or(false);
        if expired {
            self.toast = None;
        }
        if let Some((msg, _)) = &self.toast {
            let msg = msg.clone();
            egui::Area::new(egui::Id::new("toast"))
                .anchor(egui::Align2::RIGHT_BOTTOM, [-18.0, -18.0])
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(pal.panel)
                        .stroke(egui::Stroke::new(1.0_f32, pal.border))
                        .rounding(egui::Rounding::same(theme::R_SM))
                        .inner_margin(egui::Margin::symmetric(14.0, 9.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).size(13.0).color(pal.text));
                        });
                });
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let _ = on_accent;
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(
            "theme_v2",
            if self.dark { "dark" } else { "light" }.to_string(),
        );
    }
}
