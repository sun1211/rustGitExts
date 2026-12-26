//! The lower pane under the revision grid: the tab strip and the selected tab's content (spec: `browse-window.tsx` bottom
//! split and `TabControl`, `commit-info.tsx`; numbers from `004-lower-tab-commit.layout.json` and `mac.css`).

use egui::{Color32, FontId, Pos2, Rect, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2};
use gx_feature_refs::{CommitDetails, RefsState};
use gx_kernel::{ReadView, SessionId};
use gx_links::links::{
    find_revision_links, parse_link_definitions, LinkContext, RevisionLink, LINK_DEFINITIONS_SETTING_KEY,
};
use gx_ui_kit::fonts::{designed_width, weight_family};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::grid_cells::{avatar_lane, paint_avatar, paint_pill, PillIcon};
use gx_ui_kit::widgets::segmented_tabs::{segmented_tabs, SegTab};

use crate::grid_model::{Pill, PillKind};
use crate::lower_model::{
    flow, format_full_date, full_message, header, listed, local_offset_seconds, message_parts, notes_of,
    show_all_link, uncommitted_text, Header, LowerTab,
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
    /// The tab that was chosen; [`LowerState::shown_tab`] is the one on show.
    pub tab: LowerTab,
    /// The commit's details are a pane beside the grid, so the lower pane has no Commit tab (the window keeps it up to date).
    pub info_beside: bool,
    /// The lower pane is hidden (the window keeps it up to date).
    pub hidden: bool,
    /// The Diff tab's filter, selected file and view options.
    pub diff: crate::diff_tab::DiffState,
    /// The File tree tab's listings, expanded folders and selection.
    pub tree: crate::file_tree_tab::TreeState,
    /// Delays the details request while the selection keeps moving.
    details_burst: crate::load_burst::LoadBurst,
    /// The commit whose details (describe and containing refs) were last requested.
    details_for: Option<String>,
    /// Where the Commit tab's context menu is open (its corner), if it is.
    menu: Option<Pos2>,
    /// The menu's two switches (`showAllBranches`, `showAllTags`): the "Contained in" rows list every name, not the first ten. They
    /// belong to the selected commit (`RevisionInfo` remounts per commit), so choosing another commit resets them.
    show_all_branches: bool,
    show_all_tags: bool,
    /// The parent or child whose chip was pressed: the grid goes there (the window takes it).
    pub go_to: Option<String>,
    /// The Edit notes dialog, while it is open.
    pub notes: Option<crate::notes_dialog::NotesState>,
}

impl LowerState {
    /// The file "File History…" and "Blame…" of the menu bar act on: the one selected in the Diff tab while that tab shows
    /// (`setSelectedFile`).
    pub fn selected_file(&self) -> Option<&str> {
        self.diff
            .selected
            .as_deref()
            .filter(|_| !self.hidden && self.shown_tab() == LowerTab::Diff)
    }

    /// Another tab was chosen; it is remembered (`layout.selectedTab`).
    pub fn choose_tab(&mut self, tab: LowerTab, out: &mut Vec<Intent>) {
        self.tab = tab;
        // The Commit tab's menu belongs to the Commit tab.
        self.menu = None;
        out.push(crate::browse_layout::remember(
            crate::browse_layout::TAB_KEY,
            serde_json::json!(crate::browse_layout::tab_name(tab)),
        ));
    }

    /// The tab on show: without a Commit tab the Diff tab stands in for it, and the choice is kept for when it is back.
    pub fn shown_tab(&self) -> LowerTab {
        match self.tab {
            LowerTab::Commit if self.info_beside => LowerTab::Diff,
            tab => tab,
        }
    }
}

/// The tab content's rectangle under the pane's top edge.
pub fn body_rect(pane: Rect) -> Rect {
    Rect::from_min_max(Pos2::new(pane.min.x, pane.min.y + BODY_OFFSET), pane.max)
}

