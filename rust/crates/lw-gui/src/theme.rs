//! Design tokens shared with the Android app and the WebUI.
//!
//! Dark: midnight blue surface (#010120), lavender CTA (#BDBBFF).
//! Light: pure white canvas, midnight CTA (#010120).

use egui::{Color32, Response, RichText, Rounding, Stroke, Ui, Vec2};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub panel2: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent_on: Color32,
    pub red: Color32,
    pub warn: Color32,
}

fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            dark,
            bg: rgb(0x010120),
            panel: rgb(0x010120),
            panel2: rgb(0x1B1B44),
            text: rgb(0xFFFFFF),
            muted: rgb(0xB4B4CC),
            border: rgb(0x35356B),
            accent: rgb(0xBDBBFF),
            accent_on: rgb(0x010120),
            red: rgb(0xB62324),
            warn: rgb(0xD29922),
        }
    } else {
        Palette {
            dark,
            bg: rgb(0xFFFFFF),
            panel: rgb(0xFFFFFF),
            panel2: rgb(0xF3F4F8),
            text: rgb(0x000000),
            muted: rgb(0x666666),
            border: rgb(0xEBEBEB),
            accent: rgb(0x010120),
            accent_on: rgb(0xFFFFFF),
            red: rgb(0xDC2626),
            warn: rgb(0xEAB308),
        }
    }
}

/// Linear mix of two colours (a = 0, b = 1).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Apply the palette to the whole egui context.
pub fn apply(ctx: &egui::Context, pal: &Palette) {
    let mut v = if pal.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.override_text_color = Some(pal.text);
    v.panel_fill = pal.bg;
    v.window_fill = pal.panel;
    v.faint_bg_color = pal.panel2;
    v.extreme_bg_color = if pal.dark {
        rgb(0x0B0B2E)
    } else {
        rgb(0xFFFFFF)
    };
    v.code_bg_color = pal.panel2;
    v.window_stroke = Stroke::new(1.0_f32, pal.border);
    v.window_rounding = Rounding::same(14.0);
    v.menu_rounding = Rounding::same(10.0);
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.selection.bg_fill = mix(pal.bg, pal.accent, 0.35);
    v.selection.stroke = Stroke::new(1.0_f32, pal.accent);
    v.hyperlink_color = pal.accent;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = pal.panel;
    w.noninteractive.weak_bg_fill = pal.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text);
    w.noninteractive.rounding = Rounding::same(10.0);

    for (state, fill) in [(&mut w.inactive, pal.panel2), (&mut w.open, pal.panel2)] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0_f32, pal.border);
        state.fg_stroke = Stroke::new(1.0_f32, pal.text);
        state.rounding = Rounding::same(10.0);
        state.expansion = 0.0;
    }
    w.hovered.bg_fill = mix(pal.panel2, pal.accent, 0.14);
    w.hovered.weak_bg_fill = mix(pal.panel2, pal.accent, 0.14);
    w.hovered.bg_stroke = Stroke::new(1.0_f32, mix(pal.border, pal.accent, 0.4));
    w.hovered.fg_stroke = Stroke::new(1.0_f32, pal.text);
    w.hovered.rounding = Rounding::same(10.0);
    w.hovered.expansion = 0.0;

    w.active.bg_fill = mix(pal.panel2, pal.accent, 0.3);
    w.active.weak_bg_fill = mix(pal.panel2, pal.accent, 0.3);
    w.active.bg_stroke = Stroke::new(1.0_f32, pal.accent);
    w.active.fg_stroke = Stroke::new(1.0_f32, pal.text);
    w.active.rounding = Rounding::same(10.0);
    w.active.expansion = 0.0;

    ctx.set_visuals(v);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    style.spacing.interact_size.y = 36.0;
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = false;
    ctx.set_style(style);
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum BtnKind {
    Primary,
    Tonal,
    Outlined,
    Danger,
    /// Compact row action (Install / Stop / Delete in lists).
    Small,
}

fn button_colors(
    pal: &Palette,
    kind: BtnKind,
) -> (Color32, Color32, Color32, Color32, Color32, Color32) {
    // (bg, hover_bg, active_bg, fg, border, hover_border)
    let up = if pal.dark {
        rgb(0xFFFFFF)
    } else {
        rgb(0x000000)
    };
    match kind {
        BtnKind::Primary => {
            let bg = pal.accent;
            let fg = pal.accent_on;
            let hover = mix(bg, up, 0.16);
            (bg, hover, mix(bg, up, 0.28), fg, bg, mix(bg, up, 0.35))
        }
        BtnKind::Tonal | BtnKind::Small => {
            let bg = pal.panel2;
            (
                bg,
                mix(bg, pal.accent, 0.16),
                mix(bg, pal.accent, 0.28),
                pal.accent,
                pal.border,
                mix(pal.border, pal.accent, 0.5),
            )
        }
        BtnKind::Outlined => (
            Color32::TRANSPARENT,
            pal.panel2,
            mix(pal.panel2, pal.accent, 0.2),
            pal.accent,
            pal.border,
            pal.accent,
        ),
        BtnKind::Danger => {
            let bg = pal.red;
            let fg = rgb(0xFFFFFF);
            let hover = mix(bg, rgb(0xFFFFFF), 0.14);
            (bg, hover, mix(bg, rgb(0x000000), 0.18), fg, bg, hover)
        }
    }
}

