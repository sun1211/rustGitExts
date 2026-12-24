//! Widgets of the native look (design system: Button, Search field, Card, section labels). Each is drawn from the
//! design tokens at the sizes the Electron reference pictures show; decisions (which fill, which colour) are the pure
//! functions at the top, so they are unit-tested without a window.

use egui::{Color32, CornerRadius, FontId, Rect, Response, Sense, Stroke, Ui, Vec2};

use super::a11y::{name, tag, tag_with};
use crate::fonts::weight_family;
use crate::icons;
use crate::theme::design::{css_color, token_rgba, Design, RADIUS_CARD, RADIUS_CONTROL};
use crate::theme::Rgba;

/// Button looks of the design system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// White control with a border (`.btn`).
    Default,
    /// Accent fill (`.btn.primary`).
    Primary,
    /// No fill and no border until hovered (the toolbar's repository and branch pills).
    Ghost,
    /// Danger fill (`.ui-button-danger`): the confirm button of a destructive action.
    Danger,
}

/// The three colours a button is drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ButtonColors {
    pub fill: Color32,
    pub stroke: Color32,
    pub text: Color32,
}

/// `layer` (a translucent token such as `--control-hover`) painted over an opaque `base`, as CSS composites it: straight sRGB
/// channels, no linear mixing.
pub fn over(base: Color32, layer: Rgba) -> Color32 {
    let mix = |b: u8, t: u8| (f32::from(b) * (1.0 - layer.a) + f32::from(t) * layer.a).round() as u8;
    Color32::from_rgb(
        mix(base.r(), layer.r),
        mix(base.g(), layer.g),
        mix(base.b(), layer.b),
    )
}

/// `mac.css` `.ui-button-primary:disabled` and `.ui-button-danger:disabled`: the tone's colour (the accent, the danger red) mixed 45 % into the control fill, no border, white text at 70 % (over that
/// fill, as the browser composes it). Whole-number percentages keep the rounding exact: 45 % of 105 and 55 % of 255 is 187.5.
fn disabled_filled(d: &Design, tone: Color32) -> ButtonColors {
    let mix = |top: u8, below: u8, percent: u16| {
        ((u16::from(top) * percent + u16::from(below) * (100 - percent) + 50) / 100) as u8
    };
    let fill = Color32::from_rgb(
        mix(tone.r(), d.control.r(), 45),
        mix(tone.g(), d.control.g(), 45),
        mix(tone.b(), d.control.b(), 45),
    );
    ButtonColors {
        fill,
        stroke: Color32::TRANSPARENT,
        text: Color32::from_rgb(
            mix(255, fill.r(), 70),
            mix(255, fill.g(), 70),
            mix(255, fill.b(), 70),
        ),
    }
}

/// `color-mix(in srgb, <color> <percent>%, black)`: each channel scaled, rounded to the nearest level.
fn mix_with_black(color: Color32, percent: u16) -> Color32 {
    let scale = |c: u8| ((u16::from(c) * percent + 50) / 100) as u8;
    Color32::from_rgb(scale(color.r()), scale(color.g()), scale(color.b()))
}

/// The colours of a button in its current state.
pub fn button_colors(
    d: &Design,
    dark: bool,
    tone: Tone,
    hovered: bool,
    pressed: bool,
    enabled: bool,
) -> ButtonColors {
    // 1. The resting look of each tone.
    let (mut fill, stroke, text) = match tone {
        Tone::Default => (d.control, d.separator_strong, d.label),
        Tone::Primary => (d.accent, d.accent, d.on_accent),
        Tone::Ghost => (Color32::TRANSPARENT, Color32::TRANSPARENT, d.label),
        Tone::Danger => (d.danger, d.danger, Color32::WHITE),
    };
    // 2. Hover and pressed: the primary darkens; the others get the translucent control layers over their fill.
    if tone == Tone::Primary {
        if hovered || pressed {
            fill = d.accent_strong;
        }
    } else if tone == Tone::Danger {
        // `.ui-button-danger:hover`: the danger colour mixed 92 % with black, border too.
        if hovered || pressed {
            fill = mix_with_black(d.danger, 92);
        }
    } else if pressed || hovered {
        // The translucent layer lies over the button's own fill, or over the window colour where the button has none
        // (a ghost button sits on the toolbar, which is the window colour).
        let base = if fill == Color32::TRANSPARENT {
            d.window
        } else {
            fill
        };
        let layer = if pressed {
            "control-active"
        } else {
            "control-hover"
        };
        if let Some(rgba) = token_rgba(dark, layer) {
            fill = over(base, rgba);
        }
    }
    // 3. A disabled filled button fades; any other keeps its shape and loses its ink.
    match tone {
        Tone::Primary if !enabled => return disabled_filled(d, d.accent),
        Tone::Danger if !enabled => return disabled_filled(d, d.danger),
        _ => {}
    }
    let text = if enabled { text } else { d.label_3 };
    // The danger button's border follows its fill on hover.
    let stroke = if tone == Tone::Danger { fill } else { stroke };
    ButtonColors { fill, stroke, text }
}

/// Width of the ring around a focused search field (`box-shadow: 0 0 0 3px var(--c-focus)`).
pub const FOCUS_RING_WIDTH: f32 = 3.0;

/// The border and the ring of a focused search field (`.ui-search:focus-within`).
pub fn search_focus_colors(d: &Design) -> (Color32, Color32) {
    (d.accent, d.focus)
}

/// The border and the ring a search field shows beyond its resting look, if any (`.ui-search-invalid` after `.ui-search:focus-within`):
/// an invalid field is red whether or not it has the keyboard; otherwise the keyboard gives the accent border and its ring.
pub fn search_edge_colors(d: &Design, invalid: bool, focused: bool) -> Option<(Color32, Color32)> {
    // 1. Invalid wins over the keyboard's look.
    if invalid {
        return Some((d.danger, d.danger_tint));
    }
    // 2. The keyboard gives the accent border and its ring.
    focused.then(|| search_focus_colors(d))
}

/// The colours of a button whose popover is open (`mac.css` `.branch-pill.toolbar-pill-pressed`): the control fill and the
/// strong border, the ordinary ink; the pointer's hover and press layers do not apply.
pub fn held_colors(d: &Design) -> ButtonColors {
    ButtonColors {
        fill: d.control,
        stroke: d.separator_strong,
        text: d.label,
    }
}

/// The shadow under a button: `--shadow-1` (`0 1px 2px rgba(20,20,22,.08)`) for the white buttons, an accent glow for the
/// primary one, none for a ghost. Measured on the reference toolbar: white buttons shade 1 px above and 3 px below, the
/// primary one 2 px above and 4 px below.
pub fn button_shadow(d: &Design, tone: Tone) -> Option<egui::Shadow> {
    match tone {
        // `.ui-button-danger` carries the same `--shadow-1` as the white buttons.
        Tone::Default | Tone::Danger => Some(egui::Shadow {
            offset: [0, 1],
            blur: 2,
            spread: 0,
            color: css_color(20, 20, 22, 0.08),
        }),
        Tone::Primary => Some(egui::Shadow {
            offset: [0, 1],
            blur: 6,
            spread: 0,
            color: css_color(d.accent.r(), d.accent.g(), d.accent.b(), 0.3),
        }),
        Tone::Ghost => None,
    }
}

