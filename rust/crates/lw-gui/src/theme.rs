//! Design system of the desktop app: colours, text sizes and the small
//! widgets every page is built from. The WebUI (`pc/webui_unified.html`) uses
//! the same colour names and values.
//!
//! Colours are looked up when something is painted ([`ink`], [`surface`]…),
//! so a change of theme or accent shows at once on every page. Widgets take
//! English text and translate it themselves.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use egui::{
    pos2, vec2, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Layout,
    Margin, Pos2, Rect, Response, RichText, Rounding, Sense, Shape, Stroke, TextStyle,
    TextureHandle, Ui, Vec2, WidgetInfo, WidgetType,
};

use crate::i18n::tr;

// ------------------------------------------------------------- colours ---

static DARK: AtomicBool = AtomicBool::new(true);
static ACCENT: AtomicU8 = AtomicU8::new(0);
static CALM: AtomicBool = AtomicBool::new(false);

type Rgb = [u8; 3];

/// Accent colours: id, name, value on dark and on light. Both keep at least
/// 4.5:1 contrast with every background (checked by a test).
pub const ACCENTS: &[(&str, &str, Rgb, Rgb)] = &[
    ("sage", "Sage", [169, 206, 139], [51, 81, 31]),
    ("midnight", "Midnight", [160, 178, 255], [36, 46, 140]),
    ("plum", "Plum", [214, 164, 240], [116, 44, 146]),
    ("amber", "Amber", [240, 188, 96], [128, 78, 0]),
    ("coral", "Coral", [255, 155, 138], [164, 46, 28]),
];

/// Select the colours used from now on.
pub fn select(dark: bool, accent: &str, calm: bool) {
    let index = ACCENTS.iter().position(|a| a.0 == accent).unwrap_or(0);
    DARK.store(dark, Ordering::Relaxed);
    ACCENT.store(index as u8, Ordering::Relaxed);
    CALM.store(calm, Ordering::Relaxed);
}

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// Whether the user asked for less motion.
pub fn calm() -> bool {
    CALM.load(Ordering::Relaxed)
}

fn pick(dark: Rgb, light: Rgb) -> Color32 {
    let [r, g, b] = if is_dark() { dark } else { light };
    Color32::from_rgb(r, g, b)
}

/// Blend two opaque colours; `t` = 0 gives `a`, 1 gives `b`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let one = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(one(a.r(), b.r()), one(a.g(), b.g()), one(a.b(), b.b()))
}

pub fn bg() -> Color32 {
    pick([12, 13, 16], [246, 246, 243])
}
pub fn sidebar_bg() -> Color32 {
    pick([17, 18, 22], [238, 239, 233])
}
pub fn surface() -> Color32 {
    pick([22, 24, 28], [255, 255, 255])
}
pub fn surface_alt() -> Color32 {
    pick([31, 33, 39], [241, 242, 236])
}
pub fn surface_hover() -> Color32 {
    pick([41, 44, 51], [230, 232, 223])
}
pub fn input_bg() -> Color32 {
    pick([15, 16, 20], [255, 255, 255])
}
pub fn border() -> Color32 {
    pick([44, 47, 55], [222, 223, 214])
}
/// Edge of controls: 3:1 against the surface, so a field can be found.
pub fn border_strong() -> Color32 {
    pick([110, 116, 128], [135, 137, 125])
}
pub fn ink() -> Color32 {
    pick([242, 242, 244], [20, 20, 15])
}
pub fn ink_soft() -> Color32 {
    pick([206, 208, 214], [58, 60, 50])
}
pub fn muted() -> Color32 {
    pick([160, 163, 173], [90, 92, 82])
}
pub fn accent() -> Color32 {
    let entry = ACCENTS[ACCENT.load(Ordering::Relaxed) as usize % ACCENTS.len()];
    pick(entry.2, entry.3)
}
/// Text and icons on top of [`accent`].
pub fn on_accent() -> Color32 {
    pick([14, 18, 12], [255, 255, 255])
}
pub fn accent_bg() -> Color32 {
    mix(surface(), accent(), 0.14)
}
pub fn ok() -> Color32 {
    pick([120, 208, 130], [28, 108, 46])
}
pub fn warn() -> Color32 {
    pick([240, 190, 90], [130, 80, 0])
}
pub fn err() -> Color32 {
    pick([255, 142, 132], [180, 38, 30])
}

