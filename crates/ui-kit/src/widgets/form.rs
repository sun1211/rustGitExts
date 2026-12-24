//! Form controls of the native skin (`mac.css`): the 24 px text box and select, radio, checkbox and the underline tabs. Numbers come
//! from the Electron reference (dump and picture `019`).

use egui::accesskit::Role;
use egui::{Color32, CornerRadius, FontId, Id, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

use super::a11y::{name, tag, tag_with};
use super::native::{over, paint_icon_at, search_edge_colors, FOCUS_RING_WIDTH, TEXT_NUDGE_Y};
use super::popover_menu::{chord_width, paint_chord};
use crate::fonts::{designed_width, weight_family};
use crate::theme::design::{Design, RADIUS_CONTROL};
use crate::theme::Rgba;

/// A text box's and a select's height (`.ui-textbox`, `.ui-select`).
pub const FIELD_HEIGHT: f32 = 24.0;
/// Inside the 1 px border the text keeps 8 px of padding.
const FIELD_PAD: f32 = 8.0;
/// The select's chevron: a 10 px glyph 8 px inside the right edge of the padding box.
const CHEVRON_SIZE: f32 = 10.0;
const CHEVRON_RIGHT: f32 = 8.0;
/// A select's right padding (`.ui-select { padding-right: 26px }`): its text stops there.
const SELECT_PAD_RIGHT: f32 = 26.0;
/// A disabled field is the whole element at half opacity.
const DISABLED_OPACITY: f32 = 0.5;
/// The radio and checkbox box, and its gap to the label.
pub const CHOICE_SIZE: f32 = 15.0;
pub const CHOICE_GAP: f32 = 7.0;
/// The border of a radio or checkbox box.
const CHOICE_BORDER: f32 = 1.0;
/// A tab: 32 px high, 14 px padding each side, an empty 14 px icon slot with a 6 px gap before the label, 2 px between tabs.
pub const TAB_HEIGHT: f32 = 32.0;
const TAB_PAD: f32 = 14.0;
const TAB_ICON_SLOT: f32 = 14.0 + 6.0;
/// The icon in that slot (`.ui-tabs-underline .ui-tab .ui-icon { width: 14px; height: 14px }`).
const TAB_ICON_SIZE: f32 = 14.0;
const TAB_GAP: f32 = 2.0;
const TAB_FONT: f32 = 12.5;
/// The strip's padding on the left (`.ui-tabs-underline > .ui-tabs-strip`).
const TAB_STRIP_PAD: f32 = 8.0;
/// How far above "centred in the tab with the standard nudge" a tab label's ink sits in picture 019 (measured: tab 1 ink rows 343..351
/// against 345..353 when centred; tab 2 the same 2 px). One pixel of it is the 2 px underline taking room from the content box.
const TAB_TEXT_LIFT: f32 = 2.0;
/// The text size of fields and choices.
const FIELD_FONT: f32 = 13.0;

/// A tab's width around its label: padding, icon slot and padding.
pub fn tab_width(label_width: f32) -> f32 {
    TAB_PAD + TAB_ICON_SLOT + label_width + TAB_PAD
}

/// `color` at `alpha` opacity over `behind` (CSS `opacity` on an element lying on `behind`).
pub fn fade_onto(color: Color32, behind: Color32, alpha: f32) -> Color32 {
    let mix = |c: u8, b: u8| (f32::from(c) * alpha + f32::from(b) * (1.0 - alpha)).round() as u8;
    Color32::from_rgb(
        mix(color.r(), behind.r()),
        mix(color.g(), behind.g()),
        mix(color.b(), behind.b()),
    )
}

/// The colour of something drawn in a field: faded over the window when the field is disabled.
fn ink(d: &Design, color: Color32, enabled: bool) -> Color32 {
    if enabled {
        return color;
    }
    fade_onto(color, d.window, DISABLED_OPACITY)
}

/// The frame of a text box or select: the fill, the 1 px border, the inset shadow under the top edge. The focus look (accent
/// border, 3 px ring) is [`paint_focus`], drawn after the content.
fn paint_field(ui: &Ui, rect: Rect, d: &Design, enabled: bool) {
    let radius = CornerRadius::same(RADIUS_CONTROL);
    let fill = ink(d, d.content, enabled);
    ui.painter().rect_filled(rect, radius, fill);
    // `box-shadow: inset 0 1px 1px rgba(0,0,0,.03)`: the row under the top border is 3 % darker.
    let inset = over(
        fill,
        Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0.03,
        },
    );
    ui.painter().rect_filled(
        Rect::from_min_size(
            Pos2::new(
                rect.min.x + 1.0 + f32::from(RADIUS_CONTROL) / 2.0,
                rect.min.y + 1.0,
            ),
            Vec2::new(rect.width() - 2.0 - f32::from(RADIUS_CONTROL), 1.0),
        ),
        CornerRadius::ZERO,
        inset,
    );
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, ink(d, d.separator_strong, enabled)),
        egui::StrokeKind::Inside,
    );
}

