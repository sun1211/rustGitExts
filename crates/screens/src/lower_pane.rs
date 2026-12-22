//! The lower pane under the revision grid: the tab strip and the selected tab's content (spec: `browse-window.tsx` bottom
//! split and `TabControl`, `commit-info.tsx`; numbers from `004-lower-tab-commit.layout.json` and `mac.css`).

use egui::{Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use gx_feature_refs::{CommitDetails, RefsState};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::{designed_width, weight_family};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::grid_cells::{avatar_lane, paint_avatar, paint_pill, PillIcon};
use gx_ui_kit::widgets::segmented_tabs::{segmented_tabs, SegTab};

use crate::grid_model::{Pill, PillKind};
use crate::lower_model::{
    full_message, header, local_offset_seconds, message_parts, uncommitted_text, Header, LowerTab,
};
use crate::revision_grid::{pill_colors, Primary};
use crate::Intent;

/// The pane's height under the grid (the split's fixed panel).
pub const LOWER_HEIGHT: f32 = 300.0;
/// Where the tab content starts under the pane's top edge: 1 px border, 4 px margin, 30 px track, 4 px margin.
pub const BODY_OFFSET: f32 = 1.0 + 4.0 + 30.0 + 4.0;
/// The commit info's padding (`.commit-info-mac`: 14px 20px) and the gap between its blocks.
const INFO_PAD_X: f32 = 20.0;
const INFO_PAD_Y: f32 = 14.0;
const INFO_GAP: f32 = 10.0;
/// The avatar's diameter and the gap after it (`.cim-header`).
const INFO_AVATAR: f32 = 34.0;
const INFO_AVATAR_GAP: f32 = 12.0;
/// Space between items of one header line (`.cim-line` column gap) and between lines.
const LINE_GAP: f32 = 14.0;
const LINE_SPACING: f32 = 6.0;
/// The hash chip: padding 1px 6px, 4 px radius, 13 px mono (`.chip-hash`).
const CHIP_PAD_X: f32 = 6.0;
const CHIP_HEIGHT: f32 = 17.0;
/// The message card (`.cim-message`): padding 10px 12px, line height 1.45, 1 px border, 8 px radius.
const CARD_PAD_X: f32 = 12.0;
const CARD_PAD_Y: f32 = 10.0;
const CARD_RADIUS: f32 = 8.0;

/// UI-only state of the lower pane.
#[derive(Clone, Debug, Default)]
pub struct LowerState {
    pub tab: LowerTab,
    /// The Diff tab's filter, selected file and view options.
    pub diff: crate::diff_tab::DiffState,
    /// The File tree tab's listings, expanded folders and selection.
    pub tree: crate::file_tree_tab::TreeState,
    /// The commit whose details (describe and containing refs) were last requested.
    details_for: Option<String>,
}

/// The tab content's rectangle under the pane's top edge.
pub fn body_rect(pane: Rect) -> Rect {
    Rect::from_min_max(Pos2::new(pane.min.x, pane.min.y + BODY_OFFSET), pane.max)
}

/// The pane: border, tab strip, and the selected tab's content.
pub fn lower_pane(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    pane: Rect,
    primary: Option<&Primary>,
    state: &mut LowerState,
    out: &mut Vec<Intent>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    // 1. The pane's own surface and its top border (the split's handle is drawn by the window).
    ui.painter().rect_filled(pane, 0.0, d.content);
    let border = Rect::from_min_size(pane.min, Vec2::new(pane.width(), 1.0));
    ui.painter().rect_filled(border, 0.0, d.separator);
    let node = ui.interact(pane, ui.id().with("lower-tabs"), Sense::hover());
    tag(ui.ctx(), &node, Some("lower-tabs"));
    // 2. The strip; a click changes the tab.
    let tabs: Vec<SegTab<'_>> = LowerTab::ALL
        .iter()
        .map(|t| SegTab {
            id: t.test_id(),
            title: t.title(),
            icon: t.icon(),
        })
        .collect();
    let selected = LowerTab::ALL.iter().position(|t| *t == state.tab).unwrap_or(0);
    let (clicked, _) = segmented_tabs(ui, Pos2::new(pane.min.x, pane.min.y + 1.0), &tabs, selected);
    if let Some(index) = clicked {
        state.tab = LowerTab::ALL[index];
        // The selected tab is remembered (`layout.selectedTab`).
        out.push(crate::browse_layout::remember(
            crate::browse_layout::TAB_KEY,
            serde_json::json!(crate::browse_layout::tab_name(state.tab)),
        ));
    }
    // 3. The tab's content.
    let body = body_rect(pane);
    match state.tab {
        LowerTab::Commit => commit_info(ui, view, session, body, primary, state, out),
        LowerTab::Diff => crate::diff_tab::diff_tab(ui, view, session, body, primary, &mut state.diff, out),
        LowerTab::FileTree => {
            crate::file_tree_tab::file_tree_tab(ui, view, session, body, primary, &mut state.tree, out)
        }
    }
    // 4. The Blame dialog opened from the File tree's header lies over the window, whatever the pane shows now.
    crate::blame_dialog::show(ui.ctx(), view, session, &mut state.tree.blame, out);
}

/// Draws `text` with its left edge at `x`, centred on `cy`; returns the width the design gives it.
fn put_text(ui: &Ui, x: f32, cy: f32, text: &str, font: FontId, color: Color32) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), color);
    let width = designed_width(galley.size().x, font.size, ui.ctx().pixels_per_point());
    ui.painter()
        .galley(Pos2::new(x, cy - galley.size().y / 2.0), galley, color);
    width
}