/// Font sizes of the shared UI standard (docs/UI-STANDARD.md). No other sizes.
/// Captions, badges, hints under fields.
pub const FS_XS: f32 = 12.0;
/// Secondary text, labels, navigation.
pub const FS_SM: f32 = 14.0;
/// Body text, inputs, buttons.
pub const FS_MD: f32 = 16.0;
/// Section headings.
pub const FS_LG: f32 = 20.0;
/// Page titles.
pub const FS_XL: f32 = 24.0;

pub const RADIUS_CARD: f32 = 14.0;
pub const RADIUS_CTRL: f32 = 8.0;
/// Height of buttons and fields.
pub const CTRL_HEIGHT: f32 = 34.0;

// --------------------------------------------------------------- fonts ---

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Page title, heading or large figure. The text is used as it is.
pub fn title(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, semibold()))
        .color(ink())
}

/// Use the system's interface font where there is one; the built-in font stays
/// as the fallback for missing characters.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates: [(&str, &[&str]); 2] = [
        (
            "ui-regular",
            &[
                "C:\\Windows\\Fonts\\segoeui.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/System/Library/Fonts/Supplemental/Arial.ttf",
            ],
        ),
        (
            "ui-semibold",
            &[
                "C:\\Windows\\Fonts\\seguisb.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
                "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
                "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            ],
        ),
    ];
    let mut bold_chain = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, paths) in candidates {
        let Some(bytes) = paths.iter().find_map(|path| std::fs::read(path).ok()) else {
            continue;
        };
        fonts
            .font_data
            .insert(name.to_string(), FontData::from_owned(bytes));
        if name == "ui-regular" {
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, name.to_string());
        }
        bold_chain.insert(0, name.to_string());
    }
    fonts.families.insert(semibold(), bold_chain);
    ctx.set_fonts(fonts);
}

/// Load the fonts once at start; [`apply`] does everything that can change.
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    apply(ctx);
}

/// Bring egui's own widgets in line with the selected colours.
pub fn apply(ctx: &egui::Context) {
    let mut visuals = if is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = bg();
    visuals.window_fill = surface();
    visuals.extreme_bg_color = input_bg();
    visuals.faint_bg_color = surface_alt();
    visuals.code_bg_color = surface_alt();
    visuals.override_text_color = None;
    visuals.hyperlink_color = accent();
    visuals.window_stroke = Stroke::new(1.0_f32, border());
    visuals.window_rounding = Rounding::same(RADIUS_CARD);
    visuals.menu_rounding = Rounding::same(10.0);
    let widgets = &mut visuals.widgets;
    for (state, fill, edge, text) in [
        (&mut widgets.noninteractive, surface(), border(), ink()),
        (
            &mut widgets.inactive,
            surface_alt(),
            border_strong(),
            ink_soft(),
        ),
        (&mut widgets.hovered, surface_hover(), accent(), ink()),
        (&mut widgets.active, surface_hover(), accent(), ink()),
        (&mut widgets.open, surface_hover(), accent(), ink()),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0_f32, edge);
        state.fg_stroke = Stroke::new(1.4_f32, text);
        state.rounding = Rounding::same(RADIUS_CTRL);
        state.expansion = 0.0;
    }
    visuals.selection.bg_fill = mix(surface(), accent(), 0.30);
    visuals.selection.stroke = Stroke::new(1.5_f32, accent());

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = vec2(10.0, 8.0);
    style.spacing.button_padding = vec2(14.0, 7.0);
    style.spacing.interact_size.y = CTRL_HEIGHT;
    style.spacing.icon_width = 20.0;
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    style.spacing.scroll.bar_width = 8.0;
    style.animation_time = if calm() { 0.0 } else { 0.16 };
    for (kind, font) in [
        (TextStyle::Heading, FontId::new(FS_LG, semibold())),
        (TextStyle::Body, FontId::proportional(FS_MD)),
        (TextStyle::Button, FontId::proportional(FS_MD)),
        (TextStyle::Monospace, FontId::monospace(FS_SM)),
        (TextStyle::Small, FontId::proportional(FS_XS)),
    ] {
        style.text_styles.insert(kind, font);
    }
    style.visuals = visuals;
    ctx.set_style_of(egui::Theme::Dark, style.clone());
    ctx.set_style_of(egui::Theme::Light, style);
}

