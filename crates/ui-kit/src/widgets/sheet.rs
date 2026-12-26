//! The native sheet: a modal box centred over a dimmed window (`.ui-dialog-sheet` in `skins/mac.css`), with a title bar (icon,
//! title, close control), a body and a footer. Numbers come from the Electron reference (dump and picture `017`).

use egui::{Align2, Color32, Context, CornerRadius, FontId, Id, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use super::a11y::{name, tag};
use super::form::{choice_enabled, CHOICE_SIZE};
use super::native::{
    button_auto_width, native_button_at, paint_icon_at, NativeButton, Tone, DIALOG_LABEL_DY,
};
use crate::fonts::weight_family;
use crate::theme::design::{css_color, token_shadow_rgba, Design};

/// The box's border and corner radius.
pub const BORDER: f32 = 1.0;
pub const RADIUS: f32 = 12.0;
/// The title bar's padding (18 above, 2 below) around its 22 px line; the sides keep 20 px.
pub const TITLE_TOP: f32 = 18.0;
pub const TITLE_LINE: f32 = 22.0;
pub const TITLE_BOTTOM: f32 = 2.0;
pub const SIDE: f32 = 20.0;
/// The gap between the title bar's icon and its text, and the icon's size.
pub const TITLE_GAP: f32 = 8.0;
pub const ICON_SIZE: f32 = 18.0;
/// The round close control: 20 px, 7 px from the box's right edge.
pub const CLOSE_SIZE: f32 = 20.0;
pub const CLOSE_RIGHT: f32 = 7.0;
/// The body's padding above and below.
pub const BODY_PAD: f32 = 12.0;
/// The footer: 14 px above, 18 below its 32 px buttons.
pub const FOOTER_TOP: f32 = 14.0;
pub const FOOTER_BOTTOM: f32 = 18.0;
pub const BUTTON_HEIGHT: f32 = 32.0;
const BUTTON_FONT: f32 = 14.0;
const BUTTON_PAD: f32 = 15.0;
/// A leading checkbox's line: 13 px text on the page's 1.35 line height.
const LEADING_LINE: f32 = 17.55;
const CHECK_SIZE: f32 = CHOICE_SIZE;

/// The title bar's height: its padding around the 22 px line.
pub fn title_bar_height() -> f32 {
    TITLE_TOP + TITLE_LINE + TITLE_BOTTOM
}

/// The box's height around a body of `body` points: borders, title bar, body padding, footer.
pub fn sheet_height(body: f32) -> f32 {
    2.0 * BORDER
        + title_bar_height()
        + BODY_PAD
        + body
        + BODY_PAD
        + FOOTER_TOP
        + BUTTON_HEIGHT
        + FOOTER_BOTTOM
}

/// The body's padding in a sheet without a title bar (`.ui-dialog-titleless .ui-dialog-body`).
pub const TITLELESS_TOP: f32 = 20.0;
pub const TITLELESS_BOTTOM: f32 = 6.0;

/// The height of a sheet without a title bar around a body of `body` points.
pub fn titleless_sheet_height(body: f32) -> f32 {
    2.0 * BORDER + TITLELESS_TOP + body + TITLELESS_BOTTOM + FOOTER_TOP + BUTTON_HEIGHT + FOOTER_BOTTOM
}

/// The rectangles of a sheet without a title bar (the confirmation): the body starts 20 px under the border, the footer 6 + 14 px
/// under the body; the icon, title and close rectangles are empty.
pub fn titleless_sheet_rects(window: Rect, width: f32, body_height: f32) -> SheetRects {
    let size = Vec2::new(width, titleless_sheet_height(body_height));
    let sheet = Rect::from_center_size(window.center(), size);
    let left = sheet.min.x + BORDER + SIDE;
    let inner_width = width - 2.0 * (BORDER + SIDE);
    let body = Rect::from_min_size(
        Pos2::new(left, sheet.min.y + BORDER + TITLELESS_TOP),
        Vec2::new(inner_width, body_height),
    );
    let footer = Rect::from_min_size(
        Pos2::new(left, body.max.y + TITLELESS_BOTTOM + FOOTER_TOP),
        Vec2::new(inner_width, BUTTON_HEIGHT),
    );
    // The browser paints each edge on a whole pixel, as for the titled sheet.
    SheetRects {
        sheet: snap(sheet),
        icon: Rect::NOTHING,
        title: Rect::NOTHING,
        close: Rect::NOTHING,
        body: snap(body),
        footer: snap(footer),
    }
}

/// Where everything of a sheet sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetRects {
    pub sheet: Rect,
    pub icon: Rect,
    pub title: Rect,
    pub close: Rect,
    pub body: Rect,
    pub footer: Rect,
}