/// With the keyboard in it a field has the accent border and a 3 px ring outside (`.ui-textbox:focus`).
fn paint_focus(ui: &Ui, rect: Rect, d: &Design) {
    paint_edge(ui, rect, d.accent, d.focus);
}

/// A border of `border` inside the box and a 3 px ring of `ring` outside it: the keyboard's look, or the invalid one.
fn paint_edge(ui: &Ui, rect: Rect, border: Color32, ring: Color32) {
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

/// A single-line text box in `rect` (24 px high). Returns the edit's response; `test_id` sits on it.
pub fn text_box(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    enabled: bool,
    test_id: Option<&str>,
) -> Response {
    text_box_hinted(ui, rect, text, enabled, test_id, "")
}

/// [`text_box`] that shows `hint` (the placeholder, in `--label-3`) while it is empty.
pub fn text_box_hinted(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    enabled: bool,
    test_id: Option<&str>,
    hint: &str,
) -> Response {
    let mode = if enabled {
        EditMode::Editable
    } else {
        EditMode::Disabled
    };
    edit_box_in(ui, rect, text, mode, test_id, hint, None, false)
}

/// A text box that shows `text` and cannot be edited (`<TextBox readOnly>`): drawn as an enabled field, and the text can be selected
/// and copied, but a key changes nothing.
pub fn text_box_readonly(ui: &mut Ui, rect: Rect, text: &str, test_id: Option<&str>) -> Response {
    let mut shown = text.to_owned();
    edit_box_in(ui, rect, &mut shown, EditMode::ReadOnly, test_id, "", None, false)
}

/// The id under which the last pass in which a key box had the keyboard is remembered.
fn key_box_pass_id() -> Id {
    Id::new("key-box-last-pass")
}

/// Whether a key box had the keyboard in the pass before this one (or has it in this one): while it records, a press is a chord for it and
/// nothing else, so the window's shortcuts leave the keys alone.
pub fn key_box_has_keyboard(ctx: &egui::Context) -> bool {
    let now = ctx.cumulative_pass_nr();
    ctx.data(|data| data.get_temp::<u64>(key_box_pass_id()))
        .is_some_and(|last| last.saturating_add(1) >= now)
}

/// The box that records a key chord (`.hotkey-recorder`): a field that shows `text` centred and takes the keyboard when pressed, with every key
/// left in this frame's input for the caller to read; the arrows, Tab and Escape stay with it instead of moving the focus. `flagged` is
/// `.hotkey-conflict` (the danger text on the danger tint); `enabled` false is the field switched off.
pub fn key_box(
    ui: &mut Ui,
    rect: Rect,
    text: &str,
    enabled: bool,
    flagged: bool,
    test_id: Option<&str>,
) -> Response {
    let d = Design::of(ui.visuals().dark_mode);
    paint_field(ui, rect, &d, enabled);
    // 1. A flagged box lies on the danger tint: the tint replaces the field's fill, inside the 1 px border.
    if flagged {
        let inner = rect.shrink(1.0);
        let radius = CornerRadius::same(RADIUS_CONTROL.saturating_sub(1));
        ui.painter().rect_filled(inner, radius, d.window);
        ui.painter().rect_filled(inner, radius, d.danger_tint);
    }
    // 2. Only an enabled box takes a press and the keyboard.
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, ui.id().with(("key-box", test_id)), sense);
    if enabled && response.clicked() {
        ui.memory_mut(|memory| memory.request_focus(response.id));
    }
    crate::widgets::a11y::draws_own_ring(ui.ctx(), &response);
    // 3. While it has the keyboard, the keys that would move the focus or close the dialog are its own, and so is every shortcut of the
    //    window (the pass is noted for [`key_box_has_keyboard`]).
    if response.has_focus() {
        let pass = ui.ctx().cumulative_pass_nr();
        ui.ctx()
            .data_mut(|data| data.insert_temp(key_box_pass_id(), pass));
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                },
            );
        });
    }
    // 4. The chord, centred (its modifier keys are icons: Inter has no ⌥); the danger colour when flagged, faded when the box is off.
    let colour = if flagged {
        d.danger
    } else {
        ink(&d, d.label, enabled)
    };
    let width = chord_width(ui, text, FIELD_FONT);
    paint_chord(
        ui,
        rect.center().x - width / 2.0,
        rect.center().y,
        text,
        FIELD_FONT,
        colour,
        TEXT_NUDGE_Y,
    );
    // 5. The keyboard's look: the accent border and ring (a flagged box keeps its own colour but still shows the ring).
    if response.has_focus() {
        paint_focus(ui, rect, &d);
    }
    tag_with(ui.ctx(), &response, rect, test_id, enabled);
    if test_id.is_some() {
        name(ui.ctx(), &response, text);
    }
    response
}

