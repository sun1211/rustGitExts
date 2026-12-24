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

/// A menu keeps this far from the window's edges (`VIEWPORT_MARGIN`).
pub const MENU_MARGIN: f32 = 4.0;

/// Where a menu of `size` goes when its corner is asked at `at` in a window of `window` (`clampToViewport`): too far right it slides
/// in, or flips to end at `flip_to` (a submenu's parent) when there is one; too low it slides up; never nearer than 4 px to an edge.
pub fn menu_origin(at: Pos2, size: Vec2, window: Vec2, flip_to: Option<f32>) -> Pos2 {
    let max_left = window.x - size.x - MENU_MARGIN;
    let max_top = window.y - size.y - MENU_MARGIN;
    let mut left = at.x;
    let mut top = at.y;
    // 1. Too far right: a submenu ends at its parent's left edge, any other menu slides in.
    if left > max_left {
        left = match flip_to {
            Some(parent_left) => parent_left - size.x,
            None => max_left,
        };
    }
    // 2. Too low: slides up, but not above the margin.
    if top > max_top {
        top = max_top.max(MENU_MARGIN);
    }
    // 3. Never nearer than the margin to the left edge.
    Pos2::new(left.max(MENU_MARGIN), top)
}

/// How long the pointer rests on a row before its submenu opens, or the open one closes (`SUBMENU_OPEN_DELAY_MS` of `menu.tsx`).
pub const SUBMENU_DELAY: f64 = 0.120;

/// The rows a popover's row opens (`MenuItemSpec.children`): one level, as every menu of the app has. `row` is the id of the parent
/// row, which is drawn with the submenu's mark (`▸`) by the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct Submenu {
    pub row: String,
    /// The width of the submenu's box.
    pub width: f32,
    pub entries: Vec<Entry>,
}

/// What the pointer is on, for the cascade's rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over<'a> {
    /// Neither a row of the menu nor the open submenu.
    Nothing,
    /// A row of the menu; `submenu` tells whether it has an enabled submenu.
    Row { id: &'a str, submenu: bool },
    /// The open submenu's box (it belongs to its parent row: the original draws it inside that row).
    Submenu,
}

/// Which submenu is open, and the open or close the pointer asked for that still waits out its delay (`MenuPopup`'s `openSubmenuId`
/// and `submenuTimer`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cascade {
    open: Option<String>,
    /// What `open` becomes when the delay is over, and when the pointer came to rest.
    pending: Option<(Option<String>, f64)>,
}

impl Cascade {
    /// The row whose submenu is open.
    pub fn open(&self) -> Option<&str> {
        self.open.as_deref()
    }

    /// A press on a row that has a submenu opens it at once (`activateEntry`).
    pub fn press(&mut self, row: &str) {
        self.open = Some(row.to_owned());
        self.pending = None;
    }

    /// One frame at time `now`. Returns the seconds until a waiting open or close is due, so the caller keeps frames coming.
    pub fn step(&mut self, over: Over<'_>, now: f64) -> Option<f64> {
        match over {
            // 1. The pointer in the open submenu changes nothing and cancels what was waiting.
            Over::Submenu => self.pending = None,
            // 2. On a row: its submenu is wanted open, any other row wants the open one closed, after the delay. A row that already
            //    has what it wants cancels the wait; a row that wants something new starts a wait of its own.
            Over::Row { id, submenu } => {
                let wanted = if submenu { Some(id.to_owned()) } else { None };
                if self.open == wanted {
                    self.pending = None;
                } else if self.pending.as_ref().map(|(target, _)| target) != Some(&wanted) {
                    self.pending = Some((wanted, now));
                }
            }
            // 3. Off the menu: a wait that was scheduled keeps running, the open submenu stays.
            Over::Nothing => {}
        }
        // 4. A wait that is due takes effect.
        let (target, since) = self.pending.clone()?;
        let remaining = SUBMENU_DELAY - (now - since);
        if remaining <= 0.0 {
            self.open = target;
            self.pending = None;
            return None;
        }
        Some(remaining)
    }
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
    show_placed_active(
        ctx, id, origin, anchor, width, entries, searches, opening, order, None,
    )
}

