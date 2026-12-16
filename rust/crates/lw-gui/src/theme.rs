//! Design tokens matching the WebUI (`pc/webui_unified.html`).
//!
//! Light is the default (pure white canvas, midnight CTA #010120, sharp 4px
//! geometry); dark swaps to midnight blue surface with a lavender CTA.
//! Components mirror the WebUI classes: `.dl`, `.go`, `.btn-sage`, `.eyebrow`,
//! `.stat-card`, `.status-block`, `.state`, `.hero-accent`, `.console-panel`.

use egui::{
    pos2, Align2, Color32, FontId, Rect, Response, RichText, Rounding, Stroke, TextureHandle, Ui,
    Vec2,
};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub panel: Color32,
    pub panel2: Color32,
    pub input: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub border: Color32,
    pub accent: Color32,
    pub accent_on: Color32,
    /// Dark brand panel (hero card, console) - same role in both themes so
    /// light and dark stay one style, only the surrounding surfaces flip.
    pub brand_panel: Color32,
    pub brand_panel_hi: Color32,
    pub on_brand: Color32,
    pub red: Color32,
    pub warn: Color32,
    pub ok: Color32,
    pub sage: Color32,
    pub sage_ink: Color32,
}

fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            dark,
            bg: rgb(0x0B0B0D),
            panel: rgb(0x151517),
            panel2: rgb(0x1E1E21),
            input: rgb(0x121214),
            text: rgb(0xF2F2F4),
            muted: rgb(0x9A9AA2),
            border: rgb(0x26262B),
            accent: rgb(0xA9CE8B),
            accent_on: rgb(0x14200D),
            brand_panel: rgb(0x101012),
            brand_panel_hi: rgb(0x22301A),
            on_brand: rgb(0xF5F6F3),
            red: rgb(0xE06C75),
            warn: rgb(0xE5C07B),
            ok: rgb(0x8CC98C),
            sage: rgb(0xA9CE8B),
            sage_ink: rgb(0x14200D),
        }
    } else {
        Palette {
            dark,
            bg: rgb(0xF6F6F3),
            panel: rgb(0xFFFFFF),
            panel2: rgb(0xEFEFEA),
            input: rgb(0xFFFFFF),
            text: rgb(0x14140F),
            muted: rgb(0x6B6B63),
            border: rgb(0xE4E4DC),
            accent: rgb(0x33511F),
            accent_on: rgb(0xFFFFFF),
            brand_panel: rgb(0x12140F),
            brand_panel_hi: rgb(0x2A3A1F),
            on_brand: rgb(0xF5F6F3),
            red: rgb(0xC0392B),
            warn: rgb(0xA97B00),
            ok: rgb(0x2F7D32),
            sage: rgb(0xCBE3B4),
            sage_ink: rgb(0x1C2A16),
        }
    }
}

/// Linear mix of two colours (a = 0, b = 1).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub const R_SM: f32 = 12.0;
pub const R_MD: f32 = 20.0;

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
    v.extreme_bg_color = pal.input;
    v.code_bg_color = pal.panel2;
    v.window_stroke = Stroke::new(1.0_f32, pal.border);
    v.window_rounding = Rounding::same(R_MD);
    v.menu_rounding = Rounding::same(R_SM);
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.selection.bg_fill = mix(pal.bg, pal.accent, 0.25);
    v.selection.stroke = Stroke::new(1.0_f32, pal.accent);
    v.hyperlink_color = pal.accent;

    let up = if pal.dark {
        rgb(0xFFFFFF)
    } else {
        rgb(0x000000)
    };
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = pal.panel;
    w.noninteractive.weak_bg_fill = pal.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, pal.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, pal.text);
    w.noninteractive.rounding = Rounding::same(R_SM);

    for state in [&mut w.inactive, &mut w.open] {
        state.bg_fill = pal.panel2;
        state.weak_bg_fill = pal.panel2;
        state.bg_stroke = Stroke::new(1.0_f32, pal.border);
        state.fg_stroke = Stroke::new(1.0_f32, pal.text);
        state.rounding = Rounding::same(R_SM);
        state.expansion = 0.0;
    }
    w.hovered.bg_fill = mix(pal.panel2, pal.text, 0.08);
    w.hovered.weak_bg_fill = mix(pal.panel2, pal.text, 0.08);
    w.hovered.bg_stroke = Stroke::new(1.0_f32, mix(pal.border, pal.text, 0.2));
    w.hovered.fg_stroke = Stroke::new(1.0_f32, pal.text);
    w.hovered.rounding = Rounding::same(R_SM);
    w.hovered.expansion = 0.0;

    w.active.bg_fill = mix(pal.panel2, up, 0.14);
    w.active.weak_bg_fill = mix(pal.panel2, up, 0.14);
    w.active.bg_stroke = Stroke::new(1.0_f32, pal.border);
    w.active.fg_stroke = Stroke::new(1.0_f32, pal.text);
    w.active.rounding = Rounding::same(R_SM);
    w.active.expansion = 0.0;

    ctx.set_visuals(v);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 8.0);
    style.spacing.interact_size.y = 36.0;
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.spacing.scroll.bar_width = 8.0;
    style.spacing.scroll.floating = false;
    ctx.set_style(style);
}