/// The rectangles of a sheet `width` wide around a body of `body_height`, centred in `window`.
pub fn sheet_rects(window: Rect, width: f32, body_height: f32) -> SheetRects {
    let size = Vec2::new(width, sheet_height(body_height));
    let sheet = Rect::from_center_size(window.center(), size);
    // 1. Content starts inside the border and the side padding.
    let left = sheet.min.x + BORDER + SIDE;
    let inner_width = width - 2.0 * (BORDER + SIDE);
    let top = sheet.min.y + BORDER;
    // 2. The 22 px title line holds the icon (18, centred in the line), the gap and the title.
    let line_top = top + TITLE_TOP;
    let icon = Rect::from_min_size(
        Pos2::new(left, line_top + (TITLE_LINE - ICON_SIZE) / 2.0),
        Vec2::splat(ICON_SIZE),
    );
    let title_left = left + ICON_SIZE + TITLE_GAP;
    let title = Rect::from_min_max(
        Pos2::new(title_left, line_top),
        Pos2::new(left + inner_width, line_top + TITLE_LINE),
    );
    // 3. The close control is centred on the title bar (`top: 50%`), 7 px from the right edge.
    let close = Rect::from_center_size(
        Pos2::new(
            sheet.max.x - BORDER - CLOSE_RIGHT - CLOSE_SIZE / 2.0,
            top + title_bar_height() / 2.0,
        ),
        Vec2::splat(CLOSE_SIZE),
    );
    // 4. The body under the title bar, the footer's button row under the body.
    let body = Rect::from_min_size(
        Pos2::new(left, top + title_bar_height() + BODY_PAD),
        Vec2::new(inner_width, body_height),
    );
    let footer = Rect::from_min_size(
        Pos2::new(left, body.max.y + BODY_PAD + FOOTER_TOP),
        Vec2::new(inner_width, BUTTON_HEIGHT),
    );
    // 5. The browser lays the box out in fractions (a 295.5 px body makes the box 427.5 px, centred at y 172.75) and paints each edge
    //    on the nearest whole pixel; egui would blur a half-covered row, so every rectangle is snapped the same way.
    SheetRects {
        sheet: snap(sheet),
        icon: snap(icon),
        title: snap(title),
        close: snap(close),
        body: snap(body),
        footer: snap(footer),
    }
}

/// `rect` with each edge on the nearest whole pixel (a half rounds up), as the browser paints a box.
fn snap(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min.round(), rect.max.round())
}

/// What tints the title icon: the dialog is about something running, done, or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    Accent,
    Success,
    /// `.ui-dialog-icon-warning`: the title icon of a warning (the Alert).
    Warning,
    /// `.ui-dialog-icon-branch`: the branch green of a branch dialog's title icon.
    Branch,
    /// `.ui-dialog-icon-tag`: the tag colour of a tag dialog's title icon.
    Tag,
    Danger,
}

/// A button of the footer, drawn right to left in the order given (the last one is the rightmost, the default).
#[derive(Clone, Copy, Debug)]
pub struct FooterButton<'a> {
    pub label: &'a str,
    pub test_id: &'a str,
    pub primary: bool,
    /// A disabled button keeps its shape, takes no press (`Create` while there is nothing to create).
    pub enabled: bool,
}

/// The text button at the footer's left edge (`Hide details ▴`): its test id, label and whether it points up.
#[derive(Clone, Copy, Debug)]
pub struct Leading<'a> {
    pub test_id: &'a str,
    pub label: &'a str,
    pub open: bool,
    /// A checkbox (its state) in place of the text button: `DialogButtons leading={<CheckBox …/>}`.
    pub check: Option<bool>,
}

/// What a sheet is.
#[derive(Clone, Copy, Debug)]
pub struct SheetSpec<'a> {
    /// The id of the box's node (`process-dialog`).
    pub test_id: &'a str,
    pub title: &'a str,
    pub icon: &'a str,
    pub tint: Tint,
    pub width: f32,
    pub leading: Option<Leading<'a>>,
    pub buttons: &'a [FooterButton<'a>],
    /// Added to the footer labels' standard shift ([`DIALOG_LABEL_DY`]). The browser rounds a label from the footer's fractional
    /// position: a box whose layout is not on a whole pixel (picture `037`: buttons at y 549.25) has its labels one pixel lower.
    pub footer_label_dy: f32,
    /// A sheet without a title bar (the confirmation): the body starts 20 px under the border and no icon, title or close control is
    /// drawn (`.ui-dialog-titleless`).
    pub titleless: bool,
    /// The default (rightmost) button is the destructive action: drawn in the danger colour instead of the accent.
    pub danger_ok: bool,
    /// The sheet is a question over a dialog, not over the page: its scrim and box sit one layer above the dialogs'.
    pub above_dialogs: bool,
}