// ----------------------------------------------------------- containers ---

/// The one card used everywhere; it spans the available width.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let result = egui::Frame::none()
        .fill(surface())
        .stroke(Stroke::new(1.0_f32, border()))
        .rounding(Rounding::same(RADIUS_CARD))
        .inner_margin(Margin::same(18.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner;
    ui.add_space(6.0);
    result
}

/// A card with a heading and an optional sentence under it.
pub fn section<R>(ui: &mut Ui, name: &str, note: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card(ui, |ui| {
        ui.label(title(tr(name), FS_LG));
        if !note.is_empty() {
            hint(ui, note);
        }
        ui.add_space(6.0);
        add(ui)
    })
}

/// Two columns when there is room for them, otherwise one under the other.
pub fn two_columns(ui: &mut Ui, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    if ui.available_width() > 760.0 {
        ui.columns(2, |columns| {
            // Columns stretch everything; buttons keep their size here.
            let layout = Layout::top_down(Align::LEFT);
            columns[0].with_layout(layout, left);
            columns[1].with_layout(layout, right);
        });
    } else {
        left(ui);
        right(ui);
    }
}

// ----------------------------------------------------------------- text ---

/// Muted helper sentence that wraps.
pub fn hint(ui: &mut Ui, text: &str) {
    note(ui, tr(text), muted());
}

/// Small text in any colour, used as it is.
pub fn note(ui: &mut Ui, text: &str, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).size(FS_SM).color(color)).wrap());
}

pub fn body(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(tr(text)).color(ink_soft())).wrap());
}

/// Name above a control. Pass its `id` to `labelled_by` of the control.
pub fn field(ui: &mut Ui, text: &str) -> Response {
    ui.add_space(4.0);
    let label = ui.label(RichText::new(tr(text)).size(FS_SM).color(ink_soft()));
    ui.add_space(-3.0);
    label
}

/// Name and value; a long value (path, command) goes on its own line.
pub fn kv(ui: &mut Ui, name: &str, value: &str) {
    if value.chars().count() > 34 {
        note(ui, tr(name), muted());
        ui.add(egui::Label::new(RichText::new(value).size(FS_SM).color(ink_soft())).wrap());
    } else {
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr(name)).size(FS_SM).color(muted()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(value).color(ink_soft()));
            });
        });
    }
    separator(ui);
}

pub fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0_f32, border()),
    );
}

/// Coloured status with a dot; colour is never the only sign.
pub fn badge(ui: &mut Ui, text: &str, color: Color32) {
    egui::Frame::none()
        .fill(mix(surface(), color, 0.12))
        .stroke(Stroke::new(1.0_f32, mix(surface(), color, 0.45)))
        .rounding(Rounding::same(99.0))
        .inner_margin(Margin::symmetric(9.0, 2.0))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.spacing_mut().interact_size.y = 20.0;
            let dot = |ui: &mut Ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.0, color);
            };
            let text = RichText::new(tr(text)).size(FS_SM).color(color);
            ui.horizontal(|ui| {
                // The dot comes first also in a row that is filled from the right.
                if ui.layout().prefer_right_to_left() {
                    ui.label(text);
                    dot(ui);
                } else {
                    dot(ui);
                    ui.label(text);
                }
            });
        });
}

/// What an empty list says, with a picture of what will be there.
pub fn empty(ui: &mut Ui, icon: Icon, text: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(18.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        paint_icon(ui.painter(), rect, icon, muted());
        hint(ui, text);
        ui.add_space(14.0);
    });
}