/// [`text_box_hinted`] that is drawn as a field whose text is refused when `invalid` (`.ui-textbox-invalid`: the danger border and a 3 px
/// ring of the danger tint, with or without the keyboard).
pub fn text_box_invalid(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    test_id: Option<&str>,
    hint: &str,
    invalid: bool,
) -> Response {
    edit_box_in(ui, rect, text, EditMode::Editable, test_id, hint, None, invalid)
}

/// A text box for a secret (a password, a passphrase): the same field, but its node is named `label` and never holds the text, so
/// neither a screen reader nor the control channel can read what was typed; `masked` shows bullets instead of the characters (the
/// original's `TextBox password`).
pub fn secret_box(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    test_id: &str,
    label: &str,
    masked: bool,
) -> Response {
    edit_box_in(
        ui,
        rect,
        text,
        EditMode::Editable,
        Some(test_id),
        "",
        Some((label, masked)),
        false,
    )
}

/// How a text box takes input.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EditMode {
    /// The keyboard edits it.
    Editable,
    /// `disabled`: faded, no keyboard, no selection.
    Disabled,
    /// `readOnly`: looks like an editable field, the text can be selected, nothing changes it.
    ReadOnly,
}

/// The field behind [`text_box_hinted`] and [`secret_box`]; `secret` is the node's name and whether to mask.
#[allow(clippy::too_many_arguments)]
fn edit_box_in(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    mode: EditMode,
    test_id: Option<&str>,
    hint: &str,
    secret: Option<(&str, bool)>,
    invalid: bool,
) -> Response {
    let enabled = mode != EditMode::Disabled;
    let read_only = mode == EditMode::ReadOnly;
    let d = Design::of(ui.visuals().dark_mode);
    paint_field(ui, rect, &d, enabled);
    // 1. The borderless edit covers the whole box, so a press anywhere in it focuses it and the test id's rectangle is the field's;
    //    its margin (the border plus the padding) keeps the text inside the padding box.
    // A read-only field edits a copy held as an immutable `&str`, which egui's edit never changes but still lets the user select from.
    let copy;
    let mut frozen: &str;
    let buffer: &mut dyn egui::TextBuffer = if read_only {
        copy = text.clone();
        frozen = copy.as_str();
        &mut frozen
    } else {
        text
    };
    let edit = egui::TextEdit::singleline(buffer)
        .frame(false)
        .interactive(enabled)
        .font(FontId::new(FIELD_FONT, weight_family(400)))
        .text_color(ink(&d, d.label, enabled))
        .hint_text(egui::RichText::new(hint).color(d.label_3))
        .password(secret.is_some_and(|(_, masked)| masked))
        .margin(egui::Margin::symmetric((1.0 + FIELD_PAD) as i8, 3))
        .vertical_align(egui::Align::Center);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let response = child.add_sized(rect.size(), edit);
    crate::widgets::a11y::field_drawn(ui.ctx(), &response);
    // egui's response leaves the margin out; the test id names the whole field. The field's text is its node's label, as a select's;
    // a secret's node carries its fixed name instead, so the typed text is in no node.
    // A box that is switched off says so in its node.
    tag_with(ui.ctx(), &response, rect, test_id, enabled && response.enabled());
    if test_id.is_some() {
        name(
            ui.ctx(),
            &response,
            secret.map_or(text.as_str(), |(label, _)| label),
        );
    }
    // 2. A refused text is red whether or not the keyboard is in it; otherwise the keyboard gives the accent border and ring.
    if let Some((border, ring)) = search_edge_colors(&d, invalid, response.has_focus()) {
        paint_edge(ui, rect, border, ring);
    }
    response
}

/// A multi-line text box in `rect` (`.ui-textarea`: the text box's frame with 5 px above and 8 px at the sides inside the border). It
/// fills the box (a press anywhere in it focuses it) and scrolls when the text is longer. `test_id` sits on it.
pub fn text_area(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    enabled: bool,
    test_id: Option<&str>,
) -> Response {
    text_area_in(
        ui,
        rect,
        text,
        enabled,
        test_id,
        FontId::new(FIELD_FONT, weight_family(400)),
    )
}

/// [`text_area`] in the monospace face (`<TextArea monospace>`: `.ui-textarea.ui-mono`), for text whose columns matter, such as a
/// file with its conflict markers.
pub fn text_area_mono(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    enabled: bool,
    test_id: Option<&str>,
) -> Response {
    text_area_in(ui, rect, text, enabled, test_id, FontId::monospace(FIELD_FONT))
}

/// The height of a line of a multi-line box, in font sizes.
const AREA_LINE_HEIGHT: f32 = 1.4;