/// What the user did this frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetOutcome {
    /// The close control was pressed.
    pub close: bool,
    /// Escape was pressed.
    pub escape: bool,
    /// Enter was pressed.
    pub enter: bool,
    /// The test id of the footer button that was pressed.
    pub pressed: Option<String>,
    /// The leading text button was pressed.
    pub leading: bool,
}

/// The shadow's blur in egui points. CSS blurs `0 16px 44px` with a gaussian (sigma 22, a long tail); egui ramps linearly across
/// `blur`, so 44 gave 5 levels too dark under the box and 5 too light 30 px away. Fitted on picture `017` (40 probes around the
/// box): 60 mean error 1.0, 66 mean 0.78, 80 mean 1.32.
const SHADOW_BLUR: u8 = 66;

/// The shadow colour of the box (`--shadow-3`).
fn shadow_color(dark: bool) -> Color32 {
    token_shadow_rgba(dark, "shadow-3").map_or(Color32::TRANSPARENT, |c| css_color(c.r, c.g, c.b, c.a))
}

/// The id under which a sheet remembers that its body has a multi-line edit with the keyboard.
fn keep_enter_id(id: &str) -> Id {
    Id::new(("sheet-keep-enter", id))
}

/// Whether [`keep_enter`] said Enter is a multi-line edit's.
pub(crate) fn enter_kept(ctx: &Context, test_id: &str) -> bool {
    ctx.data(|data| data.get_temp::<bool>(keep_enter_id(test_id))) == Some(true)
}

/// The body of the sheet `test_id` says, once per frame, whether a multi-line edit has the keyboard: the sheet then leaves Enter to
/// it from the next frame on instead of reading it as OK.
pub fn keep_enter(ctx: &Context, test_id: &str, keep: bool) {
    ctx.data_mut(|data| data.insert_temp(keep_enter_id(test_id), keep));
}

/// The id under which a dialog remembers that another dialog covers it.
fn keys_held_id(id: &str) -> Id {
    Id::new(("dialog-keys-held", id))
}

/// Said once per frame for the dialog `test_id`: another dialog was opened over it (the Remotes dialog over Pull or Push), so Escape and
/// Enter are that dialog's and this one leaves them alone from the next frame on.
pub fn hold_keys(ctx: &Context, test_id: &str, held: bool) {
    ctx.data_mut(|data| data.insert_temp(keys_held_id(test_id), held));
}

/// Whether [`hold_keys`] said the dialog `test_id` is covered.
pub(crate) fn keys_held(ctx: &Context, test_id: &str) -> bool {
    ctx.data(|data| data.get_temp::<bool>(keys_held_id(test_id))) == Some(true)
}

/// The id under which a sheet remembers its body's height for the next frame.
fn body_height_id(id: &str) -> Id {
    Id::new(("sheet-body-height", id))
}