// -------------------------------------------------------------- buttons ---

/// In a row that may continue on the next line: start the next line when a
/// button with this text does not fit any more. (egui would break its text.)
fn next_line_if_needed(ui: &mut Ui, text: &str, font: FontId) {
    if !ui.layout().main_wrap() || ui.cursor().left() <= ui.max_rect().left() + 1.0 {
        return;
    }
    let text = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::WHITE);
    if text.size().x + 2.0 * ui.spacing().button_padding.x > ui.available_size_before_wrap().x {
        ui.end_row();
    }
}

fn styled_button(
    ui: &mut Ui,
    text: &str,
    fill: Color32,
    edge: Color32,
    color: Color32,
) -> Response {
    next_line_if_needed(ui, tr(text), FontId::new(FS_SM, semibold()));
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for (state, amount) in [
            (&mut widgets.inactive, 0.0),
            (&mut widgets.hovered, 0.10),
            (&mut widgets.active, 0.20),
        ] {
            state.weak_bg_fill = mix(fill, color, amount);
            state.bg_stroke = Stroke::new(1.0_f32, if amount > 0.0 { color } else { edge });
        }
        let text = RichText::new(tr(text))
            .font(FontId::new(FS_SM, semibold()))
            .color(color);
        ui.add(
            egui::Button::new(text)
                .min_size(vec2(0.0, CTRL_HEIGHT))
                .wrap_mode(egui::TextWrapMode::Extend),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

/// The one most important action of a page.
pub fn primary(ui: &mut Ui, text: &str) -> Response {
    styled_button(ui, text, accent(), accent(), on_accent())
}

pub fn secondary(ui: &mut Ui, text: &str) -> Response {
    styled_button(ui, text, surface_alt(), border_strong(), ink())
}

/// Deleting and other things that cannot be taken back.
pub fn danger(ui: &mut Ui, text: &str) -> Response {
    styled_button(ui, text, surface_alt(), err(), err())
}

/// Square button with an icon; `name` is its tooltip and spoken name.
pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CTRL_HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), tr(name)));
    let lit = response.hovered() || response.has_focus();
    let t = ui.ctx().animate_bool(response.id, lit);
    ui.painter()
        .rect_filled(rect, RADIUS_CTRL, surface_hover().gamma_multiply(t));
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, RADIUS_CTRL, Stroke::new(1.5_f32, accent()));
    }
    paint_icon(ui.painter(), rect.shrink(8.0), icon, mix(muted(), ink(), t));
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr(name))
}

/// One of a few choices shown side by side.
pub fn chip(ui: &mut Ui, text: &str, selected: bool) -> Response {
    next_line_if_needed(ui, tr(text), FontId::proportional(FS_SM));
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        let (fill, edge, color) = if selected {
            (accent_bg(), accent(), accent())
        } else {
            (surface_alt(), border_strong(), ink_soft())
        };
        widgets.inactive.weak_bg_fill = fill;
        widgets.inactive.bg_stroke = Stroke::new(1.0_f32, edge);
        widgets.hovered.weak_bg_fill = mix(fill, color, 0.08);
        let label = tr(text).to_string();
        let response = ui.add(
            egui::Button::new(RichText::new(&label).size(FS_SM).color(color))
                .min_size(vec2(0.0, 30.0))
                // The whole choice moves to the next line, not half its text.
                .wrap_mode(egui::TextWrapMode::Extend),
        );
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), selected, &label)
        });
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

/// Choose one of `(id, name)`. Returns whether it changed.
pub fn choice(ui: &mut Ui, value: &mut String, options: &[(&str, &str)]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(6.0);
        for (id, name) in options {
            if chip(ui, name, value == id).clicked() && value != id {
                *value = (*id).to_string();
                changed = true;
            }
        }
    });
    changed
}