/// [`show_placed`] with one row drawn as the active one (the row whose submenu is open).
#[allow(clippy::too_many_arguments)]
fn show_placed_active(
    ctx: &egui::Context,
    id: &str,
    origin: Pos2,
    anchor: Rect,
    width: f32,
    entries: &[Entry],
    searches: &mut [SearchSlot<'_>],
    opening: bool,
    order: egui::Order,
    active: Option<&str>,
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
                    Entry::Row(row) => paint_row(
                        ui,
                        &d,
                        &rect,
                        row,
                        active.is_some_and(|a| a == row.id),
                        &mut outcome,
                    ),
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
    crate::widgets::a11y::silent(ctx, &area.response);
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

/// [`show_ordered`] for a menu whose rows may open submenus (`MenuPopup`): hovering such a row opens its submenu after
/// [`SUBMENU_DELAY`], a press opens it at once, the submenu's box starts at the row's right edge and top (it flips to the parent's left
/// when it would not fit), and Escape or a press outside both boxes closes everything. A press on a row with a submenu is not a choice:
/// only a row of a submenu, or a row without one, is reported in [`Outcome::chosen`].
#[allow(clippy::too_many_arguments)]
pub fn show_cascade(
    ctx: &egui::Context,
    id: &str,
    anchor: Rect,
    width: f32,
    entries: &[Entry],
    submenus: &[Submenu],
    cascade: &mut Cascade,
    order: egui::Order,
) -> Outcome {
    let window = ctx.screen_rect().size();
    // 1. The main box where a popover goes under its anchor, and each row's rectangle.
    let size = popover_size(width, entries);
    let origin = popover_origin(anchor, size, window);
    let main_box = Rect::from_min_size(origin, size);
    let rects = entry_rects(origin, width, entries);
    let row_rects: Vec<(&Row, Rect)> = entries
        .iter()
        .zip(&rects)
        .filter_map(|(entry, rect)| match entry {
            Entry::Row(row) => Some((row, *rect)),
            _ => None,
        })
        .collect();
    let has_submenu = |row: &Row| row.enabled && submenus.iter().any(|s| s.row == row.id);
    // 2. The open submenu's box: at its row's right edge and top, flipped to the parent's left edge when it would not fit. An open
    //    row that is gone (or lost its submenu) leaves nothing open.
    let child = cascade
        .open()
        .and_then(|open| submenus.iter().find(|s| s.row == open))
        .and_then(|s| {
            let (_, row) = row_rects.iter().find(|(r, _)| r.id == s.row)?;
            let child_size = popover_size(s.width, &s.entries);
            let at = menu_origin(row.right_top(), child_size, window, Some(origin.x));
            Some((s, *row, at, Rect::from_min_size(at, child_size)))
        });
    if child.is_none() && cascade.open().is_some() {
        *cascade = Cascade::default();
    }
    // 3. What the pointer is on decides whether a submenu opens or closes.
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let over = match pointer {
        Some(p) if child.as_ref().is_some_and(|(_, _, _, b)| b.contains(p)) => Over::Submenu,
        Some(p) => row_rects
            .iter()
            .find(|(_, r)| r.contains(p))
            .map_or(Over::Nothing, |(row, _)| Over::Row {
                id: row.id.as_str(),
                submenu: has_submenu(row),
            }),
        None => Over::Nothing,
    };
    if let Some(wait) = cascade.step(over, ctx.input(|i| i.time)) {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }
    // 4. Draw the main box, then the submenu above it (the row that opened it counts as inside the main box).
    let open_row = child.as_ref().map(|(s, _, _, _)| s.row.as_str());
    let main = show_placed_active(
        ctx,
        id,
        origin,
        Rect::from_min_size(anchor.min, Vec2::ZERO),
        width,
        entries,
        &mut [],
        false,
        order,
        open_row,
    );
    let mut sub = Outcome::default();
    if let Some((s, row, at, _)) = &child {
        sub = show_placed(
            ctx,
            &format!("{id}-sub-{}", s.row),
            *at,
            *row,
            s.width,
            &s.entries,
            &mut [],
            false,
            order,
        );
    }
    // 5. A press on a row with a submenu opens it and chooses nothing.
    let mut outcome = Outcome {
        chosen: sub.chosen.or(main.chosen),
        close: false,
    };
    if let Some(chosen) = outcome.chosen.clone() {
        if row_rects.iter().any(|(r, _)| r.id == chosen && has_submenu(r)) {
            cascade.press(&chosen);
            outcome.chosen = None;
        }
    }
    // 6. Escape closes it all; so does a press outside both boxes (a press in either one is not a press outside the other).
    let pressed = ctx.input(|i| i.pointer.any_pressed());
    let inside = pointer
        .is_some_and(|p| main_box.contains(p) || child.as_ref().is_some_and(|(_, _, _, b)| b.contains(p)));
    outcome.close = (main.close || sub.close) && !(pressed && inside);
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
    chord_width(ui, shortcut, KBD_SIZE)
}

/// Draws a shortcut from `x`: key icons and text, left to right.
fn paint_shortcut(ui: &Ui, x: f32, cy: f32, shortcut: &str, ink: Color32) {
    paint_chord(ui, x, cy, shortcut, KBD_SIZE, ink, TEXT_NUDGE_Y);
}

/// The width of a chord written in the mac glyph style ("⌥⇧⌘J") when its text is `size` high: a modifier key is an icon that takes
/// 11 px at the popover's 11 px text (more or less in step with `size`), the rest is text.
pub fn chord_width(ui: &Ui, chord: &str, size: f32) -> f32 {
    let scale = size / KBD_SIZE;
    shortcut_parts(chord)
        .iter()
        .map(|part| match part {
            Part::Key(_) => KEY_ADVANCE * scale,
            Part::Text(text) => width_of(ui, text, size),
        })
        .sum()
}

/// Draws a chord from `x`, centred on `cy`, with its modifier keys as icons (Inter has no glyph for ⌥) and the text `nudge_y` above
/// the centre as the caller's text sits; returns its width ([`chord_width`]).
pub fn paint_chord(ui: &Ui, x: f32, cy: f32, chord: &str, size: f32, ink: Color32, nudge_y: f32) -> f32 {
    let scale = size / KBD_SIZE;
    let start = x;
    let mut x = x;
    for part in shortcut_parts(chord) {
        match part {
            Part::Key(icon) => {
                // The box is 12 px, the advance 11 (at 11 px text): the icon's margin overlaps the gap.
                let (key_box, advance) = (KEY_BOX * scale, KEY_ADVANCE * scale);
                let left = x - (key_box - advance) / 2.0;
                paint_icon_at(
                    ui,
                    icon,
                    Pos2::new(left, cy - key_lift(icon) * scale),
                    key_box,
                    ink,
                );
                x += advance;
            }
            Part::Text(text) => {
                let font = FontId::new(size, weight_family(400));
                let galley = ui.painter().layout_no_wrap(text.clone(), font, ink);
                let width = designed_width(galley.size().x, size, ui.ctx().pixels_per_point());
                ui.painter()
                    .galley(Pos2::new(x, cy - galley.size().y / 2.0 + nudge_y), galley, ink);
                x += width;
            }
        }
    }
    x - start
}

/// One row: leading slot, label (cut with an ellipsis), shortcut; hover is the selection fill with white ink.
fn paint_row(ui: &mut Ui, d: &Design, rect: &Rect, row: &Row, active: bool, outcome: &mut Outcome) {
    // 0. A disabled row only looks at the pointer: no sense of a press, no hover fill (`disabled` menu entry).
    let sense = if row.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(*rect, ui.id().with(("popover-row", &row.id)), sense);
    // The row whose submenu is open keeps the look of a hovered row while the pointer is in the submenu (`ui-menu-row-active`).
    let hovered = (response.hovered() || active) && row.enabled;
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
    crate::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::MenuItem);
    if matches!(row.lead, Lead::Check(true)) {
        crate::widgets::a11y::toggled(ui.ctx(), &response, true);
    }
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

    /// A moment just after the delay is over (float sums such as `10.0 + 0.12 - 10.0` fall a hair short of 0.12).
    const DUE: f64 = SUBMENU_DELAY + 0.001;

    fn on_row(id: &str, submenu: bool) -> Over<'_> {
        Over::Row { id, submenu }
    }

    /// Spec `menu.tsx` `scheduleSubmenu`: the pointer must rest on a row with a submenu for 120 ms before it opens; not before.
    #[test]
    fn a_submenu_opens_after_the_pointer_rested_on_its_row() {
        let mut c = Cascade::default();
        assert!(c.step(on_row("navigate", true), 10.0).is_some());
        assert_eq!(c.open(), None);
        let early = c.step(on_row("navigate", true), 10.0 + SUBMENU_DELAY - 0.01);
        assert!(early.is_some_and(|w| w > 0.0));
        assert_eq!(c.open(), None, "not yet");
        assert_eq!(c.step(on_row("navigate", true), 10.0 + DUE), None);
        assert_eq!(c.open(), Some("navigate"));
    }

    /// Spec `activateEntry`: a press on a row with a submenu opens it at once.
    #[test]
    fn a_press_opens_the_submenu_at_once() {
        let mut c = Cascade::default();
        c.press("compare");
        assert_eq!(c.open(), Some("compare"));
    }

    /// Spec `scheduleSubmenu`: resting on a row with no submenu closes the open one, after the same delay.
    #[test]
    fn a_row_without_a_submenu_closes_the_open_one_after_the_delay() {
        let mut c = Cascade::default();
        c.press("navigate");
        assert!(c.step(on_row("checkout-commit", false), 5.0).is_some());
        assert_eq!(c.open(), Some("navigate"));
        assert_eq!(c.step(on_row("checkout-commit", false), 5.0 + DUE), None);
        assert_eq!(c.open(), None);
    }

    /// The pointer that moved on into the open submenu keeps it: a close that was waiting is cancelled.
    #[test]
    fn the_pointer_in_the_submenu_cancels_a_waiting_close() {
        let mut c = Cascade::default();
        c.press("navigate");
        c.step(on_row("revert", false), 1.0);
        assert_eq!(c.step(Over::Submenu, 1.05), None);
        assert_eq!(c.step(Over::Submenu, 2.0), None);
        assert_eq!(c.open(), Some("navigate"));
    }

    /// Resting again on the row that is open changes nothing and drops a wait for something else.
    #[test]
    fn the_open_row_wants_nothing_to_change() {
        let mut c = Cascade::default();
        c.press("navigate");
        c.step(on_row("revert", false), 1.0);
        assert_eq!(c.step(on_row("navigate", true), 1.05), None);
        assert_eq!(c.step(Over::Nothing, 5.0), None);
        assert_eq!(c.open(), Some("navigate"));
    }

    /// Moving from one row with a submenu to another starts the second one's own wait; the first is not opened meanwhile.
    #[test]
    fn moving_to_another_submenu_row_restarts_the_wait() {
        let mut c = Cascade::default();
        c.step(on_row("navigate", true), 1.0);
        c.step(on_row("compare", true), 1.1);
        assert_eq!(c.open(), None);
        assert!(c
            .step(on_row("compare", true), 1.1 + SUBMENU_DELAY - 0.02)
            .is_some());
        assert_eq!(c.open(), None);
        assert_eq!(c.step(on_row("compare", true), 1.1 + DUE), None);
        assert_eq!(c.open(), Some("compare"));
    }

    /// Leaving the menu altogether keeps the open submenu (only a press outside closes it) and lets a scheduled wait finish.
    #[test]
    fn leaving_the_menu_keeps_what_is_open_and_lets_a_scheduled_open_finish() {
        let mut c = Cascade::default();
        c.step(on_row("navigate", true), 1.0);
        assert_eq!(c.step(Over::Nothing, 1.0 + DUE), None);
        assert_eq!(c.open(), Some("navigate"));
        assert_eq!(c.step(Over::Nothing, 9.0), None);
        assert_eq!(c.open(), Some("navigate"));
    }

    /// Spec `clampToViewport`: a submenu too far right ends at its parent's left edge.
    #[test]
    fn a_submenu_that_does_not_fit_flips_to_its_parents_left() {
        let window = Vec2::new(1000.0, 700.0);
        let size = Vec2::new(200.0, 100.0);
        assert_eq!(
            menu_origin(Pos2::new(300.0, 50.0), size, window, Some(120.0)),
            Pos2::new(300.0, 50.0)
        );
        assert_eq!(
            menu_origin(Pos2::new(900.0, 50.0), size, window, Some(700.0)),
            Pos2::new(500.0, 50.0)
        );
    }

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
    /// Spec: Inter has no ⌥, so a chord's modifier keys are icons that take 11 px at the popover's 11 px text and grow with the text
    /// (the Hotkeys page writes the same chords at 13 px); text after them is only text.
    #[test]
    fn a_chords_modifier_keys_are_icons_that_grow_with_the_text() {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        let mut widths = None;
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                widths = Some((
                    chord_width(ui, "⌥⇧⌘", 11.0),
                    chord_width(ui, "⌥⇧⌘", 13.0),
                    chord_width(ui, "", 13.0),
                    chord_width(ui, "⌥⌘J", 11.0) - chord_width(ui, "⌥⌘", 11.0),
                    width_of(ui, "J", 11.0),
                ));
            });
        });
        let (small, large, empty, letter_after, letter) = widths.unwrap();
        assert!((small - 3.0 * KEY_ADVANCE).abs() < 0.001, "{small}");
        assert!((large - 3.0 * KEY_ADVANCE * 13.0 / 11.0).abs() < 0.001, "{large}");
        assert_eq!(empty, 0.0);
        assert!((letter_after - letter).abs() < 0.001, "{letter_after} {letter}");
    }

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
