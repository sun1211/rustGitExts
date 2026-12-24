//! The frame of the big tools (`.ui-dialog-panel` with `DialogButtons`): the kit's panel, a body whose content starts 12 px inside it,
//! and a footer with buttons at both ends. Places come from the pictures `parity/electron-native/mac-light-*.layout.json`.

use egui::{Context, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::form::{text_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{
    button_auto_width, native_button_at, NativeButton, Tone, DIALOG_LABEL_DY, TEXT_NUDGE_Y,
};
use gx_ui_kit::widgets::panel::{show_panel_with_footer, PanelSpec};
use gx_ui_kit::widgets::sheet::BUTTON_HEIGHT;

/// The body's padding on every side while its content fits.
const PAD: f32 = 12.0;
/// The panel's border, title bar with its rule, and footer with its rule and border: what the body does not get of the height.
const FRAME: f32 = 39.0 + 57.0 + 1.0;
/// Between two buttons of the footer.
const GAP: f32 = 8.0;
/// A form row's label ends this far before its box.
const LABEL_GAP: f32 = 10.0;
/// "Browse": its width and the space before it.
const BROWSE: Vec2 = Vec2::new(79.0, BUTTON_HEIGHT);
const BROWSE_GAP: f32 = 6.0;
/// `.ui-form-row { margin: 3px 0 }`.
const ROW_MARGIN: f32 = 3.0;
/// The height a row with a button takes, margins included, and one without.
pub const PATH_ROW: f32 = BUTTON_HEIGHT + 2.0 * ROW_MARGIN;
pub const FORM_ROW: f32 = FIELD_HEIGHT + 2.0 * ROW_MARGIN;

/// A button of the footer.
#[derive(Clone, Copy, Debug)]
pub struct Act<'a> {
    pub label: &'a str,
    pub test_id: &'a str,
    pub tone: Tone,
    pub enabled: bool,
    pub icon: Option<&'a str>,
}

impl<'a> Act<'a> {
    pub fn new(label: &'a str, test_id: &'a str, tone: Tone, enabled: bool) -> Self {
        Self {
            label,
            test_id,
            tone,
            enabled,
            icon: None,
        }
    }

    pub fn icon(self, icon: &'a str) -> Self {
        Self {
            icon: Some(icon),
            ..self
        }
    }
}

/// What the tool is.
#[derive(Clone, Copy, Debug)]
pub struct Tool<'a> {
    pub test_id: &'a str,
    pub title: &'a str,
    pub icon: &'a str,
    pub size: Vec2,
    /// The footer's buttons from its left edge, and from its right edge (the last one is the rightmost).
    pub left: &'a [Act<'a>],
    pub right: &'a [Act<'a>],
}

/// What the person did this frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Did {
    /// Escape, the close control or the Cancel button.
    pub dismissed: bool,
    pub enter: bool,
    pub pressed: Option<String>,
}

impl Did {
    pub fn is(&self, test_id: &str) -> bool {
        self.pressed.as_deref() == Some(test_id)
    }
}

/// The room for the content of a tool of this size.
pub fn content_size(size: Vec2) -> Vec2 {
    Vec2::new(size.x - 2.0 - 2.0 * PAD, size.y - FRAME - 2.0 * PAD)
}

/// Draws the tool; `body` gets the content's rectangle, `lead` the footer's (for checkboxes at its left edge).
pub fn show_tool(
    ctx: &Context,
    tool: &Tool<'_>,
    body: impl FnOnce(&mut Ui, Rect),
    lead: impl FnOnce(&mut Ui, Rect),
) -> Did {
    let spec = PanelSpec {
        test_id: tool.test_id,
        title: tool.title,
        icon: tool.icon,
        width: tool.size.x,
        height: tool.size.y,
        buttons: &[],
        keys: true,
        plain_body: true,
        footer_strip: Some(BUTTON_HEIGHT),
        over_dialog: false,
        covered: false,
    };
    let mut pressed = None;
    let outcome = show_panel_with_footer(
        ctx,
        &spec,
        |ui| {
            let from = ui.max_rect().min + Vec2::splat(PAD);
            body(ui, Rect::from_min_size(from, content_size(tool.size)));
        },
        |ui, strip| {
            lead(ui, strip);
            let mut x = strip.min.x;
            for act in tool.left {
                let width = act_width(ui, act);
                draw_act(ui, Pos2::new(x, strip.min.y), width, act, &mut pressed);
                x += width + GAP;
            }
            let mut end = strip.max.x;
            for act in tool.right.iter().rev() {
                let width = act_width(ui, act);
                draw_act(ui, Pos2::new(end - width, strip.min.y), width, act, &mut pressed);
                end -= width + GAP;
            }
        },
    );
    Did {
        dismissed: outcome.escape || outcome.close || pressed.as_deref() == Some("dialog-cancel"),
        enter: outcome.enter,
        pressed,
    }
}