/// The multi-line box in `font`.
fn text_area_in(
    ui: &mut Ui,
    rect: Rect,
    text: &mut String,
    enabled: bool,
    test_id: Option<&str>,
    font: FontId,
) -> Response {
    let d = Design::of(ui.visuals().dark_mode);
    paint_field(ui, rect, &d, enabled);
    // 1. The edit sits inside the border and is at least as big as the room, so the empty part of the box is part of it.
    let inner = rect.shrink(1.0);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    let color = ink(&d, d.label, enabled);
    let mut layout = |ui: &Ui, text: &str, width: f32| {
        // `.ui-textarea { line-height: 1.4 }`.
        let format = egui::TextFormat {
            line_height: Some(font.size * AREA_LINE_HEIGHT),
            ..egui::TextFormat::simple(font.clone(), color)
        };
        let mut job = egui::text::LayoutJob::single_section(text.to_owned(), format);
        job.wrap.max_width = width;
        ui.fonts(|f| f.layout_job(job))
    };
    let edit = egui::TextEdit::multiline(text)
        .frame(false)
        .interactive(enabled)
        .layouter(&mut layout)
        .margin(egui::Margin::symmetric(FIELD_PAD as i8, 5))
        .desired_width(inner.width())
        .min_size(inner.size());
    let response = egui::ScrollArea::vertical()
        .id_salt(("text-area", test_id))
        .auto_shrink([false, false])
        .show(&mut child, |ui| ui.add(edit))
        .inner;
    crate::widgets::a11y::area_drawn(ui.ctx(), &response);
    // 2. The test id names the whole field (a switched-off one says so); the keyboard in it gives the accent border and ring.
    tag_with(ui.ctx(), &response, rect, test_id, enabled && response.enabled());
    if test_id.is_some() {
        name(ui.ctx(), &response, text);
    }
    if response.has_focus() {
        paint_focus(ui, rect, &d);
    }
    response
}

/// A select in `rect` (24 px high) showing `value`; the caller opens its list on a click. `test_id` sits on it.
pub fn select_box(ui: &mut Ui, rect: Rect, value: &str, enabled: bool, test_id: &str) -> Response {
    let d = Design::of(ui.visuals().dark_mode);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, ui.id().with(("select", test_id)), sense);
    // The node says it is off when the select is (a select that is off only senses hover, which `Response::enabled` does not tell).
    tag_with(
        ui.ctx(),
        &response,
        response.rect,
        Some(test_id),
        enabled && response.enabled(),
    );
    name(ui.ctx(), &response, value);
    crate::widgets::a11y::role(ui.ctx(), &response, Role::ComboBox);
    if enabled {
        crate::widgets::a11y::field_drawn(ui.ctx(), &response);
    }
    paint_field(ui, rect, &d, enabled);
    // 1. The value, 13 px in the label colour, from the padding.
    let galley = ui.painter().layout_no_wrap(
        value.to_owned(),
        FontId::new(FIELD_FONT, weight_family(400)),
        ink(&d, d.label, enabled),
    );
    // The text is clipped where the field's right padding begins (`overflow: clip` with `padding-right: 26px`): a long choice is cut, not
    // drawn over the chevron.
    let text_area = Rect::from_min_max(
        rect.min,
        Pos2::new(rect.max.x - 1.0 - SELECT_PAD_RIGHT, rect.max.y),
    );
    ui.painter().with_clip_rect(text_area).galley(
        Pos2::new(
            rect.min.x + 1.0 + FIELD_PAD,
            rect.center().y - galley.size().y / 2.0 + TEXT_NUDGE_Y,
        ),
        galley,
        ink(&d, d.label, enabled),
    );
    // 2. The chevron (`select-chevron.svg`, `select-chevron-dark.svg`).
    let chevron = if ui.visuals().dark_mode {
        Color32::from_rgb(235, 235, 245)
    } else {
        Color32::from_rgb(60, 60, 67)
    };
    paint_icon_at(
        ui,
        "select-chevron",
        Pos2::new(rect.max.x - 1.0 - CHEVRON_RIGHT - CHEVRON_SIZE, rect.center().y),
        CHEVRON_SIZE,
        ink(&d, chevron, enabled),
    );
    // 3. The keyboard is on it: accent border and ring.
    crate::widgets::a11y::draws_own_ring(ui.ctx(), &response);
    if response.has_focus() {
        paint_focus(ui, rect, &d);
    }
    response
}

/// The box of a radio or checkbox at `top_left`, then its label: the response covers both. `radio` draws a circle (checked: an accent
/// ring and a 7 px dot on `--content`), a checkbox a 4 px-radius square (checked: accent fill and a white check).
pub fn choice(
    ui: &mut Ui,
    top_left: Pos2,
    label: &str,
    checked: bool,
    radio: bool,
    test_id: &str,
) -> Response {
    choice_shifted(ui, top_left, label, checked, radio, test_id, 0.0)
}

/// [`choice`] whose label sits `label_dy` points lower than the standard placement. The browser rounds each text to a whole pixel
/// from its own fractional position, so two labels 21 px apart can differ by a pixel from the same design (picture `037`: the first
/// radio's label is one pixel higher than the standard placement puts it, the second's is not).
pub fn choice_shifted(
    ui: &mut Ui,
    top_left: Pos2,
    label: &str,
    checked: bool,
    radio: bool,
    test_id: &str,
    label_dy: f32,
) -> Response {
    choice_impl(
        ui, top_left, label, checked, radio, test_id, label_dy, true, None, None,
    )
}

