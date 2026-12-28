//! The native revision grid: the header, the 32 px rows with the graph column, the message cell (ref pills and subject), the
//! author, date and id cells. The numbers come from the Electron reference (`003-browse-commit-selected.layout.json` and the
//! picture) and from `mac.css` / `styles.css`; each is named where it is used.

use std::collections::{BTreeSet, HashMap};

use egui::epaint::{CubicBezierShape, PathStroke};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape as EShape, Stroke, StrokeKind, Ui, Vec2,
};
use gx_feature_refs::RefsState;
use gx_feature_revisions::{Page, RevisionsState};
use gx_feature_status::StatusState;
use gx_git_model::models::misc::BranchTracking;
use gx_git_model::models::refs::{GitRef, RefKind};
use gx_git_model::models::repo_state::RepoState;
use gx_git_model::models::revision::GitRevision;
use gx_git_model::models::status::StagedStatus;
use gx_graph::{
    GraphCommit, GraphDecorationsInput, GraphSpanGap, IncrementalGraphDecorations, BRANCH_FAMILIES,
    DEFAULT_GRAPH_COLOR_COUNT,
};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::{css_color, token_rgba, Design};
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::grid_cells::{
    avatar_lane, badge_extent, paint_avatar, paint_badge, paint_pill, pill_extent as kit_pill_extent,
    PillColors, PillIcon, AVATAR_SIZE, PILLS_GAP, PILL_HEIGHT, SUBJECT_GAP,
};
use gx_ui_kit::widgets::sidebar::ellipsize;
use gx_ui_kit::widgets::virtual_grid::{click_selection, navigate};

use crate::graph_paint::{
    column_width, head_line, lanes_needed, row_shapes, span_gap, GraphRows, Ink, NodeKind, NodeStyle,
    RowGraph, Shape, Spans, DOT_RADIUS, HEAD_RING, HOLLOW_DASH, LINE_WIDTH,
};
use crate::grid_model::{
    is_authored, is_dimmed, pills, plan_rows, pseudo_caption, relative_date, short_id, until_date_changes,
    Pill, PillKind, RowSlot, INDEX_ROW_ID, WORK_TREE_ROW_ID,
};
use crate::lower_model::children_of;
use crate::Intent;

/// The lower pane's default height (`lower-tabs` is 300 px high in the reference window); it is the split's fixed panel.
pub const DEFAULT_BOTTOM_HEIGHT: f32 = 300.0;
/// The grid's smallest height (`minFirst={120}` of the bottom split).
pub const MIN_GRID_HEIGHT: f32 = 120.0;
/// The lower pane's smallest height (`minSecond={100}`).
pub const MIN_BOTTOM_HEIGHT: f32 = 100.0;
/// The 1 px splitter between the grid and the lower pane.
pub const SPLITTER: f32 = 1.0;
/// The header's height without its 1 px bottom border.
pub const HEADER_HEIGHT: f32 = 29.0;
/// The header's bottom border.
pub const HEADER_BORDER: f32 = 1.0;
/// One row.
pub const ROW_HEIGHT: f32 = 32.0;
/// Left and right padding of a cell (`.ui-grid-cell`).
pub const CELL_PAD: f32 = 10.0;
/// The message cell's left padding (`.ui-grid-cell-message`).
pub const MESSAGE_PAD: f32 = 2.0;
/// Gap between the avatar and the author's name.
pub const AUTHOR_GAP: f32 = 6.0;

/// The widths of the columns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnWidths {
    /// The graph follows its lanes until the person gives it a width.
    pub graph: Option<f32>,
    pub message: f32,
    pub author: f32,
    pub date: f32,
    pub id: f32,
}

impl Default for ColumnWidths {
    /// The design's widths (`MAC_DEFAULT_WIDTHS`: Author 110, Date 100, ID 70, message 500).
    fn default() -> Self {
        Self {
            graph: None,
            message: 500.0,
            author: 110.0,
            date: 100.0,
            id: 70.0,
        }
    }
}

/// The columns side by side, each as a rectangle of the grid's height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnRects {
    pub graph: Rect,
    pub message: Rect,
    pub author: Rect,
    pub date: Rect,
    pub id: Rect,
}

/// Places the columns left to right from the grid's left edge.
pub fn column_rects(grid: Rect, graph_width: f32, widths: &ColumnWidths) -> ColumnRects {
    // Each column starts where the one before it ends and spans the grid's height.
    let mut x = grid.min.x;
    let mut next = |width: f32| {
        let rect = Rect::from_min_max(egui::pos2(x, grid.min.y), egui::pos2(x + width, grid.max.y));
        x += width;
        rect
    };
    ColumnRects {
        graph: next(graph_width),
        message: next(widths.message),
        author: next(widths.author),
        date: next(widths.date),
        id: next(widths.id),
    }
}

/// The 1 px column cues in the header, one at the right edge of each column (`.ui-grid-resize::after`: 8 px from the top and
/// bottom of the 29 px header, 1 px wide, inside the last pixel of the column).
pub fn header_cues(columns: &ColumnRects, grid: Rect) -> Vec<Rect> {
    [
        columns.graph,
        columns.message,
        columns.author,
        columns.date,
        columns.id,
    ]
    .iter()
    .filter(|column| column.width() > 0.0)
    .map(|column| {
        Rect::from_min_max(
            egui::pos2(column.max.x - 1.0, grid.min.y + 8.0),
            egui::pos2(column.max.x, grid.min.y + HEADER_HEIGHT - 8.0),
        )
    })
    .collect()
}

/// Where the rows start: under the header and its border.
pub fn body_top(grid: Rect) -> f32 {
    grid.min.y + HEADER_HEIGHT + HEADER_BORDER
}

/// The rectangle of row `index` when the list is scrolled by `scroll` px; as wide as the grid.
pub fn row_rect(grid: Rect, index: usize, scroll: f32) -> Rect {
    let top = body_top(grid) + index as f32 * ROW_HEIGHT - scroll;
    Rect::from_min_size(egui::pos2(grid.min.x, top), Vec2::new(grid.width(), ROW_HEIGHT))
}

/// The height the grid takes of a content area `content_height` high when the lower pane (the fixed panel) is `bottom_height`:
/// what is left after it and the 1 px splitter, within the split's minimums.
pub fn grid_height(content_height: f32, bottom_height: f32) -> f32 {
    // 1. What is left after the fixed lower pane and the splitter; 2. never below the grid's minimum, never so tall that the
    // lower pane drops under its own minimum.
    let left = content_height - bottom_height - SPLITTER;
    let most = content_height - MIN_BOTTOM_HEIGHT - SPLITTER;
    left.min(most).max(MIN_GRID_HEIGHT)
}

/// The split's 1 px handle: the full width of `content`, directly under the grid (spec: picture 002, the rule at y 472).
pub fn splitter_rect(content: Rect, bottom_height: f32) -> Rect {
    // 1. It starts where the grid ends (the grid is as tall as `grid_height` says).
    let top = content.min.y + grid_height(content.height(), bottom_height);
    Rect::from_min_size(
        egui::pos2(content.min.x, top),
        Vec2::new(content.width(), SPLITTER),
    )
}

/// What fills a row's background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowTint {
    /// The selection tint.
    Selected,
    /// The faint accent of a commit by the configured `user.email`.
    Authored,
    /// The faint stripe of every other row.
    Alternate,
    Plain,
}

/// Which background a row gets (`getRowClassName`): a selected row keeps the selection colour; otherwise "authored" wins over the
/// stripe of the even rows.
pub fn row_tint(selected: bool, authored: bool, index: usize, alternate: bool) -> RowTint {
    if selected {
        return RowTint::Selected;
    }
    if authored {
        return RowTint::Authored;
    }
    // The original stripes the even rows (index 0, 2, ...).
    if alternate && index.is_multiple_of(2) {
        return RowTint::Alternate;
    }
    RowTint::Plain
}

/// The opacity of a row's text cells: commits outside the active branch fade to half, 0.85 while selected.
pub fn text_alpha(dimmed: bool, selected: bool) -> f32 {
    match (dimmed, selected) {
        (false, _) => 1.0,
        (true, false) => 0.5,
        (true, true) => 0.85,
    }
}

/// Where the pills and the subject of a message cell start.
#[derive(Clone, Debug, PartialEq)]
pub struct MessageLayout {
    pub pill_x: Vec<f32>,
    pub subject_x: f32,
}

/// Lays out pills of the given widths from `origin_x`, 3 px apart, and the subject 4 px after the last one.
pub fn message_layout(origin_x: f32, pill_widths: &[f32]) -> MessageLayout {
    let mut x = origin_x;
    let mut pill_x = Vec::with_capacity(pill_widths.len());
    for (index, width) in pill_widths.iter().enumerate() {
        // 3 px between two pills (`.ref-labels { gap: 3px }`).
        if index > 0 {
            x += PILLS_GAP;
        }
        pill_x.push(x);
        x += width;
    }
    // The subject follows the last pill by 4 px (`.grid-message { gap: 4px }`).
    let subject_x = if pill_widths.is_empty() {
        origin_x
    } else {
        x + SUBJECT_GAP
    };
    MessageLayout { pill_x, subject_x }
}

/// The author cell: the avatar's left edge and the name's left edge.
pub fn author_layout(cell: Rect) -> (f32, f32) {
    let avatar = cell.min.x + CELL_PAD;
    (avatar, avatar + AVATAR_SIZE + AUTHOR_GAP)
}

// ---------------------------------------------------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------------------------------------------------

/// The highlight pass and the spread lane changes of one loaded page, kept until the page, HEAD or the pseudo rows change.
#[derive(Clone, Debug, Default)]
struct Decorations {
    seq: u64,
    head: Option<String>,
    /// How many pseudo rows there were.
    pseudo: usize,
    /// Which rows are outside the active branch, the lanes in use and the lane changes spread over rows; a longer page only adds to it.
    pass: IncrementalGraphDecorations,
    gap: Option<GraphSpanGap>,
}

/// What the lower pane shows: the first selected row, with the facts its panels need.
#[derive(Clone, Debug, PartialEq)]
pub enum Primary {
    /// A commit, with the ids of the loaded commits that name it as a parent.
    Commit {
        revision: Box<GitRevision>,
        children: Vec<String>,
    },
    /// The working-tree row with its changed-file count.
    Worktree(usize),
    /// The staged row with its changed-file count.
    Index(usize),
    /// Two commits, for the Diff tab: what changed going from the first picked to the second.
    Compare { from: String, to: String },
}

/// The selected ids in the order they were picked (`selectedIds`): what is still selected keeps its place, what is new comes after it in
/// grid order. A range starts over in grid order: its caller empties `order` first.
pub fn pick_order(
    order: &[String],
    selected: &BTreeSet<String>,
    grid: impl Iterator<Item = String>,
) -> Vec<String> {
    let mut next: Vec<String> = order
        .iter()
        .filter(|id| selected.contains(*id))
        .cloned()
        .collect();
    // The rows are looked through only while a picked one has no place yet.
    let mut rest = grid.filter(|id| selected.contains(id));
    while next.len() < selected.len() {
        let Some(id) = rest.next() else { break };
        if !next.contains(&id) {
            next.push(id);
        }
    }
    next
}

/// A Refresh waiting for its reload: what the selection was when it started and which page was on screen
/// (`refreshAndFocusHead` in `browse-window.tsx`).
#[derive(Clone, Debug, PartialEq)]
pub struct HeadJump {
    selection_at_start: BTreeSet<String>,
    seq_at_start: u64,
}

/// What a waiting Refresh does with the page on screen now.
#[derive(Clone, Debug, PartialEq)]
pub enum JumpOutcome {
    /// The reload it asked for has not arrived: keep waiting.
    Wait,
    /// Select this row (HEAD's).
    Select(String),
    /// Nothing to do any more: the user picked something else, or there is no HEAD row.
    Drop,
}

impl HeadJump {
    /// A Refresh that starts now, with `selected` picked and page `seq` on screen.
    pub fn new(selected: &BTreeSet<String>, seq: u64) -> Self {
        Self {
            selection_at_start: selected.clone(),
            seq_at_start: seq,
        }
    }

    /// Decides from the current selection, the page on screen and HEAD's row id.
    pub fn outcome(&self, selected: &BTreeSet<String>, seq: u64, head_row: Option<&str>) -> JumpOutcome {
        // 1. The reload the Refresh asked for is a newer page; jumping on the old rows would land on the old HEAD.
        if seq <= self.seq_at_start {
            return JumpOutcome::Wait;
        }
        // 2. A row the user picked meanwhile must not be taken away from them.
        if *selected != self.selection_at_start {
            return JumpOutcome::Drop;
        }
        // 3. HEAD's row, when the page has one.
        head_row.map_or(JumpOutcome::Drop, |id| JumpOutcome::Select(id.to_owned()))
    }
}