/// Drop-down with a name above it. `options` are `(id, text)`; the texts are
/// used as they are. Returns whether the choice changed.
pub fn dropdown(
    ui: &mut Ui,
    name: &str,
    value: &mut String,
    placeholder: &str,
    options: &[(String, String)],
) -> bool {
    let label = field(ui, name);
    let shown = options
        .iter()
        .find(|(id, _)| id == value)
        .map(|(_, text)| text.clone())
        .unwrap_or_else(|| tr(placeholder).to_string());
    let before = value.clone();
    let width = ui.available_width().min(420.0);
    egui::ComboBox::from_id_salt(name)
        .selected_text(RichText::new(shown).color(ink()))
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            for (id, text) in options {
                ui.selectable_value(value, id.clone(), text);
            }
        })
        .response
        .labelled_by(label.id);
    *value != before
}

/// Text field with a name above it.
pub fn text_field(
    ui: &mut Ui,
    name: &str,
    value: &mut String,
    placeholder: &str,
    lines: usize,
    secret: bool,
) -> Response {
    let label = field(ui, name);
    // A secret field can be shown for a moment to check a pasted key.
    let shown_id = label.id.with("shown");
    let shown = secret && ui.data(|d| d.get_temp::<bool>(shown_id).unwrap_or(false));
    let edit = if lines > 1 {
        egui::TextEdit::multiline(value).desired_rows(lines)
    } else {
        egui::TextEdit::singleline(value).password(secret && !shown)
    };
    if secret {
        let toggle = if shown { tr("Hide") } else { tr("Show") };
        if ui.small_button(toggle).clicked() {
            ui.data_mut(|d| d.insert_temp(shown_id, !shown));
        }
    }
    let response = ui
        .add(
            edit.desired_width(f32::INFINITY)
                .margin(Margin::symmetric(10.0, 8.0))
                .text_color(ink())
                .hint_text(RichText::new(tr(placeholder)).color(muted())),
        )
        .labelled_by(label.id);
    clipboard_menu(&response, secret && !shown);
    response
}

/// Right-click menu with Paste (and Copy/Cut unless the field is secret).
pub fn clipboard_menu(field: &Response, secret: bool) {
    field.context_menu(|ui| {
        let mut send = |label: &str, command: egui::ViewportCommand| {
            if ui.button(tr(label)).clicked() {
                field.request_focus();
                ui.ctx().send_viewport_cmd(command);
                ui.close_menu();
            }
        };
        send("Paste", egui::ViewportCommand::RequestPaste);
        if !secret {
            send("Copy", egui::ViewportCommand::RequestCopy);
            send("Cut", egui::ViewportCommand::RequestCut);
        }
    });
}

/// Number with a name on the left. Returns whether it changed.
pub fn number<N: egui::emath::Numeric>(
    ui: &mut Ui,
    name: &str,
    note: &str,
    value: &mut N,
    range: std::ops::RangeInclusive<N>,
    step: f64,
) -> bool {
    let mut changed = false;
    row(ui, name, note, |ui, label| {
        changed = ui
            .add(
                egui::DragValue::new(value)
                    .range(range)
                    .speed(step)
                    .max_decimals(if N::INTEGRAL || step >= 1.0 { 0 } else { 2 }),
            )
            .labelled_by(label)
            .changed();
    });
    changed
}

/// Name and explanation on the left, a control on the right.
pub fn row(ui: &mut Ui, name: &str, note: &str, control: impl FnOnce(&mut Ui, egui::Id)) {
    let text_width = (ui.available_width() - 120.0).max(90.0);
    ui.horizontal(|ui| {
        let label = ui
            .allocate_ui_with_layout(
                vec2(text_width, 20.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let label =
                        ui.add(egui::Label::new(RichText::new(tr(name)).color(ink())).wrap());
                    if !note.is_empty() {
                        hint(ui, note);
                    }
                    label.id
                },
            )
            .inner;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            control(ui, label);
        });
    });
    ui.add_space(4.0);
}

