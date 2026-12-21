//! The toolbar's popover menus (spec `popover.tsx`, `repo-popover.tsx`, `branch-popover.tsx`, `more-menu.tsx`, skin
//! `.ui-popover`, `mac.css` `.popover-menu-*`; numbers from the `010`, `011` and `025` layout dumps).

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use super::a11y::{name, tag, tag_with};
use super::native::{paint_icon_at, search_input_boxed, EDIT_POPOVER};
use super::popover::{place_popover, AnchorEdge, Size2};
use super::sidebar::ellipsize;
use crate::fonts::{designed_width, weight_family};
use crate::theme::design::{css_color, token_shadow_rgba, Design};

/// The popover box: a 1 px border and 8 px padding on every side.
pub const BORDER: f32 = 1.0;
pub const PADDING: f32 = 8.0;
/// A menu row's height; a rule's block (5 px above and below its 1 px line); the search field's block (22 px high with 2 px
/// above and 6 px below it, `.branch-popover-search`).
pub const ROW_HEIGHT: f32 = 24.0;
pub const RULE_BLOCK: f32 = 11.0;
pub const SEARCH_BLOCK: f32 = 30.0;
pub const SEARCH_HEIGHT: f32 = 22.0;
/// The search field's margin: 2 px at the sides and above, 6 px below.
pub const SEARCH_MARGIN: [f32; 3] = [2.0, 2.0, 6.0];
/// A row's side padding, the gap between its parts and its leading slot (check mark or glyph).
pub const ROW_PAD: f32 = 8.0;
pub const ROW_GAP: f32 = 8.0;
pub const LEAD_WIDTH: f32 = 15.0;
/// The popover's corner radius.
pub const RADIUS: f32 = 10.0;

/// What a row shows in its leading slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lead {
    /// A check mark when `true`, an empty slot of the same width when `false`.
    Check(bool),
    /// A 15 px glyph.
    Icon(&'static str),
}

/// One row of a popover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub test_id: String,
    pub label: String,
    pub lead: Lead,
    /// The shortcut in the mac glyph style ("⇧⌘D"), right-aligned.
    pub shortcut: Option<String>,
    /// A disabled row is drawn in the faint ink, takes no hover fill and no press (`{ disabled: true }` of a menu entry).
    pub enabled: bool,
    /// The text shown while the pointer rests on the row (`tooltip` of a menu entry).
    pub tooltip: Option<String>,
}

/// What a popover lists, top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Row(Row),
    Rule,
    /// A search field; the number picks which of the caller's texts it edits (the branch popover has two).
    Search(u8),
}

/// The height one entry takes.
pub fn entry_height(entry: &Entry) -> f32 {
    match entry {
        Entry::Row(_) => ROW_HEIGHT,
        Entry::Rule => RULE_BLOCK,
        Entry::Search(_) => SEARCH_BLOCK,
    }
}

/// The popover's outer size for a width and its entries (the box includes its border and padding).
pub fn popover_size(width: f32, entries: &[Entry]) -> Vec2 {
    let inner: f32 = entries.iter().map(entry_height).sum();
    Vec2::new(width, inner + 2.0 * (BORDER + PADDING))
}

/// Where the popover goes: 4 px under the anchor, its left edge on the anchor's and slid inside the window.
pub fn popover_origin(anchor: Rect, size: Vec2, window: Vec2) -> Pos2 {
    let at = place_popover(
        AnchorEdge {
            left: anchor.left(),
            bottom: anchor.bottom(),
        },
        Size2 {
            width: size.x,
            height: size.y,
        },
        Size2 {
            width: window.x,
            height: window.y,
        },
    );
    Pos2::new(at.left, at.top)
}

/// The rectangle of every entry, in the same order, for a popover whose top-left is `origin`.
pub fn entry_rects(origin: Pos2, width: f32, entries: &[Entry]) -> Vec<Rect> {
    let inset = BORDER + PADDING;
    let mut y = origin.y + inset;
    let mut rects = Vec::with_capacity(entries.len());
    for entry in entries {
        let height = entry_height(entry);
        rects.push(Rect::from_min_size(
            Pos2::new(origin.x + inset, y),
            Vec2::new(width - 2.0 * inset, height),
        ));
        y += height;
    }
    rects
}