/// Draws the sheet over a scrim and reports what was done. `body` draws into the body rectangle (a child `Ui` whose width is
/// the body's); the height it uses is remembered and sizes the box from the next frame on (the first frame draws nothing).
pub fn show_sheet(ctx: &Context, spec: &SheetSpec<'_>, body: impl FnOnce(&mut Ui)) -> SheetOutcome {
    let mut outcome = SheetOutcome::default();
    let window = ctx.screen_rect();
    // The box is centred on what the menu strip leaves of the window (all of it where the menus are the system's).
    let area_below = ctx.available_rect();
    let dark = ctx.style().visuals.dark_mode;
    let d = Design::of(dark);
    // 1. Keys: Escape and Enter belong to the sheet while it is open; Enter stays with a multi-line edit that has the keyboard (a
    //    form's Enter in a `<textarea>` is a line break, not a submit).
    let held = keys_held(ctx, spec.test_id);
    if !held {
        outcome.escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    }
    let keeps_enter = enter_kept(ctx, spec.test_id);
    // Enter on a button presses that button (Cancel cancels), as in any form.
    if !keeps_enter && !held && !crate::widgets::a11y::button_has_keyboard(ctx) {
        outcome.enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
    }
    // 2. The body's height is only known after it was drawn once.
    let Some(body_height) = ctx.data(|data| data.get_temp::<f32>(body_height_id(spec.test_id))) else {
        ctx.data_mut(|data| data.insert_temp(body_height_id(spec.test_id), 0.0_f32));
        ctx.request_repaint();
        return outcome;
    };
    let at = if spec.titleless {
        titleless_sheet_rects(area_below, spec.width, body_height)
    } else {
        sheet_rects(area_below, spec.width, body_height)
    };
    // 3. The scrim covers the window and takes the presses meant for the page below.
    // A sheet over the page: the scrim on `Foreground`, the box on `Tooltip`. A question over a dialog (which is itself on `Tooltip`)
    // goes one layer up each, so its scrim dims and blocks that dialog and its box stays above its own scrim: two areas on one layer
    // would swap places when the scrim is pressed (egui raises the pressed area) and bury the box.
    let (scrim_order, box_order) = if spec.above_dialogs {
        (Order::Tooltip, Order::Debug)
    } else {
        (Order::Foreground, Order::Tooltip)
    };
    show_scrim(
        ctx,
        Id::new(("sheet-scrim", spec.test_id)),
        window,
        d.overlay,
        scrim_order,
    );
    // A question or a sheet over dialogs shares its layer with them: it takes the top of it every frame, so a dialog that was raised
    // after the question's scrim was first drawn (the Remotes dialog keeps itself on top) cannot end up above it.
    if spec.above_dialogs {
        ctx.move_to_top(egui::LayerId::new(
            scrim_order,
            Id::new(("sheet-scrim", spec.test_id)),
        ));
    }
    // 4. The box above the scrim.
    let area = egui::Area::new(Id::new(("sheet-box", spec.test_id)))
        .order(box_order)
        .fixed_pos(at.sheet.min)
        .show(ctx, |ui| {
            paint_box(ui, &d, at.sheet);
            let node = ui.interact(at.sheet, ui.id().with("box"), Sense::hover());
            tag(ui.ctx(), &node, Some(spec.test_id));
            crate::widgets::a11y::role(ui.ctx(), &node, egui::accesskit::Role::Dialog);
            // The box is named by its title, as a dialog is for a screen reader (a titleless sheet has none).
            if !spec.titleless {
                name(ui.ctx(), &node, spec.title);
            }
            // Without a title bar there is nothing to draw above the body.
            if !spec.titleless {
                paint_title_bar(ui, &d, &at, spec, &mut outcome);
            }
            // 5. The body: a child at its rectangle; how tall it came out sizes the next frame.
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(("sheet-body", spec.test_id))
                    .max_rect(Rect::from_min_size(
                        at.body.min,
                        Vec2::new(at.body.width(), 4000.0),
                    )),
            );
            child.spacing_mut().item_spacing = Vec2::ZERO;
            body(&mut child);
            let used = child.min_rect().height();
            ctx.data_mut(|data| data.insert_temp(body_height_id(spec.test_id), used));
            if (used - body_height).abs() > 0.5 {
                ctx.request_repaint();
            }
            paint_footer(ui, &d, &at, spec, &mut outcome);
        });
    crate::widgets::a11y::silent(ctx, &area.response);
    outcome
}

/// The id under which the last pass that drew a dialog's scrim is remembered.
fn dialog_pass_id() -> Id {
    Id::new("dialog-last-pass")
}

/// Whether a dialog was on screen in the pass before this one (or is in this one): every dialog, sheet or panel, lies on a scrim, and the
/// scrim notes the pass it was drawn in. The window's key dispatcher reads it first thing in a pass, before the dialogs are drawn, so it
/// sees the pass before; a dialog that was closed in that pass is already gone.
pub fn dialog_is_open(ctx: &Context) -> bool {
    let now = ctx.cumulative_pass_nr();
    ctx.data(|data| data.get_temp::<u64>(dialog_pass_id()))
        .is_some_and(|last| last.saturating_add(1) >= now)
}

/// ⌘. is the Mac's Cancel key: while a dialog is open it is read as Escape (`dialog.tsx` `isCancelKey`). Call it first in a pass.
pub fn read_cancel_chord(ctx: &Context) {
    if !dialog_is_open(ctx) {
        return;
    }
    ctx.input_mut(|i| {
        if i.consume_key(egui::Modifiers::COMMAND, egui::Key::Period) {
            i.events.push(egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
    });
}

/// The dimmed layer over the whole window. Its layer is the top one under the pointer, so presses stop there and nothing below
/// reacts (checked: without this area a press on the toolbar reaches it; `interactable(false)` does not change that).
pub(crate) fn show_scrim(ctx: &Context, id: Id, window: Rect, overlay: Color32, order: Order) {
    // The scrim is the one thing every dialog draws, so it is where "a dialog is open" is noted (see `dialog_is_open`).
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| data.insert_temp(dialog_pass_id(), pass));
    let area = egui::Area::new(id)
        .order(order)
        .fixed_pos(window.min)
        .show(ctx, |ui| {
            ui.set_min_size(window.size());
            ui.painter().rect_filled(window, 0.0, overlay);
        });
    crate::widgets::a11y::silent(ctx, &area.response);
    crate::widgets::a11y::dialog_drawn(ctx, id);
    // While a dialog is open only it and what lies above it take the keyboard: Tab goes round inside (a modal `<dialog>`).
    ctx.memory_mut(|m| m.set_modal_layer(egui::LayerId::new(order, id)));
}

/// The shadow, the fill and the 1 px border of the box.
pub(crate) fn paint_box(ui: &Ui, d: &Design, rect: Rect) {
    let radius = CornerRadius::same(RADIUS as u8);
    // 1. `box-shadow: var(--shadow-3)` = `0 16px 44px`.
    ui.painter().add(
        egui::Shadow {
            offset: [0, 16],
            blur: SHADOW_BLUR,
            spread: 0,
            color: shadow_color(ui.visuals().dark_mode),
        }
        .as_shape(rect, radius),
    );
    // 2. The window colour inside, the separator border over its edge.
    ui.painter().rect_filled(rect, radius, d.window);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER, d.separator),
        egui::StrokeKind::Inside,
    );
}