/// Apply button visuals for the duration of `add`.
pub fn with_button_style<R>(
    ui: &mut Ui,
    pal: &Palette,
    kind: BtnKind,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let (bg, hover_bg, active_bg, fg, border, hover_border) = button_colors(pal, kind);
    let radius = if kind == BtnKind::Small { 10.0 } else { 12.0 };
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for (state, bg, fg, stroke) in [
            (&mut w.inactive, bg, fg, border),
            (&mut w.hovered, hover_bg, fg, hover_border),
            (&mut w.active, active_bg, fg, hover_border),
            (&mut w.open, bg, fg, border),
        ] {
            state.weak_bg_fill = bg;
            state.bg_fill = bg;
            state.fg_stroke = Stroke::new(1.0_f32, fg);
            state.bg_stroke = Stroke::new(1.0_f32, stroke);
            state.rounding = Rounding::same(radius);
            state.expansion = 0.0;
        }
        add(ui)
    })
    .inner
}

fn button_text(text: &str, pal: &Palette, kind: BtnKind) -> RichText {
    let (_, _, _, fg, _, _) = button_colors(pal, kind);
    RichText::new(text)
        .size(if kind == BtnKind::Small { 12.5 } else { 14.0 })
        .strong()
        .color(fg)
}

/// A button with the Lenswright look. Call `ui.add_sized([w, h], ...)` or use
/// the `button`/`wide_button` helpers below.
pub fn button<'a>(pal: &Palette, text: &str, kind: BtnKind) -> egui::Button<'a> {
    let (_, _, _, _, _, _) = button_colors(pal, kind);
    egui::Button::new(button_text(text, pal, kind))
        .rounding(Rounding::same(if kind == BtnKind::Small {
            10.0
        } else {
            12.0
        }))
        .min_size(Vec2::new(
            0.0,
            if kind == BtnKind::Small { 34.0 } else { 44.0 },
        ))
}

/// Convenience: add a standard button using the palette (hover/active states work
/// because the visuals are set for the duration of the call).
pub fn btn(ui: &mut Ui, pal: &Palette, text: &str, kind: BtnKind) -> Response {
    with_button_style(ui, pal, kind, |ui| ui.add(button(pal, text, kind)))
}

/// Full-width button (primary CTA style).
pub fn wide(ui: &mut Ui, pal: &Palette, text: &str, kind: BtnKind) -> Response {
    let height = if kind == BtnKind::Small { 34.0 } else { 46.0 };
    let w = ui.available_width();
    with_button_style(ui, pal, kind, |ui| {
        ui.add_sized([w, height], button(pal, text, kind))
    })
}

/// Small status pill (e.g. READY / INSUFFICIENT_MEMORY).
#[allow(dead_code)]
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(mix(color, Color32::BLACK, 0.75))
        .stroke(Stroke::new(1.0_f32, color))
        .rounding(Rounding::same(999.0))
        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(color));
        });
}

/// Rounded card container.
pub fn card<R>(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(pal.panel)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(14.0))
        .inner_margin(egui::Margin::same(18.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Uppercase monospace eyebrow label.
pub fn eyebrow(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.5)
            .family(egui::FontFamily::Monospace)
            .color(pal.muted),
    );
}

/// Small muted label.
pub fn hint(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(pal.muted));
}

/// Field label.
pub fn field_label(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.0)
            .family(egui::FontFamily::Monospace)
            .color(pal.muted),
    );
}

/// Sidebar navigation button.
pub fn nav(ui: &mut Ui, pal: &Palette, label: &str, selected: bool) -> Response {
    let w = ui.available_width();
    let radius = 12.0;
    let up = if pal.dark {
        rgb(0xFFFFFF)
    } else {
        rgb(0x000000)
    };
    let (bg, hover_bg, fg) = if selected {
        (pal.accent, pal.accent, pal.accent_on)
    } else {
        (Color32::TRANSPARENT, pal.panel2, pal.text)
    };
    ui.scope(|ui| {
        let wv = &mut ui.visuals_mut().widgets;
        for (state, fill) in [
            (&mut wv.inactive, bg),
            (
                &mut wv.hovered,
                if selected {
                    mix(bg, up, 0.12)
                } else {
                    hover_bg
                },
            ),
            (
                &mut wv.active,
                if selected {
                    mix(bg, up, 0.22)
                } else {
                    mix(pal.panel2, pal.accent, 0.2)
                },
            ),
            (&mut wv.open, bg),
        ] {
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.0_f32, fg);
            state.rounding = Rounding::same(radius);
            state.expansion = 0.0;
        }
        ui.add_sized(
            [w, 40.0],
            egui::Button::new(RichText::new(label).size(14.0).strong().color(fg))
                .rounding(Rounding::same(radius)),
        )
    })
    .inner
}

/// Status dot colour (green).
pub fn ok_green() -> Color32 {
    Color32::from_rgb(0x3F, 0xB9, 0x50)
}