/// What a popover asks for this frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The id of the row that was clicked.
    pub chosen: Option<String>,
    /// Escape or a press outside the popover and its anchor.
    pub close: bool,
}

/// The size of the row labels (`.popover-menu-item` 12.5 px) and of a shortcut (`.popover-menu-kbd` 11 px).
const LABEL_SIZE: f32 = 12.5;
const KBD_SIZE: f32 = 11.0;
/// The glyph size inside a row.
const GLYPH: f32 = 15.0;
/// A row's corner radius.
const ROW_RADIUS: f32 = 5.0;
/// Row text is drawn this far above the centred position: the browser's text box sits higher than egui's galley. Measured on the
/// `010`/`011`/`025` pictures: the first ink row of 5 labels was 2, 2, 2, 2 and 1 px lower than the reference's.
const TEXT_NUDGE_Y: f32 = -2.0;
/// A modifier key of a shortcut is drawn as an icon in a box this big (1 px strokes); it advances 11 px: 9 px of ink and a 2 px
/// gap, as the reference's `⇧⌘D` measures. Inter has no glyph for these keys (⌥ would be an empty box).
const KEY_BOX: f32 = 12.0;
pub const KEY_ADVANCE: f32 = 11.0;
/// The keys' ink is centred this far above the row's centre (the caps of the letter that follows sit above it).
const KEY_LIFT: f32 = 1.5;

/// How far above the row's centre an icon of a shortcut is drawn: a modifier key sits with the caps of the letter after it; a
/// submenu's chevron is centred.
pub fn key_lift(icon: &str) -> f32 {
    if icon == "chevron-right" {
        return 0.0;
    }
    KEY_LIFT
}

/// One piece of a shortcut: a modifier key drawn as the named icon, or text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Key(&'static str),
    Text(String),
}

/// Splits a shortcut in the mac glyph style ("⇧⌘D") into modifier-key icons and the text after them.
pub fn shortcut_parts(shortcut: &str) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    for ch in shortcut.chars() {
        // 1. A modifier glyph is an icon; the control key's caret is the chevron.
        let key = match ch {
            '⇧' => Some("key-shift"),
            '⌘' => Some("key-command"),
            '⌥' => Some("key-option"),
            '⌃' => Some("chevron-up"),
            // 1b. A submenu's mark (`.ui-menu-arrow`).
            '▸' => Some("chevron-right"),
            _ => None,
        };
        match (key, parts.last_mut()) {
            (Some(name), _) => parts.push(Part::Key(name)),
            // 2. Anything else joins the text before it.
            (None, Some(Part::Text(text))) => text.push(ch),
            (None, _) => parts.push(Part::Text(ch.to_string())),
        }
    }
    parts
}

/// The fill of the popover: `--content`, opaque. The skin makes it 94 % over a 24 px blur of what is behind; egui cannot blur,
/// and a translucent fill lets the shadow and the grid's text show (see the test).
fn popover_fill(d: &Design) -> Color32 {
    d.content
}

/// A search field of a popover: the text it edits, its hint and its test id.
pub struct SearchSlot<'a> {
    pub text: &'a mut String,
    pub hint: &'a str,
    pub test_id: &'static str,
}