/// `.ui-dialog-sheet:not(:has([data-testid="dialog-cancel"])) .ui-dialog-close`: a sheet whose footer has a Cancel button hides its
/// close control (Cancel, Escape dismiss it); one without (the process sheet's lone Close) shows it.
pub fn has_close_control(buttons: &[FooterButton<'_>]) -> bool {
    !buttons.iter().any(|b| b.test_id == "dialog-cancel")
}

/// The title bar: tinted icon, the title (16 px semibold), the round close control.
fn paint_title_bar(
    ui: &mut Ui,
    d: &Design,
    at: &SheetRects,
    spec: &SheetSpec<'_>,
    outcome: &mut SheetOutcome,
) {
    let tint = match spec.tint {
        Tint::Accent => d.accent,
        Tint::Success => d.success,
        Tint::Warning => d.warning,
        Tint::Branch => d.branch_local,
        Tint::Tag => d.tag,
        Tint::Danger => d.danger,
    };
    paint_icon_at(
        ui,
        spec.icon,
        Pos2::new(at.icon.min.x, at.icon.center().y),
        ICON_SIZE,
        tint,
    );
    // 1. 16 px / 22 px line, weight 600, letter spacing -0.1; `white-space: nowrap; overflow: hidden; text-overflow: ellipsis` cuts a
    //    title that is longer than the room between the icon and the bar's right edge.
    let job_of = |text: &str| {
        let mut job = egui::text::LayoutJob::default();
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: FontId::new(16.0, weight_family(600)),
                color: d.label,
                extra_letter_spacing: -0.1,
                ..egui::TextFormat::default()
            },
        );
        job
    };
    let shown = super::sidebar::ellipsize(spec.title, at.title.width(), |text| {
        ui.painter().layout_job(job_of(text)).size().x
    });
    let galley = ui.painter().layout_job(job_of(&shown));
    // No `TEXT_NUDGE_Y` here or on the toggle below: picture 017 has the sheet's title 0.93 px and its toggle 0.89 px lower than the
    // standard placement puts them (vertical centre of the ink, `ui_s9_04`).
    ui.painter().galley(
        Pos2::new(at.title.min.x, at.title.center().y - galley.size().y / 2.0),
        galley,
        d.label,
    );
    // 2. The close control: a 20 px circle, grey × (11 px), a hover fill; a footer with a Cancel button has no such control.
    if !has_close_control(spec.buttons) {
        return;
    }
    let close = ui.interact(at.close, ui.id().with("close"), Sense::click());
    tag(ui.ctx(), &close, Some("dialog-close"));
    crate::widgets::a11y::takes_enter(ui.ctx(), &close);
    name(ui.ctx(), &close, "Close");
    if close.hovered() {
        ui.painter()
            .circle_filled(at.close.center(), CLOSE_SIZE / 2.0, d.control_hover);
    }
    paint_icon_at(
        ui,
        "dialog-close",
        Pos2::new(at.close.center().x - 5.5, at.close.center().y),
        11.0,
        d.label_3,
    );
    if close.clicked() {
        outcome.close = true;
    }
}