/// Name, explanation and a switch. Returns whether it changed.
pub fn toggle(ui: &mut Ui, name: &str, note: &str, on: &mut bool) -> bool {
    let mut changed = false;
    row(ui, name, note, |ui, label| {
        let (rect, mut response) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
        if response.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *on, tr(name))
        });
        let t = ui.ctx().animate_bool_responsive(response.id, *on);
        let edge = if response.has_focus() {
            ink()
        } else {
            mix(border_strong(), accent(), t)
        };
        let radius = rect.height() / 2.0;
        ui.painter().rect(
            rect.shrink(1.0),
            radius,
            mix(surface_hover(), accent(), t),
            Stroke::new(if response.has_focus() { 2.0_f32 } else { 1.0 }, edge),
        );
        let knob = radius - 5.0;
        let x = egui::lerp(rect.left() + 5.0 + knob..=rect.right() - 5.0 - knob, t);
        ui.painter().circle_filled(
            pos2(x, rect.center().y),
            knob,
            mix(ink_soft(), on_accent(), t),
        );
        changed = response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .labelled_by(label)
            .changed();
    });
    changed
}

/// Round colour sample of the accent picker.
pub fn swatch(ui: &mut Ui, id: &str, name: &str, selected: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    response
        .widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, selected, tr(name)));
    if let Some(entry) = ACCENTS.iter().find(|entry| entry.0 == id) {
        ui.painter()
            .circle_filled(rect.center(), 11.0, pick(entry.2, entry.3));
    }
    if selected || response.hovered() || response.has_focus() {
        let edge = if selected { ink() } else { border_strong() };
        ui.painter()
            .circle_stroke(rect.center(), 15.0, Stroke::new(2.0_f32, edge));
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr(name))
}

/// Entry of the side bar. Without `wide` only the icon is shown.
pub fn nav(ui: &mut Ui, icon: Icon, name: &str, selected: bool, wide: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(WidgetType::SelectableLabel, true, selected, tr(name))
    });
    let lit = ui
        .ctx()
        .animate_bool(response.id.with("lit"), response.hovered());
    let on = ui.ctx().animate_bool(response.id.with("on"), selected);
    let fill = mix(
        mix(sidebar_bg(), surface_hover(), lit),
        mix(sidebar_bg(), accent(), 0.18),
        on,
    );
    ui.painter().rect_filled(rect, RADIUS_CTRL, fill);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            RADIUS_CTRL,
            Stroke::new(1.5_f32, accent()),
        );
    }
    // A bar marks the open page, not only the colour.
    let bar = Rect::from_center_size(
        pos2(rect.left() + 2.0, rect.center().y),
        vec2(3.0, 18.0 * on),
    );
    ui.painter().rect_filled(bar, 2.0, accent());
    let color = mix(ink_soft(), accent(), on);
    let icon_x = if wide {
        rect.left() + 22.0
    } else {
        rect.center().x
    };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(pos2(icon_x, rect.center().y), Vec2::splat(18.0)),
        icon,
        color,
    );
    if wide {
        let family = if selected {
            semibold()
        } else {
            FontFamily::Proportional
        };
        ui.painter().text(
            pos2(rect.left() + 42.0, rect.center().y),
            Align2::LEFT_CENTER,
            tr(name),
            FontId::new(FS_SM, family),
            mix(ink_soft(), ink(), on),
        );
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if wide {
        response
    } else {
        response.on_hover_text(tr(name))
    }
}

/// Preview of a result: the picture, or an icon of its kind.
pub fn tile(ui: &mut Ui, picture: Option<&TextureHandle>, kind: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect(
        rect,
        RADIUS_CTRL,
        surface_alt(),
        Stroke::new(1.0_f32, border()),
    );
    if let Some(picture) = picture {
        // Cut to a square from the middle.
        let [w, h] = picture.size().map(|v| v.max(1) as f32);
        let part = vec2((h / w).min(1.0), (w / h).min(1.0));
        let uv = Rect::from_center_size(pos2(0.5, 0.5), part);
        egui::Image::new((picture.id(), rect.size()))
            .uv(uv)
            .rounding(RADIUS_CTRL)
            .paint_at(ui, rect.shrink(1.0));
        return;
    }
    let icon = match kind {
        "audio" => Icon::Voice,
        "video" => Icon::Video,
        "model" => Icon::Shape,
        "image" => Icon::Image,
        _ => Icon::File,
    };
    paint_icon(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(size * 0.45)),
        icon,
        muted(),
    );
}

