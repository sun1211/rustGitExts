//! Widgets of the native look (design system: Button, Search field, Card, section labels). Each is drawn from the
//! design tokens at the sizes the Electron reference pictures show; decisions (which fill, which colour) are the pure
//! functions at the top, so they are unit-tested without a window.

use egui::{Color32, CornerRadius, FontId, Rect, Response, Sense, Stroke, Ui, Vec2};

use super::a11y::{name, tag};
use crate::fonts::weight_family;
use crate::icons;
use crate::theme::design::{token_rgba, Design, RADIUS_CARD, RADIUS_CONTROL};
use crate::theme::Rgba;

/// Button looks of the design system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// White control with a border (`.btn`).
    Default,
    /// Accent fill (`.btn.primary`).
    Primary,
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
    };
    // 2. Hover and pressed: the primary darkens; the others get the translucent control layers over their fill.
    if tone == Tone::Primary {
        if hovered || pressed {
            fill = d.accent_strong;
        }
    } else if pressed || hovered {
        // The translucent layer lies over the button's own fill, or over the page where the button has none.
        let base = if fill == Color32::TRANSPARENT {
            d.content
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
    // 3. A disabled button keeps its shape and loses its ink.
    let text = if enabled { text } else { d.label_3 };
    ButtonColors { fill, stroke, text }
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
    /// A count drawn as a pill after the label (the Commit button's changed-files count).
    pub badge: Option<u32>,
    pub enabled: bool,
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
            badge: None,
            enabled: true,
            test_id: None,
        }
    }
}

/// Vertical correction of Inter text centred in a line box. egui centres the font's row; the browser rounds the baseline
/// differently, so on the reference pictures the same text sits 1 px higher (measured on 001: labels and button text).
pub const TEXT_NUDGE_Y: f32 = -1.0;

/// Width of an icon in a button.
pub const ICON_SIZE: f32 = 14.0;
/// Space between an icon and the label.
const ICON_GAP: f32 = 8.0;
/// Horizontal padding of a button with a label.
const PADDING_X: f32 = 12.0;
/// Distance from the left edge to the content of a start-aligned button (reference: icon at x + 16).
const START_PADDING: f32 = 16.0;

/// Draws a button; the response is clicked when the user pressed it.
pub fn native_button(ui: &mut Ui, spec: &NativeButton<'_>) -> Response {
    let d = Design::of(ui.visuals().dark_mode);
    let font = FontId::new(spec.font_size, weight_family(spec.weight));
    // 1. Lay the label out first: the auto width needs it.
    let galley = spec.label.map(|text| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), d.label)
    });
    let badge_galley = spec.badge.map(|n| {
        ui.painter()
            .layout_no_wrap(n.to_string(), FontId::new(11.0, weight_family(600)), d.on_accent)
    });
    let content_width = spec.icon.map_or(0.0, |_| ICON_SIZE)
        + galley.as_ref().map_or(0.0, |g| {
            g.size().x + if spec.icon.is_some() { ICON_GAP } else { 0.0 }
        })
        + badge_galley
            .as_ref()
            .map_or(0.0, |g| g.size().x + 14.0 + ICON_GAP);
    // 2. An icon-only button is square; a labelled one pads its content.
    let auto = if spec.label.is_some() {
        content_width + 2.0 * PADDING_X
    } else {
        spec.height
    };
    let size = Vec2::new(spec.width.unwrap_or(auto), spec.height);
    let sense = if spec.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    tag(ui.ctx(), &response, spec.test_id);
    if let Some(label) = spec.label {
        name(ui.ctx(), &response, label);
    }
    // 3. Paint: background, then icon + label centred as one group.
    if ui.is_rect_visible(rect) {
        let colors = button_colors(
            &d,
            ui.visuals().dark_mode,
            spec.tone,
            response.hovered(),
            response.is_pointer_button_down_on(),
            spec.enabled,
        );
        let radius = CornerRadius::same(RADIUS_CONTROL);
        ui.painter().rect_filled(rect, radius, colors.fill);
        if colors.stroke != Color32::TRANSPARENT {
            ui.painter().rect_stroke(
                rect,
                radius,
                Stroke::new(1.0_f32, colors.stroke),
                egui::StrokeKind::Inside,
            );
        }
        let mut x = content_origin(rect, content_width, spec.align);
        if let Some(icon) = spec.icon {
            let icon_rect = Rect::from_min_size(
                egui::pos2(x, rect.center().y - ICON_SIZE / 2.0),
                Vec2::splat(ICON_SIZE),
            );
            if let Some(image) = icons::image(icon, ICON_SIZE, colors.text) {
                image.paint_at(ui, icon_rect);
            }
            x += ICON_SIZE + if galley.is_some() { ICON_GAP } else { 0.0 };
        }
        if let Some(galley) = galley {
            let pos = egui::pos2(x, rect.center().y - galley.size().y / 2.0 + TEXT_NUDGE_Y);
            let width = galley.size().x;
            ui.painter().galley(pos, galley, colors.text);
            x += width + ICON_GAP;
        }
        if let Some(badge) = badge_galley {
            let pill = Rect::from_min_size(
                egui::pos2(x, rect.center().y - 8.0),
                Vec2::new(badge.size().x + 10.0, 16.0),
            );
            ui.painter()
                .rect_filled(pill, CornerRadius::same(8), Color32::from_white_alpha(56));
            ui.painter().galley(
                egui::pos2(pill.min.x + 5.0, pill.center().y - badge.size().y / 2.0),
                badge,
                colors.text,
            );
        }
    }
    response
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
            color: Color32::from_black_alpha(20),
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
    let d = Design::of(ui.visuals().dark_mode);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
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
    // 2. The borderless edit fills the rest: x = frame + 30, 18 px high, centred.
    let edit_rect = Rect::from_min_size(
        egui::pos2(rect.min.x + 30.0, rect.center().y - 9.0),
        Vec2::new(rect.width() - 38.0, 18.0),
    );
    let edit = egui::TextEdit::singleline(text)
        .frame(false)
        .hint_text(egui::RichText::new(hint).color(d.label_3))
        .margin(egui::Margin::ZERO)
        .vertical_align(egui::Align::Center);
    // Why: `ui.put` would move the parent's cursor to the edit's bottom (22 px), above the frame's own 26 px; a child
    // UI leaves the layout where the frame allocation put it.
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect));
    let response = child.add_sized(edit_rect.size(), edit);
    tag(ui.ctx(), &response, test_id);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn light() -> Design {
        Design::of(false)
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
}