/// The footer: the leading text button on the left, the buttons from the right edge inwards.
fn paint_footer(ui: &mut Ui, d: &Design, at: &SheetRects, spec: &SheetSpec<'_>, outcome: &mut SheetOutcome) {
    // 1. Buttons, rightmost first, 8 px apart.
    let mut right = at.footer.max.x;
    for button in spec.buttons.iter().rev() {
        let draw = NativeButton {
            label: Some(button.label),
            tone: match (button.primary, spec.danger_ok) {
                (true, true) => Tone::Danger,
                (true, false) => Tone::Primary,
                (false, _) => Tone::Default,
            },
            height: BUTTON_HEIGHT,
            // `.ui-button`: 14 px label, `padding: 0 14px` plus the 1 px border.
            font_size: BUTTON_FONT,
            padding_x: BUTTON_PAD,
            label_dy: DIALOG_LABEL_DY + spec.footer_label_dy,
            enabled: button.enabled,
            test_id: Some(button.test_id),
            ..NativeButton::default()
        };
        let width = button_auto_width(ui, &draw);
        let rect = Rect::from_min_size(
            Pos2::new(right - width, at.footer.min.y),
            Vec2::new(width, BUTTON_HEIGHT),
        );
        if native_button_at(ui, rect, &draw).clicked() {
            outcome.pressed = Some(button.test_id.to_owned());
        }
        right = rect.min.x - 8.0;
    }
    // 2. A leading checkbox: the 13 px label on its 17.55 px line, centred in the 32 px row, the 15 px box centred on the line.
    if let Some(leading) = spec.leading.filter(|l| l.check.is_some()) {
        let top = at.footer.min.y + (BUTTON_HEIGHT - LEADING_LINE) / 2.0 + (LEADING_LINE - CHECK_SIZE) / 2.0;
        let response = choice_enabled(
            ui,
            Pos2::new(at.footer.min.x, top),
            leading.label,
            leading.check == Some(true),
            leading.test_id,
            true,
        );
        if response.clicked() {
            outcome.leading = true;
        }
        return;
    }
    // 2b. The leading text button, 11 px in `--label-2`, vertically centred in the row.
    if let Some(leading) = spec.leading {
        let font = FontId::new(11.0, weight_family(400));
        let galley = ui
            .painter()
            .layout_no_wrap(leading.label.to_owned(), font, d.label_2);
        // The text, 2 px of gap and the 6 px triangle; the row is 15 px high and rounds to a whole pixel (dump `017`: y 430).
        let size = Vec2::new(galley.size().x + TRIANGLE_GAP + TRIANGLE_SIZE.x + 0.3, 15.0);
        let rect = Rect::from_min_size(
            Pos2::new(at.footer.min.x, (at.footer.center().y - size.y / 2.0).round()),
            size,
        );
        let response = ui.interact(rect, ui.id().with("leading"), Sense::click());
        tag(ui.ctx(), &response, Some(leading.test_id));
        crate::widgets::a11y::takes_enter(ui.ctx(), &response);
        name(ui.ctx(), &response, leading.label);
        let ink = if response.hovered() { d.label } else { d.label_2 };
        let text_pos = Pos2::new(rect.min.x, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(text_pos, galley.clone(), ink);
        paint_triangle(
            ui,
            Pos2::new(rect.min.x + galley.size().x + TRIANGLE_GAP, rect.center().y + 0.5),
            leading.open,
            ink,
        );
        if response.clicked() {
            outcome.leading = true;
        }
    }
    let _ = Align2::LEFT_CENTER;
}

/// The small solid triangle after the leading text (`▴` open, `▾` closed): 6 px wide and 5 px high in picture `017` (ink columns
/// 515-520, rows 436-440), 2 px after the text.
const TRIANGLE_SIZE: Vec2 = Vec2::new(6.0, 5.0);
const TRIANGLE_GAP: f32 = 2.0;

fn paint_triangle(ui: &Ui, left_centre: Pos2, up: bool, color: Color32) {
    let half = TRIANGLE_SIZE.y / 2.0;
    let (apex, base) = if up { (-half, half) } else { (half, -half) };
    let points = vec![
        Pos2::new(left_centre.x, left_centre.y + base),
        Pos2::new(left_centre.x + TRIANGLE_SIZE.x, left_centre.y + base),
        Pos2::new(left_centre.x + TRIANGLE_SIZE.x / 2.0, left_centre.y + apex),
    ];
    ui.painter()
        .add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Rect};

    fn window() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 773.0))
    }

    /// The text shapes one frame of a sheet with this title paints (the sheet measures itself on its first pass, so the third is read).
    fn painted_texts(title: &str) -> Vec<(String, f32)> {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let buttons = [FooterButton {
            label: "Close",
            test_id: "dialog-ok",
            primary: true,
            enabled: true,
        }];
        let mut shapes = Vec::new();
        for _ in 0..3 {
            let raw = egui::RawInput {
                screen_rect: Some(window()),
                ..egui::RawInput::default()
            };
            let output = ctx.run(raw, |ctx| {
                let spec = SheetSpec {
                    test_id: "t",
                    title,
                    icon: "clone",
                    tint: Tint::Accent,
                    width: 420.0,
                    leading: None,
                    buttons: &buttons,
                    footer_label_dy: 0.0,
                    titleless: false,
                    danger_ok: false,
                    above_dialogs: false,
                };
                show_sheet(ctx, &spec, |_ui| {});
            });
            shapes = output.shapes;
        }
        shapes
            .into_iter()
            .filter_map(|clipped| match clipped.shape {
                egui::Shape::Text(text) => Some((text.galley.text().to_owned(), text.galley.size().x)),
                _ => None,
            })
            .collect()
    }

    /// Spec (`.ui-dialog-title { white-space: nowrap; overflow: hidden; text-overflow: ellipsis }`): a title longer than the room between
    /// the icon and the title bar's right edge is cut with an ellipsis and never reaches past the box; a short one is painted whole.
    #[test]
    fn a_long_title_is_cut_with_an_ellipsis_inside_the_title_bar() {
        let room = sheet_rects(window(), 420.0, 39.0).title.width();
        let long = format!("Clone {}", "/very/long/folder/".repeat(12));
        let texts = painted_texts(&long);
        let (shown, width) = texts
            .iter()
            .find(|(text, _)| text.starts_with("Clone"))
            .expect("the title is painted");
        assert!(shown.ends_with('…') && shown.len() < long.len(), "{shown:?}");
        assert!(
            *width <= room + 0.5,
            "the title is {width} px wide, the room {room}"
        );
        let short = painted_texts("Fetching…");
        assert!(short.iter().any(|(text, _)| text == "Fetching…"), "{short:?}");
    }

    /// Dump `017`: a 39 px body (status 15 + gap 12 + empty log 12) gives the sheet 171 px: 2 border + 42 title bar + 12 + 39 + 12 +
    /// 14 + 32 + 18.
    #[test]
    fn the_height_is_the_parts_around_the_body() {
        assert_eq!(sheet_height(39.0), 171.0);
        assert_eq!(sheet_height(0.0), 132.0);
    }

    /// `mac.css` `.ui-dialog-sheet.ui-dialog-titleless .ui-dialog-body { padding-top: 20px; padding-bottom: 6px }`: no title bar, so
    /// the box is 2 border + 20 + body + 6 + footer (14 + 32 + 18). A 50 px body gives 142.
    #[test]
    fn a_titleless_sheet_has_no_title_bar_and_its_own_body_padding() {
        assert_eq!(titleless_sheet_height(50.0), 142.0);
        assert_eq!(titleless_sheet_height(0.0), 92.0);
        let at = titleless_sheet_rects(window(), 400.0, 50.0);
        // Centred in the 1280 x 773 window: x 440, and (773 - 142) / 2 = 315.5 rounds up to 316.
        assert_eq!(at.sheet.size(), vec2(400.0, 142.0));
        assert_eq!(at.sheet.min.x, 440.0);
        // The body starts a border and 20 px inside, 20 px from the sides, and is 358 wide (400 - 2 - 2 x 20).
        assert_eq!(at.body.min.x, at.sheet.min.x + 1.0 + 20.0);
        assert_eq!(at.body.min.y, at.sheet.min.y + 1.0 + 20.0);
        assert_eq!(at.body.width(), 358.0);
        assert_eq!(at.body.height(), 50.0);
        // The footer's buttons sit 6 + 14 px under the body and 18 + 1 px above the box's bottom edge.
        assert_eq!(at.footer.min.y, at.body.max.y + 6.0 + 14.0);
        assert_eq!(at.footer.height(), 32.0);
        assert_eq!(at.footer.max.y + 18.0 + 1.0, at.sheet.max.y);
    }

    /// Dump `017`: `process-dialog` 430,301 420×171, centred in the 1280×773 window.
    #[test]
    fn the_sheet_is_centred_in_the_window() {
        let at = sheet_rects(window(), 420.0, 39.0);
        assert_eq!(
            at.sheet,
            Rect::from_min_size(pos2(430.0, 301.0), vec2(420.0, 171.0))
        );
    }

    /// Dump `017`: status 451,356 378 wide; the footer's `dialog-ok` right edge at 829 and its top at 421; the toggle's top 430.
    #[test]
    fn the_body_and_the_footer_sit_where_the_dump_puts_them() {
        let at = sheet_rects(window(), 420.0, 39.0);
        assert_eq!(at.body.min, pos2(451.0, 356.0));
        assert_eq!(at.body.width(), 378.0);
        assert_eq!(at.body.height(), 39.0);
        assert_eq!(at.footer.min.y, 421.0);
        assert_eq!(at.footer.height(), 32.0);
        assert_eq!(at.footer.max.x, 829.0);
        assert_eq!(at.footer.min.x, 451.0);
    }

    /// `.ui-dialog-titlebar` padding 18/20/2: the icon (18) and the title share the 22 px line; the close control (20 px) is 7 px
    /// from the right edge and centred on the title bar.
    #[test]
    fn the_title_bar_holds_the_icon_the_title_and_the_close_control() {
        let at = sheet_rects(window(), 420.0, 39.0);
        assert_eq!(at.icon.min, pos2(451.0, 322.0));
        assert_eq!(at.icon.size(), vec2(18.0, 18.0));
        assert_eq!(at.title.min.x, 451.0 + 18.0 + 8.0);
        assert_eq!(at.title.height(), 22.0);
        assert_eq!(at.close.size(), vec2(20.0, 20.0));
        assert_eq!(at.close.max.x, 850.0 - 1.0 - 7.0);
        assert_eq!(at.close.center().y, 301.0 + 1.0 + 21.0);
    }

    /// Dump `037` (the Create-repository sheet): a 295.5 px body makes the box 427.5 px high, centred at y 172.75. Chrome snaps each edge
    /// to a whole pixel, so the picture has the box on rows 173..600 (border rows 173 and 599), its body from 228 and its buttons from
    /// 549 to 581; unsnapped, every edge would be a half-covered row.
    #[test]
    fn a_fractional_box_is_snapped_to_whole_pixels_like_the_browsers() {
        let at = sheet_rects(window(), 580.0, 295.5);
        assert_eq!(
            at.sheet,
            Rect::from_min_max(pos2(350.0, 173.0), pos2(930.0, 600.0))
        );
        assert_eq!(at.body.min, pos2(371.0, 228.0));
        assert_eq!(at.footer.min.y, 549.0);
        assert_eq!(at.footer.max.y, 581.0);
        // The whole-pixel sheets of `017` are untouched.
        let whole = sheet_rects(window(), 420.0, 39.0);
        assert_eq!(whole.sheet.min, pos2(430.0, 301.0));
    }

    /// `mac.css`: `.ui-dialog-sheet:not(:has([data-testid="dialog-cancel"])) .ui-dialog-close` shows the close control only when the
    /// footer has no Cancel (pictures `017`: Close alone, with the control; `037`: Cancel and Create, without).
    #[test]
    fn the_close_control_shows_only_when_the_footer_has_no_cancel() {
        let close = FooterButton {
            label: "Close",
            test_id: "dialog-ok",
            primary: true,
            enabled: true,
        };
        let cancel = FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        };
        assert!(has_close_control(&[close]));
        assert!(!has_close_control(&[cancel, close]));
        assert!(has_close_control(&[]));
    }

    /// Spec (the window's shortcuts wait behind a dialog): a dialog is open in the pass after one that drew a scrim, in no pass before it
    /// and no more after a pass that drew none.
    #[test]
    fn a_dialog_is_open_in_the_pass_after_its_scrim_was_drawn() {
        let ctx = egui::Context::default();
        let mut seen = Vec::new();
        for draws_scrim in [false, true, true, false, false] {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                // The dispatcher reads first thing in a pass, before the dialogs of that pass are drawn.
                seen.push(dialog_is_open(ctx));
                if draws_scrim {
                    show_scrim(
                        ctx,
                        Id::new("scrim"),
                        window(),
                        egui::Color32::BLACK,
                        Order::Foreground,
                    );
                }
            });
        }
        // Passes: none, draws, draws, none, none: what each pass saw of the one before it.
        assert_eq!(seen, [false, false, true, true, false]);
    }

    /// `--c-overlay` over the picture's pixels: white content reads (183,184,185), the window colour (the toolbar strip) reads
    /// (177,179,181), the Commit button (9,105,218) reads (16,82,160). Straight sRGB blending is within the colour tolerance of 2
    /// levels (the browser's screenshot differs by 1-2 levels in blue).
    #[test]
    fn the_scrim_darkens_what_is_below_it_like_the_picture() {
        let layer = crate::theme::design::token_rgba(false, "overlay").unwrap();
        for (below, want) in [
            (egui::Color32::WHITE, [183_i32, 184, 185]),
            (egui::Color32::from_rgb(246, 248, 250), [177, 179, 181]),
            (egui::Color32::from_rgb(9, 105, 218), [16, 82, 160]),
        ] {
            let got = crate::widgets::native::over(below, layer);
            for (channel, (g, w)) in [got.r(), got.g(), got.b()].into_iter().zip(want).enumerate() {
                assert!(
                    (i32::from(g) - w).abs() <= 2,
                    "channel {channel} over {below:?}: {g} against the picture's {w}"
                );
            }
        }
    }
}