/// Where a button puts its icon and label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentAlign {
    /// Centred as one group (toolbar buttons).
    Center,
    /// Against the left edge with the button's padding (the dashboard's start links).
    Start,
}

/// Left x of a button's content (icon + label) inside `rect`.
pub fn content_origin(rect: Rect, content_width: f32, align: ContentAlign) -> f32 {
    match align {
        ContentAlign::Start => rect.min.x + START_PADDING,
        // Why: content wider than the button starts at its edge instead of spilling out to the left.
        ContentAlign::Center => (rect.center().x - content_width / 2.0).max(rect.min.x),
    }
}

/// Everything a native button draws from.
#[derive(Clone, Debug)]
pub struct NativeButton<'a> {
    pub label: Option<&'a str>,
    pub icon: Option<&'a str>,
    pub tone: Tone,
    /// Fixed width in points; `None` sizes to the content.
    pub width: Option<f32>,
    /// Height in points (the toolbar uses 32 and 30).
    pub height: f32,
    /// Font weight of the label (500 in the design's buttons).
    pub weight: u16,
    /// Font size of the label in points (13 in toolbars, 14 on the dashboard).
    pub font_size: f32,
    pub align: ContentAlign,
    /// Horizontal padding of a centred button that sizes to its content.
    pub padding_x: f32,
    /// Size of the leading icon (the reference draws the settings gear at 18).
    pub icon_size: f32,
    /// A small icon after the label (the pills' chevron).
    pub trailing_icon: Option<&'a str>,
    /// Space between the icon, the label and the trailing icon (8, a toolstrip's buttons use 6).
    pub gap: f32,
    /// The trailing icon's size and the room it takes (12; a toolstrip's caret takes 11).
    pub trailing_size: f32,
    /// Colour of the leading icon when it is not the text colour (the branch pill's green).
    pub icon_color: Option<Color32>,
    /// A count drawn as a pill after the label (the Commit button's changed-files count).
    pub badge: Option<&'a str>,
    /// The count is a small accent pill (the branch pill's commits ahead) instead of the grey one.
    pub badge_accent: bool,
    pub enabled: bool,
    /// Extra vertical shift of the label, in points, added to the standard placement (0 except in dialogs, see [`DIALOG_LABEL_DY`]).
    pub label_dy: f32,
    /// The button's popover is open (`.toolbar-pill-pressed`): white with the strong border, whatever the pointer does.
    pub held: bool,
    /// A toggle that is on (`.ui-toolstrip-button-checked`): the strong accent tint without a border, whatever the pointer does.
    pub checked: bool,
    pub test_id: Option<&'a str>,
}

impl Default for NativeButton<'_> {
    fn default() -> Self {
        Self {
            label: None,
            icon: None,
            tone: Tone::Default,
            width: None,
            height: 32.0,
            weight: 500,
            font_size: 13.0,
            align: ContentAlign::Center,
            padding_x: PADDING_X,
            icon_size: ICON_SIZE,
            trailing_icon: None,
            gap: ICON_GAP,
            trailing_size: TRAILING_ICON_SIZE,
            icon_color: None,
            badge: None,
            badge_accent: false,
            enabled: true,
            label_dy: 0.0,
            held: false,
            checked: false,
            test_id: None,
        }
    }
}

/// Vertical correction of Inter text centred in a line box. egui centres the font's row; the browser rounds the baseline
/// differently, so on the reference pictures the same text sits 1 px higher (measured on 001: labels and button text).
pub const TEXT_NUDGE_Y: f32 = -1.0;

/// How far up a 14 px button label inside a dialog sits compared with the same button on the page. Measured on the reference pictures
/// as the vertical centre of the label's ink: the dashboard's 14 px buttons match with the standard placement (differences 0.00, 0.03,
/// 0.03 px), while Cancel, Push, Close, Manage remotes and Show options in the dialogs `017` and `019` sit 0.72 to 0.96 px lower than the
/// reference. The 17 px high label of a 14 px text centres on a half pixel, which egui rounds down the screen and the dialog's layout
/// (its box lies on y = 151.5 in the browser) rounds up.
pub const DIALOG_LABEL_DY: f32 = -1.0;

/// Width of an icon in a button.
pub const ICON_SIZE: f32 = 16.0;
/// Size of an icon drawn inside a toggle chip (the reference's ✦ is 7 px of ink).
const CHIP_ICON_SIZE: f32 = 9.0;
/// Room of the trailing chevron.
const TRAILING_ICON_SIZE: f32 = 12.0;
/// Size of its glyph (`.ui-toolstrip-caret::after`).
const TRAILING_GLYPH: f32 = 10.0;
/// Space between an icon and the label.
const ICON_GAP: f32 = 8.0;
/// Horizontal padding of a button with a label.
const PADDING_X: f32 = 12.0;
/// White over the button's own fill for the count pill: measured on the reference (accent (9,105,218) becomes (77,146,228)).
const BADGE_ALPHA: f32 = 0.275;
/// Horizontal padding of the count pill inside a button.
const BADGE_PADDING: f32 = 10.0;
/// Space before the count pill of a split button (`.ui-toolstrip-button { gap: 6px }`).
const BADGE_GAP: f32 = 6.0;
/// Distance from the left edge to the content of a start-aligned button (reference: icon at x + 16).
const START_PADDING: f32 = 16.0;

/// The laid-out pieces of a button's content.
struct Content {
    label: Option<std::sync::Arc<egui::Galley>>,
    badge: Option<std::sync::Arc<egui::Galley>>,
    /// Width of icon + label + trailing icon + badge with their gaps.
    width: f32,
}

/// The text of a count pill: on the primary button as measured on the reference, else `.ui-toolstrip-badge` (10 px bold) or the branch pill's
/// `.branch-ahead-badge` (9 px).
fn badge_galley(ui: &Ui, text: &str, tone: Tone, accent: bool) -> std::sync::Arc<egui::Galley> {
    let font = match (tone, accent) {
        (Tone::Primary, _) => FontId::new(11.0, weight_family(600)),
        (_, true) => FontId::new(9.0, weight_family(700)),
        _ => FontId::new(10.0, weight_family(700)),
    };
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
}

/// A pill is at least as wide as it is high (`min-width: 16px`).
fn pill_width(text: &egui::Galley) -> f32 {
    (text.size().x + BADGE_PADDING).max(16.0)
}

/// The width of the count pill `text` in a button of `tone`.
pub fn badge_width(ui: &Ui, text: &str, tone: Tone) -> f32 {
    pill_width(&badge_galley(ui, text, tone, false))
}

