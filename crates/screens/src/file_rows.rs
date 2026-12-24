//! How a changed-files list looks, whichever window it is in (`file-status-list.tsx`, `mac.css` `.file-status-*`, `.file-meta`): a row of the
//! tree, the footer with its totals, the sentence of an empty list and the "Group files" menu.

use std::collections::HashMap;

use egui::{Color32, Context, CornerRadius, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::{paint_icon_at, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::popover_menu;

use crate::commit_model::Row;
use crate::diff_model::FileStatus;
use crate::diff_tab::{pill_letter, put, HINT_SIZE};
use crate::file_grouping::{menu_rows, Grouping};

/// A row's height.
pub(crate) const ROW: f32 = 24.0;
/// The footer's height, its 1 px rule included.
pub(crate) const SUMMARY_HEIGHT: f32 = 36.0;
const ROW_FONT: f32 = 12.5;
const ROW_RADIUS: u8 = 5;
const ROW_PAD_X: f32 = 8.0;
const ROW_INDENT: f32 = 16.0;
const ROW_LEAD: f32 = 4.0;
const TWISTY: f32 = 12.0;
const ROW_GAP: f32 = 6.0;
const ROW_ICON: f32 = 14.0;
const TWISTY_ICON: f32 = 9.0;
/// `.file-stat-add`, `.file-stat-del`: 11 px, weight 500.
const STAT_FONT: f32 = 11.0;
/// `.file-stats { gap: 8px }`: between the footer's two totals.
const TOTALS_GAP: f32 = 8.0;

/// Lines added and removed in one file; `None` for a binary file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stat {
    pub added: Option<i64>,
    pub removed: Option<i64>,
}

/// The counts of a list's files, by path.
pub type Stats = HashMap<String, Stat>;

/// `renderCount`: a count as drawn; nothing when it is unknown or 0 (a pure addition shows no "−0").
fn count(n: Option<i64>, sign: char) -> Option<String> {
    n.filter(|n| *n != 0).map(|n| format!("{sign}{n}"))
}

/// `renderTotals`: what the shown files add and remove together, both always shown; a file without counts adds nothing. `None` when no
/// file has counts (nobody asked, or git has not answered yet).
pub fn totals<'a>(names: impl Iterator<Item = &'a str>, stats: &Stats) -> Option<(String, String)> {
    let known: Vec<&Stat> = names.filter_map(|name| stats.get(name)).collect();
    if known.is_empty() {
        return None;
    }
    let added: i64 = known.iter().filter_map(|s| s.added).sum();
    let removed: i64 = known.iter().filter_map(|s| s.removed).sum();
    Some((format!("+{added}"), format!("−{removed}")))
}

/// What a row shows besides its [`Row`].
#[derive(Clone, Copy, Default)]
pub(crate) struct Extra<'a> {
    pub(crate) selected: bool,
    pub(crate) hovered: bool,
    pub(crate) stat: Option<Stat>,
    /// The test id of the node that says the counts.
    pub(crate) stat_id: &'static str,
    /// The path a renamed file had (`renderRenameSuffix`: " ← old").
    pub(crate) old: Option<&'a str>,
}