/// UI-only state of the native grid.
#[derive(Clone, Debug, Default)]
pub struct GridState {
    /// A Refresh waiting for its reload (set by the window when the toolbar's Refresh is pressed).
    pub head_jump: Option<HeadJump>,
    /// The last picked row, kept up to date by the grid every frame (the lower pane reads it).
    pub primary: Option<Primary>,
    /// The selected rows, by row id (a commit's object id, or one of the two artificial ids).
    pub selected: BTreeSet<String>,
    /// The selected ids in the order they were picked, and the commits among them.
    order: Vec<String>,
    pub commits: Vec<String>,
    /// The first picked commit: what the menu bar's commands act on.
    first_commit: Option<Box<GitRevision>>,
    /// What the Diff tab shows.
    pub changes: Option<Primary>,
    /// The row an arrow key went to: it is scrolled into view, no further than needed.
    follow_key: Option<usize>,
    /// The row of the last plain click, where a shift-click range starts.
    anchor: Option<usize>,
    /// The columns' widths and where the grid is scrolled to sideways.
    pub sizing: crate::grid_columns::Sizing,
    /// The row that was double-clicked, until the window has done what that asks for.
    pub activated: Option<Activated>,
    /// The columns the View menu shows (the window keeps it up to date).
    pub columns: gx_menu_model::MenuColumns,
    decorations: Option<Decorations>,
    /// Sessions whose HEAD row was selected when their history first arrived.
    head_selected: BTreeSet<u64>,
    /// Sessions whose HEAD was looked for beyond the first page.
    head_looked_for: BTreeSet<u64>,
    /// What each session remembers to follow HEAD (`crate::head_jump`).
    follow: std::collections::BTreeMap<u64, crate::head_jump::HeadFollow>,
    /// The open right-click menu: where it opened (the pointer).
    menu: Option<Rect>,
    /// Which submenu of that menu is open.
    cascade: gx_ui_kit::widgets::popover_menu::Cascade,
    /// A commit the grid was asked to go to (`goToRevision`): it is selected and brought into view once its row is listed.
    pub go_to: Option<String>,
    /// "Go to Merge Base": the two commits whose merge base core was asked for.
    pub merge_base_of: Option<(String, String)>,
    /// The window's own jump to a checked-out commit beyond the loaded page: the commit, and the selection when it was asked for. It
    /// tells nothing when it fails, and a pick made meanwhile ends it.
    quiet_jump: Option<(String, BTreeSet<String>)>,
    /// The row after the last one drawn.
    drawn_to: usize,
    /// The Advanced filter has a limit of its own: the page never grows past it (the window keeps it up to date).
    pub limited: bool,
    /// The commit `go_to` named is not on the loaded page: what is being waited for.
    widen: Option<Widen>,
    /// Something to tell the person; the window shows it as an error notice.
    pub notice: Option<&'static str>,
    /// What of the toolbar's filter is set (the window keeps it up to date): the words of an empty grid.
    pub filter_in_use: FilterInUse,
    /// "Clear Filter" was pressed; the window takes it.
    pub clear_filter_asked: bool,
    /// The row to scroll into view on the next frame.
    reveal: Option<usize>,
    /// What a row of the menu asked of the window (a dialog, Push); the window takes them.
    pub asks: Vec<crate::left_panel::LeftAsk>,
    /// "Message (full)" was pressed for this commit while only a preview of its message was known: it is copied once it has been read.
    copy_pending: Option<String>,
}

// ---------------------------------------------------------------------------------------------------------------------
// Colours
// ---------------------------------------------------------------------------------------------------------------------

/// The grey of lines and dots outside the active branch (`--gitext-app-graph-non-relative-branch`), light and dark.
const DIM_LINE: Color32 = Color32::from_rgb(0xd3, 0xd3, 0xd3);
const DIM_LINE_DARK: Color32 = Color32::from_rgb(0x70, 0x70, 0x70);

/// A layout colour slot as a colour: the seven lane colours, then the branch families' own slots (`getLaneColor`); grey when the
/// line is not part of the active branch.
fn ink_color(d: &Design, dark: bool, ink: Ink) -> Color32 {
    if !ink.relative {
        return if dark { DIM_LINE_DARK } else { DIM_LINE };
    }
    if ink.slot >= DEFAULT_GRAPH_COLOR_COUNT {
        return family_color(d, dark, ink.slot - DEFAULT_GRAPH_COLOR_COUNT);
    }
    d.lane[ink.slot % DEFAULT_GRAPH_COLOR_COUNT]
}

/// The text colour of a branch family (`--gitext-branch-family-<key>`), the lane colour when the theme has none.
fn family_color(d: &Design, dark: bool, index: usize) -> Color32 {
    let Some(family) = BRANCH_FAMILIES.get(index) else {
        return d.lane[0];
    };
    match token_rgba(dark, &format!("family-{}-text", family.key())) {
        Some(c) => css_color(c.r, c.g, c.b, c.a),
        None => d.lane[0],
    }
}

/// A token's colour with its own alpha scaled by `factor` (a 2 % or 6 % tint of a text or accent colour).
fn tinted(dark: bool, token: &str, factor: f32, fallback: Color32) -> Color32 {
    match token_rgba(dark, token) {
        Some(c) => css_color(c.r, c.g, c.b, c.a * factor),
        None => fallback,
    }
}

/// The background of a row (`RowTint`): the selection tint, the 6 % accent of authored rows, the 2 % label stripe, or none.
fn tint_color(d: &Design, dark: bool, tint: RowTint) -> Color32 {
    match tint {
        RowTint::Selected => d.selection_tint,
        RowTint::Authored => tinted(dark, "accent", 0.06, Color32::TRANSPARENT),
        RowTint::Alternate => tinted(dark, "label", 0.02, Color32::TRANSPARENT),
        RowTint::Plain => Color32::TRANSPARENT,
    }
}

/// A pill's colours: the HEAD pill solid accent with white text; a family branch its family's text on its background; any other
/// the kind's colour as text on a 16 % (tags 18 %) tint of it.
pub(crate) fn pill_colors(d: &Design, dark: bool, pill: &Pill) -> PillColors {
    if pill.kind == PillKind::HeadPointer {
        return PillColors {
            text: Color32::WHITE,
            fill: d.accent,
        };
    }
    if let Some(family) = pill.family {
        let text = token_rgba(dark, &format!("family-{}-text", family.key()));
        let fill = token_rgba(dark, &format!("family-{}-bg", family.key()));
        if let (Some(t), Some(f)) = (text, fill) {
            return PillColors {
                text: css_color(t.r, t.g, t.b, t.a),
                fill: css_color(f.r, f.g, f.b, f.a),
            };
        }
    }
    let (token, strength) = match pill.kind {
        PillKind::Remote => ("branch-remote", 0.16),
        PillKind::Tag => ("tag", 0.18),
        _ => ("branch-local", 0.16),
    };
    let ink = match pill.kind {
        PillKind::Remote => d.branch_remote,
        PillKind::Tag => d.tag,
        _ => d.branch_local,
    };
    PillColors {
        text: ink,
        fill: tinted(dark, token, strength, Color32::TRANSPARENT),
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Data
// ---------------------------------------------------------------------------------------------------------------------

/// What the grid reads from the kernel for one frame.
struct GridData<'a> {
    page: &'a Page,
    refs_by_object: HashMap<&'a str, Vec<&'a GitRef>>,
    current_branch: Option<&'a str>,
    /// Whether the overview (the branch) has arrived: until it has, HEAD's key is not complete.
    settled: bool,
    tracking: &'a [BranchTracking],
    /// The configured `user.email` ("Highlight authored revisions"), when there is one.
    user_email: Option<&'a str>,
    /// The details the lower pane (or "Message (full)") asked for: the last commit whose details were read.
    details: Option<&'a gx_feature_refs::CommitDetails>,
    slots: Vec<RowSlot>,
    head_index: Option<usize>,
    now: i64,
    /// The repository is in the middle of a bisect (the menu then offers the bisect rows).
    bisecting: bool,
}

/// The loaded page and everything around it, or `None` before the first page arrives.
fn read_data<'a>(view: &ReadView<'a>, session: SessionId) -> Option<GridData<'a>> {
    let page = view.session::<RevisionsState>(session)?.page()?;
    let refs_state = view.session::<RefsState>(session);
    // 1. The refs grouped by the commit they sit on (peeled tag entries are bookkeeping).
    let mut refs_by_object: HashMap<&str, Vec<&GitRef>> = HashMap::new();
    for r in refs_state.map_or(&[][..], |s| s.refs()) {
        if !r.is_dereference {
            refs_by_object.entry(r.object_id.as_str()).or_default().push(r);
        }
    }
    let overview = refs_state.and_then(|s| s.overview());
    // 2. The changed files: unstaged ones make the working-tree row, staged ones the staged row.
    let files = view
        .session::<StatusState>(session)
        .and_then(|s| s.snapshot())
        .map_or(&[][..], |snap| snap.files.as_slice());
    let staged = files.iter().filter(|f| f.staged == StagedStatus::Index).count();
    let unstaged = files.len() - staged;
    // 3. Which rows there are, with the artificial ones directly above HEAD.
    let head_index = page
        .head_id
        .as_deref()
        .and_then(|head| page.revisions.iter().position(|r| r.object_id.as_str() == head));
    Some(GridData {
        page,
        refs_by_object,
        current_branch: overview.and_then(|o| o.current_branch.as_deref()),
        settled: overview.is_some(),
        tracking: overview.map_or(&[][..], |o| o.tracking.as_slice()),
        user_email: overview
            .and_then(|o| o.user_email.as_deref())
            .map(str::trim)
            .filter(|email| !email.is_empty()),
        details: refs_state.and_then(|s| s.details()),
        slots: plan_rows(page.revisions.len(), head_index, unstaged, staged),
        head_index,
        now: now_seconds(),
        // 4. The repository's state decides whether the menu has its bisect rows (`repoState?.kind === "bisecting"`).
        bisecting: view
            .session::<StatusState>(session)
            .and_then(StatusState::repo_state)
            == Some(RepoState::Bisecting),
    })
}

/// The clock the relative dates read (the original's `Date.now()`).
pub(crate) fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// The id a row is selected by.
fn row_id(data: &GridData<'_>, slot: RowSlot) -> String {
    match slot {
        RowSlot::Commit(i) => data.page.revisions[i].object_id.as_str().to_owned(),
        RowSlot::Worktree(_) => WORK_TREE_ROW_ID.to_owned(),
        RowSlot::Index(_) => INDEX_ROW_ID.to_owned(),
    }
}

/// The first selected row as the lower pane needs it.
fn primary_of(data: &GridData<'_>, slot: RowSlot) -> Primary {
    match slot {
        RowSlot::Commit(index) => {
            let revision = &data.page.revisions[index];
            Primary::Commit {
                children: children_of(&data.page.revisions, revision.object_id.as_str()),
                revision: Box::new(GitRevision::clone(revision)),
            }
        }
        RowSlot::Worktree(count) => Primary::Worktree(count),
        RowSlot::Index(count) => Primary::Index(count),
    }
}

/// Works out what the window shows and acts on for the selected rows, from the order they were picked in: the Commit and File tree tabs
/// follow the last one (`primaryRow`), commands take the first commit (`selectedRevisions[0]`), the Diff tab compares the first two when
/// both are commits, else shows the first row (`getSource`).
fn settle_selection(state: &mut GridState, data: &GridData<'_>) {
    let grid = data.slots.iter().map(|slot| row_id(data, *slot));
    state.order = pick_order(&state.order, &state.selected, grid);
    // 1. The picked rows that are loaded.
    let slots: Vec<RowSlot> = state
        .order
        .iter()
        .filter_map(|id| slot_of(data, state, id))
        .map(|index| data.slots[index])
        .collect();
    // 2. The commits among them.
    let commits: Vec<&GitRevision> = slots
        .iter()
        .filter_map(|slot| match slot {
            RowSlot::Commit(i) => Some(&*data.page.revisions[*i]),
            _ => None,
        })
        .collect();
    state.commits = commits.iter().map(|r| r.object_id.as_str().to_owned()).collect();
    state.first_commit = commits.first().map(|r| Box::new((*r).clone()));
    // 3. The rows the tabs follow.
    state.primary = slots.last().map(|slot| primary_of(data, *slot));
    state.changes = match slots.as_slice() {
        [RowSlot::Commit(from), RowSlot::Commit(to), ..] => Some(Primary::Compare {
            from: data.page.revisions[*from].object_id.as_str().to_owned(),
            to: data.page.revisions[*to].object_id.as_str().to_owned(),
        }),
        _ => slots.first().map(|slot| primary_of(data, *slot)),
    };
}

/// The highlight pass of the page (which rows are outside the active branch) and its spread lane changes, cached.
fn refresh_decorations(state: &mut GridState, data: &GridData<'_>) {
    let head = data.page.head_id.clone();
    let pseudo = pseudo_count(data);
    let fresh = state
        .decorations
        .as_ref()
        .is_some_and(|d| d.seq == data.page.seq && d.head == head && d.pseudo == pseudo);
    if fresh {
        return;
    }
    let rows = PageRows::new(data, state);
    let gap = span_gap(&rows, &head_line(&rows));
    // The rows of the page before are kept: only those a longer page adds are worked out.
    let mut pass = state.decorations.take().map(|d| d.pass).unwrap_or_default();
    let input = GraphDecorationsInput {
        commits: &[],
        layout: &data.page.graph,
        head_id: head.as_deref(),
        highlight: true,
        gap,
    };
    pass.update_with(&input, |index| {
        data.page
            .revisions
            .get(index)
            .map(|r| GraphCommit::from_revision(r))
    });
    state.decorations = Some(Decorations {
        seq: data.page.seq,
        head,
        pseudo,
        pass,
        gap,
    });
}

/// How many rows are no commits.
fn pseudo_count(data: &GridData<'_>) -> usize {
    data.slots.len() - data.page.revisions.len()
}

/// The row of the commit `index` of the page: the rows that are no commits stand right above HEAD, or on top without one (`plan_rows`).
fn slot_of_commit(data: &GridData<'_>, index: usize) -> usize {
    if index < data.head_index.unwrap_or(0) {
        index
    } else {
        index + pseudo_count(data)
    }
}

/// HEAD's row among the drawn ones.
fn head_slot(data: &GridData<'_>) -> Option<usize> {
    data.head_index.map(|index| slot_of_commit(data, index))
}

/// The row with this id. The highlight pass, which is up to date from the start of the frame, knows the place of every commit, so no row
/// is walked: the selection is looked up in every frame.
fn slot_of(data: &GridData<'_>, state: &GridState, id: &str) -> Option<usize> {
    // 1. The rows that are no commits: one or two, right above HEAD.
    let first = data.head_index.unwrap_or(0);
    let mut pseudo = first..first + pseudo_count(data);
    if id == WORK_TREE_ROW_ID || id == INDEX_ROW_ID {
        return pseudo.find(|i| row_id(data, data.slots[*i]) == id);
    }
    // 2. A commit.
    let index = state.decorations.as_ref()?.pass.index_of(id)?;
    Some(slot_of_commit(data, index))
}

/// Starts a Refresh's jump to HEAD: remembers the selection and the page on screen.
pub fn request_head_jump(state: &mut GridState, view: &ReadView<'_>, session: SessionId) {
    let seq = read_data(view, session).map_or(0, |data| data.page.seq);
    state.head_jump = Some(HeadJump::new(&state.selected, seq));
}