/// Button kinds mapping to the WebUI classes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    /// `.go` - full-width primary CTA (accent fill, 44px, 14px medium).
    Go,
    /// `.go.btn-sage` - sage pill CTA used by Generate.
    GoSage,
    /// `button.dl` - white surface button with border, 40px, 12px.
    Dl,
    /// plain `button` - panel2 fill with border, 36px, 14px.
    Default,
    /// compact `button.dl` for rows (32px, 12px).
    Small,
}

struct BtnColors {
    bg: Color32,
    hover: Color32,
    active: Color32,
    fg: Color32,
    border: Color32,
    hover_border: Color32,
    radius: f32,
    height: f32,
    font: f32,
}

fn button_colors(pal: &Palette, kind: BtnKind) -> BtnColors {
    let accent_hover = mix(pal.accent, pal.text, 0.15);
    match kind {
        BtnKind::Go => BtnColors {
            bg: pal.accent,
            hover: accent_hover,
            active: mix(pal.accent, pal.text, 0.25),
            fg: pal.accent_on,
            border: pal.accent,
            hover_border: accent_hover,
            radius: R_SM,
            height: 44.0,
            font: 14.0,
        },
        BtnKind::GoSage => BtnColors {
            bg: pal.sage,
            hover: mix(pal.sage, pal.sage_ink, 0.08),
            active: mix(pal.sage, pal.sage_ink, 0.16),
            fg: pal.sage_ink,
            border: pal.sage,
            hover_border: pal.sage,
            radius: 22.0,
            height: 44.0,
            font: 14.0,
        },
        BtnKind::Dl => BtnColors {
            bg: pal.panel,
            hover: pal.panel2,
            active: mix(pal.panel2, pal.text, 0.06),
            fg: pal.text,
            border: pal.border,
            hover_border: mix(pal.border, pal.text, 0.15),
            radius: R_SM,
            height: 40.0,
            font: 12.0,
        },
        BtnKind::Default => BtnColors {
            bg: pal.panel2,
            hover: mix(pal.panel2, pal.text, 0.08),
            active: mix(pal.panel2, pal.text, 0.14),
            fg: pal.text,
            border: pal.border,
            hover_border: mix(pal.border, pal.text, 0.2),
            radius: R_SM,
            height: 36.0,
            font: 14.0,
        },
        BtnKind::Small => BtnColors {
            bg: pal.panel,
            hover: pal.panel2,
            active: mix(pal.panel2, pal.text, 0.06),
            fg: pal.text,
            border: pal.border,
            hover_border: mix(pal.border, pal.text, 0.15),
            radius: R_SM,
            height: 32.0,
            font: 12.0,
        },
    }
}

/// Apply button visuals for the duration of `add`.
pub fn with_button_style<R>(
    ui: &mut Ui,
    pal: &Palette,
    kind: BtnKind,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let c = button_colors(pal, kind);
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for (state, bg, fg, stroke) in [
            (&mut w.inactive, c.bg, c.fg, c.border),
            (&mut w.hovered, c.hover, c.fg, c.hover_border),
            (&mut w.active, c.active, c.fg, c.hover_border),
            (&mut w.open, c.bg, c.fg, c.border),
        ] {
            state.weak_bg_fill = bg;
            state.bg_fill = bg;
            state.fg_stroke = Stroke::new(1.0_f32, fg);
            state.bg_stroke = Stroke::new(1.0_f32, stroke);
            state.rounding = Rounding::same(c.radius);
            state.expansion = 0.0;
        }
        add(ui)
    })
    .inner
}