/// One row in `rect`: the selection or hover fill, the twisty (a folder's) or its empty column, the icon, the name, the counts and the pill.
pub(crate) fn paint_row(ui: &mut Ui, d: &Design, rect: Rect, row: &Row, extra: Extra<'_>) {
    let inset = Rect::from_min_max(
        Pos2::new(rect.min.x + ROW_PAD_X, rect.min.y),
        Pos2::new(rect.max.x - ROW_PAD_X, rect.max.y),
    );
    let (depth, label, status, expanded) = parts(row);
    // 1. The fill: selected is the selection tint, hovered the hover layer.
    if extra.selected {
        ui.painter()
            .rect_filled(inset, CornerRadius::same(ROW_RADIUS), d.selection_tint);
    } else if extra.hovered {
        ui.painter()
            .rect_filled(inset, CornerRadius::same(ROW_RADIUS), d.control_hover);
    }
    // 2. The twisty column and the icon.
    let cy = rect.center().y;
    let content = inset.min.x + ROW_LEAD + depth as f32 * ROW_INDENT;
    if let Some(open) = expanded {
        let icon = if open {
            "chevron-down-thick"
        } else {
            "chevron-right-thick"
        };
        paint_icon_at(ui, icon, Pos2::new(content + 1.5, cy), TWISTY_ICON, d.label_3);
    }
    let icon_x = content + TWISTY + ROW_GAP;
    let tint = if extra.selected { d.label_2 } else { d.label_3 };
    // A group of the status grouping keeps the icon's slot but draws nothing in it (`<Icon name={undefined}>`).
    if let Some(glyph) = row_glyph(row) {
        paint_icon_at(ui, glyph, Pos2::new(icon_x, cy), ROW_ICON, tint);
    }
    // 3. At the right edge, 6 px in: a file's pill, and its counts before it.
    let mut end = inset.max.x - 6.0;
    if let Some(status) = status {
        pill_letter(ui, d, Pos2::new(end, cy), status);
        end -= 16.0 + ROW_GAP;
        end = paint_counts(ui, d, end, cy, extra);
    }
    // 4. The name, cut where the counts begin.
    let whole = ui.clip_rect();
    ui.set_clip_rect(whole.intersect(Rect::from_min_max(rect.min, Pos2::new(end, rect.max.y))));
    let (weight, ink) = if extra.selected {
        (600, d.selection)
    } else if matches!(row, Row::Group { .. }) {
        // `.ui-tree-row-bold .ui-tree-label { font-weight: 700 }`
        (700, d.label)
    } else {
        (400, d.label)
    };
    let muted = if extra.selected { ink } else { d.label_3 };
    let mut x = icon_x + ROW_ICON + ROW_GAP;
    let mut word = |text: &str, color: Color32| {
        if !text.is_empty() {
            let font = FontId::new(ROW_FONT, weight_family(weight));
            x += put(ui, x, cy + TEXT_NUDGE_Y, text, font, color);
        }
    };
    // The folder of a file in the flat and grouped layouts comes first, in the muted ink (`<span className="muted">`).
    word(row_dir(row), muted);
    word(label, ink);
    if let Some(old) = extra.old {
        word(&format!(" ← {old}"), muted);
    }
    ui.set_clip_rect(whole);
}

/// `+7 −2` ending at `end`; returns where the name must stop.
fn paint_counts(ui: &mut Ui, d: &Design, end: f32, cy: f32, extra: Extra<'_>) -> f32 {
    let Some(stat) = extra.stat else {
        return end;
    };
    let (added, removed) = (count(stat.added, '+'), count(stat.removed, '−'));
    let words: Vec<&str> = [&added, &removed]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
    if words.is_empty() {
        return end;
    }
    // 1. From the right: what was removed, then what was added.
    let mut x = end;
    for (text, color) in [(&removed, d.danger), (&added, d.success)] {
        if let Some(text) = text {
            x = put_right(ui, x, cy, text, color) - ROW_GAP;
        }
    }
    // 2. The node that says them.
    let spot = Rect::from_min_max(Pos2::new(x + ROW_GAP, cy - 8.0), Pos2::new(end, cy + 8.0));
    let node = ui.interact(spot, ui.id().with((extra.stat_id, cy as i32)), Sense::hover());
    name(ui.ctx(), &node, &words.join(" "));
    tag(ui.ctx(), &node, Some(extra.stat_id));
    x
}

/// Draws a count that ends at `right`; returns its left edge.
fn put_right(ui: &Ui, right: f32, cy: f32, text: &str, color: Color32) -> f32 {
    let font = FontId::new(STAT_FONT, weight_family(500));
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let left = right - galley.size().x;
    ui.painter().galley(
        Pos2::new(left, cy + TEXT_NUDGE_Y - galley.size().y / 2.0),
        galley,
        color,
    );
    left
}

/// The glyph in front of a row's name: a folder's (and an extension group's) folder, a file's page, none for a status group.
fn row_glyph(row: &Row) -> Option<&'static str> {
    match row {
        Row::Folder { .. } => Some("folder"),
        Row::Group { folder_icon, .. } => folder_icon.then_some("folder"),
        Row::File { .. } => Some("file"),
    }
}

/// The folder drawn before a file's name (empty in the tree and for folders and groups).
pub(crate) fn row_dir(row: &Row) -> &str {
    match row {
        Row::File { dir, .. } => dir,
        Row::Folder { .. } | Row::Group { .. } => "",
    }
}

/// A row's depth, label, status pill and — for a folder or a group — whether it is open.
fn parts(row: &Row) -> (usize, &str, Option<FileStatus>, Option<bool>) {
    match row {
        Row::Folder {
            label,
            depth,
            expanded,
            ..
        } => (*depth, label, None, Some(*expanded)),
        Row::Group { label, expanded, .. } => (0, label, None, Some(*expanded)),
        Row::File {
            label, depth, status, ..
        } => (*depth, label, Some(*status), None),
    }
}

/// The sentence of an empty list: 12 px in `label-2`, 18 px in from the tree's edge and from its top (an 8 px padding and the sentence's 10).
pub(crate) fn draw_empty(ui: &Ui, d: &Design, tree: Rect, text: &str) {
    put(
        ui,
        tree.min.x + 18.0,
        tree.min.y + 18.0 + TEXT_NUDGE_Y,
        text,
        FontId::new(HINT_SIZE, weight_family(400)),
        d.label_2,
    );
}