/// Runs a waiting Refresh once its reload has arrived: selects HEAD's row, or drops the request.
fn apply_head_jump(held: Option<&RevisionsState>, state: &mut GridState, data: &GridData<'_>) {
    let Some(jump) = state.head_jump.clone() else {
        return;
    };
    let head_row = data
        .head_index
        .map(|index| data.page.revisions[index].object_id.as_str());
    match jump.outcome(&state.selected, data.page.seq, head_row) {
        JumpOutcome::Wait => {}
        JumpOutcome::Select(id) => {
            state.head_jump = None;
            state.selected = BTreeSet::from([id]);
            state.reveal = head_slot(data);
        }
        JumpOutcome::Drop => {
            state.head_jump = None;
            // The reload is here and HEAD is not on it: a pick made meanwhile is the only other reason.
            if head_row.is_none() && state.selected == jump.selection_at_start {
                jump_beyond_page(held, state, data);
            }
        }
    }
}

/// One page of the history (`GRID_PAGE_SIZE`), and how many more a "go to" may load (`MAX_HEAD_JUMP_PAGES`).
const PAGE_SIZE: u64 = 1000;
const MAX_JUMP_PAGES: u64 = 5;

/// How far the search for a commit beyond the loaded page has come.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Widen {
    /// Git was asked where the commit stands; the number of the answer before.
    Locating { id: String, before: u64 },
    /// A longer page was asked for; the number of the page before.
    Loading { id: String, before: u64 },
}

/// How close to the last loaded row the drawn rows come before the next page is read.
const LOAD_AHEAD: usize = 60;

/// The page is full, so there may be older commits beyond it (`hasMoreRows`): how long it is. A limit the person typed is the end.
fn full_page(held: &RevisionsState, state: &GridState, data: &GridData<'_>) -> Option<u64> {
    let limit = held.last_request()?.filter.max_count?;
    let is_full = data.page.revisions.len() as u64 >= limit;
    (is_full && !state.limited && !held.is_loading()).then_some(limit)
}

/// How many rows to read back when the history changes: the drawn ones and one page below them, and every selected row, in whole pages
/// (`rowsNeededAfterChange`).
fn rows_needed(drawn_to: usize, deepest_selected: Option<usize>) -> u64 {
    let wanted = (drawn_to as u64 + PAGE_SIZE).max(deepest_selected.map_or(0, |index| index as u64 + 1));
    wanted.div_ceil(PAGE_SIZE) * PAGE_SIZE
}

/// Reads the next page when the drawn rows come near the end of the loaded ones, and tells core which rows a change must bring back.
fn page_as_drawn(
    held: &RevisionsState,
    session: SessionId,
    state: &GridState,
    data: &GridData<'_>,
    out: &mut Vec<Intent>,
) {
    let mut run = |id: &str, params: serde_json::Value| {
        out.push(Intent::Run {
            id: id.to_owned(),
            params,
            repo: Some(session.0),
        });
    };
    // 1. The same query, one page longer. Its `git log` waits where it stopped, so only the new rows are read.
    if let Some(limit) =
        full_page(held, state, data).filter(|_| state.drawn_to + LOAD_AHEAD >= data.slots.len())
    {
        let mut query = held.last_request().cloned().unwrap_or_default();
        query.filter.max_count = Some(limit + PAGE_SIZE);
        run("revisions.load", serde_json::json!(query));
    }
    // 2. Said only when it changes, which is once per page scrolled.
    let selected = state.selected.iter();
    let deepest = selected.filter_map(|id| slot_of(data, state, id)).max();
    let needed = (!state.limited).then(|| rows_needed(state.drawn_to, deepest));
    if held.needed_rows() != needed {
        run("revisions.viewport", serde_json::json!({ "rows": needed }));
    }
}

/// Starts the window's own jump to HEAD when its row is not on the loaded page; false when there is nothing more to look in.
fn jump_beyond_page(held: Option<&RevisionsState>, state: &mut GridState, data: &GridData<'_>) -> bool {
    let (Some(held), Some(head)) = (held, data.page.head_id.clone()) else {
        return false;
    };
    if full_page(held, state, data).is_none() {
        return false;
    }
    state.quiet_jump = Some((head.clone(), state.selected.clone()));
    state.go_to = Some(head);
    true
}

/// The page size that holds the row `index`, in whole pages.
fn pages_for(index: usize) -> u64 {
    (index as u64 / PAGE_SIZE + 1) * PAGE_SIZE
}

/// `goToRevision`: selects the commit the grid was asked to go to and remembers its row to scroll into view. A commit that is not on
/// the loaded page stays asked for: [`widen_for_go_to`] looks further.
fn apply_go_to(state: &mut GridState, data: &GridData<'_>) {
    let Some(index) = state.go_to.as_deref().and_then(|id| {
        data.slots.iter().position(|slot| match slot {
            RowSlot::Commit(i) => data.page.revisions[*i].object_id.as_str() == id,
            _ => false,
        })
    }) else {
        return;
    };
    state.selected = state.go_to.take().into_iter().collect();
    state.anchor = Some(index);
    state.reveal = Some(index);
    state.widen = None;
}

/// The commit asked for is older than the page: git says where it stands in the same query, and exactly enough pages are read. Out of
/// reach (five more pages) or filtered out, the person is told.
fn widen_for_go_to(
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut GridState,
    data: &GridData<'_>,
    out: &mut Vec<Intent>,
) {
    let Some(id) = state.go_to.clone() else {
        return;
    };
    let Some(held) = view.session::<RevisionsState>(session) else {
        return;
    };
    let mut query = held.last_request().cloned().unwrap_or_default();
    let limit = query.filter.max_count;
    let run = |id: &str, params: serde_json::Value| Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    };
    let not_there = |state: &mut GridState| {
        let quiet = state
            .quiet_jump
            .take()
            .is_some_and(|(target, _)| state.go_to.as_ref() == Some(&target));
        state.go_to = None;
        state.widen = None;
        if quiet {
            return;
        }
        state.notice = Some("That revision is not in the list with the current filter.");
    };
    let answered = held.located().map_or(0, |a| a.seq);
    match state.widen.clone() {
        Some(Widen::Locating { id: asked, before }) if asked == id => {
            let Some(answer) = held.located().filter(|a| a.seq > before && a.object_id == id) else {
                return;
            };
            let Some(index) = answer.index else {
                return not_there(state);
            };
            query.filter.max_count = Some(pages_for(index).max(limit.unwrap_or(0)));
            out.push(run("revisions.load", serde_json::json!(query)));
            state.widen = Some(Widen::Loading {
                id,
                before: data.page.seq,
            });
        }
        Some(Widen::Loading { id: asked, before }) if asked == id => {
            // The longer page is here and still does not list it: the history changed meanwhile.
            if data.page.seq > before {
                not_there(state);
            }
        }
        _ => {
            // A longer page is on its way: look at that one.
            if held.is_loading() {
                return;
            }
            // A page that is not full is the whole history of this filter.
            let Some(limit) = full_page(held, state, data) else {
                return not_there(state);
            };
            let params = serde_json::json!({
                "filter": query.filter, "objectId": id, "searchLimit": limit + MAX_JUMP_PAGES * PAGE_SIZE,
            });
            out.push(run("revisions.locate", params));
            state.widen = Some(Widen::Locating { id, before: answered });
        }
    }
}

/// Where the Navigate rows lead from the commit `from` (`goToParent`, `goToChild`): its first parent, or the topmost listed commit that
/// has it as a parent; `None` when there is none on the page.
fn navigate_target(
    revisions: &[impl std::borrow::Borrow<GitRevision>],
    head: Option<&str>,
    pick: &crate::grid_menu::Pick,
    from: &str,
) -> Option<String> {
    use crate::grid_menu::Pick;
    match pick {
        Pick::GoToParent => revisions
            .iter()
            .map(std::borrow::Borrow::borrow)
            .find(|r| r.object_id.as_str() == from)
            .and_then(|r| r.first_parent_id())
            .map(|p| p.as_str().to_owned()),
        // `children_of` lists the children newest first and stops at the commit itself: the first is the topmost one.
        Pick::GoToChild => crate::lower_model::children_of(revisions, from)
            .into_iter()
            .next(),
        Pick::GoToCurrent => head.map(str::to_owned),
        _ => None,
    }
}

/// The merge base came: the grid goes to it, or says that the two commits have none (`goToMergeBase`).
fn take_merge_base(view: &ReadView<'_>, session: SessionId, state: &mut GridState) {
    let answer = view
        .session::<RevisionsState>(session)
        .and_then(RevisionsState::merge_base);
    // The answer for another pair (the Compare dialog asks too) is not the one waited for.
    let Some(answer) = answer.filter(|a| {
        state
            .merge_base_of
            .as_ref()
            .is_some_and(|(first, second)| a.first == *first && a.second == *second)
    }) else {
        return;
    };
    state.merge_base_of = None;
    match &answer.object_id {
        Some(id) => state.go_to = Some(id.clone()),
        None => state.notice = Some("The selected commits have no common ancestor."),
    }
}

/// A command of the grid that a key runs on the first selected commit (the RevisionGrid scope, and the Go to keys of the Browse scope).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCommand {
    GoToParent,
    GoToChild,
    GoToCurrent,
    CherryPick,
    Revert,
    CheckoutRevision,
}

/// The id of the first picked commit, or `None` when the selection holds none (the uncommitted rows are no commit).
pub fn primary_commit(state: &GridState) -> Option<String> {
    state.commits.first().cloned()
}

/// Runs a key's command: the same dialogs and moves as the grid's context menu rows (`browse-command-handlers.ts`: `primary()?.objectId`).
/// Cherry pick and Checkout revision open with nothing typed when no commit is selected; Revert needs a commit; the Go to moves find
/// their target on the loaded page and do nothing when it is not there.
pub fn run_key(state: &mut GridState, view: &ReadView<'_>, session: SessionId, key: KeyCommand) {
    use crate::branch_dialogs::Request;
    use crate::grid_menu::Pick;
    use crate::left_panel::LeftAsk;
    let commit = primary_commit(state);
    let typed = commit.clone().unwrap_or_default();
    match key {
        KeyCommand::CherryPick => state
            .asks
            .push(LeftAsk::Dialog(Request::CherryPick { revision: typed })),
        KeyCommand::CheckoutRevision => state
            .asks
            .push(LeftAsk::Dialog(Request::CheckoutRevision { revision: typed })),
        KeyCommand::Revert => {
            if let Some(revision) = commit {
                state.asks.push(LeftAsk::Dialog(Request::Revert { revision }));
            }
        }
        KeyCommand::GoToParent | KeyCommand::GoToChild | KeyCommand::GoToCurrent => {
            let Some(data) = read_data(view, session) else {
                return;
            };
            let pick = match key {
                KeyCommand::GoToParent => Pick::GoToParent,
                KeyCommand::GoToChild => Pick::GoToChild,
                _ => Pick::GoToCurrent,
            };
            state.go_to = navigate_target(&data.page.revisions, data.page.head_id.as_deref(), &pick, &typed);
        }
    }
}

/// Once the checked-out branch or commit changes (a checkout, a commit, a reset, a fetch that moved the branch, in the app or in a
/// terminal), the new HEAD's row is selected a single time, unless the person picked another row after the change (`HeadJumpGuard`).
fn follow_head(
    held: Option<&RevisionsState>,
    state: &mut GridState,
    session: SessionId,
    data: &GridData<'_>,
) {
    // 1. HEAD's key is the branch and the commit: wait until the overview has told the branch, or the key would "change" when it arrives.
    if !data.settled {
        return;
    }
    let follow = state.follow.entry(session.0).or_default();
    if !follow.observe(data.current_branch, data.page.head_id.as_deref()) {
        return;
    }
    // 2. The jump: HEAD's row, brought into view; further pages are looked through when this one does not have it.
    if let Some(index) = data.head_index {
        state.selected = BTreeSet::from([data.page.revisions[index].object_id.as_str().to_owned()]);
        state.reveal = head_slot(data);
    } else if state.go_to.is_none() {
        jump_beyond_page(held, state, data);
    }
}

/// The first time a session's history arrives, HEAD's row is selected and brought into view (the original jumps to and selects HEAD).
fn select_head_once(
    held: Option<&RevisionsState>,
    state: &mut GridState,
    session: SessionId,
    data: &GridData<'_>,
) {
    if state.head_selected.contains(&session.0) || !state.selected.is_empty() {
        return;
    }
    let Some(index) = data.head_index else {
        // HEAD may stand beyond the page: it is looked for once, and the newest commit is selected when it is not there.
        if state.go_to.is_some() || held.is_some_and(RevisionsState::is_loading) {
            return;
        }
        if !state.head_looked_for.insert(session.0) || !jump_beyond_page(held, state, data) {
            state.head_selected.insert(session.0);
            state.selected.extend(
                data.page
                    .revisions
                    .first()
                    .map(|r| r.object_id.as_str().to_owned()),
            );
        }
        return;
    };
    state.head_selected.insert(session.0);
    state
        .selected
        .insert(data.page.revisions[index].object_id.as_str().to_owned());
    // The checked-out commit may stand below the first rows: scroll to it, as Refresh does.
    state.reveal = head_slot(data);
}

// ---------------------------------------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------------------------------------