/// Draws the popover under `anchor` and reports what was chosen. `searches[n]` serves `Entry::Search(n)`. Escape and a press
/// outside the box and the anchor close it; `opening` is true on the first frame, when the first field takes the keyboard.
#[allow(clippy::too_many_arguments)]
pub fn show(
    ctx: &egui::Context,
    id: &str,
    anchor: Rect,
    width: f32,
    entries: &[Entry],
    searches: &mut [SearchSlot<'_>],
    opening: bool,
) -> Outcome {
    show_ordered(
        ctx,
        id,
        anchor,
        width,
        entries,
        searches,
        opening,
        egui::Order::Foreground,
    )
}

/// [`show`] on a given layer: a list opened from a dialog must lie above the dialog's own layer.
#[allow(clippy::too_many_arguments)]
pub fn show_ordered(
    ctx: &egui::Context,
    id: &str,
    anchor: Rect,
    width: f32,
    entries: &[Entry],
    searches: &mut [SearchSlot<'_>],
    opening: bool,
    order: egui::Order,
) -> Outcome {
    // The box goes under the anchor, slid inside the window.
    let size = popover_size(width, entries);
    let origin = popover_origin(anchor, size, ctx.screen_rect().size());
    show_placed(ctx, id, origin, anchor, width, entries, searches, opening, order)
}

/// [`show_ordered`] with the box's top-left corner given: a context menu opens where the pointer was, not under an anchor. A press
/// inside `anchor` (the row that opened a submenu) does not close it.
#[allow(clippy::too_many_arguments)]
pub fn show_placed(
    ctx: &egui::Context,
    id: &str,
    origin: Pos2,
    anchor: Rect,
    width: f32,
    entries: &[Entry],
    searches: &mut [SearchSlot<'_>],
    opening: bool,
    order: egui::Order,
) -> Outcome {
    let d = Design::of(ctx.style().visuals.dark_mode);
    let mut outcome = Outcome::default();
    // 1. Escape closes it (consumed, so a dialog below it does not also close).
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        outcome.close = true;
    }
    // 2. The box: its size from the entries, its place as given.
    let size = popover_size(width, entries);
    let area = egui::Area::new(egui::Id::new(("popover-menu", id)))
        .order(order)
        .fixed_pos(origin)
        .show(ctx, |ui| {
            let (box_rect, box_response) = ui.allocate_exact_size(size, Sense::hover());
            // The box is a node of its own, named by the popover id (`repo-popover`, `branch-popover`, `more-menu`).
            tag(ui.ctx(), &box_response, Some(id));
            paint_box(ui, &d, box_rect);
            let rects = entry_rects(box_rect.min, width, entries);
            for (entry, rect) in entries.iter().zip(rects) {
                match entry {
                    Entry::Row(row) => paint_row(ui, &d, &rect, row, &mut outcome),
                    Entry::Rule => paint_rule(ui, &d, rect),
                    Entry::Search(slot) => paint_search(
                        ui,
                        rect,
                        searches.get_mut(usize::from(*slot)),
                        opening && *slot == 0,
                    ),
                }
            }
        });
    // 3. A press outside both the box and the anchor closes it.
    if ctx.input(|i| i.pointer.any_pressed()) {
        if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
            if !area.response.rect.contains(p) && !anchor.contains(p) {
                outcome.close = true;
            }
        }
    }
    outcome
}

/// The shadow, the translucent fill and the 1 px border with its 10 px radius.
fn paint_box(ui: &Ui, d: &Design, rect: Rect) {
    let dark = ui.visuals().dark_mode;
    let color =
        token_shadow_rgba(dark, "shadow-3").map_or(Color32::TRANSPARENT, |c| css_color(c.r, c.g, c.b, c.a));
    let radius = CornerRadius::same(RADIUS as u8);
    // 1. `box-shadow: 0 10px 30px var(--c-shadow)`.
    ui.painter().add(
        egui::Shadow {
            offset: [0, 10],
            blur: 30,
            spread: 0,
            color,
        }
        .as_shape(rect, radius),
    );
    // 2. Fill, then the border inside the box.
    ui.painter().rect_filled(rect, radius, popover_fill(d));
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(BORDER, d.separator),
        egui::StrokeKind::Inside,
    );
}

/// A 1 px rule inside its 11 px block, inset 2 px at the sides.
fn paint_rule(ui: &Ui, d: &Design, block: Rect) {
    let line = Rect::from_min_size(
        Pos2::new(block.min.x + 2.0, block.min.y + 5.0),
        Vec2::new(block.width() - 4.0, 1.0),
    );
    ui.painter().rect_filled(line, 0.0, d.separator);
}