/// A hash chip (`.chip-hash`) with its top-left corner at `min`; returns its rectangle.
fn chip(ui: &Ui, d: &Design, min: Pos2, text: &str) -> Rect {
    let font = FontId::monospace(13.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, d.label_2);
    let rect = Rect::from_min_size(min, Vec2::new(galley.size().x + 2.0 * CHIP_PAD_X, CHIP_HEIGHT));
    ui.painter().rect_filled(rect, 4.0, d.label_4);
    ui.painter().galley(
        Pos2::new(rect.min.x + CHIP_PAD_X, rect.center().y - galley.size().y / 2.0),
        galley,
        d.label_2,
    );
    rect
}

/// A node the tests and the screen reader find, over `rect`.
fn node(ui: &Ui, rect: Rect, id: &'static str, label: &str) {
    let response = ui.interact(rect, ui.id().with(id), Sense::hover());
    tag(ui.ctx(), &response, Some(id));
    name(ui.ctx(), &response, label);
}

/// The Commit tab (`CommitInfo`): empty hint, the uncommitted rows' text, or a commit's header, message and refs.
fn commit_info(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    body: Rect,
    primary: Option<&Primary>,
    state: &mut LowerState,
    out: &mut Vec<Intent>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    let x = body.min.x + INFO_PAD_X;
    match primary {
        // 1. Nothing selected.
        None => {
            put_text(
                ui,
                x,
                body.min.y + INFO_PAD_Y + 10.0,
                "Select a commit to see its details.",
                FontId::new(13.0, weight_family(400)),
                d.label_2,
            );
        }
        // 2. The artificial rows.
        Some(Primary::Worktree(count)) => uncommitted(ui, &d, body, uncommitted_text(false, *count)),
        Some(Primary::Index(count)) => uncommitted(ui, &d, body, uncommitted_text(true, *count)),
        // 3. A commit: ask for its details once, then draw what is known.
        Some(Primary::Commit { revision, children }) => {
            let id = revision.object_id.as_str();
            if state.details_for.as_deref() != Some(id) {
                state.details_for = Some(id.to_owned());
                out.push(Intent::Run {
                    id: "refs.commitDetails".into(),
                    params: serde_json::json!({ "objectId": id }),
                    repo: Some(session.0),
                });
            }
            let details = view
                .session::<RefsState>(session)
                .and_then(|s| s.details())
                .filter(|details| details.object_id == id);
            let offset = local_offset_seconds(revision.author_unix_time);
            let head = header(revision, children, offset);
            let loaded = details.and_then(|details| details.revision.as_ref());
            let message = full_message(revision, loaded);
            let bottom = commit_header_and_message(
                ui,
                &d,
                body,
                &head,
                &message,
                details,
                revision.author.clone().unwrap_or_default(),
            );
            commit_refs(ui, &d, body, bottom + INFO_GAP, details);
        }
    }
    node(ui, body, "commit-info", "");
}