/// The width of a check box and its label (what [`choice`] covers), for a row that places something after it.
pub fn choice_width(ui: &Ui, label: &str) -> f32 {
    let d = Design::of(ui.visuals().dark_mode);
    let font = FontId::new(FIELD_FONT, weight_family(400));
    CHOICE_SIZE
        + CHOICE_GAP
        + ui.painter()
            .layout_no_wrap(label.to_owned(), font, d.label)
            .size()
            .x
}

/// [`choice`] that can be switched off: a disabled box is drawn at 40 % (`input:disabled { opacity: 0.4 }`; the label keeps its ink) and a
/// press on it does nothing.
pub fn choice_enabled(
    ui: &mut Ui,
    top_left: Pos2,
    label: &str,
    checked: bool,
    test_id: &str,
    enabled: bool,
) -> Response {
    choice_impl(
        ui, top_left, label, checked, false, test_id, 0.0, enabled, None, None,
    )
}

/// A check box or radio with every option: `enabled` (off draws the box at 40 % and ignores a press), `wrap` (the label's width and line
/// pitch, when it may take several lines) and `ink` (the label's colour, when the row inherits one other than the label colour).
#[allow(clippy::too_many_arguments)]
pub fn choice_in(
    ui: &mut Ui,
    top_left: Pos2,
    label: &str,
    checked: bool,
    radio: bool,
    test_id: &str,
    enabled: bool,
    wrap: Option<(f32, f32)>,
    ink: Option<Color32>,
) -> Response {
    choice_impl(
        ui, top_left, label, checked, radio, test_id, 0.0, enabled, wrap, ink,
    )
}

/// A check box whose label wraps at `text_width` on lines `line_height` apart (a long label in a narrow list: `.ui-checkbox` is a flex
/// row with `align-items: center`, so the box is centred against all the lines). The response covers the box and the text.
pub fn choice_wrapped(
    ui: &mut Ui,
    top_left: Pos2,
    label: &str,
    checked: bool,
    test_id: &str,
    text_width: f32,
    line_height: f32,
) -> Response {
    choice_impl(
        ui,
        top_left,
        label,
        checked,
        false,
        test_id,
        0.0,
        true,
        Some((text_width, line_height)),
        None,
    )
}

/// How high [`choice_wrapped`] is for `label`: the lines, or the box when they are lower than it.
pub fn choice_wrapped_height(ui: &Ui, label: &str, text_width: f32, line_height: f32) -> f32 {
    wrapped_row_height(&wrapped_galley(ui, label, text_width, line_height), line_height)
}

/// The lines of `galley` at the CSS line pitch (the galley's own height is rounded up to whole points per line, which would drift a long
/// list off the page's layout), or the box when they are lower than it.
fn wrapped_row_height(galley: &egui::Galley, line_height: f32) -> f32 {
    (galley.rows.len() as f32 * line_height).max(CHOICE_SIZE)
}

/// The label laid out at `width` on lines `line_height` apart (a word longer than the line is broken where it must).
fn wrapped_galley(ui: &Ui, label: &str, width: f32, line_height: f32) -> std::sync::Arc<egui::Galley> {
    let d = Design::of(ui.visuals().dark_mode);
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    job.append(
        label,
        0.0,
        egui::text::TextFormat {
            font_id: FontId::new(FIELD_FONT, weight_family(400)),
            color: d.label,
            line_height: Some(line_height),
            ..egui::text::TextFormat::default()
        },
    );
    ui.painter().layout_job(job)
}