fn spec_of<'a>(act: &Act<'a>) -> NativeButton<'a> {
    NativeButton {
        label: Some(act.label),
        icon: act.icon,
        tone: act.tone,
        height: BUTTON_HEIGHT,
        // `.ui-button`: 14 px label, `padding: 0 14px` plus the 1 px border.
        font_size: 14.0,
        padding_x: 15.0,
        label_dy: DIALOG_LABEL_DY,
        enabled: act.enabled,
        test_id: Some(act.test_id),
        ..NativeButton::default()
    }
}

/// The width of a button of this kind, for one that stands in the body.
pub fn act_width(ui: &Ui, act: &Act<'_>) -> f32 {
    button_auto_width(ui, &spec_of(act))
}

/// Draws a button at `at`; a press is noted in `pressed`.
pub fn draw_act(ui: &mut Ui, at: Pos2, width: f32, act: &Act<'_>, pressed: &mut Option<String>) {
    let rect = Rect::from_min_size(at, Vec2::new(width, BUTTON_HEIGHT));
    if native_button_at(ui, rect, &spec_of(act)).clicked() {
        *pressed = Some(act.test_id.to_owned());
    }
}

/// A form row's label, ending before the box, which starts a third into the row; returns the box's left edge.
fn row_label(ui: &Ui, at: Pos2, width: f32, middle: f32, label: &str) -> f32 {
    let d = Design::of(ui.visuals().dark_mode);
    let start = at.x + (width / 3.0).round();
    ui.painter().text(
        Pos2::new(start - LABEL_GAP, middle + TEXT_NUDGE_Y),
        egui::Align2::RIGHT_CENTER,
        label,
        FontId::new(13.0, weight_family(400)),
        d.label,
    );
    start
}

/// A row with a label and a text box; it is [`FORM_ROW`] high.
pub fn form_row(ui: &mut Ui, at: Pos2, width: f32, label: &str, text: &mut String, id: &str) {
    let top = at.y + ROW_MARGIN;
    let start = row_label(ui, at, width, top + FIELD_HEIGHT / 2.0, label);
    let field = Rect::from_min_size(
        Pos2::new(start, top),
        Vec2::new(at.x + width - start, FIELD_HEIGHT),
    );
    text_box(ui, field, text, true, Some(id));
}

/// A row with a label, a path box and "Browse"; true when that was pressed. It is [`PATH_ROW`] high.
pub fn path_row(
    ui: &mut Ui,
    at: Pos2,
    width: f32,
    label: &str,
    text: &mut String,
    on: bool,
    id: &str,
) -> bool {
    let top = at.y + ROW_MARGIN;
    let middle = top + BUTTON_HEIGHT / 2.0;
    let start = row_label(ui, at, width, middle, label);
    let browse = Pos2::new(at.x + width - BROWSE.x, top);
    let field = Rect::from_min_max(
        Pos2::new(start, middle - FIELD_HEIGHT / 2.0),
        Pos2::new(browse.x - BROWSE_GAP, middle + FIELD_HEIGHT / 2.0),
    );
    text_box(ui, field, text, on, Some(id));
    let mut pressed = None;
    let act = Act::new("Browse", "patch-browse", Tone::Default, on);
    draw_act(ui, browse, BROWSE.x, &act, &mut pressed);
    pressed.is_some()
}

/// The white box of a list or a log.
pub fn content_box(ui: &Ui, rect: Rect, radius: u8) {
    let d = Design::of(ui.visuals().dark_mode);
    let corner = CornerRadius::same(radius);
    ui.painter().rect_filled(rect, corner, d.content);
    ui.painter().rect_stroke(
        rect,
        corner,
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
}

/// The column heads of a grid: small capitals on the content colour with a rule under them.
pub fn grid_head(ui: &Ui, rect: Rect, columns: &[(f32, &str)]) {
    let d = Design::of(ui.visuals().dark_mode);
    ui.painter().rect_filled(rect, 0.0, d.content);
    ui.painter().hline(
        rect.x_range(),
        rect.max.y - 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    heads(ui, rect, columns, 11.5, d.label_3);
}

/// The column heads of a table (`.push-grid th`): small capitals on a tinted, rounded band.
pub fn table_head(ui: &Ui, rect: Rect, columns: &[(f32, &str)]) {
    let d = Design::of(ui.visuals().dark_mode);
    ui.painter().rect_filled(rect, CornerRadius::same(8), d.label_4);
    heads(ui, rect, columns, 11.0, d.label_2);
}

fn heads(ui: &Ui, rect: Rect, columns: &[(f32, &str)], size: f32, color: egui::Color32) {
    for (x, title) in columns {
        ui.painter().text(
            Pos2::new(rect.min.x + x, rect.center().y + TEXT_NUDGE_Y),
            egui::Align2::LEFT_CENTER,
            title.to_uppercase(),
            FontId::new(size, weight_family(600)),
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `mac-light-history-reflog.layout.json`: the box is 250,127 780x520, its grid starts at x 263 and is 754 wide; the footer's rule is
    /// at y 589, so the content is 178 to 577.
    #[test]
    fn the_content_is_what_the_frame_leaves() {
        assert_eq!(content_size(Vec2::new(780.0, 520.0)), Vec2::new(754.0, 399.0));
    }
}
