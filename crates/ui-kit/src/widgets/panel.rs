//! The native panel dialog: a fixed-size modal box centred over a dimmed window (`.ui-dialog-panel` in `skins/mac.css`) with a
//! centred title bar, a scrolling body and a footer with its own rule. Numbers come from the Electron reference (dump and
//! picture `019`).

use egui::{Color32, Context, CornerRadius, FontId, Id, Margin, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use super::a11y::{name, tag};
use super::native::{
    button_auto_width, native_button_at, paint_icon_at, NativeButton, Tone, DIALOG_LABEL_DY, TEXT_NUDGE_Y,
};
use super::sheet::{
    enter_kept, keys_held, paint_box, show_scrim, FooterButton, BORDER, BUTTON_HEIGHT, CLOSE_RIGHT,
    CLOSE_SIZE,
};
use crate::fonts::{designed_width, weight_family};
use crate::theme::design::Design;

/// The title bar's height from the box's top edge to its rule's row (the rule is its last row).
pub const TITLE_BAR: f32 = 38.0;
/// The title: a 15 px icon, 6 px, then the 13 px / 600 text, centred as a group.
const TITLE_ICON: f32 = 15.0;
const TITLE_GAP: f32 = 6.0;
/// The title's text sits one pixel higher than the standard placement: its centre lies on the bar's half pixel (rule at y 190, bar
/// content 153 to 190), and picture 019 has the "P" rows 165 to 174 where the standard placement gives 166 to 175.
const TITLE_TEXT_DY: f32 = -1.0;
const TITLE_FONT: f32 = 13.0;
/// The body's padding: 12 on three sides, 24 on the right (12 and the scrollbar's lane).
pub const BODY_PAD: f32 = 12.0;
pub const BODY_PAD_RIGHT: f32 = 24.0;
/// The footer: its 1 px rule, 12 px, the 32 px buttons, 12 px; the buttons end 16 px from the box's inner right edge.
const FOOTER_PAD: f32 = 12.0;
const FOOTER_SIDE: f32 = 16.0;
/// A footer's height around content `content` px high: the rule, the padding, the content, the padding.
fn footer_height(content: f32) -> f32 {
    1.0 + FOOTER_PAD + content + FOOTER_PAD
}
const BUTTON_FONT: f32 = 14.0;
const BUTTON_PAD: f32 = 15.0;
const BUTTON_GAP: f32 = 8.0;
/// The overlay scrollbar's thumb: 6 px wide, 4 px from the box's right edge, 3 px from both ends of the track.
const THUMB_WIDTH: f32 = 6.0;
const THUMB_RIGHT: f32 = 9.0;
const THUMB_INSET: f32 = 3.0;

/// Where everything of a panel sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelRects {
    pub panel: Rect,
    /// The row of the title bar's rule.
    pub title_rule_y: f32,
    /// Between the title rule and the footer rule.
    pub body: Rect,
    /// The row of the footer's rule.
    pub footer_rule_y: f32,
    /// The buttons' top edge and the right edge of the last one.
    pub buttons_top: f32,
    pub buttons_right: f32,
    /// Where a strip footer's content goes: 16 px from both inner edges, the strip's height high.
    pub footer_content: Rect,
    /// The round close control.
    pub close: Rect,
    /// The content's left and right edge (inside the body's padding).
    pub content_x: (f32, f32),
}

/// The rectangles of a `width` x `height` panel centred in `window`, on whole pixels (a half pixel rounds up, as the reference's).
pub fn panel_rects(window: Rect, width: f32, height: f32) -> PanelRects {
    panel_rects_with(window, width, height, None)
}