// ---------------------------------------------------------------- icons ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Overview,
    Image,
    Edit,
    Upscale,
    Caption,
    Transcribe,
    Voice,
    Shape,
    Outputs,
    Models,
    Tasks,
    Settings,
    Refresh,
    Video,
    File,
    Warning,
    Close,
}

enum Part {
    Line(&'static [(f32, f32)]),
    Circle(f32, f32, f32),
    Dot(f32, f32),
    /// Left, top, right, bottom, corner radius.
    Box(f32, f32, f32, f32, f32),
}

/// Drawn on a 20 x 20 grid with one line width, so all icons look related.
fn icon_parts(icon: Icon) -> &'static [Part] {
    use Part::{Box, Circle, Dot, Line};
    match icon {
        Icon::Overview => &[
            Box(2.0, 2.0, 9.0, 11.0, 1.5),
            Box(12.0, 2.0, 18.0, 7.0, 1.5),
            Box(12.0, 10.0, 18.0, 18.0, 1.5),
            Box(2.0, 14.0, 9.0, 18.0, 1.5),
        ],
        Icon::Image => &[
            Box(2.0, 3.0, 18.0, 17.0, 2.5),
            Circle(7.0, 8.0, 1.6),
            Line(&[
                (3.0, 15.5),
                (8.0, 11.5),
                (11.0, 14.0),
                (14.0, 10.5),
                (17.5, 14.0),
            ]),
        ],
        Icon::Edit => &[
            Line(&[
                (3.0, 17.0),
                (4.0, 13.0),
                (14.0, 3.0),
                (17.0, 6.0),
                (7.0, 16.0),
                (3.0, 17.0),
            ]),
            Line(&[(11.5, 5.5), (14.5, 8.5)]),
        ],
        Icon::Upscale => &[
            Box(2.0, 11.0, 9.0, 18.0, 1.5),
            Line(&[(9.0, 2.0), (18.0, 2.0), (18.0, 11.0)]),
            Line(&[(18.0, 2.0), (11.0, 9.0)]),
        ],
        Icon::Caption => &[
            Line(&[(2.0, 6.0), (2.0, 2.0), (6.0, 2.0)]),
            Line(&[(14.0, 2.0), (18.0, 2.0), (18.0, 6.0)]),
            Line(&[(18.0, 14.0), (18.0, 18.0), (14.0, 18.0)]),
            Line(&[(6.0, 18.0), (2.0, 18.0), (2.0, 14.0)]),
            Line(&[(6.0, 8.0), (14.0, 8.0)]),
            Line(&[(6.0, 12.0), (11.0, 12.0)]),
        ],
        Icon::Transcribe => &[
            Box(7.0, 2.0, 13.0, 11.5, 3.0),
            Line(&[
                (4.0, 9.0),
                (4.6, 12.0),
                (7.0, 14.4),
                (10.0, 15.0),
                (13.0, 14.4),
                (15.4, 12.0),
                (16.0, 9.0),
            ]),
            Line(&[(10.0, 15.0), (10.0, 18.0)]),
        ],
        Icon::Voice => &[
            Line(&[
                (2.0, 7.5),
                (5.0, 7.5),
                (10.0, 3.5),
                (10.0, 16.5),
                (5.0, 12.5),
                (2.0, 12.5),
                (2.0, 7.5),
            ]),
            Line(&[(13.0, 7.0), (14.3, 10.0), (13.0, 13.0)]),
            Line(&[(15.8, 4.5), (18.0, 10.0), (15.8, 15.5)]),
        ],
        Icon::Shape => &[
            Line(&[
                (10.0, 2.0),
                (2.5, 14.0),
                (10.0, 18.0),
                (17.5, 14.0),
                (10.0, 2.0),
            ]),
            Line(&[(10.0, 2.0), (10.0, 18.0)]),
        ],
        Icon::Outputs => &[Line(&[
            (2.0, 16.5),
            (2.0, 4.0),
            (8.0, 4.0),
            (10.0, 6.5),
            (18.0, 6.5),
            (18.0, 16.5),
            (2.0, 16.5),
        ])],
        Icon::Models => &[
            Line(&[
                (10.0, 2.0),
                (17.5, 6.0),
                (17.5, 14.0),
                (10.0, 18.0),
                (2.5, 14.0),
                (2.5, 6.0),
                (10.0, 2.0),
            ]),
            Line(&[(2.5, 6.0), (10.0, 10.0), (17.5, 6.0)]),
            Line(&[(10.0, 10.0), (10.0, 18.0)]),
        ],
        Icon::Tasks => &[
            Circle(10.0, 10.0, 8.0),
            Line(&[(10.0, 5.0), (10.0, 10.0), (13.5, 12.0)]),
        ],
        Icon::Settings => &[
            Line(&[(2.0, 6.0), (5.0, 6.0)]),
            Circle(7.5, 6.0, 2.4),
            Line(&[(10.0, 6.0), (18.0, 6.0)]),
            Line(&[(2.0, 14.0), (10.0, 14.0)]),
            Circle(12.5, 14.0, 2.4),
            Line(&[(15.0, 14.0), (18.0, 14.0)]),
        ],
        Icon::Refresh => &[
            Line(&[
                (17.0, 10.0),
                (16.0, 13.6),
                (13.4, 16.2),
                (10.0, 17.0),
                (6.5, 16.1),
                (4.0, 13.5),
                (3.0, 10.0),
                (4.0, 6.5),
                (6.5, 4.0),
                (10.0, 3.0),
                (13.5, 4.0),
                (16.5, 7.0),
            ]),
            Line(&[(17.0, 2.5), (16.7, 7.2), (12.0, 7.0)]),
        ],
        Icon::Video => &[
            Box(2.0, 4.0, 13.0, 16.0, 2.0),
            Line(&[(13.0, 9.0), (18.0, 6.0), (18.0, 14.0), (13.0, 11.0)]),
        ],
        Icon::File => &[
            Line(&[
                (4.0, 2.0),
                (12.0, 2.0),
                (16.0, 6.0),
                (16.0, 18.0),
                (4.0, 18.0),
                (4.0, 2.0),
            ]),
            Line(&[(12.0, 2.0), (12.0, 6.0), (16.0, 6.0)]),
        ],
        Icon::Warning => &[
            Line(&[(10.0, 2.5), (18.5, 17.0), (1.5, 17.0), (10.0, 2.5)]),
            Line(&[(10.0, 8.0), (10.0, 12.0)]),
            Dot(10.0, 14.4),
        ],
        Icon::Close => &[
            Line(&[(5.0, 5.0), (15.0, 15.0)]),
            Line(&[(15.0, 5.0), (5.0, 15.0)]),
        ],
    }
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let scale = rect.width().min(rect.height()) / 20.0;
    let origin = rect.center() - Vec2::splat(10.0 * scale);
    let at = |x: f32, y: f32| -> Pos2 { origin + vec2(x, y) * scale };
    let stroke = Stroke::new((1.7 * scale).max(1.3), color);
    for part in icon_parts(icon) {
        match *part {
            Part::Line(points) => {
                let points = points.iter().map(|(x, y)| at(*x, *y)).collect();
                painter.add(Shape::line(points, stroke));
            }
            Part::Circle(x, y, r) => {
                painter.circle_stroke(at(x, y), r * scale, stroke);
            }
            Part::Dot(x, y) => {
                painter.circle_filled(at(x, y), 1.2 * scale, color);
            }
            Part::Box(left, top, right, bottom, radius) => {
                painter.rect_stroke(
                    Rect::from_min_max(at(left, top), at(right, bottom)),
                    radius * scale,
                    stroke,
                );
            }
        }
    }
}