#[allow(clippy::too_many_arguments)]
fn choice_impl(
    ui: &mut Ui,
    top_left: Pos2,
    label: &str,
    checked: bool,
    radio: bool,
    test_id: &str,
    label_dy: f32,
    enabled: bool,
    wrap: Option<(f32, f32)>,
    ink: Option<Color32>,
) -> Response {
    let d = Design::of(ui.visuals().dark_mode);
    // 0. The box's colours at full strength, or at 40 % when the box is off.
    let fade = |colour: Color32| {
        if enabled {
            colour
        } else {
            colour.gamma_multiply(0.4)
        }
    };
    // The label's size is the form's unless the caller's row sets its own (`.confirm-suppress .ui-checkbox { font-size: 12px }`).
    let font = ui
        .style()
        .override_font_id
        .clone()
        .unwrap_or_else(|| FontId::new(FIELD_FONT, weight_family(400)));
    // The ink is laid out with the text: a galley that has a colour of its own ignores the one it is painted with.
    let ink_color = ink.unwrap_or(d.label);
    // A wrapped label makes the row as high as its lines, with the box centred against them; one that does not wrap is the box's height.
    let (galley, row_height) = match wrap {
        Some((width, line)) => {
            let galley = wrapped_galley(ui, label, width, line);
            let height = wrapped_row_height(&galley, line);
            (galley, height)
        }
        None => (
            ui.painter().layout_no_wrap(label.to_owned(), font, ink_color),
            CHOICE_SIZE,
        ),
    };
    let rect = Rect::from_min_size(
        top_left,
        Vec2::new(CHOICE_SIZE + CHOICE_GAP + galley.size().x, row_height),
    );
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, ui.id().with(("choice", test_id)), sense);
    // The node says it is off when the box is, so a test (and a screen reader) can tell.
    tag_with(
        ui.ctx(),
        &response,
        response.rect,
        Some(test_id),
        enabled && response.enabled(),
    );
    name(ui.ctx(), &response, label);
    let kind = if radio { Role::RadioButton } else { Role::CheckBox };
    crate::widgets::a11y::role(ui.ctx(), &response, kind);
    crate::widgets::a11y::toggled(ui.ctx(), &response, checked);
    let boxed = Rect::from_min_size(
        Pos2::new(top_left.x, top_left.y + (row_height - CHOICE_SIZE) / 2.0),
        Vec2::splat(CHOICE_SIZE),
    );
    let centre = boxed.center();
    // 0. The keyboard's ring goes round the box, not the label (`input[type="checkbox"]:focus-visible`).
    crate::widgets::a11y::draws_own_ring(ui.ctx(), &response);
    if response.has_focus() && crate::widgets::a11y::focus_visible(ui.ctx()) {
        let radius = if radio { CHOICE_SIZE / 2.0 } else { 4.0 };
        ui.painter().rect_stroke(
            boxed,
            CornerRadius::same((radius + FOCUS_RING_WIDTH) as u8),
            Stroke::new(FOCUS_RING_WIDTH, d.focus),
            egui::StrokeKind::Outside,
        );
    }
    // 1. The box: the CSS border is 1.4 px, which Chrome draws as one device pixel (picture 019: the ring is 1 px wide), inside the
    //    15 px square.
    let edge = fade(if checked { d.accent } else { d.label_3 });
    let fill = fade(if checked && !radio { d.accent } else { d.content });
    if radio {
        ui.painter().circle_filled(centre, CHOICE_SIZE / 2.0, fill);
        // egui strokes a circle outside its radius (`tessellate_circle`: `PathStroke::outside`), so the ring's inner edge is the radius.
        ui.painter().circle_stroke(
            centre,
            CHOICE_SIZE / 2.0 - CHOICE_BORDER,
            Stroke::new(CHOICE_BORDER, edge),
        );
        if checked {
            ui.painter().circle_filled(centre, 3.5, fade(d.accent));
        }
    } else {
        let corner = CornerRadius::same(4);
        ui.painter().rect_filled(boxed, corner, fill);
        ui.painter().rect_stroke(
            boxed,
            corner,
            Stroke::new(CHOICE_BORDER, edge),
            egui::StrokeKind::Inside,
        );
        if checked {
            // `check-white.svg` at 10 px (`background-size: 10px 10px`): the glyph's stroke is 3.4 of 24, 1.4 px.
            paint_icon_at(
                ui,
                "check-white",
                Pos2::new(centre.x - 5.0, centre.y),
                10.0,
                fade(d.on_accent),
            );
        }
    }
    // 2. The label, in the label colour unless the caller's row inherits another (the Settings source's radios are secondary).
    ui.painter().galley(
        Pos2::new(
            top_left.x + CHOICE_SIZE + CHOICE_GAP,
            centre.y - galley.size().y / 2.0 + TEXT_NUDGE_Y + label_dy,
        ),
        galley,
        ink_color,
    );
    response
}

/// One tab of [`underline_tabs`].
#[derive(Clone, Copy, Debug)]
pub struct TabSpec<'a> {
    pub label: &'a str,
    pub test_id: &'a str,
}