fn button<'a>(pal: &Palette, text: &str, kind: BtnKind) -> egui::Button<'a> {
    let c = button_colors(pal, kind);
    egui::Button::new(RichText::new(text).size(c.font).color(c.fg))
        .rounding(Rounding::same(c.radius))
        .min_size(Vec2::new(0.0, c.height))
}

/// Standard button: `theme::btn(ui, &pal, "Refresh", BtnKind::Dl)`.
/// Square preview tile for an output row: image thumbnail when available,
/// otherwise a kind glyph (audio / video / text / image / file). Mirrors the
/// WebUI `.output-thumb` / `.output-icon` and Android `ivOutputThumbnail`.
pub fn output_tile(ui: &mut Ui, pal: &Palette, tex: Option<&TextureHandle>, kind: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    let painter = ui.painter();
    let rounding = Rounding::same(R_SM);
    painter.rect_filled(rect, rounding, mix(pal.panel, pal.text, 0.04));
    painter.rect_stroke(rect, rounding, Stroke::new(1.0, pal.border));
    if let Some(tex) = tex {
        let tsize = tex.size_vec2();
        let (uw, uh) = if tsize.x <= 0.0 || tsize.y <= 0.0 {
            (1.0, 1.0)
        } else if tsize.x > tsize.y {
            (tsize.y / tsize.x, 1.0)
        } else {
            (1.0, tsize.x / tsize.y)
        };
        let u0 = (1.0 - uw) / 2.0;
        let v0 = (1.0 - uh) / 2.0;
        let uv = Rect::from_min_max(pos2(u0, v0), pos2(u0 + uw, v0 + uh));
        let inner = rect.shrink(1.0);
        painter
            .with_clip_rect(inner)
            .image(tex.id(), inner, uv, Color32::from_white_alpha(255));
    } else {
        let glyph = match kind {
            "audio" => "🎵",
            "video" => "🎬",
            "text" => "📄",
            "image" => "🖼",
            _ => "📁",
        };
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(size * 0.44),
            pal.muted,
        );
    }
}

pub fn btn(ui: &mut Ui, pal: &Palette, text: &str, kind: BtnKind) -> Response {
    with_button_style(ui, pal, kind, |ui| ui.add(button(pal, text, kind)))
}

/// Full-width CTA (`.go`).
pub fn wide(ui: &mut Ui, pal: &Palette, text: &str, kind: BtnKind) -> Response {
    let c = button_colors(pal, kind);
    let w = ui.available_width();
    with_button_style(ui, pal, kind, |ui| {
        ui.add_sized([w, c.height], button(pal, text, kind))
    })
}

/// Small rounded metadata label (`512x512`, `# seed`, elapsed).
pub fn meta_pill(ui: &mut Ui, pal: &Palette, text: &str) {
    egui::Frame::none()
        .fill(pal.panel2)
        .rounding(Rounding::same(R_SM))
        .inner_margin(egui::Margin::symmetric(10.0, 4.0))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .size(11.0)
                    .family(egui::FontFamily::Monospace)
                    .color(pal.muted),
            );
        });
}

/// `.eyebrow`: uppercase monospace 10px muted.
pub fn eyebrow(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.0)
            .family(egui::FontFamily::Monospace)
            .color(pal.muted),
    );
}

/// `.eyebrow` in a custom colour (hero / console panels).
pub fn eyebrow_color(ui: &mut Ui, color: Color32, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.0)
            .family(egui::FontFamily::Monospace)
            .color(color),
    );
}

/// `.hint`: muted helper text.
pub fn hint(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(pal.muted));
}

/// `label`: uppercase monospace 10px muted with the WebUI's top/bottom rhythm.
pub fn field_label(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add_space(10.0);
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.0)
            .family(egui::FontFamily::Monospace)
            .color(pal.muted),
    );
    ui.add_space(2.0);
}

