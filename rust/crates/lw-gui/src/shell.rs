//! The window around the pages: side bar, page title, messages, questions,
//! and what happens when the window is closed or hidden.

use std::time::{Duration, Instant};

use egui::{Align, Align2, Layout, Margin, RichText, Ui};

use crate::app::{App, Tab};
use crate::i18n::tr;
use crate::theme::{self, Icon};

/// Below this width the side bar shows only icons.
const WIDE_FROM: f32 = 860.0;
const FADE_SECONDS: f32 = 0.16;

impl App {
    /// Everything that is painted. Uses only the context, so tests can run it
    /// without a window.
    pub fn frame(&mut self, ctx: &egui::Context) {
        self.handle_events(ctx);
        self.follow_system_theme(ctx);
        self.side_bar(ctx);
        let room = ctx.screen_rect().width();
        let edge = if room < 600.0 { 14.0 } else { 26.0 };
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::bg())
                    .inner_margin(Margin::symmetric(edge, 0.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(self.tab.name())
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let shown = self.tab_since.elapsed().as_secs_f32() / FADE_SECONDS;
                        if shown < 1.0 && !theme::calm() {
                            ui.set_opacity(egui::emath::easing::quadratic_out(shown));
                            ctx.request_repaint();
                        }
                        // Long lines are hard to read on a large screen.
                        ui.set_max_width(ui.available_width().min(1180.0));
                        ui.add_space(20.0);
                        self.page_head(ui);
                        ui.add_space(10.0);
                        ui.add_enabled_ui(self.ask.is_none(), |ui| self.page(ui));
                        ui.add_space(24.0);
                    });
            });
        self.question(ctx);
        self.message(ctx);
    }

    fn page_head(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let width = ui.available_width() - 50.0;
            ui.allocate_ui_with_layout(
                egui::vec2(width, 46.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(theme::title(tr(self.tab.name()), theme::FS_XL));
                    theme::hint(ui, self.tab.note());
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::icon_button(ui, Icon::Refresh, "Load again").clicked() {
                    self.refresh();
                    self.refresh_tasks();
                    self.say(tr("Loaded again"));
                }
            });
        });
        if !self.online {
            ui.add_space(6.0);
            theme::note(
                ui,
                tr("The built-in server does not answer. Close Lenswright and open it again."),
                theme::err(),
            );
        }
        let new_version = self
            .update
            .result
            .as_ref()
            .is_some_and(|info| info["update_available"] == true);
        if new_version && matches!(self.tab, Tab::Overview) {
            ui.add_space(6.0);
            theme::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    theme::badge(ui, "A new version is available", theme::accent());
                    if theme::secondary(ui, "Show").clicked() {
                        self.open(Tab::Settings);
                    }
                });
            });
        }
    }

    fn side_bar(&mut self, ctx: &egui::Context) {
        let wide = ctx.screen_rect().width() >= WIDE_FROM;
        egui::SidePanel::left("side bar")
            .exact_width(if wide { 214.0 } else { 60.0 })
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::none()
                    .fill(theme::sidebar_bg())
                    .inner_margin(Margin::symmetric(10.0, 16.0)),
            )
            .show(ctx, |ui| {
                if wide {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.label(theme::title("Lenswright", theme::FS_LG));
                    });
                    ui.add_space(8.0);
                }
                ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                    self.server_state(ui, wide);
                    ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| self.nav_list(ui, wide));
                    });
                });
            });
    }

    fn nav_list(&mut self, ui: &mut Ui, wide: bool) {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (group, tab) in Tab::ALL {
            if !group.is_empty() {
                ui.add_space(10.0);
                if wide {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().interact_size.y = 20.0;
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(tr(group))
                                .size(theme::FS_SM)
                                .color(theme::muted()),
                        );
                    });
                } else {
                    theme::separator(ui);
                }
            }
            if theme::nav(ui, tab.icon(), tab.name(), tab == self.tab, wide).clicked() {
                self.open(tab);
            }
        }
    }

    fn server_state(&self, ui: &mut Ui, wide: bool) {
        let (text, color) = if self.online {
            ("Running on this computer", theme::ok())
        } else {
            ("The server is not running", theme::err())
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 20.0;
            ui.add_space(if wide { 10.0 } else { 14.0 });
            let (rect, dot) = ui.allocate_exact_size(egui::Vec2::splat(10.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 4.0, color);
            if wide {
                ui.label(
                    RichText::new(tr(text))
                        .size(theme::FS_SM)
                        .color(theme::muted()),
                );
            } else {
                dot.on_hover_text(tr(text));
            }
        });
    }

    fn question(&mut self, ctx: &egui::Context) {
        let Some(question) = &self.ask else { return };
        let (mut yes, mut no) = (false, ctx.input(|i| i.key_pressed(egui::Key::Escape)));
        let id = egui::Id::new("question");
        egui::Area::new(id.with("shade"))
            .order(egui::Order::Middle)
            .fixed_pos(egui::Pos2::ZERO)
            .show(ctx, |ui| {
                let all = ctx.screen_rect();
                ui.painter()
                    .rect_filled(all, 0.0, egui::Color32::from_black_alpha(140));
                no |= ui.allocate_rect(all, egui::Sense::click()).clicked();
            });
        egui::Area::new(id)
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(theme::surface())
                    .stroke(egui::Stroke::new(1.0_f32, theme::border_strong()))
                    .rounding(theme::RADIUS_CARD)
                    .inner_margin(Margin::same(22.0))
                    .show(ui, |ui| {
                        ui.set_width((ctx.screen_rect().width() - 80.0).min(400.0));
                        ui.label(theme::title(&question.title, theme::FS_LG));
                        theme::note(ui, &question.text, theme::ink_soft());
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            yes = theme::danger(ui, question.yes).clicked();
                            let cancel = theme::secondary(ui, "Cancel");
                            // The safe answer is ready for the keyboard.
                            if ui.memory(|m| m.focused().is_none()) {
                                cancel.request_focus();
                            }
                            no |= cancel.clicked();
                        });
                    });
            });
        if yes {
            if let Some(question) = self.ask.take() {
                (question.action)(self);
            }
        } else if no {
            self.ask = None;
        }
    }

    fn message(&mut self, ctx: &egui::Context) {
        let Some((text, since)) = &self.toast else {
            return;
        };
        // Longer texts need longer to read.
        let limit = Duration::from_millis(2500 + 45 * text.chars().count() as u64);
        let age = since.elapsed();
        if age > limit {
            self.toast = None;
            return;
        }
        let fade = if theme::calm() {
            1.0
        } else {
            (age.as_secs_f32() / FADE_SECONDS).min(1.0)
        };
        egui::Area::new(egui::Id::new("message"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::RIGHT_BOTTOM, [-20.0, -20.0 + (1.0 - fade) * 10.0])
            .show(ctx, |ui| {
                ui.set_opacity(fade);
                egui::Frame::none()
                    .fill(theme::surface())
                    .stroke(egui::Stroke::new(1.0_f32, theme::accent()))
                    .rounding(10.0)
                    .inner_margin(Margin::symmetric(16.0, 11.0))
                    .show(ui, |ui| {
                        ui.set_max_width(340.0);
                        ui.add(egui::Label::new(RichText::new(text).color(theme::ink())).wrap());
                    });
            });
        ctx.request_repaint_after(if fade < 1.0 {
            Duration::ZERO
        } else {
            limit - age
        });
    }

    /// Hide or minimize the window; the server keeps running.
    fn hide(&self, ctx: &egui::Context) {
        if self.tray.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        } else {
            crate::desktop::minimize_own_window(ctx);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(at) = self.minimize_at {
            // The window is shown after its first painted frame; minimizing
            // before that is undone by winit's show. Wait briefly instead.
            let now = Instant::now();
            if now >= at {
                self.minimize_at = None;
                self.hide(ctx);
            } else {
                ctx.request_repaint_after(at - now);
            }
        }

        // Tray menu / icon clicks. Windows handles them in `Tray::create`.
        #[cfg(not(windows))]
        if let Some(tray) = &self.tray {
            match tray.poll() {
                Some(crate::tray::TrayEvent::Show) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                Some(crate::tray::TrayEvent::Hide) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                Some(crate::tray::TrayEvent::Quit) => self.quit(ctx),
                None => {}
            }
            // The tray is polled, so keep the loop awake to notice its clicks.
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        // Closing keeps the server alive unless the user chose otherwise. On
        // Windows `native_window` normally handles this first, because a
        // minimized window gets no update.
        if ctx.input(|i| i.viewport().close_requested()) && !crate::desktop::close_ends() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide(ctx);
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        if let Some(path) = dropped {
            self.handle_dropped(path);
        }
        if crate::desktop::hidden() {
            // Nothing to draw, and nothing that would ask for the next frame.
            self.handle_events(ctx);
            return;
        }
        self.keep_current(ctx);
        self.frame(ctx);
    }
}