/// Paints a count pill with its left edge at `x`; returns its width.
fn paint_badge(
    ui: &Ui,
    x: f32,
    cy: f32,
    text: std::sync::Arc<egui::Galley>,
    tone: Tone,
    accent: bool,
) -> Rect {
    let d = Design::of(ui.visuals().dark_mode);
    let height = if accent { 14.0 } else { 16.0 };
    let pill = Rect::from_min_size(
        egui::pos2(x, cy - height / 2.0),
        Vec2::new(pill_width(&text), height),
    );
    let (fill, ink) = match (tone, accent) {
        (Tone::Primary, _) => (css_color(255, 255, 255, BADGE_ALPHA), Color32::WHITE),
        (_, true) => (d.accent, Color32::WHITE),
        _ => (d.label_4, d.label_2),
    };
    ui.painter().rect_filled(pill, CornerRadius::same(8), fill);
    let at = egui::pos2(
        pill.center().x - text.size().x / 2.0,
        cy - text.size().y / 2.0 + TEXT_NUDGE_Y,
    );
    ui.painter().galley(at, text, ink);
    pill
}

/// Lays out the text of `spec` and sums the content width.
fn measure(ui: &Ui, spec: &NativeButton<'_>) -> Content {
    let font = FontId::new(spec.font_size, weight_family(spec.weight));
    // Why: the placeholder colour makes the painter use the tone's ink given at paint time; a colour baked in here would
    // show dark text on the primary button.
    let label = spec.label.map(|text| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER)
    });
    let badge = spec
        .badge
        .map(|n| badge_galley(ui, n, spec.tone, spec.badge_accent));
    // 1. Parts in order: icon, label, badge, trailing icon; a gap between neighbours.
    let mut parts = Vec::new();
    if spec.icon.is_some() {
        parts.push(spec.icon_size);
    }
    if let Some(label) = &label {
        parts.push(label.size().x);
    }
    if let Some(badge) = &badge {
        parts.push(pill_width(badge));
    }
    if spec.trailing_icon.is_some() {
        parts.push(spec.trailing_size);
    }
    let gaps = parts.len().saturating_sub(1) as f32 * spec.gap;
    Content {
        width: parts.iter().sum::<f32>() + gaps,
        label,
        badge,
    }
}

/// The width a button of `spec` takes when it is not given one: content + padding (an icon-only button is square).
pub fn button_auto_width(ui: &Ui, spec: &NativeButton<'_>) -> f32 {
    if spec.label.is_none() && spec.trailing_icon.is_none() {
        return spec.height;
    }
    measure(ui, spec).width + 2.0 * spec.padding_x
}

/// Draws a button in the layout flow; the response is clicked when the user pressed it.
pub fn native_button(ui: &mut Ui, spec: &NativeButton<'_>) -> Response {
    let width = spec.width.unwrap_or_else(|| button_auto_width(ui, spec));
    let sense = if spec.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, spec.height), sense);
    paint_button(ui, rect, &response, spec);
    response
}

/// Draws a button at an exact rectangle (the toolbar places every element by the reference's coordinates).
pub fn native_button_at(ui: &mut Ui, rect: Rect, spec: &NativeButton<'_>) -> Response {
    let sense = if spec.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    // Why: a button without a test id still needs a stable id; the label or icon names it, the rect position separates twins.
    let salt = (spec.test_id, spec.label, spec.icon, rect.min.x as i32);
    let response = ui.interact(rect, ui.id().with(("native-button", salt)), sense);
    paint_button(ui, rect, &response, spec);
    response
}

/// Paints the shadow, background and content of a button into `rect` and records its test id and name.
fn paint_button(ui: &mut Ui, rect: Rect, response: &Response, spec: &NativeButton<'_>) {
    let d = Design::of(ui.visuals().dark_mode);
    tag_with(
        ui.ctx(),
        response,
        response.rect,
        spec.test_id,
        spec.enabled && response.enabled(),
    );
    crate::widgets::a11y::takes_enter(ui.ctx(), response);
    if let Some(label) = spec.label {
        name(ui.ctx(), response, label);
    }
    if !ui.is_rect_visible(rect) {
        return;
    }
    let content = measure(ui, spec);
    // 1. An open popover holds its button in the pressed look; otherwise hover and press decide.
    let colors = if spec.checked {
        ButtonColors {
            // Opaque, over the white the original's tint lies on: the button's shadow would show through.
            fill: token_rgba(ui.visuals().dark_mode, "accent-tint-strong")
                .map_or(d.accent_tint_strong, |t| over(d.content, t)),
            stroke: Color32::TRANSPARENT,
            text: d.accent_strong,
        }
    } else if spec.held {
        held_colors(&d)
    } else {
        button_colors(
            &d,
            ui.visuals().dark_mode,
            spec.tone,
            response.hovered(),
            response.is_pointer_button_down_on(),
            spec.enabled,
        )
    };
    let radius = CornerRadius::same(RADIUS_CONTROL);
    // 2. Shadow (`.ui-button:disabled { box-shadow: none }`), fill, border.
    if let Some(shadow) = button_shadow(&d, spec.tone).filter(|_| spec.enabled) {
        ui.painter().add(shadow.as_shape(rect, radius));
    }
    ui.painter().rect_filled(rect, radius, colors.fill);
    if colors.stroke != Color32::TRANSPARENT {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0_f32, colors.stroke),
            egui::StrokeKind::Inside,
        );
    }
    // 3. Content: icon, label, badge, trailing icon, left to right.
    let mut x = content_origin(rect, content.width, spec.align);
    let cy = rect.center().y;
    if let Some(icon) = spec.icon {
        paint_icon(
            ui,
            icon,
            egui::pos2(x, cy),
            spec.icon_size,
            spec.icon_color.unwrap_or(colors.text),
        );
        x += spec.icon_size + spec.gap;
    }
    if let Some(galley) = content.label {
        let width = galley.size().x;
        let pos = egui::pos2(x, cy - galley.size().y / 2.0 + TEXT_NUDGE_Y + spec.label_dy);
        ui.painter().galley(pos, galley, colors.text);
        x += width + spec.gap;
    }
    if let Some(badge) = content.badge {
        let pill = paint_badge(ui, x, cy, badge, spec.tone, spec.badge_accent);
        // The count is its own node so tests (and screen readers) can read it: `<test id>-badge`.
        if let (Some(test_id), Some(n)) = (spec.test_id, spec.badge) {
            let count = ui.interact(pill, response.id.with("badge"), Sense::hover());
            tag(ui.ctx(), &count, Some(&format!("{test_id}-badge")));
            name(ui.ctx(), &count, n);
        }
        x += pill.width() + spec.gap;
    }
    if let Some(icon) = spec.trailing_icon {
        // The glyph ends where its room does.
        let left = x + spec.trailing_size - TRAILING_GLYPH;
        paint_icon(ui, icon, egui::pos2(left, cy), TRAILING_GLYPH, d.label_3);
    }
}