/// The commit's details as a pane beside the grid (`.commit-info-pane`): the content colour and a 1 px line at its left.
pub fn info_pane(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    pane: Rect,
    primary: Option<&Primary>,
    state: &mut LowerState,
    out: &mut Vec<Intent>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    ui.painter().rect_filled(pane, 0.0, d.content);
    let border = Rect::from_min_size(pane.min, Vec2::new(1.0, pane.height()));
    ui.painter().rect_filled(border, 0.0, d.separator);
    let node = ui.interact(pane, ui.id().with("commit-info-pane"), Sense::hover());
    tag(ui.ctx(), &node, Some("commit-info-pane"));
    let body = Rect::from_min_max(Pos2::new(border.max.x, pane.min.y), pane.max);
    commit_info(ui, view, session, body, primary, state, out);
}

/// The pane: border, tab strip, and the selected tab's content. `primary` is the row the Commit and File tree tabs follow, `changes` what
/// the Diff tab shows.
#[allow(clippy::too_many_arguments)]
pub fn lower_pane(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    pane: Rect,
    primary: Option<&Primary>,
    changes: Option<&Primary>,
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
    let offered: Vec<LowerTab> = LowerTab::ALL
        .into_iter()
        .filter(|t| !(state.info_beside && *t == LowerTab::Commit))
        .collect();
    let shown = state.shown_tab();
    let tabs: Vec<SegTab<'_>> = offered
        .iter()
        .map(|t| SegTab {
            id: t.test_id(),
            title: t.title(),
            icon: t.icon(),
        })
        .collect();
    let selected = offered.iter().position(|t| *t == shown).unwrap_or(0);
    let (clicked, _) = segmented_tabs(ui, Pos2::new(pane.min.x, pane.min.y + 1.0), &tabs, selected);
    if let Some(index) = clicked {
        state.choose_tab(offered[index], out);
    }
    // 3. The tab's content.
    let body = body_rect(pane);
    // The pane beside the grid has the menu when the details are there.
    if state.tab != LowerTab::Commit && !state.info_beside {
        state.menu = None;
    }
    match state.shown_tab() {
        LowerTab::Commit => commit_info(ui, view, session, body, primary, state, out),
        LowerTab::Diff => crate::diff_tab::diff_tab(ui, view, session, body, changes, &mut state.diff, out),
        LowerTab::FileTree => {
            crate::file_tree_tab::file_tree_tab(ui, view, session, body, primary, &mut state.tree, out)
        }
    }
}