/// Draws the grid of `session` inside `grid` (the 1019 x 420 `revision-grid` of the reference window).
pub fn native_grid(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    grid: Rect,
    state: &mut GridState,
    out: &mut Vec<Intent>,
) {
    let dark = ui.visuals().dark_mode;
    let d = Design::of(dark);
    // 1. The grid is a node of its own, on the content colour.
    let node = ui.interact(grid, ui.id().with("revision-grid"), Sense::hover());
    tag(ui.ctx(), &node, Some("revision-grid"));
    ui.painter().rect_filled(grid, 0.0, d.content);
    // 1a. Git refused the query (a regular expression it cannot compile, typically): say why instead of showing old rows.
    let error = view
        .session::<RevisionsState>(session)
        .and_then(RevisionsState::error);
    if let Some(message) = error {
        draw_header(
            ui,
            &d,
            grid,
            &state.sizing.rects(grid, column_width(1), &state.columns),
        );
        let title = error_title(&state.filter_in_use);
        state.clear_filter_asked = draw_empty_state(ui, &d, grid, title, message, "grid-filter-error");
        return;
    }
    // 2. Without a page there are placeholder rows under the header: "loading", not "this is an empty repository".
    let Some(data) = read_data(view, session) else {
        draw_header(
            ui,
            &d,
            grid,
            &state.sizing.rects(grid, column_width(1), &state.columns),
        );
        let body = Rect::from_min_max(Pos2::new(grid.min.x, grid.min.y + HEADER_HEIGHT), grid.max);
        crate::loading::grid_skeleton(ui, &d, body);
        return;
    };
    refresh_decorations(state, &data);
    let held = view.session::<RevisionsState>(session);
    // A row picked while HEAD was looked for keeps the selection.
    if state
        .quiet_jump
        .as_ref()
        .is_some_and(|(_, before)| *before != state.selected)
    {
        let (target, _) = state.quiet_jump.take().unwrap_or_default();
        state.go_to = state.go_to.take().filter(|id| *id != target);
    }
    // 2a0. A "go to" the person asked for selects that commit like a click does (so no automatic jump takes it back).
    take_merge_base(view, session, state);
    apply_go_to(state, &data);
    if state.go_to.is_none() && state.quiet_jump.take().is_some() {
        // The window's own jump is no pick of the person's.
        state
            .follow
            .entry(session.0)
            .or_default()
            .leave_selection(&state.selected);
    }
    widen_for_go_to(view, session, state, &data, out);
    // 2a. A selection other than the one the last frame left is the person's pick.
    state
        .follow
        .entry(session.0)
        .or_default()
        .note_selection(&state.selected);
    // 2b. The grid's own moves: the opening's pick of HEAD, a Refresh's return to it, and the follow of a HEAD that changed.
    select_head_once(held, state, session, &data);
    apply_head_jump(held, state, &data);
    follow_head(held, state, session, &data);
    state
        .follow
        .entry(session.0)
        .or_default()
        .leave_selection(&state.selected);
    settle_selection(state, &data);
    // 3. The rows with their graphs, and the column widths they need.
    draw_rows(ui, &d, dark, grid, &data, state, out);
    if let Some(held) = held {
        page_as_drawn(held, session, state, &data, out);
    }
    // 3a. No row at all: say why, and offer to clear the filter when there is one.
    if data.slots.is_empty() {
        let (title, line) = empty_words(&state.filter_in_use);
        state.clear_filter_asked = draw_empty_state(ui, &d, grid, &title, line, "grid-empty");
    }
    show_menu(ui.ctx(), session, &data, state, out);
    finish_pending_copy(ui.ctx(), &data, state);
}

/// Draws again when the first of the dates on screen reads differently: at most once a minute, as young commits need it, and at least once
/// a day. Yesterday's commits do not wake a window that nobody touches (T2a).
fn redraw_when_a_date_changes(ctx: &egui::Context, seconds: i64) {
    let wait = u64::try_from(seconds).unwrap_or(0).clamp(60, 86_400);
    ctx.request_repaint_after(std::time::Duration::from_secs(wait));
}

/// What of the filter is set, for the words of an empty grid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilterInUse {
    pub active: bool,
    /// Regex is on and something is typed: a refused query is the expression's fault.
    pub regex: bool,
    pub typed: String,
}

/// The title over git's line when it refused the query (`getGridErrorTitle`).
fn error_title(filter: &FilterInUse) -> &'static str {
    if filter.regex {
        return "That regular expression cannot be used. Check it, or turn Regex off.";
    }
    "The filter could not be applied."
}

/// The title of a grid without rows, and the line under it when a filter can be cleared (`renderGridEmptyState`).
fn empty_words(filter: &FilterInUse) -> (String, &'static str) {
    if !filter.active {
        return ("No commits.".to_owned(), "");
    }
    let title = if filter.typed.is_empty() {
        "No commits match the current filter".to_owned()
    } else {
        format!("No commits match \"{}\"", filter.typed)
    };
    (title, "Check the spelling, or clear the filter")
}

/// The macOS skin's `.empty-state` in the middle of the grid's body: a 34 px glyph, a title, a line and "Clear Filter", 10 px apart. Without a
/// line there is nothing to clear, so there is no button either. Returns whether it was pressed.
fn draw_empty_state(ui: &mut Ui, d: &Design, grid: Rect, title: &str, line: &str, id: &str) -> bool {
    let body = Rect::from_min_max(Pos2::new(grid.min.x, grid.min.y + HEADER_HEIGHT), grid.max);
    let limit = (body.width() - 48.0).max(0.0);
    let clears = !line.is_empty();
    let text = |words: &str, size: f32, weight: u16, color: Color32| {
        let font = FontId::new(size, weight_family(weight));
        ui.painter().layout(words.to_owned(), font, color, limit)
    };
    let title_text = text(title, 14.0, 600, d.label_2);
    let line_text = text(line, 12.0, 400, d.label_2);
    // 1. The stack's height decides where it starts.
    let below = if clears {
        10.0 + line_text.size().y + 10.0 + 32.0
    } else {
        0.0
    };
    let icon = 34.0 + 10.0;
    let mut y = body.center().y - (icon + title_text.size().y + below) / 2.0;
    let middle = body.center().x;
    let top = y;
    gx_ui_kit::widgets::native::paint_icon_at(
        ui,
        if clears { "search" } else { "commit" },
        Pos2::new(middle - 17.0, y + 17.0),
        34.0,
        d.label_3,
    );
    y += icon;
    let mut end = y + title_text.size().y;
    ui.painter().galley(
        Pos2::new(middle - title_text.size().x / 2.0, y),
        title_text,
        d.label_2,
    );
    if clears {
        let at = Pos2::new(middle - line_text.size().x / 2.0, end + 10.0);
        end = at.y + line_text.size().y;
        ui.painter().galley(at, line_text, d.label_2);
    }
    // 2. The message is one node named by both lines, so it can be read.
    let area = Rect::from_min_max(
        Pos2::new(middle - limit / 2.0, top),
        Pos2::new(middle + limit / 2.0, end),
    );
    let node = ui.interact(area, ui.id().with(id), Sense::hover());
    tag(ui.ctx(), &node, Some(id));
    name(ui.ctx(), &node, format!("{title} {line}").trim());
    if !clears {
        return false;
    }
    // 3. The way out.
    let spec = crate::submodules_dialog::action_spec(
        "Clear Filter",
        None,
        gx_ui_kit::widgets::native::Tone::Default,
        true,
        "grid-clear-filter",
    );
    let width = gx_ui_kit::widgets::native::button_auto_width(ui, &spec);
    let button = Rect::from_min_size(
        Pos2::new(middle - width / 2.0, end + 10.0),
        Vec2::new(width, 32.0),
    );
    gx_ui_kit::widgets::native::native_button_at(ui, button, &spec).clicked()
}

/// The header: titles, the cues between columns and the border below.
fn draw_header(ui: &Ui, d: &Design, grid: Rect, columns: &ColumnRects) {
    let painter = ui.painter();
    // 0. The graph's cell has no title; it is a node all the same.
    if columns.graph.width() > 0.0 {
        let head = Rect::from_min_size(columns.graph.min, Vec2::new(columns.graph.width(), HEADER_HEIGHT));
        let node = ui.interact(head, ui.id().with("grid-graph"), Sense::hover());
        tag(ui.ctx(), &node, Some("grid-graph"));
    }
    // 1. The titles (12 px, semibold, 0.4 px letter spacing, upper case).
    for (rect, title) in [
        (columns.message, "MESSAGE"),
        (columns.author, "AUTHOR"),
        (columns.date, "DATE"),
        (columns.id, "ID"),
    ] {
        if rect.width() <= 0.0 {
            continue;
        }
        let mut job = LayoutJob::default();
        job.append(
            title,
            0.0,
            TextFormat {
                font_id: FontId::new(12.0, weight_family(600)),
                color: d.label_3,
                extra_letter_spacing: 0.4,
                ..TextFormat::default()
            },
        );
        let galley = painter.layout_job(job);
        let origin = Pos2::new(
            rect.min.x + CELL_PAD,
            grid.min.y + HEADER_HEIGHT / 2.0 - galley.size().y / 2.0,
        );
        painter.galley(origin, galley, d.label_3);
        // Each title is a node, so a screen reader and a test can tell which columns show.
        let head = Rect::from_min_size(rect.min, Vec2::new(rect.width(), HEADER_HEIGHT));
        let node = ui.interact(head, ui.id().with(("grid-column", title)), Sense::hover());
        tag(ui.ctx(), &node, Some("grid-column"));
        name(ui.ctx(), &node, title);
    }
    // 2. The cues between the columns, then the border under the header.
    for cue in header_cues(columns, grid) {
        painter.rect_filled(cue, 0.0, d.separator);
    }
    let border_y = grid.min.y + HEADER_HEIGHT;
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(grid.min.x, border_y),
            Pos2::new(grid.max.x, border_y + HEADER_BORDER),
        ),
        0.0,
        d.separator,
    );
}

/// The header, then the rows that are in view.
fn draw_rows(
    ui: &mut Ui,
    d: &Design,
    dark: bool,
    grid: Rect,
    data: &GridData<'_>,
    state: &mut GridState,
    out: &mut Vec<Intent>,
) {
    // 0. A row the grid was sent to is scrolled to once, this frame.
    let reveal = state.reveal.take();
    let follow = state.follow_key.take();
    let mut sizing = std::mem::take(&mut state.sizing);
    // 1. The graph column's width follows the lanes in use (and the artificial rows' lane).
    let row_graphs = PageRows::new(data, state);
    let head = head_line(&row_graphs);
    let has_pseudo = data.slots.iter().any(|s| !matches!(s, RowSlot::Commit(_)));
    let layout_lanes = state.decorations.as_ref().map_or(1, |x| x.pass.lane_count());
    let lanes = lanes_needed(layout_lanes, has_pseudo, &head);
    let lanes_width = column_width(lanes);
    let columns = sizing.rects(grid, lanes_width, &state.columns);
    sizing.wheel(ui, grid, &columns, lanes_width);
    let columns = sizing.rects(grid, lanes_width, &state.columns);
    draw_header(ui, d, grid, &columns);
    sizing.grips(ui, d, &columns, out);
    let hidden_lanes = (lanes_width - columns.graph.width()).max(0.0);
    // 2. The rows scroll under the header.
    let body = Rect::from_min_max(Pos2::new(grid.min.x, body_top(grid)), grid.max);
    let mut body_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("revision-grid-body")
            .max_rect(body),
    );
    body_ui.set_clip_rect(body.intersect(ui.clip_rect()));
    // The rows are one stop for the Tab key (`role="grid"`, `tabIndex={0}`); the arrows go through them.
    let keys = body_ui.interact(body, body_ui.id().with("keys"), Sense::focusable_noninteractive());
    tag(ui.ctx(), &keys, Some("grid-rows"));
    gx_ui_kit::widgets::a11y::speak(ui.ctx(), &keys, egui::accesskit::Role::Grid, "Revisions");
    if keys.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                keys.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
        });
    }
    let total = data.slots.len() as f32 * ROW_HEIGHT;
    let mut clicked: Option<(usize, egui::Modifiers)> = None;
    let mut activated: Option<usize> = None;
    let mut context_clicked: Option<usize> = None;
    let mut menu_at: Option<Pos2> = None;
    let hovered = std::cell::Cell::new(None);
    let mut drawn_to = 0;
    let mut date_changes_in = i64::MAX;
    egui::ScrollArea::vertical()
        .id_salt("revision-grid-scroll")
        .auto_shrink([false, false])
        .show_viewport(&mut body_ui, |ui, viewport| {
            ui.set_min_height(total);
            let origin = ui.min_rect().min;
            // A row the grid was sent to is brought to the middle of the view, whether or not it is drawn yet.
            if let Some(index) = follow {
                ui.scroll_to_rect(
                    Rect::from_min_size(
                        Pos2::new(grid.min.x, origin.y + index as f32 * ROW_HEIGHT),
                        Vec2::new(grid.width(), ROW_HEIGHT),
                    ),
                    None,
                );
            }
            if let Some(index) = reveal {
                ui.scroll_to_rect(
                    Rect::from_min_size(
                        Pos2::new(grid.min.x, origin.y + index as f32 * ROW_HEIGHT),
                        Vec2::new(grid.width(), ROW_HEIGHT),
                    ),
                    Some(egui::Align::Center),
                );
            }
            let first = (viewport.min.y / ROW_HEIGHT).floor().max(0.0) as usize;
            let last = ((viewport.max.y / ROW_HEIGHT).ceil() as usize + 1).min(data.slots.len());
            drawn_to = last;
            for index in first..last {
                if let RowSlot::Commit(i) = data.slots[index] {
                    let commit = data.page.revisions[i].author_unix_time;
                    date_changes_in = date_changes_in.min(until_date_changes(commit, data.now));
                }
                let rect = Rect::from_min_size(
                    Pos2::new(grid.min.x, origin.y + index as f32 * ROW_HEIGHT),
                    Vec2::new(grid.width(), ROW_HEIGHT),
                );
                let cell = RowContext {
                    d,
                    dark,
                    data,
                    columns: &columns,
                    graph_scroll: sizing.graph_scroll,
                    hidden_lanes,
                    row_graphs: &row_graphs,
                    head: &head,
                    state: &*state,
                    hovered: &hovered,
                };
                match draw_row(ui, &cell, index, rect) {
                    Some(RowClick::Primary(modifiers)) => clicked = Some((index, modifiers)),
                    // It is a click like the first one too (the original gets `click` before `dblclick`): a quick ⌘-click still toggles.
                    Some(RowClick::Double(modifiers)) => {
                        clicked = Some((index, modifiers));
                        activated = Some(index);
                    }
                    Some(RowClick::Secondary) => {
                        context_clicked = Some(index);
                        menu_at = ui.ctx().input(|i| i.pointer.interact_pos());
                    }
                    None => {}
                }
            }
        });
    redraw_when_a_date_changes(ui.ctx(), date_changes_in);
    // 2b. The commit the pointer rests on shows its card.
    // Not while the grid's menu is open: the menu starts 4 px under the pointer, so the row still has the pointer.
    let under = hovered
        .get()
        .filter(|_| state.menu.is_none())
        .map(|(index, at)| (&data.page.revisions[index], at));
    let due = crate::commit_hover::is_due(ui.ctx(), under.map(|(r, _)| r.object_id.as_str()));
    if let (true, Some((revision, at))) = (due, under) {
        let refs = data.refs_by_object.get(revision.object_id.as_str());
        crate::commit_hover::show(ui.ctx(), revision, refs.map_or(&[], Vec::as_slice), at);
    }
    state.sizing = sizing;
    state.drawn_to = drawn_to;
    // 3. A click changes the selection; a right click selects the row it lands on unless it is already selected; the arrow keys
    //    move it.
    if let Some((index, modifiers)) = clicked {
        apply_click(state, data, index, modifiers);
        keys.request_focus();
    }
    // A double click opens what the row stands for.
    if let Some(index) = activated {
        state.activated = Some(match data.slots[index] {
            RowSlot::Commit(_) => Activated::Commit,
            _ => Activated::Uncommitted,
        });
        ui.ctx().request_repaint();
    }
    if let Some(index) = context_clicked {
        apply_context_click(state, data, index);
        // The menu opens under the pointer (whatever menu was open).
        if let Some(at) = menu_at {
            state.menu = Some(Rect::from_min_size(at, Vec2::ZERO));
            state.cascade = gx_ui_kit::widgets::popover_menu::Cascade::default();
        }
    }
    // The rows take the keys while they have the keyboard or nothing else has it.
    let elsewhere = ui.memory(|m| m.focused()).is_some_and(|id| id != keys.id);
    if !elsewhere {
        apply_keys(ui, state, data, body.height());
    }
}

