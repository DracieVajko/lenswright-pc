//! eframe shell: top bar, sidebar, animated tab content, toast.

use egui::RichText;
use serde_json::Value;

use crate::app::{App, Tab};
use crate::theme::{self, BtnKind};

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Drain background results.
        while let Ok(msg) = self.rx.try_recv() {
            self.handle_msg(ctx, msg);
        }
        // Drag & drop files onto the window.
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
        ctx.set_visuals({
            let mut v = ctx.style().visuals.clone();
            v.window_rounding = egui::Rounding::same(14.0);
            v
        });

        // ---------- Top bar ----------
        egui::TopBottomPanel::top("topbar")
            .frame(
                egui::Frame::none()
                    .fill(pal.bg)
                    .inner_margin(egui::Margin::symmetric(20.0, 14.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        theme::eyebrow(ui, &pal, "Lenswright  local AI");
                        ui.label(
                            RichText::new(self.tab.label())
                                .size(22.0)
                                .strong()
                                .color(pal.text),
                        );
                        ui.label(
                            RichText::new(self.tab.subtitle())
                                .size(13.0)
                                .color(pal.muted),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let theme_label = if self.dark { "☀ Light" } else { "🌙 Dark" };
                        if theme::btn(ui, &pal, theme_label, BtnKind::Outlined).clicked() {
                            let dark = !self.dark;
                            self.set_theme(dark, ctx);
                        }
                        if theme::btn(ui, &pal, "⟳ Refresh", BtnKind::Outlined).clicked() {
                            self.refresh();
                            self.toast("Refreshed");
                        }
                    });
                });
            });

        // ---------- Sidebar ----------
        egui::SidePanel::left("sidebar")
            .exact_width(218.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(pal.bg)
                    .inner_margin(egui::Margin::symmetric(14.0, 14.0)),
            )
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Lenswright")
                        .size(20.0)
                        .strong()
                        .color(pal.text),
                );
                theme::hint(ui, &pal, "local AI workbench");
                ui.add_space(12.0);

                for tab in Tab::ALL {
                    let label = format!("{}   {}", tab.icon(), tab.label());
                    if theme::nav(ui, &pal, &label, tab == self.tab).clicked() {
                        self.switch_tab(tab);
                    }
                    ui.add_space(2.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.add_space(4.0);
                    theme::hint(
                        ui,
                        &pal,
                        &format!("{}  ·  online", self.base.trim_start_matches("http://")),
                    );
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("•").size(16.0).color(if self.server_ok {
                            theme::ok_green()
                        } else {
                            pal.red
                        }));
                        theme::hint(ui, &pal, "server");
                    });
                });
            });

        // ---------- Content ----------
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(pal.bg).inner_margin(egui::Margin {
                left: 18.0,
                right: 18.0,
                top: 4.0,
                bottom: 14.0,
            }))
            .show(ctx, |ui| {
                // Fade + slide animation on tab switch.
                let elapsed = self.tab_started.elapsed().as_secs_f32();
                let t = (elapsed / 0.22).clamp(0.0, 1.0);
                if t < 1.0 {
                    ctx.request_repaint();
                }
                let ease = 1.0 - (1.0 - t).powi(3);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.scope(|ui| {
                            ui.set_opacity(ease);
                            ui.add_space((1.0 - ease) * 10.0);
                            match self.tab {
                                Tab::Overview => self.overview_ui(ui),
                                Tab::Generate => self.generate_ui(ui, ctx),
                                Tab::Chat => self.chat_ui(ui, ctx),
                                Tab::Transcribe => self.transcribe_ui(ui, ctx),
                                Tab::Upscale => self.upscale_ui(ui, ctx),
                                Tab::Caption => self.caption_ui(ui, ctx),
                                Tab::Edit => self.edit_ui(ui, ctx),
                                Tab::Models => self.models_ui(ui, ctx),
                                Tab::Tasks => self.tasks_ui(ui, ctx),
                                Tab::Outputs => self.outputs_ui(ui, ctx),
                                Tab::Settings => self.settings_ui(ui, ctx),
                            }
                        });
                    });
            });

        // ---------- Toast ----------
        let expired = self
            .toast
            .as_ref()
            .map(|(_, at)| at.elapsed().as_secs_f32() > 4.0)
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
                        .fill(pal.panel2)
                        .stroke(egui::Stroke::new(1.0_f32, pal.border))
                        .rounding(egui::Rounding::same(12.0))
                        .inner_margin(egui::Margin::symmetric(14.0, 9.0))
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).size(13.0).color(pal.text));
                        });
                });
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let _ = Value::Null;
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(
            "theme",
            if self.dark { "dark" } else { "light" }.to_string(),
        );
    }
}