/// The text of a row part, left edge at `x`, centred on `cy`; returns its width at the design size.
fn put(ui: &Ui, x: f32, cy: f32, text: &str, size: f32, color: Color32) -> f32 {
    let font = FontId::new(size, weight_family(400));
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let width = designed_width(galley.size().x, size, ui.ctx().pixels_per_point());
    ui.painter().galley(
        Pos2::new(x, cy - galley.size().y / 2.0 + TEXT_NUDGE_Y),
        galley,
        color,
    );
    width
}

/// The width a string takes at the design size.
fn width_of(ui: &Ui, text: &str, size: f32) -> f32 {
    let font = FontId::new(size, weight_family(400));
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, Color32::BLACK);
    designed_width(galley.size().x, size, ui.ctx().pixels_per_point())
}

/// The width of a shortcut: 11 px per modifier key, the text's own width after them.
fn shortcut_width(ui: &Ui, shortcut: &str) -> f32 {
    shortcut_parts(shortcut)
        .iter()
        .map(|part| match part {
            Part::Key(_) => KEY_ADVANCE,
            Part::Text(text) => width_of(ui, text, KBD_SIZE),
        })
        .sum()
}

/// Draws a shortcut from `x`: key icons and text, left to right.
fn paint_shortcut(ui: &Ui, x: f32, cy: f32, shortcut: &str, ink: Color32) {
    let mut x = x;
    for part in shortcut_parts(shortcut) {
        match part {
            Part::Key(icon) => {
                // The box is 12 px, the advance 11: the icon's 1.5 px margin overlaps the gap.
                let left = x - (KEY_BOX - KEY_ADVANCE) / 2.0;
                paint_icon_at(ui, icon, Pos2::new(left, cy - key_lift(icon)), KEY_BOX, ink);
                x += KEY_ADVANCE;
            }
            Part::Text(text) => x += put(ui, x, cy, &text, KBD_SIZE, ink),
        }
    }
}

/// One row: leading slot, label (cut with an ellipsis), shortcut; hover is the selection fill with white ink.
fn paint_row(ui: &mut Ui, d: &Design, rect: &Rect, row: &Row, outcome: &mut Outcome) {
    // 0. A disabled row only looks at the pointer: no sense of a press, no hover fill (`disabled` menu entry).
    let sense = if row.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(*rect, ui.id().with(("popover-row", &row.id)), sense);
    let hovered = response.hovered() && row.enabled;
    if hovered {
        ui.painter().rect_filled(*rect, ROW_RADIUS, d.selection);
    }
    // A disabled row is written in the faint ink (the label's tertiary level).
    let ink = if !row.enabled {
        d.label_3
    } else if hovered {
        d.on_accent
    } else {
        d.label
    };
    let glyph_ink = if hovered { d.on_accent } else { d.label_2 };
    let cy = rect.center().y;
    let mut x = rect.min.x + ROW_PAD;
    // 1. The leading slot: a check mark in the label's ink, a glyph in the secondary ink, or nothing.
    match &row.lead {
        // The check is the original's inline SVG with a stroke of 3, in the label's ink.
        Lead::Check(true) => paint_icon_at(ui, "check-bold", Pos2::new(x, cy), GLYPH, ink),
        Lead::Check(false) => {}
        Lead::Icon(name) => paint_icon_at(ui, name, Pos2::new(x, cy), GLYPH, glyph_ink),
    }
    x += LEAD_WIDTH + ROW_GAP;
    // 2. The shortcut keeps its width at the right; the label takes what is left of the row.
    let right = rect.max.x - ROW_PAD;
    let kbd_width = row.shortcut.as_deref().map_or(0.0, |k| shortcut_width(ui, k));
    let kbd_gap = if row.shortcut.is_some() { ROW_GAP } else { 0.0 };
    let room = right - x - kbd_width - kbd_gap;
    let shown = ellipsize(&row.label, room, |t| width_of(ui, t, LABEL_SIZE));
    put(ui, x, cy, &shown, LABEL_SIZE, ink);
    if let Some(kbd) = &row.shortcut {
        let kbd_ink = if hovered {
            css_color(255, 255, 255, 0.8)
        } else {
            d.label_3
        };
        paint_shortcut(ui, right - kbd_width, cy, kbd, kbd_ink);
    }
    // 3. The row is a button for tests and screen readers.
    // A disabled row says so in the node tree: the sense it was given is not what `Response::enabled` reports.
    tag_with(
        ui.ctx(),
        &response,
        response.rect,
        Some(&row.test_id),
        row.enabled,
    );
    name(ui.ctx(), &response, &row.label);
    // 4. The tooltip: the whole text of a row that was cut or shortened (a message's later lines).
    if let Some(text) = &row.tooltip {
        response.clone().on_hover_text(text);
    }
    if response.clicked() && row.enabled {
        outcome.chosen = Some(row.id.clone());
    }
}