/// The dialogs the pane's tabs opened. They lie over the window whether or not the pane shows, so the window draws them itself.
pub fn dialogs(
    ui: &Ui,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut LowerState,
    out: &mut Vec<Intent>,
) {
    // 1. The Blame dialog opened from the File tree's header, the Diff tab's file menu or the menu bar.
    crate::blame_dialog::show(ui.ctx(), view, session, &mut state.tree.blame, out);
    // 2. The Edit notes dialog opened from the Commit tab's menu: once the note is saved the tab reads the details again, so the note
    //    shows under the message.
    if crate::notes_dialog::show(ui.ctx(), view, session, &mut state.notes, out)
        == crate::notes_dialog::After::Saved
    {
        state.details_for = None;
    }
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
fn chip(ui: &Ui, min: Pos2, text: &str, ink: Color32, ground: Color32) -> Rect {
    let font = FontId::monospace(13.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, ink);
    let rect = Rect::from_min_size(min, Vec2::new(galley.size().x + 2.0 * CHIP_PAD_X, CHIP_HEIGHT));
    ui.painter().rect_filled(rect, 4.0, ground);
    ui.painter().galley(
        Pos2::new(rect.min.x + CHIP_PAD_X, rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
    rect
}

/// A node the tests and the screen reader find, over `rect`.
fn node(ui: &Ui, rect: Rect, id: &'static str, label: &str) {
    let response = ui.interact(rect, ui.id().with(id), Sense::hover());
    tag(ui.ctx(), &response, Some(id));
    name(ui.ctx(), &response, label);
}

/// The Commit tab (`CommitInfo`): empty hint, the uncommitted rows' text, or a commit's header, message and refs, in a vertical scroll
/// (`.commit-info { overflow: auto }`): a note and the "Show all" rows make it longer than the pane. Another commit starts at the top
/// without being told to: its message, note and refs come with its details, so the content is short until they arrive and the area
/// takes its offset back to 0 (`nt_13` watches this; an explicit reset could not be told from it in any run).
fn commit_info(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    body: Rect,
    primary: Option<&Primary>,
    state: &mut LowerState,
    out: &mut Vec<Intent>,
) {
    let mut inner = ui.new_child(UiBuilder::new().id_salt("commit-info-inner").max_rect(body));
    ScrollArea::vertical()
        .id_salt("commit-info-scroll")
        .auto_shrink([false, false])
        .show(&mut inner, |ui| {
            // What scrolls out of the pane must not show: the area lets its content bleed 3 px past its edge (`clip_rect_margin`).
            ui.set_clip_rect(ui.clip_rect().intersect(body));
            // The content is drawn as if the tab began where the scrolled content does.
            let top = ui.cursor().min.y;
            let content = Rect::from_min_size(Pos2::new(body.min.x, top), body.size());
            let bottom = commit_info_content(ui, view, session, content, body, primary, state, out);
            // The CSS padding under the last block belongs to the scrolled height.
            ui.allocate_space(Vec2::new(body.width(), (bottom + INFO_PAD_Y - top).max(0.0)));
        });
}

/// The tab's blocks with the content's top-left corner at `body.min` (which scrolls); `visible` is the part of the pane showing it.
/// Returns where the last block ends.
#[allow(clippy::too_many_arguments)]
fn commit_info_content(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    body: Rect,
    visible: Rect,
    primary: Option<&Primary>,
    state: &mut LowerState,
    out: &mut Vec<Intent>,
) -> f32 {
    let d = Design::of(ui.visuals().dark_mode);
    let x = body.min.x + INFO_PAD_X;
    // 1. The tab's own node comes first so that what is drawn over it (links) takes the presses; a right click on it opens the menu
    //    (`onContextMenu` of `RevisionInfo`; the uncommitted rows have none).
    let surface = ui.interact(visible, ui.id().with("commit-info"), Sense::click());
    tag(ui.ctx(), &surface, Some("commit-info"));
    gx_ui_kit::widgets::a11y::silent(ui.ctx(), &surface);
    name(ui.ctx(), &surface, "");
    let is_commit = matches!(primary, Some(Primary::Commit { .. }));
    if !is_commit {
        state.menu = None;
    }
    if let (true, true, Some(at)) = (
        is_commit,
        surface.secondary_clicked(),
        surface.interact_pointer_pos(),
    ) {
        state.menu = Some(at);
    }
    match primary {
        // 2. Nothing selected.
        None | Some(Primary::Compare { .. }) => {
            put_text(
                ui,
                x,
                body.min.y + INFO_PAD_Y + 10.0,
                "Select a commit to see its details.",
                FontId::new(13.0, weight_family(400)),
                d.label_2,
            );
            body.min.y + INFO_PAD_Y + 20.0
        }
        // 3. The artificial rows.
        Some(Primary::Worktree(count)) => {
            uncommitted(ui, &d, body, uncommitted_text(false, *count));
            body.min.y + INFO_PAD_Y + 48.0
        }
        Some(Primary::Index(count)) => {
            uncommitted(ui, &d, body, uncommitted_text(true, *count));
            body.min.y + INFO_PAD_Y + 48.0
        }
        // 4. A commit: ask for its details once, then draw what is known.
        Some(Primary::Commit { revision, children }) => {
            let id = revision.object_id.as_str();
            if state.details_for.as_deref() != Some(id) && state.details_burst.pass(ui, id) {
                state.details_for = Some(id.to_owned());
                // Another commit: its own menu state, none of the last one's.
                state.menu = None;
                state.show_all_branches = false;
                state.show_all_tags = false;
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
            let mut pressed = None;
            let mut mail = false;
            let bottom = commit_header_and_message(
                ui,
                &d,
                body,
                &head,
                &message,
                details,
                revision.author.as_deref().unwrap_or_default().to_owned(),
                &mut pressed,
                &mut mail,
            );
            // The author's name is a mail link (`mailLink`); the command allows web and mail addresses only.
            if let (true, Some(email)) = (mail, &revision.author_email) {
                out.push(Intent::run(
                    "external.openExternal",
                    serde_json::json!({ "url": format!("mailto:{email}") }),
                ));
            }
            // The chips show short ids; the commit is the parent or child that starts with it.
            if let Some(short) = pressed {
                let parents = revision.parent_ids.iter().flatten().map(|id| id.as_str());
                state.go_to = parents
                    .chain(children.iter().map(String::as_str))
                    .find(|id| id.starts_with(&short))
                    .map(str::to_owned);
                ui.ctx().request_repaint();
            }
            // The note sits under the message card (nothing for a commit without one), then the refs.
            let mut next = bottom + INFO_GAP;
            if let Some(notes) = notes_of(loaded) {
                next = notes_block(ui, &d, body, next, notes) + INFO_GAP;
            }
            let refs = commit_refs(
                ui,
                &d,
                body,
                next,
                details,
                (state.show_all_branches, state.show_all_tags),
            );
            state.show_all_branches |= refs.more_branches;
            state.show_all_tags |= refs.more_tags;
            // "Links": what the person's revision link rules find in the message and in the branches holding the commit.
            let links = revision_links(view, &message, details);
            let link_top = if refs.bottom > next {
                refs.bottom + PILL_GAP
            } else {
                next
            };
            let bottom = links_row(ui, &d, body, link_top, &links, out).unwrap_or(refs.bottom);
            // 5. The menu, over everything.
            if let Some(at) = state.menu {
                match crate::commit_info_menu::show(
                    ui.ctx(),
                    at,
                    state.show_all_branches,
                    state.show_all_tags,
                ) {
                    crate::commit_info_menu::Outcome::Open => {}
                    crate::commit_info_menu::Outcome::Closed => state.menu = None,
                    crate::commit_info_menu::Outcome::Picked(pick) => {
                        state.menu = None;
                        let date = format_full_date(revision.author_unix_time, offset);
                        let copied = crate::commit_info_menu::copy_info_text(
                            revision.author.as_deref(),
                            revision.author_email.as_deref(),
                            &date,
                            id,
                            &message,
                        );
                        picked(ui.ctx(), view, session, state, pick, id, copied, out);
                    }
                }
            }
            bottom
        }
    }
}

/// The links the "Revision links" rules find for one commit (`useRevisionLinks`).
fn revision_links(view: &ReadView<'_>, message: &str, details: Option<&CommitDetails>) -> Vec<RevisionLink> {
    let stored = view
        .slice::<gx_feature_settings::SettingsState>()
        .and_then(|state| {
            state
                .settings()
                .values
                .get(LINK_DEFINITIONS_SETTING_KEY)
                .and_then(|value| value.as_str().map(str::to_owned))
        });
    let context = LinkContext {
        message: message.to_owned(),
        local_branches: details.map(|d| d.local_branches.clone()).unwrap_or_default(),
        remote_branches: details.map(|d| d.remote_branches.clone()).unwrap_or_default(),
    };
    find_revision_links(&parse_link_definitions(stored.as_deref()), &context)
}

/// The "Links" row: a caption and one link per match, wrapping like the ref rows. `None` when there is no link to show.
fn links_row(
    ui: &Ui,
    d: &Design,
    body: Rect,
    top: f32,
    links: &[RevisionLink],
    out: &mut Vec<Intent>,
) -> Option<f32> {
    if links.is_empty() {
        return None;
    }
    let left = body.min.x + INFO_PAD_X;
    let room = body.width() - 2.0 * INFO_PAD_X;
    let font = FontId::new(13.0, weight_family(400));
    let mut widths = vec![text_width(ui, "Links", &font)];
    widths.extend(links.iter().map(|link| text_width(ui, &link.caption, &font)));
    let placed = flow(&widths, room, PILL_GAP);
    let at = |i: usize| {
        let (line, x) = placed.items[i];
        (left + x, top + line as f32 * (PILL_LINE + PILL_GAP))
    };
    let (cx, cy) = at(0);
    put_text(ui, cx, cy + 10.0, "Links", font.clone(), d.label_2);
    for (i, link) in links.iter().enumerate() {
        let (x, y) = at(i + 1);
        put_text(ui, x, y + 10.0, &link.caption, font.clone(), d.accent);
        let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(widths[i + 1], PILL_LINE));
        let response = ui
            .interact(rect, ui.id().with(("commit-link", i)), Sense::click())
            // The address is shown before it is followed.
            .on_hover_text(&link.url)
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        tag(ui.ctx(), &response, Some("commit-info-link"));
        name(ui.ctx(), &response, &link.caption);
        if response.clicked() {
            // The system's browser opens it; the command allows web and mail addresses only.
            out.push(Intent::run(
                "external.openExternal",
                serde_json::json!({ "url": link.url }),
            ));
        }
    }
    let height = placed.lines as f32 * PILL_LINE + (placed.lines as f32 - 1.0) * PILL_GAP;
    Some(top + height)
}

/// What a row of the menu does for the commit `id`.
#[allow(clippy::too_many_arguments)]
fn picked(
    ctx: &egui::Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut LowerState,
    pick: crate::commit_info_menu::Pick,
    id: &str,
    info: String,
    out: &mut Vec<Intent>,
) {
    use crate::commit_info_menu::Pick;
    match pick {
        Pick::CopyInfo => ctx.copy_text(info),
        Pick::CopyLink => ctx.copy_text(id.to_owned()),
        Pick::ToggleBranches => state.show_all_branches = !state.show_all_branches,
        Pick::ToggleTags => state.show_all_tags = !state.show_all_tags,
        // The dialog reads the note afresh: it waits for the first details answer after it opened.
        Pick::AddNotes => {
            let answers = view
                .session::<RefsState>(session)
                .map_or(0, |refs| refs.details_answers());
            state.notes = Some(crate::notes_dialog::NotesState::new(id.to_owned(), answers));
            out.push(Intent::Run {
                id: "refs.commitDetails".into(),
                params: serde_json::json!({ "objectId": id }),
                repo: Some(session.0),
            });
        }
    }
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
    let y = body.min.y + INFO_PAD_Y + 38.0;
    let width = put_text(
        ui,
        x,
        y,
        &sentence,
        FontId::new(13.0, weight_family(400)),
        d.label_2,
    );
    // The sentence is a node of its own, so that it can be read.
    let rect = Rect::from_min_max(Pos2::new(x, y - 9.0), Pos2::new(x + width, y + 9.0));
    node(ui, rect, "commit-info-uncommitted", &sentence);
}

/// `text` cut into the lines it takes in `width`, at word ends (an empty text is one empty line).
fn wrapped(ui: &Ui, text: &str, font: &FontId, width: f32) -> Vec<String> {
    let galley = ui.painter().layout(
        text.to_owned(),
        font.clone(),
        Color32::PLACEHOLDER,
        width.max(1.0),
    );
    galley.rows.iter().map(|row| row.text()).collect()
}

/// A wrapping line of the header (`.cim-line { flex-wrap: wrap; gap: 4px 14px }`): where the next item goes.
struct Flow {
    left: f32,
    right: f32,
    x: f32,
    /// The middle of the line being filled.
    cy: f32,
}

impl Flow {
    /// A wrapped line's 18 px and the gap above it.
    const STEP: f32 = 18.0 + 4.0;

    /// Goes to a new line when `width` does not fit in this one (an item that starts a line stays there).
    fn make_room(&mut self, width: f32) {
        if self.x > self.left && self.x + width > self.right {
            self.x = self.left;
            self.cy += Self::STEP;
        }
    }

    /// Draws `text` as the next item; one wider than the whole line is itself cut into lines. Returns where it is.
    fn text(&mut self, ui: &Ui, text: &str, font: &FontId, color: Color32) -> Rect {
        self.make_room(text_width(ui, text, font));
        let start = Pos2::new(self.x, self.cy - 9.0);
        let mut width: f32 = 0.0;
        for (i, line) in wrapped(ui, text, font, self.right - self.x + 1.0)
            .iter()
            .enumerate()
        {
            if i > 0 {
                self.cy += 18.0;
            }
            width = width.max(put_text(ui, self.x, self.cy, line, font.clone(), color));
        }
        self.x += width + LINE_GAP;
        Rect::from_min_max(start, Pos2::new(start.x + width, self.cy + 9.0))
    }
}

/// The width of a hash chip.
fn chip_width(ui: &Ui, text: &str) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::monospace(13.0), Color32::PLACEHOLDER);
    galley.size().x + 2.0 * CHIP_PAD_X
}

/// The header (avatar, author, times, chips) and the message card; returns the card's bottom edge.
#[allow(clippy::too_many_arguments)]
fn commit_header_and_message(
    ui: &Ui,
    d: &Design,
    body: Rect,
    head: &Header,
    message: &str,
    details: Option<&CommitDetails>,
    author: String,
    pressed: &mut Option<String>,
    mail: &mut bool,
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
    // The branch pills keep their width at the right (`flex: none`); the lines wrap in what is left (`flex-wrap: wrap`).
    let pills = header_branches(ui, d, body, top, details);
    let mut line = Flow {
        left: left + INFO_AVATAR + INFO_AVATAR_GAP,
        right: pills - INFO_AVATAR_GAP,
        x: left + INFO_AVATAR + INFO_AVATAR_GAP,
        cy: top + 10.0,
    };
    let caption = FontId::new(13.0, weight_family(400));
    let rect = line.text(ui, &head.author, &FontId::new(14.0, weight_family(600)), d.accent);
    if head.email.is_some() {
        let link = ui
            .interact(rect, ui.id().with("commit-author"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        tag(ui.ctx(), &link, Some("commit-info-author"));
        gx_ui_kit::widgets::a11y::speak(ui.ctx(), &link, egui::accesskit::Role::Link, &head.author);
        *mail = link.clicked();
    }
    if let Some(email) = &head.email {
        let text = format!("<{email}>");
        let rect = line.text(ui, &text, &caption, d.label_2);
        node(ui, rect, "commit-info-email", &text);
    }
    line.text(
        ui,
        &format!("{} {}", head.caption, head.when),
        &caption,
        d.label_2,
    );
    if let Some(committer) = &head.committer {
        let text = format!("· committed by {committer} {}", head.committer_when);
        line.text(ui, &text, &caption, d.label_2);
    }
    // 2. The second line: Hash, Parents and Children chips. A label and its chips stay together.
    line.x = line.left;
    line.cy += 9.0 + LINE_SPACING + 8.5;
    let one = std::slice::from_ref(&head.hash);
    for (label, ids) in [
        ("Hash ", one),
        ("Parents ", head.parents.as_slice()),
        ("Children ", head.children.as_slice()),
    ] {
        if ids.is_empty() {
            continue;
        }
        let chips: f32 = ids.iter().map(|id| chip_width(ui, id) + 4.0).sum();
        line.make_room(text_width(ui, label, &caption) + chips - 4.0);
        line.x += put_text(ui, line.x, line.cy, label, caption.clone(), d.label_2);
        for id in ids {
            // More chips than one line holds go on in the next.
            line.make_room(chip_width(ui, id));
            let at = Pos2::new(line.x, line.cy - CHIP_HEIGHT / 2.0);
            let rect = if label == "Hash " {
                let rect = chip(ui, at, id, d.label_2, d.label_4);
                node(ui, rect, "commit-info-hash", id);
                rect
            } else {
                // A parent or a child is a link (`.chip-hash-link`): accent under the pointer, a click goes to the commit.
                let rect = Rect::from_min_size(at, Vec2::new(chip_width(ui, id), CHIP_HEIGHT));
                let response = ui.interact(rect, ui.id().with(("commit-info-go", label, id)), Sense::click());
                tag(ui.ctx(), &response, Some("commit-info-go"));
                name(ui.ctx(), &response, id);
                if response.clicked() {
                    *pressed = Some(id.clone());
                }
                let (ink, ground) = if response.hovered() {
                    (d.accent, d.accent_tint)
                } else {
                    (d.label_2, d.label_4)
                };
                chip(ui, at, id, ink, ground)
            };
            line.x = rect.max.x + 4.0;
        }
        line.x += LINE_GAP - 4.0;
    }
    let line2 = line.cy;
    // 3. The message card under the header; its lines wrap at the card's edge (`white-space: pre-wrap`).
    let card_top = top + INFO_AVATAR.max(line2 + 9.0 - top) + INFO_GAP;
    let (subject, rest) = message_parts(message);
    let subject_font = FontId::new(14.0, weight_family(600));
    let room = body.width() - 2.0 * (INFO_PAD_X + 1.0 + CARD_PAD_X);
    let subject = wrapped(ui, &subject, &subject_font, room);
    let rest: Vec<String> = rest
        .lines()
        .flat_map(|line| wrapped(ui, line, &caption, room))
        .collect();
    let subject_line = 14.0 * 1.45;
    let subject_h = subject.len() as f32 * subject_line;
    let rest_h = if rest.is_empty() {
        0.0
    } else {
        4.0 + rest.len() as f32 * 13.0 * 1.45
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
    for (i, line) in subject.iter().enumerate() {
        let y = card.min.y + 1.0 + CARD_PAD_Y + (i as f32 + 0.5) * subject_line;
        put_text(ui, text_x, y, line, subject_font.clone(), d.label);
    }
    for (i, line) in rest.iter().enumerate() {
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

/// The local branches the commit is the tip of, as pills on the header's right edge (up to three). Returns where they
/// start: the edge itself, and the gap, without any.
fn header_branches(ui: &Ui, d: &Design, body: Rect, top: f32, details: Option<&CommitDetails>) -> f32 {
    let mut right = body.max.x - INFO_PAD_X;
    let branches = details.map_or(&[][..], |d| d.local_branches.as_slice());
    if branches.is_empty() {
        return right + INFO_AVATAR_GAP;
    }
    let dark = ui.visuals().dark_mode;
    for branch in branches.iter().take(3).rev() {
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
    // The gap is between pills only.
    right + 6.0
}

/// One line of the notes block: 13 px text on the page's 1.35 line height.
const NOTES_LINE: f32 = 13.0 * 1.35;

/// The commit's note (`renderNotes`): "Notes:" in bold, then the text as it is in a monospace block, one line per line of the note.
/// `top` is where the block starts; returns where it ends.
fn notes_block(ui: &Ui, d: &Design, body: Rect, top: f32, notes: &str) -> f32 {
    let left = body.min.x + INFO_PAD_X;
    put_text(
        ui,
        left,
        top + NOTES_LINE / 2.0,
        "Notes:",
        FontId::new(13.0, weight_family(700)),
        d.label,
    );
    let mut y = top + NOTES_LINE;
    for line in notes.lines() {
        put_text(
            ui,
            left,
            y + NOTES_LINE / 2.0,
            line,
            FontId::monospace(13.0),
            d.label,
        );
        y += NOTES_LINE;
    }
    node(
        ui,
        Rect::from_min_max(Pos2::new(left, top), Pos2::new(body.max.x - INFO_PAD_X, y)),
        "commit-info-notes",
        notes,
    );
    y
}

/// The width `text` takes in `font`.
fn text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::PLACEHOLDER);
    designed_width(galley.size().x, font.size, ui.ctx().pixels_per_point())
}

/// What the refs rows ended with.
struct Refs {
    /// "[Show all]" of the branch rows (local or remote) was pressed.
    more_branches: bool,
    /// "[Show all]" of the tags row was pressed.
    more_tags: bool,
    /// Where the last row ends (the `top` it was given when it drew nothing).
    bottom: f32,
}

/// The height of a pill row's line, and the gap between the items of a row and between its lines (`.cim-pill-row { gap: 6px }`).
const PILL_LINE: f32 = 20.0;
const PILL_GAP: f32 = 6.0;

/// "Contained in" / "Remotes" / "Tags" pill rows, then "Derives from" with the describe chip (`renderMacContained`). A row lists ten
/// names unless its switch is on (`show_all`: branches, tags), with "[Show all]" after them when more were cut, and wraps to the next
/// line when the names pass the right edge.
fn commit_refs(
    ui: &Ui,
    d: &Design,
    body: Rect,
    top: f32,
    details: Option<&CommitDetails>,
    show_all: (bool, bool),
) -> Refs {
    let mut refs = Refs {
        more_branches: false,
        more_tags: false,
        bottom: top,
    };
    let Some(details) = details else {
        return refs;
    };
    let dark = ui.visuals().dark_mode;
    let left = body.min.x + INFO_PAD_X;
    let room = body.width() - 2.0 * INFO_PAD_X;
    let caption = FontId::new(13.0, weight_family(400));
    let mut y = top;
    // Per row: caption, names, the kind of pill, the row's test id and whether its switch is on. The remote branches go with the
    // branches' switch (`expandBranches` for both).
    let rows: [(&str, &[String], PillKind, &str, bool); 3] = [
        (
            "Contained in",
            &details.local_branches,
            PillKind::Branch,
            "commit-info-branches",
            show_all.0,
        ),
        (
            "Remotes",
            &details.remote_branches,
            PillKind::Remote,
            "commit-info-remote-branches",
            show_all.0,
        ),
        (
            "Tags",
            &details.tags,
            PillKind::Tag,
            "commit-info-tags",
            show_all.1,
        ),
    ];
    // 1. One row of pills per kind that has any.
    for (label, names, kind, test_id, all) in rows {
        if names.is_empty() {
            continue;
        }
        let shown = &names[..listed(names.len(), all)];
        let link = show_all_link(names.len(), all);
        let icon = if kind == PillKind::Tag {
            PillIcon::Tag
        } else {
            PillIcon::None
        };
        // 2. The items in order: the caption, the pills, the link; where each goes follows from their widths.
        let link_text = "[Show all]";
        let mut widths = vec![text_width(ui, label, &caption)];
        widths.extend(
            shown
                .iter()
                .map(|text| gx_ui_kit::widgets::grid_cells::pill_extent(ui, text, icon)),
        );
        if link {
            widths.push(text_width(ui, link_text, &caption));
        }
        let placed = flow(&widths, room, PILL_GAP);
        let at = |i: usize| {
            let (line, x) = placed.items[i];
            (left + x, y + line as f32 * (PILL_LINE + PILL_GAP))
        };
        let (cx, cy) = at(0);
        put_text(ui, cx, cy + 10.0, label, caption.clone(), d.label_2);
        for (i, text) in shown.iter().enumerate() {
            let (px, py) = at(i + 1);
            let pill = Pill {
                kind,
                text: text.clone(),
                current: false,
                family: None,
            };
            paint_pill(
                ui,
                Pos2::new(px, py + 1.0),
                text,
                icon,
                pill_colors(d, dark, &pill),
            );
        }
        if link {
            let (lx, ly) = at(widths.len() - 1);
            let width = *widths.last().unwrap_or(&0.0);
            put_text(ui, lx, ly + 10.0, link_text, caption.clone(), d.accent);
            let rect = Rect::from_min_size(Pos2::new(lx, ly), Vec2::new(width, PILL_LINE));
            // Each row's link is its own node; the remote row's has the local row's effect (both are the branches' switch).
            let id = match kind {
                PillKind::Tag => "commit-info-tags-show-all",
                PillKind::Remote => "commit-info-remote-branches-show-all",
                _ => "commit-info-branches-show-all",
            };
            let response = ui.interact(rect, ui.id().with(id), Sense::click());
            tag(ui.ctx(), &response, Some(id));
            name(ui.ctx(), &response, link_text);
            if response.clicked() {
                if kind == PillKind::Tag {
                    refs.more_tags = true;
                } else {
                    refs.more_branches = true;
                }
            }
        }
        // 3. A node for the whole row, named by the names it lists.
        let height = placed.lines as f32 * PILL_LINE + (placed.lines as f32 - 1.0) * PILL_GAP;
        node(
            ui,
            Rect::from_min_size(Pos2::new(left, y), Vec2::new(room, height)),
            test_id,
            &shown.join(", "),
        );
        y += height + PILL_GAP;
        refs.bottom = y - PILL_GAP;
    }
    // 4. "Derives from" and the describe chip.
    if let Some(describe) = &details.describe {
        let x = left + put_text(ui, left, y + 10.0, "Derives from", caption, d.label_2) + 6.0;
        chip(ui, Pos2::new(x, y + 1.5), describe, d.label_2, d.label_4);
        node(
            ui,
            Rect::from_min_size(Pos2::new(left, y), Vec2::new(room, PILL_LINE)),
            "commit-info-refs",
            describe,
        );
        refs.bottom = y + PILL_LINE;
    }
    refs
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