/// "2 files changed   +7 −2": 11 px in `label-2`, under a 1 px rule at the list's foot, the totals at the right.
pub(crate) fn draw_summary(
    ui: &mut Ui,
    d: &Design,
    list: Rect,
    id: &'static str,
    text: &str,
    totals: Option<&(String, String)>,
) {
    let foot = Rect::from_min_max(Pos2::new(list.min.x, list.max.y - SUMMARY_HEIGHT), list.max);
    let node = ui.interact(foot, ui.id().with(id), Sense::hover());
    // 1. The rule is the summary's own top border.
    ui.painter().rect_filled(
        Rect::from_min_size(foot.min, Vec2::new(foot.width(), 1.0)),
        0.0,
        d.separator,
    );
    // 2. The text: 14 px in, 10 px padding under the rule.
    let cy = foot.min.y + 1.0 + 10.0 + 7.0;
    let font = FontId::new(STAT_FONT, weight_family(400));
    put(ui, foot.min.x + 14.0, cy, text, font, d.label_2);
    // 3. The totals, 14 px from the right edge.
    if let Some((added, removed)) = totals {
        let left = put_right(ui, foot.max.x - 14.0, cy, removed, d.danger);
        put_right(ui, left - TOTALS_GAP, cy, added, d.success);
        name(ui.ctx(), &node, &format!("{text} {added} {removed}"));
    } else {
        name(ui.ctx(), &node, text);
    }
    tag(ui.ctx(), &node, Some(id));
}

/// What the "Group files" menu did this frame.
pub(crate) enum GroupMenu {
    Open,
    Closed,
    Chosen(String),
}

/// The "Group files" menu under its button (`anchor`), above any dialog.
pub(crate) fn group_menu(ctx: &Context, id: &'static str, anchor: Rect, grouping: &Grouping) -> GroupMenu {
    check_menu(ctx, id, anchor, &menu_rows(grouping))
}

/// A menu of rows with check marks under its button, above any dialog.
pub(crate) fn check_menu(
    ctx: &Context,
    id: &'static str,
    anchor: Rect,
    entries: &[popover_menu::Entry],
) -> GroupMenu {
    let width = crate::commit_dialog::menu_width(ctx, entries);
    // 1. The popover's fill is translucent (the original blurs what is behind it, egui cannot): an opaque backing first, below it.
    let size = popover_menu::popover_size(width, entries);
    let origin = popover_menu::popover_origin(anchor, size, ctx.screen_rect().size());
    let backing = egui::LayerId::new(egui::Order::Debug, egui::Id::new(("popover-menu", id)));
    ctx.layer_painter(backing).rect_filled(
        Rect::from_min_size(origin, size),
        CornerRadius::same(popover_menu::RADIUS as u8),
        Design::of(ctx.style().visuals.dark_mode).content,
    );
    // 2. The rows.
    let order = egui::Order::Debug;
    let menu = popover_menu::show_ordered(ctx, id, anchor, width, entries, &mut [], false, order);
    match menu.chosen {
        Some(id) => GroupMenu::Chosen(id),
        None if menu.close => GroupMenu::Closed,
        None => GroupMenu::Open,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stat(added: i64, removed: i64) -> Stat {
        Stat {
            added: Some(added),
            removed: Some(removed),
        }
    }

    /// Spec `renderCount`: "A pure addition shows no "−0"; nothing at all when the count is unknown (binary, untracked)".
    #[test]
    fn a_count_of_nothing_is_not_shown() {
        assert_eq!(count(Some(7), '+').as_deref(), Some("+7"));
        assert_eq!(count(Some(0), '−'), None);
        assert_eq!(count(None, '+'), None);
    }

    /// Spec `renderSummary`: the sum of what the shown files report, a binary file adds nothing; both totals once any file has counts.
    #[test]
    fn the_totals_add_what_the_shown_files_report() {
        let stats: Stats = [
            ("a".to_owned(), stat(3, 0)),
            ("b".to_owned(), stat(2, 0)),
            ("binary".to_owned(), Stat::default()),
        ]
        .into();
        let of = |names: &[&str]| totals(names.iter().copied(), &stats);
        assert_eq!(of(&["a", "b", "binary"]), Some(("+5".into(), "−0".into())));
        assert_eq!(of(&["a"]), Some(("+3".into(), "−0".into())));
        assert_eq!(of(&["untracked"]), None);
        assert_eq!(of(&[]), None);
    }
}