/// The search field: 22 px high with its 2 / 2 / 6 px margin; the text is the caller's.
fn paint_search(ui: &mut Ui, block: Rect, slot: Option<&mut SearchSlot<'_>>, take_focus: bool) {
    let Some(slot) = slot else {
        return;
    };
    let field = Rect::from_min_size(
        Pos2::new(block.min.x + SEARCH_MARGIN[0], block.min.y + SEARCH_MARGIN[1]),
        Vec2::new(block.width() - 2.0 * SEARCH_MARGIN[0], SEARCH_HEIGHT),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("popover-search", slot.test_id))
            .max_rect(field),
    );
    let response = search_input_boxed(
        &mut child,
        slot.text,
        slot.hint,
        field.size(),
        EDIT_POPOVER,
        Some(slot.test_id),
        false,
    );
    // 1. The first field has the keyboard when the popover opens (spec: the first input takes focus).
    if take_focus {
        response.request_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A submenu's mark (`▸` of `.ui-menu-arrow`) is the chevron icon in the shortcut's slot, not a font glyph Inter lacks.
    #[test]
    fn the_submenu_mark_is_the_chevron_icon() {
        assert_eq!(shortcut_parts("▸"), vec![Part::Key("chevron-right")]);
        // It is not lifted like a modifier key: the lift is for the caps of the letter that follows a modifier.
        assert_eq!(key_lift("chevron-right"), 0.0);
        assert_eq!(key_lift("key-command"), KEY_LIFT);
    }

    fn row(label: &str) -> Entry {
        Entry::Row(Row {
            id: label.to_owned(),
            test_id: "row".to_owned(),
            label: label.to_owned(),
            lead: Lead::Check(false),
            shortcut: None,
            enabled: true,
            tooltip: None,
        })
    }

    /// Dump `011` probes (480,100) = (254,255,255) and (480,300) = (254,255,255): inside the box the picture is `--content`, with
    /// none of the grid behind it showing. The skin's 94 % fill rests on a 24 px backdrop blur that egui cannot do; at 94 % egui's
    /// shadow (painted under the whole box) darkened the interior to (250,250,251) and the grid's text showed through.
    #[test]
    fn the_popover_fill_hides_what_is_behind_it() {
        let d = Design::of(false);
        assert_eq!(popover_fill(&d), d.content);
        assert_eq!(popover_fill(&d).a(), 255);
    }

    /// Dump `010` (`⇧⌘D`) and `011` (`⌥⌘B`): the modifier keys become icons, the letter stays text.
    #[test]
    fn a_shortcut_splits_into_key_icons_and_text() {
        assert_eq!(
            shortcut_parts("⇧⌘D"),
            [
                Part::Key("key-shift"),
                Part::Key("key-command"),
                Part::Text("D".to_owned())
            ]
        );
        assert_eq!(
            shortcut_parts("⌥⌘B"),
            [
                Part::Key("key-option"),
                Part::Key("key-command"),
                Part::Text("B".to_owned())
            ]
        );
        assert_eq!(
            shortcut_parts("⌃F5"),
            [Part::Key("chevron-up"), Part::Text("F5".to_owned())]
        );
        assert_eq!(shortcut_parts(""), Vec::<Part>::new());
    }

    /// Dump `010`: `⇧` ink spans x 329..337, `⌘` 340..348 and `D` starts at 351: each key advances 11 px (9 px of ink, 2 px gap).
    #[test]
    fn each_modifier_key_advances_eleven_px() {
        assert_eq!(KEY_ADVANCE, 11.0);
        assert_eq!(340.0 - 329.0, KEY_ADVANCE);
    }

    /// Dump `010`: the repository popover is 240 x 77 (item, rule, item).
    #[test]
    fn the_repository_popover_is_240_by_77() {
        let size = popover_size(240.0, &[row("a"), Entry::Rule, row("b")]);
        assert_eq!((size.x, size.y), (240.0, 77.0));
    }

    /// Dump `011`: the branch popover is 230 x 297 (search, 2 branches, rule, 2 actions, rule, 3 scopes, rule, 2 toggles).
    #[test]
    fn the_branch_popover_is_230_by_297() {
        let entries = [
            Entry::Search(0),
            row("1"),
            row("2"),
            Entry::Rule,
            row("3"),
            row("4"),
            Entry::Rule,
            row("5"),
            row("6"),
            row("7"),
            Entry::Rule,
            row("8"),
            row("9"),
        ];
        let size = popover_size(230.0, &entries);
        assert_eq!((size.x, size.y), (230.0, 297.0));
    }

    /// Dump `025`: the "more" popover is 180 x 90 (three rows).
    #[test]
    fn the_more_popover_is_180_by_90() {
        let size = popover_size(180.0, &[row("a"), row("b"), row("c")]);
        assert_eq!((size.x, size.y), (180.0, 90.0));
    }

    /// Dumps `010` / `011` / `025`: the anchors' rectangles in `003` give these origins; the "more" popover is slid 8 px
    /// inside the window's right edge (1280 - 8 - 180 = 1092).
    #[test]
    fn popovers_sit_four_px_under_their_anchor_and_slide_inside_the_window() {
        let window = Vec2::new(1280.0, 773.0);
        let repo = Rect::from_min_size(Pos2::new(135.0, 11.0), Vec2::new(135.0, 30.0));
        let branch = Rect::from_min_size(Pos2::new(278.0, 11.0), Vec2::new(93.0, 30.0));
        let more = Rect::from_min_size(Pos2::new(1234.0, 10.0), Vec2::new(32.0, 32.0));
        assert_eq!(
            popover_origin(repo, Vec2::new(240.0, 77.0), window),
            Pos2::new(135.0, 45.0)
        );
        assert_eq!(
            popover_origin(branch, Vec2::new(230.0, 297.0), window),
            Pos2::new(278.0, 45.0)
        );
        assert_eq!(
            popover_origin(more, Vec2::new(180.0, 90.0), window),
            Pos2::new(1092.0, 46.0)
        );
    }

    /// Dump `011`: the rows of the branch popover start at x 287 and y 84, 108 | 143, 167 | 202, 226, 250 | 285, 309.
    #[test]
    fn rows_land_where_the_branch_dump_puts_them() {
        let entries = [
            Entry::Search(0),
            row("1"),
            row("2"),
            Entry::Rule,
            row("3"),
            row("4"),
            Entry::Rule,
            row("5"),
            row("6"),
            row("7"),
            Entry::Rule,
            row("8"),
            row("9"),
        ];
        let rects = entry_rects(Pos2::new(278.0, 45.0), 230.0, &entries);
        let ys: Vec<f32> = entries
            .iter()
            .zip(&rects)
            .filter(|(e, _)| matches!(e, Entry::Row(_)))
            .map(|(_, r)| r.min.y)
            .collect();
        assert_eq!(ys, [84.0, 108.0, 143.0, 167.0, 202.0, 226.0, 250.0, 285.0, 309.0]);
        assert_eq!((rects[1].min.x, rects[1].width()), (287.0, 212.0));
    }
}