/// The strip of underline tabs in `strip` (its top-left is the first tab's row, its width the rule's): the selected tab has weight 600, the
/// label colour and a 2 px accent underline, the others the secondary colour. Returns the index of a pressed tab.
pub fn underline_tabs(ui: &mut Ui, strip: Rect, tabs: &[TabSpec<'_>], selected: usize) -> Option<usize> {
    underline_tabs_with_icons(ui, strip, tabs, &[], selected)
}

/// [`underline_tabs`] where tab `n` draws the icon `icons[n]` (`<Icon name={tab.icon}/>`, 14 px, in the label's ink) in the slot before its
/// label; a tab with no entry in `icons` keeps the slot empty.
pub fn underline_tabs_with_icons(
    ui: &mut Ui,
    strip: Rect,
    tabs: &[TabSpec<'_>],
    icons: &[&str],
    selected: usize,
) -> Option<usize> {
    let d = Design::of(ui.visuals().dark_mode);
    let mut pressed = None;
    let mut left = strip.min.x + TAB_STRIP_PAD;
    for (index, tab) in tabs.iter().enumerate() {
        let on = index == selected;
        let weight = if on { 600 } else { 400 };
        let galley = ui.painter().layout_no_wrap(
            tab.label.to_owned(),
            FontId::new(TAB_FONT, weight_family(weight)),
            d.label,
        );
        // The tab's width follows the label as the reference's font sets it, not egui's wider step.
        let width = tab_width(designed_width(
            galley.size().x,
            TAB_FONT,
            ui.ctx().pixels_per_point(),
        ));
        let rect = Rect::from_min_size(Pos2::new(left, strip.min.y), Vec2::new(width, TAB_HEIGHT));
        // Only the chosen tab takes the keyboard; the arrows go along the strip.
        let sense = if on { Sense::click() } else { Sense::CLICK };
        let response = ui.interact(rect, ui.id().with(("tab", tab.test_id)), sense);
        tag(ui.ctx(), &response, Some(tab.test_id));
        name(ui.ctx(), &response, tab.label);
        crate::widgets::a11y::role(ui.ctx(), &response, Role::Tab);
        crate::widgets::a11y::chosen(ui.ctx(), &response, on);
        if on {
            let next = crate::widgets::a11y::tab_keys(ui.ctx(), ui.id(), &response, index, tabs.len());
            pressed = next.or(pressed);
        }
        let color = if on || response.hovered() {
            d.label
        } else {
            d.label_2
        };
        ui.painter().galley(
            Pos2::new(
                rect.min.x + TAB_PAD + TAB_ICON_SLOT,
                rect.center().y - galley.size().y / 2.0 + TEXT_NUDGE_Y - TAB_TEXT_LIFT,
            ),
            galley,
            color,
        );
        // The icon fills the slot before the label, centred in the content box (the tab less its 2 px underline).
        if let Some(icon) = icons.get(index) {
            paint_icon_at(
                ui,
                icon,
                Pos2::new(rect.min.x + TAB_PAD, rect.min.y + (TAB_HEIGHT - 2.0) / 2.0),
                TAB_ICON_SIZE,
                color,
            );
        }
        if on {
            ui.painter().rect_filled(
                Rect::from_min_max(Pos2::new(rect.min.x, rect.max.y - 2.0), rect.max),
                CornerRadius::ZERO,
                d.accent,
            );
        }
        if response.clicked() {
            pressed = Some(index);
        }
        left = rect.max.x + TAB_GAP;
    }
    // The strip's own border runs under all of them (the selected tab's underline lies above it).
    ui.painter().hline(
        strip.min.x..=strip.max.x,
        strip.min.y + TAB_HEIGHT + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::design::Design;
    use egui::Color32;

    /// Runs `body` in one frame of a bare egui context and returns what it returned.
    fn in_frame<R>(body: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let ctx = egui::Context::default();
        let mut out = None;
        let mut body = Some(body);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(body) = body.take() {
                    out = Some(body(ui));
                }
            });
        });
        out.unwrap()
    }

    /// One frame of `draw` over a 200 x 24 rectangle in `ctx` with `events` typed, the box asking for the keyboard; returns the box's id.
    fn typed_frame(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        draw: impl Fn(&mut egui::Ui, Rect) -> Response,
    ) -> egui::Id {
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(200.0, FIELD_HEIGHT));
        let mut id = egui::Id::NULL;
        let input = egui::RawInput {
            events,
            ..egui::RawInput::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let response = draw(ui, rect);
                response.request_focus();
                id = response.id;
            });
        });
        id
    }

    /// Spec (the Hotkeys page's recorder takes every key): a key box has the keyboard in the pass after one in which it was focused, and
    /// not before it was pressed nor once the focus has gone.
    #[test]
    fn a_key_box_says_while_it_has_the_keyboard() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(160.0, 24.0));
        let mut seen = Vec::new();
        // Passes: the box is drawn without the keyboard, it asks for it (egui hands it over in the next pass), it keeps it, another widget
        // asks for it (handed over in the next pass again), and a pass of nothing.
        for (focus, other) in [
            (false, false),
            (true, false),
            (false, false),
            (false, true),
            (false, false),
            (false, false),
        ] {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                seen.push(key_box_has_keyboard(ctx));
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = key_box(ui, rect, "⌘J", true, false, Some("box"));
                    if focus {
                        response.request_focus();
                    }
                    if other {
                        ui.memory_mut(|m| m.request_focus(egui::Id::new("another")));
                    }
                });
            });
        }
        // What each pass saw of the pass before it: the box had the keyboard in the third and fourth pass, so the fourth and fifth see it.
        assert_eq!(seen, [false, false, false, true, true, false]);
    }

    /// Where the caret is in the box `id` (a character index), once frames have run.
    fn caret(ctx: &egui::Context, id: egui::Id) -> Option<usize> {
        egui::TextEdit::load_state(ctx, id)
            .and_then(|state| state.cursor.char_range())
            .map(|range| range.primary.index)
    }

    /// `<TextBox readOnly>`: the keyboard can be in it, but typing changes nothing: the caret stays where it was. In an editable box the
    /// same typing moves the caret one character on, so the frames do deliver the text.
    #[test]
    fn a_read_only_box_takes_no_typing_where_an_editable_one_does() {
        let typed = || vec![egui::Event::Text("z".to_owned())];
        // 1. Read-only: a frame to take the keyboard, one to settle, then one with a key typed.
        let ctx = egui::Context::default();
        let read_only = |ui: &mut egui::Ui, rect: Rect| text_box_readonly(ui, rect, "abc", None);
        typed_frame(&ctx, Vec::new(), read_only);
        let id = typed_frame(&ctx, Vec::new(), read_only);
        let before = caret(&ctx, id);
        typed_frame(&ctx, typed(), read_only);
        assert_eq!(
            caret(&ctx, id),
            before,
            "typing moved the caret of a read-only box"
        );
        // 2. Editable, the control: the same frames move the caret.
        let ctx = egui::Context::default();
        let cell = std::cell::RefCell::new(String::from("abc"));
        let editable = |ui: &mut egui::Ui, rect: Rect| text_box(ui, rect, &mut cell.borrow_mut(), true, None);
        typed_frame(&ctx, Vec::new(), editable);
        let id = typed_frame(&ctx, Vec::new(), editable);
        let before = caret(&ctx, id);
        typed_frame(&ctx, typed(), editable);
        assert_ne!(
            caret(&ctx, id),
            before,
            "typing did not move the caret of an editable box: the frames do not deliver text"
        );
        assert_eq!(cell.borrow().as_str(), "abcz");
    }

    /// A label that fits is one line (the box is lower than a line, so the row is the line); a long one wraps at the width given and the
    /// row grows with its lines, a word that is longer than the line being broken where it must so nothing runs past the width.
    #[test]
    fn a_wrapped_label_grows_the_row_and_never_runs_past_its_width() {
        let (short, long, wide) = in_frame(|ui| {
            let short = choice_wrapped_height(ui, "alpha", 400.0, 17.55);
            let words = "word ".repeat(60);
            let long = choice_wrapped_height(ui, &words, 400.0, 17.55);
            let unbroken = "/".to_owned() + &"x".repeat(300);
            let r = choice_wrapped(ui, Pos2::new(0.0, 0.0), &unbroken, false, "wide", 400.0, 17.55);
            (short, long, r.rect)
        });
        assert!((short - 17.55).abs() < 0.01, "one line: {short}");
        assert!(
            long > 2.0 * 17.55,
            "sixty words in 400 px take several lines: {long}"
        );
        assert!(
            wide.width() <= CHOICE_SIZE + CHOICE_GAP + 400.0 + 0.5,
            "an unbroken word is broken at the width: {wide:?}"
        );
    }

    /// The box sits in the middle of the lines (`align-items: center`), and an unwrapped check box is exactly as before: the box at the
    /// top of its 15 px row.
    #[test]
    fn the_box_is_centred_against_the_lines_of_a_wrapped_label() {
        let (wrapped_box_top, plain_rect) = in_frame(|ui| {
            let words = "word ".repeat(60);
            let height = choice_wrapped_height(ui, &words, 400.0, 17.55);
            let plain = choice(ui, Pos2::new(10.0, 20.0), "alpha", false, false, "plain");
            (20.0 + (height - CHOICE_SIZE) / 2.0, plain.rect)
        });
        assert!(
            wrapped_box_top > 20.0 + 15.0,
            "the box is lower than the first line: {wrapped_box_top}"
        );
        assert_eq!(plain_rect.min, Pos2::new(10.0, 20.0));
        assert_eq!(plain_rect.height(), CHOICE_SIZE);
    }

    /// Dump `019`: the tabs are 138, 106 and 186 px wide: padding 14, an empty 14 px icon slot and its 6 px gap, the label, padding 14
    /// (so the width is the label's plus 48). The labels' widths in the reference font are 90, 58 and 138.
    #[test]
    fn a_tab_is_its_label_plus_48() {
        assert_eq!(tab_width(90.0), 138.0);
        assert_eq!(tab_width(58.0), 106.0);
        assert_eq!(tab_width(138.0), 186.0);
    }

    /// `.ui-textbox:disabled { opacity: 0.5 }` over the window colour: picture `019` reads the disabled URL box's fill as (250,251,252)
    /// (white over (246,248,250)) and its border as (227,232,236) ((209,217,224) over it).
    #[test]
    fn a_disabled_field_is_half_transparent_over_the_window() {
        let d = Design::of(false);
        let fill = fade_onto(d.content, d.window, 0.5);
        for (got, want) in [(fill.r(), 250), (fill.g(), 251), (fill.b(), 252)] {
            assert!((i32::from(got) - want).abs() <= 1, "{fill:?} vs (250, 251, 252)");
        }
        let border = fade_onto(d.separator_strong, d.window, 0.5);
        assert!((i32::from(border.g()) - 232).abs() <= 1, "{border:?}");
        assert_eq!(fade_onto(Color32::WHITE, d.window, 1.0), Color32::WHITE);
    }
}