/// What the menu acts on: the commits among the selected rows (first picked first), the first one's refs.
fn menu_target(data: &GridData<'_>, state: &GridState) -> Option<(crate::grid_menu::Target, String)> {
    // A right click may have changed the selection in this very frame.
    let grid = data.slots.iter().map(|slot| row_id(data, *slot));
    let commits: Vec<&GitRevision> = pick_order(&state.order, &state.selected, grid)
        .iter()
        .filter_map(|id| revision_of(data, id))
        .collect();
    let first = commits.first()?;
    let refs: &[&GitRef] = data
        .refs_by_object
        .get(first.object_id.as_str())
        .map_or(&[], Vec::as_slice);
    let names = |kind: RefKind| -> Vec<String> {
        refs.iter()
            .filter(|r| r.kind == kind && !r.name.ends_with("/HEAD"))
            .map(|r| r.name.clone())
            .collect()
    };
    Some((
        crate::grid_menu::Target {
            single: commits.len() == 1,
            local: names(RefKind::Head),
            remote: names(RefKind::Remote),
            tags: names(RefKind::Tag),
            current: data.current_branch.map(str::to_owned),
            copy: copy_texts(first, refs),
            bisecting: data.bisecting,
        },
        first.object_id.as_str().to_owned(),
    ))
}

/// What "Copy to clipboard" offers for `revision` with these refs (`buildRevisionContextMenu`: `shortId`, `Name <email>`,
/// `formatFullDate`, and a row for each ref but the stash and the peeled tags).
fn copy_texts(revision: &GitRevision, refs: &[&GitRef]) -> crate::grid_menu::CopyTexts {
    let id = revision.object_id.as_str();
    crate::grid_menu::CopyTexts {
        hash: id.to_owned(),
        short: id.chars().take(8).collect(),
        subject: revision.subject.clone(),
        author: format!(
            "{} <{}>",
            revision.author.as_deref().unwrap_or_default(),
            revision.author_email.as_deref().unwrap_or_default()
        ),
        date: crate::lower_model::format_full_date(
            revision.author_unix_time,
            crate::lower_model::local_offset_seconds(revision.author_unix_time),
        ),
        refs: refs
            .iter()
            .filter(|r| r.kind != RefKind::Stash && !r.is_dereference)
            .map(|r| (r.complete_name.clone(), r.name.clone()))
            .collect(),
    }
}

/// `commit.copy` from the menu bar: the chosen text of the first selected commit goes to the clipboard.
pub fn copy_from_menu(
    state: &mut GridState,
    ctx: &egui::Context,
    session: SessionId,
    what: &str,
    out: &mut Vec<Intent>,
) -> bool {
    let Some(revision) = &state.first_commit else {
        return false;
    };
    let texts = copy_texts(revision, &[]);
    let text = match what {
        "hash" => texts.hash,
        "short" => texts.short,
        "subject" => texts.subject,
        "author" => texts.author,
        "date" => texts.date,
        // The whole message may still have to be read: the grid copies it when it has arrived.
        "message" => {
            state.copy_pending = Some(texts.hash.clone());
            out.push(Intent::Run {
                id: "refs.commitDetails".to_owned(),
                params: serde_json::json!({ "objectId": texts.hash }),
                repo: Some(session.0),
            });
            ctx.request_repaint();
            return true;
        }
        _ => return false,
    };
    ctx.copy_text(text);
    true
}

/// The revision of the loaded page with this id.
fn revision_of<'a>(data: &GridData<'a>, id: &str) -> Option<&'a GitRevision> {
    let found = data.page.revisions.iter().find(|r| r.object_id.as_str() == id);
    found.map(|r| &**r)
}

/// Copies the message that "Message (full)" waited for once it has been read; forgets it when its commit is no longer selected.
fn finish_pending_copy(ctx: &egui::Context, data: &GridData<'_>, state: &mut GridState) {
    let Some(id) = state.copy_pending.clone() else {
        return;
    };
    if !state.selected.contains(&id) {
        state.copy_pending = None;
        return;
    }
    let text = revision_of(data, &id)
        .and_then(|revision| crate::lower_model::known_full_message(revision, data.details));
    if let Some(text) = text {
        ctx.copy_text(text);
        state.copy_pending = None;
    }
}

/// The ids of the selected commits, in the order the grid lists them.
fn selected_ids(data: &GridData<'_>, state: &GridState) -> Vec<String> {
    data.slots
        .iter()
        .filter_map(|slot| match slot {
            RowSlot::Commit(i) => Some(data.page.revisions[*i].object_id.as_str()),
            _ => None,
        })
        .filter(|id| state.selected.contains(*id))
        .map(str::to_owned)
        .collect()
}

/// Which uncommitted row the menu is for: the first selected one, top first, when no commit is selected (`commits.length === 0`).
fn uncommitted_target(data: &GridData<'_>, state: &GridState) -> Option<crate::grid_menu::Uncommitted> {
    use crate::grid_menu::Uncommitted;
    data.slots.iter().find_map(|slot| match slot {
        RowSlot::Worktree(_) if state.selected.contains(WORK_TREE_ROW_ID) => Some(Uncommitted::WorkTree),
        RowSlot::Index(_) if state.selected.contains(INDEX_ROW_ID) => Some(Uncommitted::Index),
        _ => None,
    })
}

/// The open right-click menu, above everything: a row acts and closes it; Escape or a press elsewhere closes it too.
fn show_menu(
    ctx: &egui::Context,
    session: SessionId,
    data: &GridData<'_>,
    state: &mut GridState,
    out: &mut Vec<Intent>,
) {
    use crate::branch_dialogs::Request;
    use crate::grid_menu::Pick;
    use crate::left_panel::LeftAsk;
    let Some(anchor) = state.menu else {
        return;
    };
    // The menu of the commits selected; a selection with no commit has the small menu of the uncommitted row (`buildUncommittedMenu`),
    // and nothing else selected has none.
    let (menu, commit) = match menu_target(data, state) {
        Some((target, commit)) => (crate::grid_menu::build(&target), commit),
        None => match uncommitted_target(data, state) {
            Some(row) => (crate::grid_menu::build_uncommitted(row), String::new()),
            None => {
                state.menu = None;
                return;
            }
        },
    };
    if menu.entries.is_empty() {
        state.menu = None;
        return;
    }
    let width = crate::commit_dialog::menu_width(ctx, &menu.entries);
    // The rows that open submenus, each box as wide as its own rows need.
    let submenus: Vec<gx_ui_kit::widgets::popover_menu::Submenu> = menu
        .submenus
        .iter()
        .map(|(row, entries)| gx_ui_kit::widgets::popover_menu::Submenu {
            row: row.clone(),
            width: crate::commit_dialog::menu_width(ctx, entries),
            entries: entries.clone(),
        })
        .collect();
    let outcome = gx_ui_kit::widgets::popover_menu::show_cascade(
        ctx,
        "grid-menu",
        anchor,
        width,
        &menu.entries,
        &submenus,
        &mut state.cascade,
        egui::Order::Foreground,
    );
    if let Some(row) = outcome.chosen {
        state.menu = None;
        let Some((_, pick)) = menu.picks.into_iter().find(|(id, _)| *id == row) else {
            return;
        };
        match pick {
            // The same command as a double click on the branch in the left panel.
            Pick::Checkout(name) => out.extend(crate::left_panel::activation_intents(
                &format!("branch:{name}"),
                session,
            )),
            Pick::CheckoutRemote(branch) => state.asks.push(LeftAsk::Dialog(Request::Checkout(
                crate::checkout_dialog::Opening {
                    branch,
                    source: crate::checkout_dialog::Source::Remote,
                },
            ))),
            Pick::Push => state.asks.push(LeftAsk::Push),
            Pick::Merge(branch) => state.asks.push(LeftAsk::Dialog(Request::Merge {
                branch: branch.unwrap_or(commit),
            })),
            Pick::CreateBranch => state
                .asks
                .push(LeftAsk::Dialog(Request::Create { start: commit })),
            Pick::Rename(branch) => state.asks.push(LeftAsk::Dialog(Request::Rename { branch })),
            Pick::Delete(branch) => state.asks.push(LeftAsk::Dialog(Request::Delete {
                selected: vec![branch],
            })),
            Pick::CreateTag => state
                .asks
                .push(LeftAsk::Dialog(Request::CreateTag { revision: commit })),
            Pick::DeleteTag(tag) => state.asks.push(LeftAsk::Dialog(Request::DeleteTag { tag })),
            Pick::ResetChanges => state
                .asks
                .push(LeftAsk::Dialog(Request::ResetChanges { paths: None })),
            Pick::Commit => state.asks.push(LeftAsk::Commit),
            Pick::ResetCurrent => state
                .asks
                .push(LeftAsk::Dialog(Request::ResetCurrent { revision: commit })),
            Pick::ResetAnother => state
                .asks
                .push(LeftAsk::Dialog(Request::ResetAnother { revision: commit })),
            Pick::CheckoutRevision => state
                .asks
                .push(LeftAsk::Dialog(Request::CheckoutRevision { revision: commit })),
            Pick::Revert => state
                .asks
                .push(LeftAsk::Dialog(Request::Revert { revision: commit })),
            Pick::CherryPick => state
                .asks
                .push(LeftAsk::Dialog(Request::CherryPick { revision: commit })),
            Pick::Archive => state
                .asks
                .push(LeftAsk::Dialog(Request::Archive { revision: commit })),
            // Advanced: a fixup, squash or amend commit of this commit from what is staged; the Rebase panel with this commit typed.
            Pick::CreateFixup(kind) => out.push(Intent::Run {
                id: "commit.fixup".to_owned(),
                params: serde_json::json!({ "revision": commit, "kind": kind }),
                repo: Some(session.0),
            }),
            Pick::RebaseOnto => state.asks.push(LeftAsk::Dialog(Request::Rebase { onto: commit })),
            // Compare: two selected commits are compared as they stand in the grid (topmost first, `[first, second] = commits`); one commit
            // is compared with HEAD or with a branch the sheet asks for.
            Pick::CompareSelected => {
                let ids = selected_ids(data, state);
                if let [first, second, ..] = ids.as_slice() {
                    state.asks.push(LeftAsk::Dialog(Request::Compare {
                        first: first.clone(),
                        second: second.clone(),
                    }));
                }
            }
            Pick::CompareToBranch => state
                .asks
                .push(LeftAsk::Dialog(Request::CompareToBranch { commit })),
            Pick::CompareWithCurrent => state.asks.push(LeftAsk::Dialog(Request::Compare {
                first: commit,
                second: "HEAD".to_owned(),
            })),
            // Navigate: the parent, the child and the current revision are selected in the grid; Go to commit asks for a sheet.
            Pick::GoToParent | Pick::GoToChild | Pick::GoToCurrent => {
                state.go_to =
                    navigate_target(&data.page.revisions, data.page.head_id.as_deref(), &pick, &commit);
            }
            Pick::SelectInPanel(shown) => state.asks.push(LeftAsk::Reveal(shown)),
            Pick::GoToCommit => state.asks.push(LeftAsk::Dialog(Request::GoToCommit)),
            Pick::Grep => state
                .asks
                .push(LeftAsk::Dialog(Request::Grep { revision: commit })),
            // Marking good or bad is of the clicked commit; skip and stop are of the bisect (`commands.bisectGood(id)`, `bisectSkip()`).
            Pick::Bisect(action) => state.asks.push(LeftAsk::Bisect {
                action,
                revision: matches!(action, "good" | "bad").then_some(commit),
            }),
            Pick::Copy(text) => ctx.copy_text(text),
            Pick::CopyFullMessage => {
                // The whole message is copied now when it is known; else it is read first and copied when it has arrived.
                let known = revision_of(data, &commit)
                    .and_then(|r| crate::lower_model::known_full_message(r, data.details));
                if let Some(text) = known {
                    ctx.copy_text(text);
                } else {
                    state.copy_pending = Some(commit.clone());
                    out.push(Intent::Run {
                        id: "refs.commitDetails".to_owned(),
                        params: serde_json::json!({ "objectId": commit }),
                        repo: Some(session.0),
                    });
                }
            }
        }
    } else if outcome.close {
        state.menu = None;
    }
}

/// What the layout knows about each grid row.
struct PageRows<'a> {
    data: &'a GridData<'a>,
    pass: Option<&'a IncrementalGraphDecorations>,
}

impl<'a> PageRows<'a> {
    fn new(data: &'a GridData<'_>, state: &'a GridState) -> Self {
        let pass = state.decorations.as_ref().map(|d| &d.pass);
        Self { data, pass }
    }
}