/// Draws icon `name` with its left edge at `left_centre.x`, centred on `left_centre.y`; an unknown name draws nothing.
pub(super) fn paint_icon(ui: &Ui, name: &str, left_centre: egui::Pos2, size: f32, tint: Color32) {
    if let Some(image) = icons::image(name, size, tint) {
        let rect = Rect::from_min_size(
            egui::pos2(left_centre.x, left_centre.y - size / 2.0),
            Vec2::splat(size),
        );
        image.paint_at(ui, rect);
    }
}

/// [`paint_icon`] for other widget modules and screens.
pub fn paint_icon_at(ui: &Ui, name: &str, left_centre: egui::Pos2, size: f32, tint: Color32) {
    paint_icon(ui, name, left_centre, size, tint);
}

/// What a toggle chip shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChipContent<'a> {
    Text(&'a str),
    Icon(&'a str),
}

/// Fill and ink of a toggle chip (`Aa`, `ab`, `.*` in the filter field): quiet until hovered, accent tint when on.
pub fn chip_colors(d: &Design, dark: bool, on: bool, hovered: bool) -> (Color32, Color32) {
    // 1. On: the accent tint over the field's white, ink in the accent.
    if on {
        let tint = token_rgba(dark, "accent-tint").map_or(d.accent_tint, |t| over(d.control, t));
        return (tint, d.accent);
    }
    // 2. Off and hovered: the hover layer over white; otherwise nothing.
    if hovered {
        let layer = token_rgba(dark, "control-hover").map_or(Color32::TRANSPARENT, |t| over(d.control, t));
        return (layer, d.label_2);
    }
    (Color32::TRANSPARENT, d.label_2)
}

/// The border of a chip: the accent while it is on (`.ui-search-toggle-on`), none otherwise.
pub fn chip_border(d: &Design, on: bool) -> Option<Color32> {
    on.then_some(d.accent)
}

/// The ink of a chip at its opacity: a disabled chip is drawn at 40 % (`.ui-search-toggle:disabled`), which fades its ink toward
/// the field behind it; an enabled one is unchanged.
pub fn faded_ink(ink: Color32, behind: Color32, enabled: bool) -> Color32 {
    if enabled {
        return ink;
    }
    // The ink is premultiplied (`--label-2` is 74 % opaque): over the field it is `ink + behind * (1 - alpha)`, then 40 % of that.
    let alpha = f32::from(ink.a()) / 255.0;
    let fade = |i: u8, b: u8| {
        let flat = f32::from(i) + f32::from(b) * (1.0 - alpha);
        (flat * 0.4 + f32::from(b) * 0.6).round().min(255.0) as u8
    };
    Color32::from_rgb(
        fade(ink.r(), behind.r()),
        fade(ink.g(), behind.g()),
        fade(ink.b(), behind.b()),
    )
}

/// A small toggle button at an exact rectangle; the response is clicked when pressed, `on` is the caller's state.
pub fn toggle_chip(ui: &mut Ui, rect: Rect, content: ChipContent<'_>, on: bool, test_id: &str) -> Response {
    toggle_chip_enabled(ui, rect, content, on, true, test_id)
}

/// [`toggle_chip`] that can be disabled: no hover, no click, drawn at 40 % opacity.
pub fn toggle_chip_enabled(
    ui: &mut Ui,
    rect: Rect,
    content: ChipContent<'_>,
    on: bool,
    enabled: bool,
    test_id: &str,
) -> Response {
    let d = Design::of(ui.visuals().dark_mode);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, ui.id().with(("chip", test_id)), sense);
    tag(ui.ctx(), &response, Some(test_id));
    crate::widgets::a11y::toggled(ui.ctx(), &response, on);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let (fill, ink) = chip_colors(&d, ui.visuals().dark_mode, on, enabled && response.hovered());
    let ink = faded_ink(ink, d.control, enabled);
    ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    if let Some(border) = chip_border(&d, on) {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
    }
    match content {
        ChipContent::Text(text) => {
            let galley =
                ui.painter()
                    .layout_no_wrap(text.to_owned(), FontId::new(11.0, weight_family(400)), ink);
            let pos = egui::pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0 + TEXT_NUDGE_Y,
            );
            ui.painter().galley(pos, galley, ink);
        }
        ChipContent::Icon(icon) => {
            paint_icon(
                ui,
                icon,
                egui::pos2(rect.center().x - CHIP_ICON_SIZE / 2.0, rect.center().y),
                CHIP_ICON_SIZE,
                ink,
            );
        }
    }
    response
}

/// Everything a split button (main action + menu arrow in one frame) draws from.
#[derive(Clone, Debug)]
pub struct SplitButton<'a> {
    /// The accessible name, and the word beside the icon unless `icon_only`.
    pub label: &'a str,
    pub icon_only: bool,
    pub badge: Option<&'a str>,
    pub icon: &'a str,
    pub main_id: &'a str,
    pub menu_id: &'a str,
}