/// `.stat-card` / bordered card: 1px border, 4px radius, 12px padding.
pub fn card<R>(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(pal.panel)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(R_SM))
        .inner_margin(egui::Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// `.status-block`: bordered box with the normal card padding.
pub fn status_block<R>(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::none()
        .fill(pal.panel)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(R_SM))
        .inner_margin(egui::Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// `.hero-accent`: accent-filled gradient card (8px radius, 20px padding).
pub fn hero<R>(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    // Paint a horizontal gradient behind the content: accent -> accent mixed
    // with white 38% (the WebUI hero-accent gradient). The gradient covers the
    // inner band so the rounded corners stay clean accent.
    let idx = ui.painter().add(egui::Shape::Noop);
    let resp = egui::Frame::none()
        .fill(pal.brand_panel)
        .rounding(Rounding::same(R_MD))
        .inner_margin(egui::Margin::symmetric(20.0, 20.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    let rect = resp.response.rect;
    if ui.is_rect_visible(rect) {
        let hi = pal.brand_panel_hi;
        let band_top = rect.top() + R_MD;
        let band_bottom = rect.bottom() - R_MD;
        let strips = 28;
        let w = rect.width();
        let mut shapes: Vec<egui::Shape> = Vec::with_capacity(strips + 1);
        shapes.push(egui::Shape::rect_filled(rect, R_MD, pal.brand_panel));
        if band_bottom > band_top {
            for i in 0..strips {
                let t0 = i as f32 / strips as f32;
                let t1 = (i + 1) as f32 / strips as f32;
                let x0 = rect.left() + w * t0;
                let x1 = rect.left() + w * t1;
                let tm = (t0 + t1) / 2.0;
                let tt = 0.40 + 0.60 * tm;
                let c = mix(pal.brand_panel, hi, tt);
                shapes.push(egui::Shape::rect_filled(
                    egui::Rect::from_min_max(egui::pos2(x0, band_top), egui::pos2(x1, band_bottom)),
                    0.0,
                    c,
                ));
            }
        }
        ui.painter().set(idx, egui::Shape::Vec(shapes));
    }
    resp.inner
}

/// `.state` badge: uppercase mono 10px, 1px border, 4px radius, coloured text.
pub fn state_badge(ui: &mut Ui, pal: &Palette, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(R_SM))
        .inner_margin(egui::Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text.to_uppercase())
                    .size(10.0)
                    .family(egui::FontFamily::Monospace)
                    .color(color),
            );
        });
}

/// Sidebar tab button.
pub fn nav(ui: &mut Ui, pal: &Palette, label: &str, selected: bool) -> Response {
    let w = ui.available_width();
    let up = if pal.dark {
        rgb(0xFFFFFF)
    } else {
        rgb(0x000000)
    };
    let fg2 = mix(pal.text, pal.bg, 0.35);
    let (bg, hover_bg, active_bg, fg) = if selected {
        (
            pal.accent,
            mix(pal.accent, up, 0.12),
            mix(pal.accent, up, 0.22),
            pal.accent_on,
        )
    } else {
        (
            Color32::TRANSPARENT,
            pal.panel2,
            mix(pal.panel2, up, 0.06),
            fg2,
        )
    };
    ui.scope(|ui| {
        let wv = &mut ui.visuals_mut().widgets;
        for (state, fill) in [
            (&mut wv.inactive, bg),
            (&mut wv.hovered, hover_bg),
            (&mut wv.active, active_bg),
            (&mut wv.open, bg),
        ] {
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.bg_stroke = Stroke::NONE;
            state.fg_stroke = Stroke::new(1.0_f32, if selected { fg } else { pal.text });
            state.rounding = Rounding::same(R_SM);
            state.expansion = 0.0;
        }
        ui.add_sized(
            [w, 44.0],
            egui::Button::new(RichText::new(label).size(14.0001).color(fg))
                .rounding(Rounding::same(R_SM)),
        )
    })
    .inner
}

/// The main panel frame (white card with a light shadow, 8px radius, 24px padding).
pub fn panel<R>(ui: &mut Ui, pal: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    let shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 4.0),
        blur: 10.0,
        spread: 0.0,
        color: Color32::from_rgba_unmultiplied(1, 1, 32, 26),
    };
    egui::Frame::none()
        .fill(pal.panel)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(R_MD))
        .inner_margin(egui::Margin::same(24.0))
        .shadow(shadow)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}