impl<'a> GraphRows<'a> for PageRows<'a> {
    fn row(&self, index: usize) -> Option<RowGraph<'a>> {
        let data = self.data;
        let i = match *data.slots.get(index)? {
            RowSlot::Commit(i) => i,
            RowSlot::Worktree(_) => return Some(pseudo_row(NodeKind::Worktree)),
            RowSlot::Index(_) => return Some(pseudo_row(NodeKind::Index)),
        };
        let id = data.page.revisions[i].object_id.as_str();
        Some(RowGraph {
            kind: NodeKind::Commit,
            layout_index: Some(i),
            graph: data.page.graph.get(i).map(|g| g.as_ref()),
            highlight: self.pass.and_then(|pass| pass.highlights().get(i)),
            has_refs: data.refs_by_object.get(id).is_some_and(|r| !r.is_empty()),
            is_head: data.head_index == Some(i),
        })
    }
    fn head_row(&self) -> Option<usize> {
        head_slot(self.data)
    }
    fn pseudo_count(&self) -> usize {
        pseudo_count(self.data)
    }
}

fn pseudo_row<'a>(kind: NodeKind) -> RowGraph<'a> {
    RowGraph {
        kind,
        layout_index: None,
        graph: None,
        highlight: None,
        has_refs: false,
        is_head: false,
    }
}

/// Everything one row needs to be drawn.
struct RowContext<'a> {
    d: &'a Design,
    dark: bool,
    data: &'a GridData<'a>,
    columns: &'a ColumnRects,
    /// How far the graph is scrolled inside its column.
    graph_scroll: f32,
    /// How much of the graph does not fit its column (0 when all of it shows).
    hidden_lanes: f32,
    row_graphs: &'a PageRows<'a>,
    head: &'a crate::graph_paint::HeadLine<'a>,
    state: &'a GridState,
    /// The commit whose message the pointer is on this frame, and where that is.
    hovered: &'a std::cell::Cell<Option<(usize, Rect)>>,
}

/// What a double click on a row asks for (`activateRow`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activated {
    /// The commit's changes: the Diff tab, with the details shown.
    Commit,
    /// The Commit dialog.
    Uncommitted,
}

/// A press on a row.
enum RowClick {
    /// The primary button, with the modifiers held.
    Primary(egui::Modifiers),
    /// The second click of a double click on the same row, with the modifiers held.
    Double(egui::Modifiers),
    /// The secondary button (the context menu's).
    Secondary,
}

/// Draws one row; returns the click on it, if any.
fn draw_row(ui: &mut Ui, cx: &RowContext<'_>, index: usize, rect: Rect) -> Option<RowClick> {
    let slot = cx.data.slots[index];
    let id = row_id(cx.data, slot);
    let selected = cx.state.selected.contains(&id);
    let response = ui.interact(rect, ui.id().with(("grid-row", index)), Sense::CLICK);
    // 1. The background: selection, authored, stripe, or the hover tint.
    let revision = match slot {
        RowSlot::Commit(i) => Some(&cx.data.page.revisions[i]),
        _ => None,
    };
    // What is read for the row: the subject, the author and the date.
    let words = match revision {
        Some(r) => format!(
            "{}, {}, {}",
            r.subject,
            r.author.as_deref().unwrap_or_default(),
            relative_date(r.author_unix_time, cx.data.now)
        ),
        // The uncommitted rows: their name and how many files.
        None => {
            let (caption, count) = pseudo_caption(slot);
            format!("{caption}, {count}")
        }
    };
    gx_ui_kit::widgets::a11y::speak(ui.ctx(), &response, egui::accesskit::Role::Row, &words);
    gx_ui_kit::widgets::a11y::chosen(ui.ctx(), &response, selected);
    // The control channel sees the selected rows.
    if selected {
        tag(ui.ctx(), &response, Some("grid-row-selected"));
        name(ui.ctx(), &response, revision.map_or("", |r| r.subject.as_str()));
        gx_ui_kit::widgets::a11y::speak(ui.ctx(), &response, egui::accesskit::Role::Row, &words);
    }
    let authored = revision.is_some_and(|r| is_authored(r.author_email.as_deref(), cx.data.user_email));
    let tint = row_tint(selected, authored, index, true);
    ui.painter()
        .rect_filled(rect, 0.0, tint_color(cx.d, cx.dark, tint));
    if response.hovered() && !selected {
        ui.painter().rect_filled(rect, 0.0, cx.d.control_hover);
    }
    // 2. The graph column, then the text cells.
    if cx.columns.graph.width() > 0.0 {
        draw_graph_cell(ui, cx, index, rect);
        // Lanes hidden past an edge fade into the row's own colour there instead of stopping dead.
        let mut ground = cx.d.content.blend(tint_color(cx.d, cx.dark, tint));
        if response.hovered() && !selected {
            ground = ground.blend(cx.d.control_hover);
        }
        let cell = Rect::from_x_y_ranges(cx.columns.graph.x_range(), rect.y_range());
        if cx.graph_scroll > 0.0 {
            fade_edge(ui, cell.min.x, cell.min.x + GRAPH_FADE, cell, ground);
        }
        if cx.graph_scroll < cx.hidden_lanes {
            fade_edge(ui, cell.max.x, cell.max.x - GRAPH_FADE, cell, ground);
        }
    }
    let dimmed = match slot {
        RowSlot::Commit(i) => is_dimmed(cx.state.decorations.as_ref().map(|x| x.pass.highlights()), i),
        _ => false,
    };
    let alpha = text_alpha(dimmed, selected);
    draw_message_cell(ui, cx, slot, rect, alpha);
    draw_text_cells(ui, cx, slot, rect, alpha);
    // 3. Which button pressed the row.
    if response.secondary_clicked() {
        return Some(RowClick::Secondary);
    }
    if gx_ui_kit::widgets::click::double_clicked_here(&response) {
        return Some(RowClick::Double(ui.input(|i| i.modifiers)));
    }
    response
        .clicked()
        .then(|| RowClick::Primary(ui.input(|i| i.modifiers)))
}

/// How wide the graph fades at an edge that hides lanes (`getGraphContentMask`).
const GRAPH_FADE: f32 = 18.0;