/// A white framed pair of buttons: `main` (icon + label) and `menu` (a chevron), with a short divider between them.
/// `frame` is the outer box; returns the responses of the main and the menu half.
pub fn split_button(
    ui: &mut Ui,
    frame: Rect,
    main: Rect,
    menu: Rect,
    spec: &SplitButton<'_>,
) -> (Response, Response) {
    let d = Design::of(ui.visuals().dark_mode);
    let dark = ui.visuals().dark_mode;
    let main_response = ui.interact(main, ui.id().with(("split", spec.main_id)), Sense::click());
    let menu_response = ui.interact(menu, ui.id().with(("split", spec.menu_id)), Sense::click());
    tag(ui.ctx(), &main_response, Some(spec.main_id));
    name(ui.ctx(), &main_response, spec.label);
    tag(ui.ctx(), &menu_response, Some(spec.menu_id));
    if !ui.is_rect_visible(frame) {
        return (main_response, menu_response);
    }
    let radius = CornerRadius::same(RADIUS_CONTROL);
    // 1. Shadow, white fill, border: one frame around both halves.
    if let Some(shadow) = button_shadow(&d, Tone::Default) {
        ui.painter().add(shadow.as_shape(frame, radius));
    }
    ui.painter().rect_filled(frame, radius, d.control);
    // 2. The hovered half gets the hover layer, rounded on the frame's outer corners only.
    let halves = [
        (
            &main_response,
            main,
            CornerRadius {
                nw: RADIUS_CONTROL,
                sw: RADIUS_CONTROL,
                ne: 0,
                se: 0,
            },
        ),
        (
            &menu_response,
            menu,
            CornerRadius {
                nw: 0,
                sw: 0,
                ne: RADIUS_CONTROL,
                se: RADIUS_CONTROL,
            },
        ),
    ];
    for (response, rect, corners) in halves {
        if response.hovered() {
            if let Some(layer) = token_rgba(dark, "control-hover") {
                ui.painter().rect_filled(rect, corners, over(d.control, layer));
            }
        }
    }
    ui.painter().rect_stroke(
        frame,
        radius,
        Stroke::new(1.0_f32, d.separator_strong),
        egui::StrokeKind::Inside,
    );
    // 3. The short divider (5 px in from the top, 6 px from the bottom on the reference).
    ui.painter().line_segment(
        [
            egui::pos2(menu.min.x + 0.5, frame.min.y + 5.0),
            egui::pos2(menu.min.x + 0.5, frame.max.y - 6.0),
        ],
        Stroke::new(1.0_f32, d.separator_strong),
    );
    // 4. Main content: icon + label centred in the main half; the chevron centred in the menu half.
    let font = FontId::new(14.0, weight_family(500));
    let word = (!spec.icon_only).then(|| ui.painter().layout_no_wrap(spec.label.to_owned(), font, d.label));
    let count = spec.badge.map(|n| badge_galley(ui, n, Tone::Default, false));
    let width = ICON_SIZE
        + word.as_ref().map_or(0.0, |w| ICON_GAP + w.size().x)
        + count.as_ref().map_or(0.0, |c| BADGE_GAP + pill_width(c));
    let cy = main.center().y;
    let mut x = main.center().x - width / 2.0;
    paint_icon(ui, spec.icon, egui::pos2(x, cy), ICON_SIZE, d.label);
    x += ICON_SIZE;
    if let Some(word) = word {
        let after = x + ICON_GAP + word.size().x;
        let at = egui::pos2(x + ICON_GAP, cy - word.size().y / 2.0 + TEXT_NUDGE_Y);
        ui.painter().galley(at, word, d.label);
        x = after;
    }
    if let (Some(count), Some(text)) = (count, spec.badge) {
        let pill = paint_badge(ui, x + BADGE_GAP, cy, count, Tone::Default, false);
        let node = ui.interact(pill, main_response.id.with("badge"), Sense::hover());
        tag(ui.ctx(), &node, Some(&format!("{}-badge", spec.main_id)));
        name(ui.ctx(), &node, text);
    }
    paint_icon(
        ui,
        "chevron-down",
        egui::pos2(menu.center().x - TRAILING_GLYPH / 2.0, menu.center().y),
        TRAILING_GLYPH,
        d.label_3,
    );
    (main_response, menu_response)
}

/// Typographic spec of a label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelStyle {
    pub size: f32,
    pub weight: u16,
    /// Extra space after every glyph, in points.
    pub spacing: f32,
    /// Height of the line box the label occupies.
    pub line_height: f32,
}

/// The small capitals label above a section (`.text-header`: 12 px, weight 600, letter-spacing 0.5 px).
pub const SECTION_LABEL: LabelStyle = LabelStyle {
    size: 12.0,
    weight: 600,
    spacing: 0.5,
    line_height: 16.0,
};

/// Size of the icon of an empty state (`.empty-state svg`).
pub const EMPTY_STATE_ICON: f32 = 34.0;

/// Uppercase section label (`RECENT REPOSITORIES`) in `label-3`, in a line box of the spec'd height. Returns the label's response.
pub fn section_label(ui: &mut Ui, text: &str) -> Response {
    let d = Design::of(ui.visuals().dark_mode);
    // 1. Why: the design sets these in capitals (`text-transform: uppercase`); egui has no such style, so the text is
    //    uppercased. Letter-spacing needs a layout job.
    let job = egui::text::LayoutJob::single_section(
        text.to_uppercase(),
        egui::text::TextFormat {
            font_id: FontId::new(SECTION_LABEL.size, weight_family(SECTION_LABEL.weight)),
            color: d.label_3,
            extra_letter_spacing: SECTION_LABEL.spacing,
            ..Default::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    // 2. The line box has the spec'd height whatever the font's own line height is; the text is centred in it.
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), SECTION_LABEL.line_height),
        Sense::hover(),
    );
    let pos = egui::pos2(rect.min.x, rect.center().y - galley.size().y / 2.0 + TEXT_NUDGE_Y);
    ui.painter().galley(pos, galley, d.label_3);
    response
}

/// The card frame (`.card`): content fill, 1 px `--separator` border, radius 8, the design's first shadow.
pub fn card_frame(d: &Design) -> egui::Frame {
    egui::Frame::new()
        .fill(d.content)
        .stroke(Stroke::new(1.0_f32, d.separator))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .shadow(egui::Shadow {
            offset: [0, 1],
            blur: 2,
            spread: 0,
            color: css_color(20, 20, 22, 0.08),
        })
}

/// A framed single-line search input with a leading search icon (`.search`): `height` 26, radius 6, hint text when empty.
/// Returns the text edit's response (the control channel's `test_id` sits on it); `text` is edited in place.
pub fn search_input(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    width: f32,
    test_id: Option<&str>,
) -> Response {
    search_input_sized(ui, text, hint, Vec2::new(width, 26.0), test_id)
}

/// Where the borderless edit sits inside a search field: its left inset (after the icon), its right inset and its height,
/// centred vertically.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditBox {
    pub left: f32,
    pub right: f32,
    pub height: f32,
}

/// The toolbar's and the left panel's field: the edit starts 30 px in, ends 8 px short and is 18 px high.
pub const EDIT_DEFAULT: EditBox = EditBox {
    left: 30.0,
    right: 8.0,
    height: 18.0,
};

/// The branch popover's field (`010`/`011` dumps: a 208 x 22 field holds a 171 x 20 input 28 px in and 1 px down).
pub const EDIT_POPOVER: EditBox = EditBox {
    left: 28.0,
    right: 9.0,
    height: 20.0,
};

/// [`search_input`] with an explicit size (the left panel's filter is 24 px high, `.left-panel-filter`).
pub fn search_input_sized(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    size: Vec2,
    test_id: Option<&str>,
) -> Response {
    search_input_boxed(ui, text, hint, size, EDIT_DEFAULT, test_id, false)
}