/// [`panel_rects`] for a footer that holds a strip `strip` px high instead of the buttons.
pub fn panel_rects_with(window: Rect, width: f32, height: f32, strip: Option<f32>) -> PanelRects {
    // 1. The footer is as high as its content: the buttons' height, or the strip's.
    let content = strip.unwrap_or(BUTTON_HEIGHT);
    let size = Vec2::new(width, height);
    let centred = Rect::from_center_size(window.center(), size);
    let panel = Rect::from_min_size(Pos2::new(centred.min.x.round(), centred.min.y.round()), size);
    let inner = panel.shrink(BORDER);
    let title_rule_y = panel.min.y + TITLE_BAR;
    let footer_rule_y = inner.max.y - footer_height(content);
    let body = Rect::from_min_max(
        Pos2::new(inner.min.x, title_rule_y + 1.0),
        Pos2::new(inner.max.x, footer_rule_y),
    );
    // The close control is centred on the title bar above the rule (`top: 50%`), 7 px from the inner right edge.
    let close = Rect::from_center_size(
        Pos2::new(
            inner.max.x - CLOSE_RIGHT - CLOSE_SIZE / 2.0,
            inner.min.y + (TITLE_BAR - BORDER) / 2.0,
        ),
        Vec2::splat(CLOSE_SIZE),
    );
    PanelRects {
        panel,
        title_rule_y,
        body,
        footer_rule_y,
        buttons_top: footer_rule_y + 1.0 + FOOTER_PAD,
        buttons_right: inner.max.x - FOOTER_SIDE,
        footer_content: Rect::from_min_size(
            Pos2::new(inner.min.x + FOOTER_SIDE, footer_rule_y + 1.0 + FOOTER_PAD),
            Vec2::new(inner.width() - 2.0 * FOOTER_SIDE, content),
        ),
        close,
        content_x: (inner.min.x + BODY_PAD, inner.max.x - BODY_PAD_RIGHT),
    }
}

/// The overlay scrollbar's thumb for a body showing `content_height` of content scrolled by `offset`; `None` when it all fits.
pub fn scroll_thumb(body: Rect, content_height: f32, offset: f32) -> Option<Rect> {
    // 1. Nothing to scroll: no thumb.
    if content_height <= body.height() {
        return None;
    }
    // 2. The track is the body minus 3 px at both ends; the thumb is the visible share of it, and moves with the offset.
    let track = body.height() - 2.0 * THUMB_INSET;
    let length = track * body.height() / content_height;
    let range = content_height - body.height();
    let top = body.min.y + THUMB_INSET + (offset / range).clamp(0.0, 1.0) * (track - length);
    Some(Rect::from_min_size(
        Pos2::new(body.max.x - THUMB_RIGHT, top),
        Vec2::new(THUMB_WIDTH, length),
    ))
}

/// What a panel is.
#[derive(Clone, Copy, Debug)]
pub struct PanelSpec<'a> {
    /// The id of the box's node (`push-dialog`).
    pub test_id: &'a str,
    pub title: &'a str,
    pub icon: &'a str,
    pub width: f32,
    pub height: f32,
    /// Drawn right to left in the order given (the last one is the rightmost, the default).
    pub buttons: &'a [FooterButton<'a>],
    /// Whether Escape and Enter are the panel's: false while something opened from it (a list) owns the keys.
    pub keys: bool,
    /// The body is the caller's to lay out edge to edge (the Settings dialog's two panes): no padding and no scrolling.
    pub plain_body: bool,
    /// The footer holds a strip this many pixels high that the caller draws (the Commit dialog's status line) instead of buttons.
    pub footer_strip: Option<f32>,
    /// The panel opens over another dialog (the Remotes dialog over Pull): its scrim and box sit on the dialogs' layer, above them,
    /// instead of the scrim being under them.
    pub over_dialog: bool,
    /// Something opened from this panel (a question, the process sheet) lies above it: the panel does not take the top this frame.
    pub covered: bool,
}

/// What the user did this frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PanelOutcome {
    pub close: bool,
    pub escape: bool,
    pub enter: bool,
    /// The test id of the footer button that was pressed.
    pub pressed: Option<String>,
}

/// Draws the panel over a scrim and reports what was done. `body` draws the content into a child `Ui` that starts at the content's
/// top-left corner and is 622 px wide in a 660 px panel; the body scrolls when the content is taller than it.
pub fn show_panel(ctx: &Context, spec: &PanelSpec<'_>, body: impl FnOnce(&mut Ui)) -> PanelOutcome {
    show_panel_with_footer(ctx, spec, body, |_, _| {})
}