/// Covers `cell` with `ground`, solid at `edge` and gone at `inner`.
fn fade_edge(ui: &Ui, edge: f32, inner: f32, cell: Rect, ground: Color32) {
    let mut mesh = egui::Mesh::default();
    for (x, color) in [(edge, ground), (inner, Color32::TRANSPARENT)] {
        mesh.colored_vertex(Pos2::new(x, cell.min.y), color);
        mesh.colored_vertex(Pos2::new(x, cell.max.y), color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// The graph's shapes of one row, drawn at the column's left edge.
fn draw_graph_cell(ui: &Ui, cx: &RowContext<'_>, index: usize, rect: Rect) {
    let spans = cx.state.decorations.as_ref().map(|d| Spans {
        layout: d.pass.spans(),
        gap: d.gap,
        highlights: d.pass.highlights(),
    });
    let shapes = row_shapes(cx.row_graphs, cx.head, spans, index, ROW_HEIGHT);
    let origin = Pos2::new(cx.columns.graph.min.x - cx.graph_scroll, rect.min.y);
    let column_clip = Rect::from_min_max(
        Pos2::new(cx.columns.graph.min.x, rect.min.y - 1.0),
        Pos2::new(cx.columns.graph.max.x, rect.max.y + 1.0),
    )
    .intersect(ui.clip_rect());
    let full = ui.painter().with_clip_rect(column_clip);
    let row_only = ui.painter().with_clip_rect(
        Rect::from_min_max(
            Pos2::new(column_clip.min.x, rect.min.y - 0.5),
            Pos2::new(column_clip.max.x, rect.max.y + 0.5),
        )
        .intersect(column_clip),
    );
    for shape in &shapes {
        draw_shape(
            cx,
            if is_clipped(shape) { &row_only } else { &full },
            origin,
            shape,
        );
    }
}

fn is_clipped(shape: &Shape) -> bool {
    matches!(
        shape,
        Shape::Line { clip: true, .. } | Shape::Curve { clip: true, .. }
    )
}

/// One graph shape, `origin` being the row's top-left corner of the graph column.
fn draw_shape(cx: &RowContext<'_>, painter: &Painter, origin: Pos2, shape: &Shape) {
    let at = |p: [f32; 2]| Pos2::new(origin.x + p[0], origin.y + p[1]);
    match shape {
        Shape::Line { from, to, ink, .. } => {
            painter.line_segment(
                [at(*from), at(*to)],
                Stroke::new(LINE_WIDTH, ink_color(cx.d, cx.dark, *ink)),
            );
        }
        Shape::Curve { points, ink, .. } => {
            let stroke = PathStroke::new(LINE_WIDTH, ink_color(cx.d, cx.dark, *ink));
            painter.add(CubicBezierShape::from_points_stroke(
                [at(points[0]), at(points[1]), at(points[2]), at(points[3])],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
        }
        Shape::Node {
            center,
            radius,
            square,
            ink,
            style,
        } => {
            draw_node(
                cx,
                painter,
                at(*center),
                *radius,
                *square,
                ink_color(cx.d, cx.dark, *ink),
                *style,
            );
        }
    }
}

/// A node: filled with the lane colour, ringed in white when it is the checked-out commit, hollow and dashed for the working tree.
fn draw_node(
    cx: &RowContext<'_>,
    painter: &Painter,
    center: Pos2,
    radius: f32,
    square: bool,
    color: Color32,
    style: NodeStyle,
) {
    let (fill, stroke) = match style {
        NodeStyle::Plain => (color, Stroke::NONE),
        NodeStyle::Head => (color, Stroke::new(1.6_f32.max(HEAD_RING), cx.d.content)),
        NodeStyle::Hollow => (cx.d.window, Stroke::new(LINE_WIDTH, color)),
        NodeStyle::Staged => (color, Stroke::new(LINE_WIDTH, color)),
    };
    // 1. A rounded square (a commit with refs) or a circle.
    if square {
        let rect = Rect::from_center_size(center, Vec2::splat(radius * 2.0));
        painter.rect_filled(rect, radius / 2.5, fill);
        painter.rect_stroke(rect, radius / 2.5, stroke, StrokeKind::Middle);
        return;
    }
    painter.circle_filled(center, radius, fill);
    // 2. The working tree's outline is dashed (1.6 on, 2 off); every other outline is solid.
    if style == NodeStyle::Hollow {
        draw_dashed_circle(painter, center, DOT_RADIUS, stroke);
        return;
    }
    painter.circle_stroke(center, radius, stroke);
}

/// A dashed circle outline (the working-tree dot).
fn draw_dashed_circle(painter: &Painter, center: Pos2, radius: f32, stroke: Stroke) {
    let steps = 48;
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let angle = std::f32::consts::TAU * i as f32 / steps as f32;
            Pos2::new(center.x + radius * angle.cos(), center.y + radius * angle.sin())
        })
        .collect();
    painter.extend(EShape::dashed_line(
        &points,
        stroke,
        HOLLOW_DASH[0],
        HOLLOW_DASH[1],
    ));
}

/// The message cell: ref pills, then the subject (or the artificial rows' caption).
fn draw_message_cell(ui: &mut Ui, cx: &RowContext<'_>, slot: RowSlot, rect: Rect, alpha: f32) {
    let cell = cx.columns.message;
    let clip = Rect::from_min_max(
        Pos2::new(cell.min.x, rect.min.y),
        Pos2::new(cell.max.x, rect.max.y),
    )
    .intersect(ui.clip_rect());
    let saved = ui.clip_rect();
    ui.set_clip_rect(clip);
    let origin_x = cell.min.x + MESSAGE_PAD;
    match slot {
        RowSlot::Commit(i) => draw_commit_message(ui, cx, i, rect, origin_x, cell.max.x - CELL_PAD, alpha),
        other => draw_pseudo_message(ui, cx, other, rect, origin_x),
    }
    ui.set_clip_rect(saved);
}

/// Pills in front of a commit's subject; the whole cell is the row's `row-commit` node.
fn draw_commit_message(
    ui: &mut Ui,
    cx: &RowContext<'_>,
    index: usize,
    rect: Rect,
    origin_x: f32,
    limit_x: f32,
    alpha: f32,
) {
    let revision = &cx.data.page.revisions[index];
    let refs: &[&GitRef] = cx
        .data
        .refs_by_object
        .get(revision.object_id.as_str())
        .map_or(&[], Vec::as_slice);
    let list = pills(refs, cx.data.current_branch, cx.data.tracking);
    // 1. Pills and badges left to right, measured first so the subject can follow them.
    let widths: Vec<f32> = list.iter().map(|p| pill_extent(ui, p)).collect();
    let layout = message_layout(origin_x, &widths);
    let top = rect.center().y - PILL_HEIGHT / 2.0;
    for (pill, x) in list.iter().zip(&layout.pill_x) {
        draw_pill(ui, cx, pill, Pos2::new(*x, top), alpha);
        // Each tag is a node of its own (`row-ref`), so a test and a screen reader can read which refs sit on the row.
        let at = Rect::from_min_size(Pos2::new(*x, top), egui::vec2(pill_extent(ui, pill), PILL_HEIGHT));
        let node = ui.interact(at, ui.id().with(("row-ref", index, *x as i32)), Sense::hover());
        tag(ui.ctx(), &node, Some("row-ref"));
        name(ui.ctx(), &node, &pill.text);
    }
    // 2. The subject, cut with an ellipsis at the cell's edge.
    let font = FontId::proportional(14.0);
    let measure = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    let subject = ellipsize(&revision.subject, (limit_x - layout.subject_x).max(0.0), measure);
    let color = cx.d.label.gamma_multiply(alpha);
    let galley = ui.painter().layout_no_wrap(subject.clone(), font, color);
    let size = galley.size();
    let pos = Pos2::new(layout.subject_x, rect.center().y - size.y / 2.0);
    ui.painter().galley(pos, galley, color);
    // 3. The node the tests and the screen reader find (`row-commit`): pills and subject together.
    let node = Rect::from_min_max(
        Pos2::new(origin_x, rect.center().y - 9.5),
        Pos2::new(layout.subject_x + size.x, rect.center().y + 9.5),
    );
    let response = ui.interact(node, ui.id().with(("row-commit", index)), Sense::hover());
    tag(ui.ctx(), &response, Some("row-commit"));
    name(ui.ctx(), &response, &revision.subject);
    // A menu or a sheet above the row takes the pointer: `contains_pointer` is false then.
    if response.contains_pointer() {
        cx.hovered.set(Some((index, node)));
    }
}

/// Width of a pill or badge on the row.
fn pill_extent(ui: &Ui, pill: &Pill) -> f32 {
    match pill.kind {
        PillKind::Ahead | PillKind::Behind => badge_extent(ui, &pill.text),
        PillKind::Tag => kit_pill_extent(ui, &pill.text, PillIcon::Tag),
        PillKind::HeadPointer => kit_pill_extent(ui, &pill.text, PillIcon::Arrow),
        _ => kit_pill_extent(ui, &pill.text, PillIcon::None),
    }
}

/// One pill or badge at `min`.
fn draw_pill(ui: &Ui, cx: &RowContext<'_>, pill: &Pill, min: Pos2, alpha: f32) {
    let _ = alpha;
    match pill.kind {
        PillKind::Ahead => draw_tracking_badge(ui, cx, pill, min, cx.d.success, "success"),
        PillKind::Behind => draw_tracking_badge(ui, cx, pill, min, cx.d.warning, "warning"),
        PillKind::Tag => drop(paint_pill(
            ui,
            min,
            &pill.text,
            PillIcon::Tag,
            pill_colors(cx.d, cx.dark, pill),
        )),
        PillKind::HeadPointer => drop(paint_pill(
            ui,
            min,
            &pill.text,
            PillIcon::Arrow,
            pill_colors(cx.d, cx.dark, pill),
        )),
        _ => drop(paint_pill(
            ui,
            min,
            &pill.text,
            PillIcon::None,
            pill_colors(cx.d, cx.dark, pill),
        )),
    }
}

/// "N ahead" (green) / "N behind" (orange): a 16 % tint with a 45 % border.
fn draw_tracking_badge(ui: &Ui, cx: &RowContext<'_>, pill: &Pill, min: Pos2, ink: Color32, token: &str) {
    let fill = tinted(cx.dark, token, 0.16, Color32::TRANSPARENT);
    let border = tinted(cx.dark, token, 0.45, Color32::TRANSPARENT);
    let min = Pos2::new(
        min.x,
        min.y + (PILL_HEIGHT - gx_ui_kit::widgets::grid_cells::BADGE_HEIGHT) / 2.0,
    );
    paint_badge(ui, min, &pill.text, ink, fill, border);
}

/// "Uncommitted changes  2 files": italic accent, the count a quiet caption; and the row's `row-worktree` / `row-index` node.
fn draw_pseudo_message(ui: &mut Ui, cx: &RowContext<'_>, slot: RowSlot, rect: Rect, origin_x: f32) {
    let (label, count) = pseudo_caption(slot);
    let ppp = ui.ctx().pixels_per_point();
    // 1. The label (14 px italic accent) with the space that follows it in the original's markup, then the caption (11 px).
    let label_font = FontId::proportional(14.0);
    let caption_font = FontId::proportional(11.0);
    let label_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), label_font.clone(), cx.d.accent);
    let mut job = LayoutJob::default();
    job.append(
        label,
        0.0,
        TextFormat {
            font_id: label_font.clone(),
            color: cx.d.accent,
            italics: true,
            ..TextFormat::default()
        },
    );
    let italic_galley = ui.painter().layout_job(job);
    let space = ui
        .painter()
        .layout_no_wrap(" ".to_owned(), label_font, cx.d.accent)
        .size()
        .x;
    let caption_galley = ui.painter().layout_no_wrap(count, caption_font, cx.d.label_2);
    // 2. The glyphs are drawn at egui's pixel step; the node's box is the layout at design size.
    let label_w = gx_ui_kit::fonts::designed_width(label_galley.size().x, 14.0, ppp);
    let space_w = gx_ui_kit::fonts::designed_width(space, 14.0, ppp);
    let caption_w = gx_ui_kit::fonts::designed_width(caption_galley.size().x, 11.0, ppp);
    let centre_y = rect.center().y;
    let caption_x = origin_x + label_w + space_w;
    ui.painter().galley(
        Pos2::new(origin_x, centre_y - italic_galley.size().y / 2.0),
        italic_galley,
        cx.d.accent,
    );
    ui.painter().galley(
        Pos2::new(caption_x, centre_y - caption_galley.size().y / 2.0),
        caption_galley,
        cx.d.label_2,
    );
    // 3. The node the tests and the screen reader find.
    let test_id = match slot {
        RowSlot::Index(_) => "row-index",
        _ => "row-worktree",
    };
    let node = Rect::from_min_max(
        Pos2::new(origin_x, centre_y - 9.5),
        Pos2::new(caption_x + caption_w, centre_y + 9.5),
    );
    let response = ui.interact(node, ui.id().with((test_id, rect.min.y as i32)), Sense::hover());
    tag(ui.ctx(), &response, Some(test_id));
    name(ui.ctx(), &response, label);
}

/// The author (avatar and name), date and id cells; the artificial rows show a dash in each.
fn draw_text_cells(ui: &mut Ui, cx: &RowContext<'_>, slot: RowSlot, rect: Rect, alpha: f32) {
    let RowSlot::Commit(index) = slot else {
        draw_no_value(ui, cx, rect);
        return;
    };
    let revision = &cx.data.page.revisions[index];
    let painter = ui.painter();
    // 1. Author: an 18 px initials avatar, then the name.
    if cx.columns.author.width() > 0.0 {
        let (avatar_x, name_x) = author_layout(cx.columns.author);
        let author = revision.author.clone().unwrap_or_default();
        let centre = Pos2::new(avatar_x + AVATAR_SIZE / 2.0, rect.center().y);
        let fill = cx.d.lane[avatar_lane(&author)].gamma_multiply(alpha);
        paint_avatar(painter, centre, AVATAR_SIZE, &author, fill);
        let limit = cx.columns.author.max.x - CELL_PAD - name_x;
        draw_clipped_text(
            ui,
            &author,
            Pos2::new(name_x, rect.center().y),
            limit,
            FontId::proportional(12.0),
            cx.d.label_2.gamma_multiply(alpha),
        );
    }
    // 2. Date and id.
    if cx.columns.date.width() > 0.0 {
        let date = relative_date(revision.author_unix_time, cx.data.now);
        let date_x = cx.columns.date.min.x + CELL_PAD;
        draw_clipped_text(
            ui,
            &date,
            Pos2::new(date_x, rect.center().y),
            cx.columns.date.width() - 2.0 * CELL_PAD,
            FontId::proportional(12.0),
            cx.d.label_2.gamma_multiply(alpha),
        );
    }
    // The id is not ellipsized: its 8 characters are wider than the cell's content box and the cell's edge cuts them (reference picture).
    let id_x = cx.columns.id.min.x + CELL_PAD;
    let id = short_id(revision.object_id.as_str(), 8);
    let clip = Rect::from_min_max(
        Pos2::new(cx.columns.id.min.x, rect.min.y),
        Pos2::new(cx.columns.id.max.x, rect.max.y),
    )
    .intersect(ui.clip_rect());
    ui.painter().with_clip_rect(clip).text(
        Pos2::new(id_x, rect.center().y),
        Align2::LEFT_CENTER,
        id,
        FontId::monospace(12.0),
        cx.d.label.gamma_multiply(alpha),
    );
}

/// Text left-aligned at `at`, vertically centred, cut with an ellipsis at `limit` px.
fn draw_clipped_text(ui: &Ui, text: &str, at: Pos2, limit: f32, font: FontId, color: Color32) {
    let measure = |t: &str| {
        ui.painter()
            .layout_no_wrap(t.to_owned(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    let shown = ellipsize(text, limit.max(0.0), measure);
    ui.painter().text(at, Align2::LEFT_CENTER, shown, font, color);
}

/// The dash the artificial rows show where a commit has author, date and id.
fn draw_no_value(ui: &Ui, cx: &RowContext<'_>, rect: Rect) {
    let cells = [cx.columns.author, cx.columns.date, cx.columns.id];
    for column in cells.into_iter().filter(|c| c.width() > 0.0) {
        draw_clipped_text(
            ui,
            "—",
            Pos2::new(column.min.x + CELL_PAD, rect.center().y),
            column.width() - 2.0 * CELL_PAD,
            FontId::proportional(12.0),
            cx.d.label_3,
        );
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Selection
// ---------------------------------------------------------------------------------------------------------------------

/// The grid indexes of the selected rows.
fn selected_indexes(state: &GridState, data: &GridData<'_>) -> BTreeSet<usize> {
    data.slots
        .iter()
        .enumerate()
        .filter(|(_, slot)| state.selected.contains(&row_id(data, **slot)))
        .map(|(i, _)| i)
        .collect()
}

/// A click: plain selects the row, command toggles it, shift extends from the last plain click.
fn apply_click(state: &mut GridState, data: &GridData<'_>, index: usize, modifiers: egui::Modifiers) {
    let current = selected_indexes(state, data);
    let next = click_selection(&current, state.anchor, index, modifiers.command, modifiers.shift);
    if modifiers.shift {
        // A range is in grid order, whatever was picked before.
        state.order.clear();
    } else {
        state.anchor = Some(index);
    }
    state.selected = next.into_iter().map(|i| row_id(data, data.slots[i])).collect();
}

/// The rows selected after a right click on `index` (`handleContextMenu`): a row outside the selection is selected on its own, a
/// row inside it keeps the whole selection.
pub fn context_selection(selected: &BTreeSet<usize>, index: usize) -> BTreeSet<usize> {
    // 1. Inside the selection: nothing changes, the menu acts on every selected row.
    if selected.contains(&index) {
        return selected.clone();
    }
    // 2. Outside it: the row alone, as in any list.
    BTreeSet::from([index])
}

/// A right click: applies [`context_selection`]. The anchor of shift-clicks stays where it was (the original does not move it).
fn apply_context_click(state: &mut GridState, data: &GridData<'_>, index: usize) {
    let next = context_selection(&selected_indexes(state, data), index);
    state.selected = next.into_iter().map(|i| row_id(data, data.slots[i])).collect();
}

/// The arrow, page, home and end keys move a single selection.
fn apply_keys(ui: &Ui, state: &mut GridState, data: &GridData<'_>, body_height: f32) {
    let page = (body_height / ROW_HEIGHT).floor().max(1.0) as usize;
    for key in [
        egui::Key::ArrowDown,
        egui::Key::ArrowUp,
        egui::Key::Home,
        egui::Key::End,
        egui::Key::PageDown,
        egui::Key::PageUp,
    ] {
        // The press says itself whether Shift was held.
        let pressed = ui.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key: k,
                    pressed: true,
                    modifiers,
                    ..
                } if *k == key => Some(modifiers.shift),
                _ => None,
            })
        });
        let Some(shift) = pressed else {
            continue;
        };
        // From the last picked row (`activeIndex`).
        let current = state
            .order
            .last()
            .and_then(|id| data.slots.iter().position(|slot| row_id(data, *slot) == *id));
        if let Some(next) = navigate(current, data.slots.len(), key, page) {
            // Shift extends from the last row that was picked alone (`handleNavigate`), in grid order.
            let modifiers = egui::Modifiers {
                shift,
                ..Default::default()
            };
            apply_click(state, data, next, modifiers);
            state.follow_key = Some(next);
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use std::sync::Arc;

    /// Five commits in a line with HEAD at `head`, and rows for changed files.
    fn with_line_of_five(
        head: Option<usize>,
        unstaged: usize,
        staged: usize,
        check: impl Fn(&GridData<'_>, &GridState),
    ) {
        let ids = ['a', 'b', 'c', 'd', 'e'];
        let revisions: Vec<Arc<GitRevision>> = (0..5)
            .map(|i| {
                Arc::new(commit(
                    ids[i],
                    ids.get(i + 1).map_or(&[][..], std::slice::from_ref),
                ))
            })
            .collect();
        let commits: Vec<GraphCommit> = revisions.iter().map(|r| GraphCommit::from_revision(r)).collect();
        let page = Page {
            seq: 1,
            graph: Arc::new(gx_graph::layout_revision_graph(&commits, 8, &Default::default())),
            head_id: head.map(|i| full(ids[i])),
            revisions: Arc::new(revisions),
        };
        let data = GridData {
            page: &page,
            refs_by_object: HashMap::new(),
            current_branch: None,
            settled: true,
            tracking: &[],
            user_email: None,
            details: None,
            slots: plan_rows(5, head, unstaged, staged),
            head_index: head,
            now: 0,
            bisecting: false,
        };
        let mut state = GridState::default();
        refresh_decorations(&mut state, &data);
        check(&data, &state);
    }

    // Spec (`buildGridRows`): the rows without a commit stand right above HEAD, or on top. Every id is found where a walk over the rows
    // finds it, and an id that has no row is not found.
    #[test]
    fn a_row_is_looked_up_where_a_walk_over_the_rows_finds_it() {
        for head in [None, Some(0), Some(2), Some(4)] {
            for (unstaged, staged) in [(0, 0), (3, 0), (0, 1), (2, 2)] {
                with_line_of_five(head, unstaged, staged, |data, state| {
                    for (index, slot) in data.slots.iter().enumerate() {
                        let id = row_id(data, *slot);
                        assert_eq!(
                            slot_of(data, state, &id),
                            Some(index),
                            "{id} {head:?} {unstaged} {staged}"
                        );
                    }
                    assert_eq!(slot_of(data, state, &full('f')), None);
                    let shown = |id| data.slots.iter().any(|slot| row_id(data, *slot) == id);
                    for id in [WORK_TREE_ROW_ID, INDEX_ROW_ID] {
                        assert_eq!(slot_of(data, state, id).is_some(), shown(id));
                    }
                    // The rows the graph is drawn from say the same.
                    let rows = PageRows::new(data, state);
                    let all: Vec<RowGraph<'_>> = (0..data.slots.len()).filter_map(|i| rows.row(i)).collect();
                    assert_eq!(
                        (rows.head_row(), rows.pseudo_count()),
                        (all.head_row(), all.pseudo_count())
                    );
                });
            }
        }
    }

    fn full(c: char) -> String {
        c.to_string().repeat(40)
    }

    fn commit(id: char, parents: &[char]) -> GitRevision {
        serde_json::from_value(json!({
            "objectId": full(id), "refs": [],
            "parentIds": parents.iter().map(|p| full(*p)).collect::<Vec<_>>(),
            "treeId": null, "author": "A", "authorEmail": "a@example.com", "authorUnixTime": 0,
            "committer": "A", "committerEmail": "a@example.com", "commitUnixTime": 0,
            "subject": "s", "body": null, "hasMultiLineMessage": false, "notes": null,
            "isAutostash": false, "reflogSelector": null
        }))
        .unwrap()
    }

    // Spec `viewport-limit.ts` `rowsNeededAfterChange`: the drawn rows, one page below them and every selected row, in whole pages.
    #[test]
    fn a_change_brings_back_the_drawn_rows_a_page_more_and_the_selection() {
        assert_eq!(rows_needed(0, None), 1000);
        assert_eq!(rows_needed(15, Some(3)), 2000);
        assert_eq!(rows_needed(1000, None), 2000);
        assert_eq!(rows_needed(1001, None), 3000);
        assert_eq!(rows_needed(15, Some(4999)), 5000);
        assert_eq!(rows_needed(15, Some(5000)), 6000);
    }

    /// Spec `goToParent` / `goToChild` / `goToCurrentRevision` (`browse/commands.tsx`): the parent is the commit's FIRST parent; the child
    /// is the first listed commit (newest) whose parents include it; the current revision is HEAD's commit; none of them when there is none.
    #[test]
    fn navigate_goes_to_the_first_parent_the_topmost_child_and_head() {
        use crate::grid_menu::Pick;
        // A merge `m` of `b` (first parent) and `c`; `b` and `c` both come from `a`; `x` is a second child of `b`, older than `m`.
        let rows = vec![
            commit('m', &['b', 'c']),
            commit('x', &['b']),
            commit('b', &['a']),
            commit('c', &['a']),
            commit('a', &[]),
        ];
        let go = |pick: Pick, from: char| navigate_target(&rows, Some(&full('x')), &pick, &full(from));
        assert_eq!(
            go(Pick::GoToParent, 'm'),
            Some(full('b')),
            "the first parent, not the second"
        );
        assert_eq!(go(Pick::GoToParent, 'a'), None, "a root has none");
        assert_eq!(go(Pick::GoToChild, 'b'), Some(full('m')), "the topmost child");
        assert_eq!(
            go(Pick::GoToChild, 'c'),
            Some(full('m')),
            "a second parent counts too"
        );
        assert_eq!(go(Pick::GoToChild, 'm'), None, "the newest has no child");
        assert_eq!(go(Pick::GoToCurrent, 'a'), Some(full('x')));
        assert_eq!(
            navigate_target(&rows, None, &Pick::GoToCurrent, &full('a')),
            None,
            "an unborn branch has no current revision"
        );
    }

    /// Spec `revision-grid.tsx` `handleContextMenu`: "Right-clicking outside the selection selects that row first (standard list
    /// behaviour)"; inside the selection the whole selection stays.
    #[test]
    fn a_right_click_outside_the_selection_selects_that_row() {
        let selection = BTreeSet::from([1, 2]);
        assert_eq!(context_selection(&selection, 0), BTreeSet::from([0]));
        assert_eq!(context_selection(&selection, 3), BTreeSet::from([3]));
    }

    #[test]
    fn a_right_click_inside_the_selection_keeps_it() {
        let selection = BTreeSet::from([1, 2]);
        assert_eq!(context_selection(&selection, 2), selection);
    }

    fn picked(ids: &[&str]) -> BTreeSet<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// Spec `buildRevisionContextMenu` "Copy to clipboard": the short hash is eight characters, the author `Name <email>` (an unknown email
    /// blank), the date `formatFullDate`, and the ref rows skip the stash.
    #[test]
    fn the_copy_texts_follow_the_originals_formats() {
        let id = "0123456789abcdef0123456789abcdef01234567";
        let revision: GitRevision = serde_json::from_value(serde_json::json!({
            "objectId": id, "refs": [], "parentIds": [], "treeId": null,
            "author": "Ann Lee", "authorEmail": null, "authorUnixTime": 1_740_798_000,
            "committer": "Ann Lee", "committerEmail": null, "commitUnixTime": 1_740_798_000,
            "subject": "Fix the thing", "body": null, "hasMultiLineMessage": false,
            "notes": null, "isAutostash": false, "reflogSelector": null
        }))
        .unwrap();
        let make = |complete: &str, name: &str, kind: &str| -> GitRef {
            serde_json::from_value(serde_json::json!({
                "objectId": id, "completeName": complete, "name": name, "kind": kind,
                "remote": "", "isDereference": false
            }))
            .unwrap()
        };
        let main = make("refs/heads/main", "main", "head");
        let stash = make("refs/stash", "stash", "stash");
        let tag = make("refs/tags/v1", "v1", "tag");
        let texts = copy_texts(&revision, &[&main, &stash, &tag]);
        assert_eq!(texts.hash, id);
        assert_eq!(texts.short, "01234567");
        assert_eq!(texts.subject, "Fix the thing");
        assert_eq!(texts.author, "Ann Lee <>");
        // The zone is this machine's, so only the shape is fixed: month/day/year, then a twelve-hour clock.
        assert!(
            texts.date.contains("/2025, ") && (texts.date.ends_with(" AM") || texts.date.ends_with(" PM")),
            "{}",
            texts.date
        );
        assert_eq!(
            texts.refs,
            [
                ("refs/heads/main".to_owned(), "main".to_owned()),
                ("refs/tags/v1".to_owned(), "v1".to_owned())
            ]
        );
    }

    /// Spec `browse-window.tsx` `refreshAndFocusHead`: Refresh jumps back to HEAD only when the selection is where it was when
    /// Refresh started, and only once the reload it asked for has arrived (a newer page than the one on screen).
    #[test]
    fn refresh_selects_head_once_the_new_page_arrives_and_nothing_moved() {
        let jump = HeadJump::new(&picked(&["stash"]), 4);
        // The old page is still on screen: wait.
        assert_eq!(
            jump.outcome(&picked(&["stash"]), 4, Some("head")),
            JumpOutcome::Wait
        );
        // The new page arrived and the selection did not move: select HEAD.
        assert_eq!(
            jump.outcome(&picked(&["stash"]), 5, Some("head")),
            JumpOutcome::Select("head".to_owned())
        );
    }

    /// Spec: "Only jump back to HEAD when the user didn't move the selection while it was fetching".
    #[test]
    fn refresh_leaves_a_selection_the_user_moved() {
        let jump = HeadJump::new(&picked(&["stash"]), 4);
        assert_eq!(
            jump.outcome(&picked(&["other"]), 5, Some("head")),
            JumpOutcome::Drop
        );
    }

    /// A history without HEAD (an empty or detached-away page) has no row to jump to: the request is dropped, not kept forever.
    #[test]
    fn refresh_without_a_head_row_is_dropped() {
        let jump = HeadJump::new(&picked(&["stash"]), 4);
        assert_eq!(jump.outcome(&picked(&["stash"]), 5, None), JumpOutcome::Drop);
    }

    use super::*;
    use egui::pos2;

    fn grid() -> Rect {
        // `revision-grid` of the reference window.
        Rect::from_min_size(pos2(261.0, 52.0), Vec2::new(1019.0, 420.0))
    }

    // Reference picture 003, measured: the header cues sit at x 330, 830, 940, 1040 and 1110, so the columns are the graph (70
    // px, three lanes), message 500, author 110, date 100 and id 70 side by side, each ending at the cue's x + 1.
    #[test]
    fn the_columns_end_where_the_reference_header_cues_are() {
        let columns = column_rects(grid(), 70.0, &ColumnWidths::default());
        let right_edges = [
            columns.graph.max.x,
            columns.message.max.x,
            columns.author.max.x,
            columns.date.max.x,
            columns.id.max.x,
        ];
        assert_eq!(right_edges, [331.0, 831.0, 941.0, 1041.0, 1111.0]);
        assert_eq!(columns.graph.min.x, 261.0);
        let cues = header_cues(&columns, grid());
        let xs: Vec<f32> = cues.iter().map(|c| c.min.x).collect();
        assert_eq!(xs, [330.0, 830.0, 940.0, 1040.0, 1110.0]);
        // 8 px below the top of the header to 8 px above its bottom: y 60..73 (13 px).
        assert_eq!((cues[0].min.y, cues[0].max.y), (60.0, 73.0));
    }

    // Reference picture 003: the header is white from y 52 to 80, its border is y 81, and the first row starts at y 82; rows
    // are 32 px apart.
    #[test]
    fn rows_start_under_the_header_and_its_border() {
        assert_eq!(body_top(grid()), 82.0);
        assert_eq!(row_rect(grid(), 0, 0.0).min.y, 82.0);
        assert_eq!(row_rect(grid(), 3, 0.0).min.y, 82.0 + 96.0);
        assert_eq!(row_rect(grid(), 3, 40.0).min.y, 82.0 + 96.0 - 40.0);
        assert_eq!(row_rect(grid(), 0, 0.0).size(), Vec2::new(1019.0, 32.0));
    }

    // Reference dump: `revision-grid` is 420 high and `lower-tabs` 300 in a content area of 721 (420 + 1 px splitter + 300). The
    // lower pane is the split's fixed panel, so a taller window gives the grid the extra; `minFirst={120}` keeps 120 px of grid.
    #[test]
    fn the_grid_takes_what_the_fixed_lower_pane_and_splitter_leave() {
        assert_eq!(grid_height(721.0, DEFAULT_BOTTOM_HEIGHT), 420.0);
        assert_eq!(grid_height(1000.0, DEFAULT_BOTTOM_HEIGHT), 699.0);
        assert_eq!(grid_height(300.0, DEFAULT_BOTTOM_HEIGHT), 120.0);
    }

    /// Spec (`toggleRow`: `[...selectedRows, row]`; `handleRowClick` with Shift: `rows.slice(from, to + 1)`).
    #[test]
    fn picked_rows_keep_the_order_they_were_picked_in() {
        let ids = |list: &[&str]| -> Vec<String> { list.iter().map(|s| (*s).to_owned()).collect() };
        let picked = |before: &[&str], now: &[&str]| {
            let selected: BTreeSet<String> = ids(now).into_iter().collect();
            pick_order(&ids(before), &selected, ids(&["a", "b", "c", "d"]).into_iter())
        };
        assert_eq!(
            picked(&["c"], &["a", "c"]),
            ids(&["c", "a"]),
            "a was added after c"
        );
        assert_eq!(picked(&["c", "a"], &["a"]), ids(&["a"]), "c was taken out");
        assert_eq!(picked(&[], &["b", "c", "d"]), ids(&["b", "c", "d"]), "a range");
        // A row that is not loaded has no place.
        assert_eq!(picked(&[], &["a", "z"]), ids(&["a"]));
    }

    // Reference picture 002: pixel row y 472 is a 1 px rule (230,234,238) across x 261..1280, directly under the grid (which ends
    // at 52 + 420) and above `lower-tabs` (which starts at 473): the split's handle.
    #[test]
    fn the_splitter_is_the_one_pixel_line_under_the_grid() {
        let content = Rect::from_min_size(egui::pos2(261.0, 52.0), Vec2::new(1019.0, 721.0));
        let line = splitter_rect(content, DEFAULT_BOTTOM_HEIGHT);
        assert_eq!(
            line,
            Rect::from_min_max(egui::pos2(261.0, 472.0), egui::pos2(1280.0, 473.0))
        );
    }

    // Reference picture 003, row colours at x 1270: selected (223,235,250); authored (240,246,253); the worktree row (250,250,250)
    // is an even row that is not authored; and `getRowClassName`: selection beats everything, authored beats the stripe.
    #[test]
    fn a_row_background_follows_selection_then_authorship_then_the_stripe() {
        assert_eq!(row_tint(true, true, 0, true), RowTint::Selected);
        assert_eq!(row_tint(false, true, 0, true), RowTint::Authored);
        assert_eq!(row_tint(false, false, 2, true), RowTint::Alternate);
        assert_eq!(row_tint(false, false, 3, true), RowTint::Plain);
        assert_eq!(row_tint(false, false, 2, false), RowTint::Plain);
    }

    // Spec `styles.css`: `.grid-row-nonrelative` cells are at opacity 0.5, 0.85 while selected.
    #[test]
    fn dimmed_rows_fade_to_half() {
        assert_eq!(text_alpha(true, false), 0.5);
        assert_eq!(text_alpha(true, true), 0.85);
        assert_eq!(text_alpha(false, false), 1.0);
        assert_eq!(text_alpha(false, true), 1.0);
    }

    // Reference picture 003, row "Add app module": the v1.0 pill starts at x 333 (cell 331 + 2) and is 50 wide; the subject's
    // ink starts at x 387, so 4 px after the pill. Between two pills (`.ref-labels { gap: 3px }`).
    #[test]
    fn the_subject_follows_the_pills_by_four_pixels() {
        let one = message_layout(333.0, &[50.0]);
        assert_eq!(one.pill_x, [333.0]);
        assert_eq!(one.subject_x, 387.0);
        let two = message_layout(333.0, &[40.0, 50.0]);
        assert_eq!(two.pill_x, [333.0, 376.0]);
        assert_eq!(two.subject_x, 430.0);
        let none = message_layout(333.0, &[]);
        assert_eq!(none.subject_x, 333.0);
    }

    // Reference picture 003: the author cell starts at x 831; the avatar's rim starts at x 842 and the name's ink at 866:
    // 10 px padding, an 18 px avatar, a 6 px gap.
    #[test]
    fn the_author_cell_has_an_avatar_then_the_name() {
        let cell = Rect::from_min_size(pos2(831.0, 242.0), Vec2::new(110.0, 32.0));
        let (avatar, name) = author_layout(cell);
        assert_eq!((avatar, name), (841.0, 865.0));
    }

    /// Spec `getGridErrorTitle`, `renderGridEmptyState`.
    #[test]
    fn an_empty_grid_says_why() {
        let mut filter = FilterInUse::default();
        assert_eq!(empty_words(&filter), ("No commits.".to_owned(), ""));
        assert_eq!(error_title(&filter), "The filter could not be applied.");
        filter.active = true;
        assert_eq!(empty_words(&filter).0, "No commits match the current filter");
        filter.typed = "(x".to_owned();
        filter.regex = true;
        assert_eq!(empty_words(&filter).0, "No commits match \"(x\"");
        assert!(error_title(&filter).starts_with("That regular expression cannot be used."));
    }
}