/// [`search_input_sized`] with the edit's own box.
pub fn search_input_boxed(
    ui: &mut Ui,
    text: &mut String,
    hint: &str,
    size: Vec2,
    edit: EditBox,
    test_id: Option<&str>,
    invalid: bool,
) -> Response {
    let d = Design::of(ui.visuals().dark_mode);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    // 1. The frame and the icon.
    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS_CONTROL), d.control);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        Stroke::new(1.0_f32, d.separator_strong),
        egui::StrokeKind::Inside,
    );
    let icon_rect = Rect::from_min_size(
        egui::pos2(rect.min.x + 10.0, rect.center().y - 6.0),
        Vec2::splat(12.0),
    );
    if let Some(image) = icons::image("search", 12.0, d.label_3) {
        image.paint_at(ui, icon_rect);
    }
    // 2. The borderless edit fills the rest, centred vertically.
    let edit_rect = Rect::from_min_size(
        egui::pos2(rect.min.x + edit.left, rect.center().y - edit.height / 2.0),
        Vec2::new(rect.width() - edit.left - edit.right, edit.height),
    );
    let edit = egui::TextEdit::singleline(text)
        .frame(false)
        .hint_text(egui::RichText::new(hint).color(d.label_3))
        .margin(egui::Margin::ZERO)
        .vertical_align(egui::Align::Center);
    // Why: egui counts what was drawn before a field into its id, so rows that load above it would take the keyboard away.
    let edit = match test_id {
        Some(id) => edit.id(ui.id().with(("search", id))),
        None => edit,
    };
    // Why: `ui.put` would move the parent's cursor to the edit's bottom (22 px), above the frame's own 26 px; a child
    // UI leaves the layout where the frame allocation put it.
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect));
    let response = child.add_sized(edit_rect.size(), edit);
    super::a11y::field_drawn(ui.ctx(), &response);
    tag(ui.ctx(), &response, test_id);
    // 3. With the keyboard in it the field shows the accent border and a ring outside (`.ui-search:focus-within`); text that is not
    //    valid shows the danger border and ring instead, with or without the keyboard (`.ui-search-invalid`).
    if let Some((border, ring)) = search_edge_colors(&d, invalid, response.has_focus()) {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(RADIUS_CONTROL + FOCUS_RING_WIDTH as u8),
            Stroke::new(FOCUS_RING_WIDTH, ring),
            egui::StrokeKind::Outside,
        );
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(RADIUS_CONTROL),
            Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light() -> Design {
        Design::of(false)
    }

    /// `skins/mac.css` `.ui-button-danger`: white ink on the danger colour with a border of the same colour; hovered or pressed, both
    /// become `color-mix(in srgb, var(--c-danger) 92%, black)`, each channel 92 % of itself; the shadow is the white buttons'.
    #[test]
    fn a_danger_button_is_red_and_darkens_on_hover() {
        let d = light();
        let rest = button_colors(&d, false, Tone::Danger, false, false, true);
        assert_eq!(
            (rest.fill, rest.stroke, rest.text),
            (d.danger, d.danger, Color32::WHITE)
        );
        let hover = button_colors(&d, false, Tone::Danger, true, false, true);
        let darker = |c: u8| (f32::from(c) * 0.92).round() as u8;
        let want = Color32::from_rgb(darker(d.danger.r()), darker(d.danger.g()), darker(d.danger.b()));
        assert_eq!((hover.fill, hover.stroke), (want, want));
        assert_ne!(want, d.danger);
        assert_eq!(button_shadow(&d, Tone::Danger), button_shadow(&d, Tone::Default));
    }

    /// `skins/mac.css` `.ui-button-danger:disabled`: `--c-danger` mixed 45 % into the control fill, no border, white ink at 70 % over it.
    #[test]
    fn a_disabled_danger_button_is_faded_red() {
        let d = light();
        let off = button_colors(&d, false, Tone::Danger, false, false, false);
        let mix = |top: u8, below: u8, part: f32| {
            (f32::from(top) * part + f32::from(below) * (1.0 - part)).round() as u8
        };
        let (red, under) = (d.danger, d.control);
        let fill = Color32::from_rgb(
            mix(red.r(), under.r(), 0.45),
            mix(red.g(), under.g(), 0.45),
            mix(red.b(), under.b(), 0.45),
        );
        assert_eq!((off.fill, off.stroke), (fill, Color32::TRANSPARENT));
        let ink = |c: u8| mix(255, c, 0.7);
        assert_eq!(
            off.text,
            Color32::from_rgb(ink(fill.r()), ink(fill.g()), ink(fill.b()))
        );
    }

    /// `styles.css` `.ui-search-toggle-on`: an on chip has a 1 px accent border (picture `016`: (9,105,218) on all four edges of
    /// `Aa`, `ab` and the sparkle); an off chip has none.
    #[test]
    fn an_on_chip_has_an_accent_border() {
        let d = light();
        assert_eq!(chip_border(&d, true), Some(Color32::from_rgb(9, 105, 218)));
        assert_eq!(chip_border(&d, false), None);
    }

    /// `styles.css` `.ui-search-toggle:disabled { opacity: 0.4 }`; picture `016`: the disabled `.*` chip's darkest ink is 193 where an
    /// enabled one's is 102-105. The ink fades toward the field behind it.
    #[test]
    fn a_disabled_chip_fades_to_forty_percent() {
        let d = light();
        let (_, ink) = chip_colors(&d, false, false, false);
        let faded = faded_ink(ink, d.control, false);
        // The thin strokes of a 12 px label never reach the full ink; the formula's value for the full ink is 190 (g).
        assert_eq!(faded.g(), 190);
        assert_eq!(faded_ink(ink, d.control, true), ink);
    }

    /// Dump `011` / `012`, `skins/mac.css` `.ui-search:focus-within`: a focused search field has the accent border (9,105,218) and a
    /// 3 px ring of `--focus` (probes: ring (144,187,238) over white).
    #[test]
    fn a_focused_search_field_has_the_accent_border_and_the_focus_ring() {
        let d = light();
        let (border, ring_colour) = search_focus_colors(&d);
        assert_eq!(border, Color32::from_rgb(9, 105, 218));
        assert_eq!(ring_colour, d.focus);
        // The picture's ring is (144,187,238); 255 x 0.55 + 105 x 0.45 = 187.5, which `over` rounds to 188 and the browser to 187.
        let ring = token_rgba(false, "focus")
            .map(|t| over(Color32::WHITE, t))
            .unwrap();
        for (got, want) in [ring.r(), ring.g(), ring.b()].into_iter().zip([144_u8, 187, 238]) {
            assert!(got.abs_diff(want) <= 1, "ring channel {got} vs {want}");
        }
        assert_eq!(FOCUS_RING_WIDTH, 3.0);
    }

    /// `skins/mac.css` `.ui-search-invalid, .ui-search-invalid:focus-within`: the border is `--c-danger` and the 3 px ring `--c-danger-tint`,
    /// with or without the keyboard (the rule comes after the focus rule); a valid field shows the focus look only with the keyboard.
    #[test]
    fn an_invalid_search_field_is_red_with_or_without_the_keyboard() {
        let d = light();
        assert_eq!(
            search_edge_colors(&d, true, false),
            Some((d.danger, d.danger_tint))
        );
        assert_eq!(
            search_edge_colors(&d, true, true),
            Some((d.danger, d.danger_tint))
        );
        assert_eq!(search_edge_colors(&d, false, true), Some(search_focus_colors(&d)));
        assert_eq!(search_edge_colors(&d, false, false), None);
        assert_eq!(d.danger, Color32::from_rgb(209, 36, 47));
    }

    /// Dump `011` / `mac.css` `.branch-pill.toolbar-pill-pressed`: while its popover is open the pill is white with the
    /// strong border (probes (282,26) = 255 and (278,26) = (209,217,224)).
    #[test]
    fn a_held_pill_is_white_with_the_strong_border() {
        let c = held_colors(&light());
        assert_eq!(c.fill, Color32::WHITE);
        assert_eq!(c.stroke, Color32::from_rgb(0xd1, 0xd9, 0xe0));
        assert_eq!(c.text, light().label);
    }

    /// Spec (design `.btn`): a default button is white with the strong separator border and `label` ink.
    #[test]
    fn default_button_colours_at_rest() {
        let c = button_colors(&light(), false, Tone::Default, false, false, true);
        assert_eq!(c.fill, Color32::WHITE);
        assert_eq!(c.stroke, Color32::from_rgb(0xd1, 0xd9, 0xe0));
    }

    /// Spec (design `.btn.primary`): fill is the accent `#0969da`, ink `#ffffff`; hover is `--accent-strong` `#0757ba`.
    #[test]
    fn primary_button_is_the_accent_and_darkens_on_hover() {
        let rest = button_colors(&light(), false, Tone::Primary, false, false, true);
        assert_eq!(rest.fill, Color32::from_rgb(0x09, 0x69, 0xda));
        assert_eq!(rest.text, Color32::WHITE);
        let hover = button_colors(&light(), false, Tone::Primary, true, false, true);
        assert_eq!(hover.fill, Color32::from_rgb(0x07, 0x57, 0xba));
    }

    /// Spec: hover lays `--control-hover` rgba(31,35,40,.05) over white; pressed lays `--control-active` rgba(31,35,40,.09).
    /// By CSS compositing, channel = 255 - (255 - ink) * alpha: hover (244,244,244), pressed (235,235,236).
    #[test]
    fn hover_and_pressed_composite_the_translucent_layers() {
        let hover = button_colors(&light(), false, Tone::Default, true, false, true).fill;
        assert_eq!(hover, Color32::from_rgb(244, 244, 244));
        let pressed = button_colors(&light(), false, Tone::Default, true, true, true).fill;
        assert_eq!(pressed, Color32::from_rgb(235, 235, 236));
    }

    /// A disabled button's text is `label-3`.
    #[test]
    fn disabled_text_is_muted() {
        let c = button_colors(&light(), false, Tone::Default, false, false, false);
        assert_eq!(c.text, light().label_3);
    }

    /// `mac.css` `.ui-button-primary:disabled`: white text at 70 %, the accent mixed 45 % into the control fill, no border. Picture
    /// `037` has the "Create" button at (144,188,238) with that text.
    #[test]
    fn a_disabled_primary_is_the_accent_faded_into_the_control_fill() {
        let d = light();
        let c = button_colors(&d, false, Tone::Primary, false, false, false);
        assert_eq!(c.fill, Color32::from_rgb(144, 188, 238), "fill");
        assert_eq!(c.stroke, Color32::TRANSPARENT, "border");
        // The text is white at 70 % over the fill: 0.7 * 255 + 0.3 * the fill's channel.
        assert_eq!(c.text, Color32::from_rgb(222, 235, 250), "text");
        // An enabled primary and a disabled default keep their looks.
        assert_eq!(
            button_colors(&d, false, Tone::Primary, false, false, true).fill,
            d.accent
        );
        assert_eq!(
            button_colors(&d, false, Tone::Default, false, false, false).text,
            d.label_3
        );
    }

    /// A button that is not enabled reports itself disabled in the inspector's node (`ui.inspect`, which the e2e suites and a screen
    /// reader read), and an enabled one does not.
    #[test]
    fn a_disabled_button_reports_itself_disabled() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        crate::widgets::a11y::enable_inspect(&ctx);
        let mut nodes = Vec::new();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for (enabled, id) in [(false, "off"), (true, "on")] {
                    native_button(
                        ui,
                        &NativeButton {
                            label: Some("Create"),
                            enabled,
                            test_id: Some(id),
                            ..Default::default()
                        },
                    );
                }
            });
            nodes = crate::widgets::a11y::take_frame_nodes(ctx);
        });
        let enabled_of = |id: &str| nodes.iter().find(|n| n.id == id).map(|n| n.enabled);
        assert_eq!(
            enabled_of("off"),
            Some(false),
            "the disabled button's node says enabled"
        );
        assert_eq!(
            enabled_of("on"),
            Some(true),
            "the enabled button's node says disabled"
        );
    }

    /// A button with a fixed width and height occupies exactly that rectangle; an icon-only button is square.
    #[test]
    fn button_sizes_follow_the_spec() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let mut sizes = Vec::new();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                sizes.push(
                    native_button(
                        ui,
                        &NativeButton {
                            label: Some("Open Repository…"),
                            width: Some(200.0),
                            ..Default::default()
                        },
                    )
                    .rect
                    .size(),
                );
                sizes.push(
                    native_button(
                        ui,
                        &NativeButton {
                            icon: Some("refresh-cw"),
                            ..Default::default()
                        },
                    )
                    .rect
                    .size(),
                );
                sizes.push(
                    native_button(
                        ui,
                        &NativeButton {
                            label: Some("Push"),
                            icon: Some("arrow-up"),
                            height: 32.0,
                            ..Default::default()
                        },
                    )
                    .rect
                    .size(),
                );
            });
        });
        assert_eq!(sizes[0], Vec2::new(200.0, 32.0));
        assert_eq!(sizes[1], Vec2::new(32.0, 32.0));
        // icon 14 + gap 8 + text + 24 padding: wider than the icon-only button
        assert!(sizes[2].x > 60.0 && sizes[2].y == 32.0, "{:?}", sizes[2]);
    }

    /// The search input is 26 px high at the requested width, with its edit at x + 30 and 18 px high.
    #[test]
    fn search_input_geometry() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let mut text = String::new();
        let mut rect = Rect::NOTHING;
        let mut edit = Rect::NOTHING;
        let mut advanced = 0.0;
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let before = ui.cursor().min;
                let response = search_input(ui, &mut text, "Search repositories…", 897.0, Some("s"));
                edit = response.rect;
                rect = Rect::from_min_size(before, Vec2::new(897.0, 26.0));
                // The widget occupies its whole 26 px frame in the parent layout, not only the edit's 18 px.
                advanced = ui.cursor().min.y - before.y;
            });
        });
        assert_eq!(advanced, 26.0, "the layout advances by the frame height");
        assert_eq!(edit.min.x - rect.min.x, 30.0);
        assert_eq!(edit.height(), 18.0);
        assert_eq!(edit.width(), 897.0 - 38.0);
    }

    /// The snapshot's CSS text (the spec).
    fn snapshot() -> String {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/design/design-system-artifact-snapshot.html"
        ))
        .expect("the design snapshot")
    }

    /// The declaration block of a CSS rule in the snapshot, e.g. `.text-header`.
    fn rule(html: &str, selector: &str) -> String {
        let at = html
            .find(&format!("{selector} {{"))
            .expect("a rule in the snapshot");
        html[at..].split('}').next().expect("a block").to_owned()
    }

    /// Spec (`.text-header`): section labels are 12 px, weight 600, letter-spacing 0.5 px.
    #[test]
    fn section_labels_follow_text_header() {
        let css = rule(&snapshot(), ".text-header");
        assert!(css.contains("font-size: 12px"), "{css}");
        assert!(css.contains("font-weight: 600"), "{css}");
        assert!(css.contains("letter-spacing: 0.5px"), "{css}");
        assert!(css.contains("line-height: 16px"), "{css}");
        assert_eq!(SECTION_LABEL.line_height, 16.0);
        assert_eq!(SECTION_LABEL.size, 12.0);
        assert_eq!(SECTION_LABEL.weight, 600);
        assert_eq!(SECTION_LABEL.spacing, 0.5);
    }

    /// Spec (`.empty-state svg`): the icon of an empty state is 34 px.
    #[test]
    fn empty_state_icon_is_34_px() {
        let css = rule(&snapshot(), ".empty-state svg");
        assert!(
            css.contains("width: 34px") && css.contains("height: 34px"),
            "{css}"
        );
        assert_eq!(EMPTY_STATE_ICON, 34.0);
    }

    /// Reference pictures: a start-aligned button puts its content 16 px from the left edge (icon at x = 1035 in a button
    /// at x = 1019); a centred one splits the free space evenly.
    #[test]
    fn content_origin_by_alignment() {
        let rect = Rect::from_min_size(egui::pos2(1019.0, 147.0), Vec2::new(200.0, 32.0));
        assert_eq!(content_origin(rect, 140.0, ContentAlign::Start), 1035.0);
        assert_eq!(content_origin(rect, 140.0, ContentAlign::Center), 1049.0);
        // content wider than the button never starts left of it
        assert_eq!(content_origin(rect, 400.0, ContentAlign::Center), 1019.0);
    }

    /// A ghost button (the toolbar pills) has no fill and no border at rest; hovered it shows the hover layer over the window
    /// colour #f6f8fa: channel = c * .95 + ink * .05 = (235, 237, 240).
    #[test]
    fn ghost_has_no_fill_until_hovered() {
        let rest = button_colors(&light(), false, Tone::Ghost, false, false, true);
        assert_eq!(rest.fill, Color32::TRANSPARENT);
        assert_eq!(rest.stroke, Color32::TRANSPARENT);
        let hover = button_colors(&light(), false, Tone::Ghost, true, false, true);
        assert_eq!(hover.fill, Color32::from_rgb(235, 237, 240));
    }

    /// Reference toolbar: white buttons throw a 2 px shadow, the primary one a larger accent glow, a ghost none.
    #[test]
    fn shadows_by_tone() {
        let d = light();
        assert_eq!(
            button_shadow(&d, Tone::Default).map(|s| (s.offset, s.blur)),
            Some(([0, 1], 2))
        );
        assert_eq!(
            button_shadow(&d, Tone::Primary).map(|s| (s.offset, s.blur)),
            Some(([0, 1], 6))
        );
        assert_eq!(button_shadow(&d, Tone::Ghost), None);
    }

    /// The reference's chips (`Aa`, `ab`, `.*`) are drawn in `rgba(31,35,40,.74)` = `--label-2`; on turns them accent.
    #[test]
    fn chip_colours() {
        let d = light();
        let (fill, ink) = chip_colors(&d, false, false, false);
        assert_eq!((fill, ink), (Color32::TRANSPARENT, d.label_2));
        // the token itself is rgba(31,35,40,.74) (the reference's chip colour); its alpha byte is 189
        let token = token_rgba(false, "label-2").expect("label-2");
        assert_eq!((token.r, token.g, token.b, d.label_2.a()), (31, 35, 40, 189));
        assert!((token.a - 0.74).abs() < 1e-6);
        let (on_fill, on_ink) = chip_colors(&d, false, true, false);
        assert_eq!(on_ink, d.accent);
        assert_ne!(on_fill, Color32::TRANSPARENT);
    }

    /// A split button answers for two rectangles: the main action and the menu arrow.
    #[test]
    fn split_button_has_two_hit_areas() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        crate::icons::install(&ctx);
        let (mut main_rect, mut menu_rect) = (Rect::NOTHING, Rect::NOTHING);
        let frame = Rect::from_min_size(egui::pos2(701.0, 10.0), Vec2::new(116.0, 32.0));
        let main = Rect::from_min_size(egui::pos2(702.0, 11.0), Vec2::new(87.0, 30.0));
        let menu = Rect::from_min_size(egui::pos2(789.0, 11.0), Vec2::new(26.0, 30.0));
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let (a, b) = split_button(
                    ui,
                    frame,
                    main,
                    menu,
                    &SplitButton {
                        label: "Fetch",
                        icon_only: false,
                        badge: None,
                        icon: "arrow-down",
                        main_id: "m",
                        menu_id: "n",
                    },
                );
                (main_rect, menu_rect) = (a.rect, b.rect);
            });
        });
        assert_eq!((main_rect, menu_rect), (main, menu));
    }

    /// Reference picture: the primary button's label is white. The label must be laid out with the placeholder colour so the
    /// painter applies the tone's ink at paint time; a colour fixed at layout time showed dark text on the blue button.
    #[test]
    fn the_primary_button_draws_its_label_in_the_ink_of_its_tone() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        crate::icons::install(&ctx);
        let run = |ctx: &egui::Context| {
            ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    native_button(
                        ui,
                        &NativeButton {
                            label: Some("Commit"),
                            tone: Tone::Primary,
                            ..Default::default()
                        },
                    );
                });
            })
        };
        // Fonts apply one frame after they are installed.
        let _ = run(&ctx);
        let output = run(&ctx);
        let text = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(t) if t.galley.text() == "Commit" => Some(t.clone()),
                _ => None,
            })
            .expect("the label is drawn");
        assert_eq!(text.fallback_color, Color32::WHITE, "ink of the primary tone");
        assert_eq!(
            text.galley.job.sections[0].format.color,
            Color32::PLACEHOLDER,
            "the label takes the painter's colour"
        );
    }

    /// Reference picture 003: the Commit badge pill over the accent fill (9,105,218) is (77,146,228); egui's blend of the
    /// pill colour over the fill must give that, not the bright (136,211,255) a linear-space premultiply gave.
    #[test]
    fn the_badge_pill_blends_to_the_reference_colour() {
        let pill = css_color(255, 255, 255, BADGE_ALPHA);
        let a = f32::from(pill.a()) / 255.0;
        let over = |src: u8, dst: u8| (f32::from(src) + f32::from(dst) * (1.0 - a)).round() as u8;
        let fill = light().accent;
        let got = [
            over(pill.r(), fill.r()),
            over(pill.g(), fill.g()),
            over(pill.b(), fill.b()),
        ];
        assert_eq!(got, [77, 146, 228]);
    }
}