/// [`show_panel`] whose footer strip (`spec.footer_strip`) is drawn by `footer`, given the strip's rectangle.
pub fn show_panel_with_footer(
    ctx: &Context,
    spec: &PanelSpec<'_>,
    body: impl FnOnce(&mut Ui),
    footer: impl FnOnce(&mut Ui, Rect),
) -> PanelOutcome {
    let mut outcome = PanelOutcome::default();
    let window = ctx.screen_rect();
    // The box is centred on what the menu strip leaves of the window (all of it where the menus are the system's).
    let area_below = ctx.available_rect();
    let d = Design::of(ctx.style().visuals.dark_mode);
    let at = panel_rects_with(area_below, spec.width, spec.height, spec.footer_strip);
    // 1. Keys: Escape and Enter belong to the panel while it is open.
    if spec.keys && !keys_held(ctx, spec.test_id) {
        outcome.escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        // Enter stays with a multi-line edit that has the keyboard, and presses a button that has it.
        if !enter_kept(ctx, spec.test_id) && !crate::widgets::a11y::button_has_keyboard(ctx) {
            outcome.enter = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        }
    }
    // 2. The scrim, then the box above it.
    let scrim_id = Id::new(("panel-scrim", spec.test_id));
    let box_id = Id::new(("panel-box", spec.test_id));
    let scrim_order = if spec.over_dialog {
        Order::Tooltip
    } else {
        Order::Foreground
    };
    show_scrim(ctx, scrim_id, window, d.overlay, scrim_order);
    let area = egui::Area::new(box_id)
        .order(Order::Tooltip)
        .fixed_pos(at.panel.min)
        .show(ctx, |ui| {
            // The box is painted, not laid out, so the area would be as small as what the widgets in it allocate: egui finds the
            // layer under the pointer by the area's size, and a scroll area in the body would never see the wheel.
            ui.expand_to_include_rect(at.panel);
            paint_box(ui, &d, at.panel);
            let node = ui.interact(at.panel, ui.id().with("box"), Sense::hover());
            tag(ui.ctx(), &node, Some(spec.test_id));
            crate::widgets::a11y::speak(ui.ctx(), &node, egui::accesskit::Role::Dialog, spec.title);
            paint_title_bar(ui, &d, &at, spec, &mut outcome);
            paint_body(ui, &d, &at, spec, body);
            paint_footer(ui, &d, &at, spec, &mut outcome, footer);
        });
    crate::widgets::a11y::silent(ctx, &area.response);
    // A panel over dialogs shares their layer: it keeps its scrim and then its box on top of it every frame (a press on a dialog under
    // it, or on its own scrim, would otherwise raise that one above the box) unless something it opened lies above it.
    if spec.over_dialog && !spec.covered {
        ctx.move_to_top(egui::LayerId::new(scrim_order, scrim_id));
        ctx.move_to_top(egui::LayerId::new(Order::Tooltip, box_id));
    }
    outcome
}

/// The title bar's side paddings (`.ui-dialog-titlebar { padding: 0 4px 0 8px }`): they are not equal, so the group centres 2 px right
/// of the panel's own centre.
const TITLE_PAD_LEFT: f32 = 8.0;
const TITLE_PAD_RIGHT: f32 = 4.0;

/// The left edge of the title group (icon, gap, title; `group` wide): centred between the paddings inside the panel's border.
pub fn title_group_left(panel: Rect, group: f32) -> f32 {
    let inner_left = panel.min.x + BORDER + TITLE_PAD_LEFT;
    let inner_right = panel.max.x - BORDER - TITLE_PAD_RIGHT;
    (inner_left + inner_right) / 2.0 - group / 2.0
}