/// The working-tree and index rows' text.
fn uncommitted(ui: &Ui, d: &Design, body: Rect, (title, sentence): (String, String)) {
    let x = body.min.x + INFO_PAD_X;
    put_text(
        ui,
        x,
        body.min.y + INFO_PAD_Y + 10.0,
        &title,
        FontId::new(14.0, weight_family(600)),
        d.label,
    );
    put_text(
        ui,
        x,
        body.min.y + INFO_PAD_Y + 38.0,
        &sentence,
        FontId::new(13.0, weight_family(400)),
        d.label_2,
    );
}

/// The header (avatar, author, times, chips) and the message card; returns the card's bottom edge.
fn commit_header_and_message(
    ui: &Ui,
    d: &Design,
    body: Rect,
    head: &Header,
    message: &str,
    details: Option<&CommitDetails>,
    author: String,
) -> f32 {
    let top = body.min.y + INFO_PAD_Y;
    let left = body.min.x + INFO_PAD_X;
    // 1. The avatar and the first line: author link, e-mail, "committed <date>" (and the committer when it differs).
    paint_avatar(
        ui.painter(),
        Pos2::new(left + INFO_AVATAR / 2.0, top + INFO_AVATAR / 2.0),
        INFO_AVATAR,
        &author,
        d.lane[avatar_lane(&author)],
    );
    let meta_x = left + INFO_AVATAR + INFO_AVATAR_GAP;
    let line1 = top + 10.0;
    let mut x = meta_x;
    x += put_text(
        ui,
        x,
        line1,
        &head.author,
        FontId::new(14.0, weight_family(600)),
        d.accent,
    ) + LINE_GAP;
    if let Some(email) = &head.email {
        let text = format!("<{email}>");
        let width = put_text(
            ui,
            x,
            line1,
            &text,
            FontId::new(13.0, weight_family(400)),
            d.label_2,
        );
        node(
            ui,
            Rect::from_min_size(Pos2::new(x, line1 - 9.0), Vec2::new(width, 18.0)),
            "commit-info-email",
            &text,
        );
        x += width + LINE_GAP;
    }
    let when = format!("{} {}", head.caption, head.when);
    x += put_text(
        ui,
        x,
        line1,
        &when,
        FontId::new(13.0, weight_family(400)),
        d.label_2,
    ) + LINE_GAP;
    if let Some(committer) = &head.committer {
        let text = format!("· committed by {committer} {}", head.committer_when);
        put_text(
            ui,
            x,
            line1,
            &text,
            FontId::new(13.0, weight_family(400)),
            d.label_2,
        );
    }
    // 2. The second line: Hash, Parents and Children chips.
    let line2 = line1 + 9.0 + LINE_SPACING + 8.5;
    let caption = FontId::new(13.0, weight_family(400));
    let mut x = meta_x;
    x += put_text(ui, x, line2, "Hash ", caption.clone(), d.label_2);
    let hash = chip(ui, d, Pos2::new(x, line2 - CHIP_HEIGHT / 2.0), &head.hash);
    node(ui, hash, "commit-info-hash", &head.hash);
    x = hash.max.x + LINE_GAP;
    for (label, ids) in [("Parents", &head.parents), ("Children", &head.children)] {
        if ids.is_empty() {
            continue;
        }
        x += put_text(ui, x, line2, &format!("{label} "), caption.clone(), d.label_2);
        for id in ids {
            x = chip(ui, d, Pos2::new(x, line2 - CHIP_HEIGHT / 2.0), id).max.x + 4.0;
        }
        x += LINE_GAP - 4.0;
    }
    // 3. The branches the commit is the tip of, right-aligned in the header.
    header_branches(ui, d, body, top, details);
    // 4. The message card under the header.
    let card_top = top + INFO_AVATAR.max(line2 + 9.0 - top) + INFO_GAP;
    let (subject, rest) = message_parts(message);
    let body_lines = rest.lines().count().max(usize::from(!rest.is_empty())) as f32;
    let subject_h = 14.0 * 1.45;
    let rest_h = if rest.is_empty() {
        0.0
    } else {
        4.0 + body_lines * 13.0 * 1.45
    };
    let card = Rect::from_min_size(
        Pos2::new(left, card_top),
        Vec2::new(
            body.width() - 2.0 * INFO_PAD_X,
            2.0 * (1.0 + CARD_PAD_Y) + subject_h + rest_h,
        ),
    );
    ui.painter().rect(
        card,
        CARD_RADIUS,
        d.content,
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
    let text_x = card.min.x + 1.0 + CARD_PAD_X;
    let subject_y = card.min.y + 1.0 + CARD_PAD_Y + subject_h / 2.0;
    put_text(
        ui,
        text_x,
        subject_y,
        &subject,
        FontId::new(14.0, weight_family(600)),
        d.label,
    );
    for (i, line) in rest.lines().enumerate() {
        let y = card.min.y + 1.0 + CARD_PAD_Y + subject_h + 4.0 + (i as f32 + 0.5) * 13.0 * 1.45;
        put_text(
            ui,
            text_x,
            y,
            line,
            FontId::new(13.0, weight_family(400)),
            d.label_2,
        );
    }
    node(ui, card, "commit-info-message", message);
    card.max.y
}

/// The local branches the commit is the tip of, as pills on the header's right edge (up to three).
fn header_branches(ui: &Ui, d: &Design, body: Rect, top: f32, details: Option<&CommitDetails>) {
    let Some(details) = details else {
        return;
    };
    let dark = ui.visuals().dark_mode;
    let mut right = body.max.x - INFO_PAD_X;
    for branch in details.local_branches.iter().take(3).rev() {
        let pill = Pill {
            kind: PillKind::Branch,
            text: branch.clone(),
            current: false,
            family: None,
        };
        let width = gx_ui_kit::widgets::grid_cells::pill_extent(ui, branch, PillIcon::None);
        right -= width;
        paint_pill(
            ui,
            Pos2::new(right, top),
            branch,
            PillIcon::None,
            pill_colors(d, dark, &pill),
        );
        right -= 6.0;
    }
}

/// "Contained in" / "Remotes" / "Tags" pill rows, then "Derives from" with the describe chip (`renderMacContained`).
fn commit_refs(ui: &Ui, d: &Design, body: Rect, top: f32, details: Option<&CommitDetails>) {
    let Some(details) = details else {
        return;
    };
    let dark = ui.visuals().dark_mode;
    let left = body.min.x + INFO_PAD_X;
    let caption = FontId::new(13.0, weight_family(400));
    let mut y = top;
    let rows: [(&str, &[String], PillKind); 3] = [
        ("Contained in", &details.local_branches, PillKind::Branch),
        ("Remotes", &details.remote_branches, PillKind::Remote),
        ("Tags", &details.tags, PillKind::Tag),
    ];
    // 1. One row of pills per kind that has any (the first three of each).
    for (label, names, kind) in rows {
        if names.is_empty() {
            continue;
        }
        let mut x = left + put_text(ui, left, y + 10.0, label, caption.clone(), d.label_2) + 6.0;
        for text in names.iter().take(3) {
            let icon = if kind == PillKind::Tag {
                PillIcon::Tag
            } else {
                PillIcon::None
            };
            let pill = Pill {
                kind,
                text: text.clone(),
                current: false,
                family: None,
            };
            x += paint_pill(ui, Pos2::new(x, y + 1.0), text, icon, pill_colors(d, dark, &pill)) + 6.0;
        }
        y += 20.0 + 6.0;
    }
    // 2. "Derives from" and the describe chip.
    if let Some(describe) = &details.describe {
        let x = left + put_text(ui, left, y + 10.0, "Derives from", caption, d.label_2) + 6.0;
        chip(ui, d, Pos2::new(x, y + 1.5), describe);
        node(
            ui,
            Rect::from_min_size(
                Pos2::new(left, y),
                Vec2::new(body.width() - 2.0 * INFO_PAD_X, 20.0),
            ),
            "commit-info-refs",
            describe,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Reference dump 004: `lower-tabs` 261,473 1019x300 and `commit-info` 261,512 1019x261: the content starts 39 px under the
    // pane's top (1 px border, 4 px margin, the 30 px track, 4 px margin).
    #[test]
    fn the_body_starts_thirty_nine_pixels_under_the_panes_top() {
        let pane = Rect::from_min_size(Pos2::new(261.0, 473.0), Vec2::new(1019.0, 300.0));
        let body = body_rect(pane);
        assert_eq!(
            body,
            Rect::from_min_size(Pos2::new(261.0, 512.0), Vec2::new(1019.0, 261.0))
        );
    }
}