/// The title bar: the icon and the title centred as a group, the rule under it, the round close control.
fn paint_title_bar(
    ui: &mut Ui,
    d: &Design,
    at: &PanelRects,
    spec: &PanelSpec<'_>,
    outcome: &mut PanelOutcome,
) {
    // 1. The group's width: icon, gap, text; its left edge puts the group's middle on the panel's.
    let galley = ui.painter().layout_no_wrap(
        spec.title.to_owned(),
        FontId::new(TITLE_FONT, weight_family(600)),
        d.label,
    );
    // The width is the title as the reference's font sets it, so the group lands where the reference's does (egui's wider glyph
    // step would push it left).
    let title_width = designed_width(galley.size().x, TITLE_FONT, ui.ctx().pixels_per_point());
    // A title without an icon (Sparse working copy) is centred alone.
    let lead = if spec.icon.is_empty() {
        0.0
    } else {
        TITLE_ICON + TITLE_GAP
    };
    let group = lead + title_width;
    let left = title_group_left(at.panel, group);
    let middle = at.close.center().y;
    if !spec.icon.is_empty() {
        paint_icon_at(ui, spec.icon, Pos2::new(left, middle), TITLE_ICON, d.label_2);
    }
    ui.painter().galley(
        Pos2::new(
            left + lead,
            middle - galley.size().y / 2.0 + TEXT_NUDGE_Y + TITLE_TEXT_DY,
        ),
        galley,
        d.label,
    );
    // 2. The rule under the bar.
    ui.painter().hline(
        at.panel.min.x + BORDER..=at.panel.max.x - BORDER,
        at.title_rule_y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    // 3. The close control: a 20 px circle with a grey x, a hover fill.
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

/// The scrolling body and its overlay thumb.
fn paint_body(ui: &mut Ui, d: &Design, at: &PanelRects, spec: &PanelSpec<'_>, body: impl FnOnce(&mut Ui)) {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("panel-body", spec.test_id))
            .max_rect(at.body),
    );
    child.set_clip_rect(at.body.intersect(ui.clip_rect()));
    // 0. A plain body is drawn as it is: the caller owns every pixel between the rules.
    if spec.plain_body {
        child.spacing_mut().item_spacing = Vec2::ZERO;
        body(&mut child);
        return;
    }
    // 1. The scroll area covers the whole body (the wheel works over the gutter too); its bar is drawn below.
    let output = egui::ScrollArea::vertical()
        .id_salt(("panel-scroll", spec.test_id))
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            egui::Frame::NONE
                .inner_margin(Margin {
                    left: BODY_PAD as i8,
                    right: BODY_PAD_RIGHT as i8,
                    top: BODY_PAD as i8,
                    bottom: BODY_PAD as i8,
                })
                .show(ui, body);
        });
    // 2. The thumb, when there is something to scroll.
    if let Some(thumb) = scroll_thumb(at.body, output.content_size.y, output.state.offset.y) {
        ui.painter()
            .rect_filled(thumb, CornerRadius::same((THUMB_WIDTH / 2.0) as u8), d.separator);
    }
}

/// The footer: its rule, the buttons from the right edge inwards, and the resize corner.
fn paint_footer(
    ui: &mut Ui,
    d: &Design,
    at: &PanelRects,
    spec: &PanelSpec<'_>,
    outcome: &mut PanelOutcome,
    footer: impl FnOnce(&mut Ui, Rect),
) {
    ui.painter().hline(
        at.panel.min.x + BORDER..=at.panel.max.x - BORDER,
        at.footer_rule_y + 0.5,
        Stroke::new(1.0_f32, d.separator),
    );
    // A strip footer is the caller's; it has no buttons.
    if spec.footer_strip.is_some() {
        footer(ui, at.footer_content);
    }
    let mut right = at.buttons_right;
    for button in spec.buttons.iter().rev() {
        let draw = NativeButton {
            label: Some(button.label),
            tone: if button.primary {
                Tone::Primary
            } else {
                Tone::Default
            },
            height: BUTTON_HEIGHT,
            // `.ui-button`: 14 px label, `padding: 0 14px` plus the 1 px border.
            font_size: BUTTON_FONT,
            padding_x: BUTTON_PAD,
            label_dy: DIALOG_LABEL_DY,
            enabled: button.enabled,
            test_id: Some(button.test_id),
            ..NativeButton::default()
        };
        let width = button_auto_width(ui, &draw);
        let rect = Rect::from_min_size(
            Pos2::new(right - width, at.buttons_top),
            Vec2::new(width, BUTTON_HEIGHT),
        );
        if native_button_at(ui, rect, &draw).clicked() {
            outcome.pressed = Some(button.test_id.to_owned());
        }
        right = rect.min.x - BUTTON_GAP;
    }
    paint_grip(ui, at.panel);
}

/// The browser's own resize handle is not a design token: pictures `019` and `031` show a long stroke in (98, 99, 100) and a short one in
/// (77, 78, 79), both on pixel centres.
const GRIP_LONG: Color32 = Color32::from_rgb(98, 99, 100);
const GRIP_SHORT: Color32 = Color32::from_rgb(77, 78, 79);

/// The resize corner the browser draws on a `resize: both` box: two short diagonals in the bottom-right corner, one pixel per step with
/// no smoothing: a 7 px one starting 3 px left of the box's right edge and 9 px above its bottom, and a 3 px one starting 4 px below
/// that (picture `019` has (967,613) to (961,619) and (967,617) to (965,619) in a box ending at (970,622); picture `031` the same
/// offsets from (1140,737)). Drawn as single pixels, not as lines: a line of width 1 on a diagonal is smoothed over two pixels.
fn paint_grip(ui: &Ui, panel: Rect) {
    let corner = Pos2::new(panel.max.x - 3.0, panel.max.y - 9.0);
    // One pixel is a coloured quad in a mesh of its own: the shape painters smooth the edges of anything this small and draw a one pixel
    // rectangle or line as nothing at all.
    let pixel = |at: Pos2, color: Color32| {
        let mut mesh = egui::Mesh::default();
        mesh.add_colored_rect(Rect::from_min_size(at, Vec2::splat(1.0)), color);
        ui.painter().add(egui::Shape::mesh(mesh));
    };
    // 1. The long stroke: seven pixels, each one left and one down from the last.
    for step in 0..7 {
        pixel(corner + Vec2::new(-(step as f32), step as f32), GRIP_LONG);
    }
    // 2. The short stroke, 4 px below the start of the long one: three pixels.
    for step in 0..3 {
        pixel(corner + Vec2::new(-(step as f32), 4.0 + step as f32), GRIP_SHORT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Rect};

    fn window() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 773.0))
    }

    /// A scroll area in the body gets the mouse wheel only when egui finds the panel's layer under the pointer, and it finds a layer by the
    /// size of its area: the box is painted, not laid out, so the area must be made as large as the box. Over the body, over the title
    /// bar and over the footer alike the pointer is on the panel's box, not on the scrim under it.
    #[test]
    fn the_layer_under_the_pointer_is_the_panels_box_everywhere_inside_it() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        crate::icons::install(&ctx);
        let buttons = [crate::widgets::sheet::FooterButton {
            label: "Close",
            test_id: "dialog-ok",
            primary: true,
            enabled: true,
        }];
        let spec = PanelSpec {
            test_id: "wheel-probe",
            title: "Probe",
            icon: "diff",
            width: 660.0,
            height: 470.0,
            buttons: &buttons,
            keys: false,
            plain_body: true,
            footer_strip: None,
            over_dialog: false,
            covered: false,
        };
        // Three frames: the fonts arrive with the first, and an area has its size from the frame before.
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(window()),
                ..egui::RawInput::default()
            };
            let _ = ctx.run(input, |ctx| {
                show_panel(ctx, &spec, |_| {});
            });
        }
        let at = panel_rects(window(), 660.0, 470.0);
        let box_layer = egui::LayerId::new(Order::Tooltip, Id::new(("panel-box", "wheel-probe")));
        for (what, point) in [
            ("the body", at.body.center()),
            ("the title bar", at.panel.min + vec2(40.0, 14.0)),
            ("the footer", at.panel.max - vec2(40.0, 14.0)),
        ] {
            assert_eq!(ctx.layer_id_at(point), Some(box_layer), "{what}");
        }
        // Outside the box the scrim is still the layer that takes the pointer.
        assert_ne!(ctx.layer_id_at(pos2(5.0, 5.0)), Some(box_layer));
    }

    /// Picture `020`: a panel whose footer holds a 15 px strip (the Commit dialog's status line) has a 40 px footer, so its body ends at
    /// the row 706 and the strip sits at (117, 719), 16 px from both inner edges.
    #[test]
    fn a_strip_footer_is_forty_pixels_high() {
        let at = panel_rects_with(window(), 1080.0, 720.0, Some(15.0));
        assert_eq!(at.panel.min, pos2(100.0, 27.0));
        assert_eq!(at.footer_rule_y, 706.0);
        assert_eq!(at.body.max.y, 706.0);
        assert_eq!(
            at.footer_content,
            Rect::from_min_size(pos2(117.0, 719.0), vec2(1046.0, 15.0))
        );
        // The footer with buttons is unchanged.
        let with_buttons = panel_rects(window(), 1080.0, 720.0);
        assert_eq!(with_buttons.footer_rule_y, 746.0 - 57.0);
    }

    /// `.ui-dialog-titlebar { padding: 0 4px 0 8px }` (styles.css) with the panel's 1 px border: the icon-and-title group is centred
    /// between x 319 and 965, i.e. on 642 and not on the panel's own centre 640 (picture 019: the icon's stem is at x 623).
    #[test]
    fn the_title_group_is_centred_between_the_bar_paddings() {
        let panel = Rect::from_min_size(pos2(310.0, 152.0), vec2(660.0, 470.0));
        for group in [40.0, 51.0, 120.0] {
            let left = title_group_left(panel, group);
            assert!(
                (left + group / 2.0 - 642.0).abs() < 1e-4,
                "group {group}: left {left}"
            );
        }
    }

    /// Dump `019`: `push-dialog` 310,152 660×470 in the 1280×773 window (151.5 rounds to 152 like the picture).
    #[test]
    fn the_panel_is_centred_and_rounded_to_whole_pixels() {
        let at = panel_rects(window(), 660.0, 470.0);
        assert_eq!(
            at.panel,
            Rect::from_min_size(pos2(310.0, 152.0), vec2(660.0, 470.0))
        );
    }

    /// Picture `019`: the title rule is the row y 190, the footer rule y 564, the buttons' top y 577 and their right edge 953; the
    /// body between the rules is 373 px high; the close control is centred at (952, 171.5).
    #[test]
    fn the_rules_the_body_and_the_footer_sit_where_the_picture_puts_them() {
        let at = panel_rects(window(), 660.0, 470.0);
        assert_eq!(at.title_rule_y, 190.0);
        assert_eq!(at.footer_rule_y, 564.0);
        assert_eq!(
            at.body,
            Rect::from_min_max(pos2(311.0, 191.0), pos2(969.0, 564.0))
        );
        assert_eq!(at.buttons_top, 577.0);
        assert_eq!(at.buttons_right, 953.0);
        assert_eq!(at.close.center(), pos2(952.0, 171.5));
    }

    /// Picture `019`: the content starts at x 323 and ends at 944 (622 wide): 12 px padding left, 24 right (12 and the scrollbar's lane).
    #[test]
    fn the_content_is_inset_by_the_body_padding() {
        let at = panel_rects(window(), 660.0, 470.0);
        assert_eq!(at.content_x, (323.0, 945.0));
    }

    /// Picture `019`: with 405 px of content in the 373 px body the thumb is x 960..965 and y 194..531 (338 px long, 3 px from both ends of the track).
    #[test]
    fn the_scrollbar_thumb_follows_the_content_size() {
        let at = panel_rects(window(), 660.0, 470.0);
        let thumb = scroll_thumb(at.body, 405.0, 0.0).unwrap();
        assert_eq!(thumb.min.x, 960.0);
        assert_eq!(thumb.max.x, 966.0);
        assert_eq!(thumb.min.y, 194.0);
        assert!((thumb.height() - 338.0).abs() < 1.0, "{}", thumb.height());
        // Scrolled to the end it rests 3 px above the body's bottom.
        let end = scroll_thumb(at.body, 405.0, 32.0).unwrap();
        assert!((end.max.y - 561.0).abs() < 0.01, "{}", end.max.y);
        // Content that fits needs none.
        assert!(scroll_thumb(at.body, 300.0, 0.0).is_none());
    }
}
