//! The File history dialog (spec: `FileHistoryDialog`, `CommitTab`, `FileDiffTab`, `FileViewTab` of `dialogs/history-dialogs.tsx`; the
//! rules are `.history-commit-*` of `styles.css` and `mac.css`, `.ui-grid*`, `.ui-tabs-underline` and `.ui-splitter` of `skins/mac.css`).
//! The commits of the checked-out branch that touched one file (a grid of message, author, date and short id, selected on the newest),
//! and under it the tabs Commit (the message and the file's change in that commit), Diff (the same change), View (the file as it was
//! then) and Blame (the Blame view at that commit). "Detect and follow renames" (on) goes on through renames.
//!
//! The panel is the kit's modal one, fixed in size (the original's is a resizable window that does not block the app): the deviation every
//! panel of this app has. The list's loading state is a few grey bars, not the original's shimmer; the diff viewer is the Diff tab's
//! own. The Commit tab's viewer options start at the defaults, the Diff tab's are the remembered ones.

use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align2, Color32, Context, CornerRadius, FontId, Key, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2,
};
use gx_feature_files::{FilesState, Output, Request};
use gx_feature_ui_prefs::UiPrefsState;
use gx_git_model::GitRevision;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::{designed_width, weight_family};
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, underline_tabs_with_icons, TabSpec, TAB_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton};
use gx_ui_kit::widgets::panel::{show_panel_with_footer, PanelSpec};
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{FooterButton, BUTTON_HEIGHT};
use gx_ui_kit::widgets::sidebar::ellipsize;
use serde_json::json;

use crate::blame_dialog::BlameState;
use crate::diff_tab::{
    prepare_viewer, put, viewer_toolbar, DiffState, HINT_SIZE, TOOLBAR_HEIGHT, TOOLBAR_PAD,
};
use crate::grid_model::{relative_date, short_id};
use crate::lower_model::{format_full_date, local_offset_seconds};
use crate::operation_dialog::CHOICE_ROW;
use crate::process_sheet::{self, SheetState};
use crate::revision_grid::{CELL_PAD, HEADER_BORDER, HEADER_HEIGHT};
use crate::splits::row_splitter;
use crate::Intent;

/// The panel's size (`width={980} height={680}`).
pub const WIDTH: f32 = 980.0;
pub const HEIGHT: f32 = 680.0;
/// `.ui-dialog-body { padding: 12px }`.
const PAD: f32 = 12.0;
/// A history row (`rowHeight={22}`).
const ROW_HEIGHT: f32 = 22.0;
/// The columns: Author Name 140, Date 130, Commit ID 80, and the message takes the rest (at least 120).
const AUTHOR_WIDTH: f32 = 140.0;
const DATE_WIDTH: f32 = 130.0;
const ID_WIDTH: f32 = 80.0;
const MESSAGE_MIN: f32 = 120.0;
/// The grid's height before one was remembered (`usePersistedState("filehistory.height", 260)`), the key, and the limits
/// (`minFirst={80} minSecond={120}`).
pub const GRID_DEFAULT: f32 = 260.0;
const HEIGHT_KEY: &str = "filehistory.height";
const GRID_MIN: f32 = 80.0;
const TABS_MIN: f32 = 120.0;
/// How many characters of an id the grid and the caption show (`shortId`).
const ID_LENGTH: usize = 8;
/// The Commit tab's padding (`.history-commit-tab`), and the gap between its three parts.
const COMMIT_PAD_X: f32 = 20.0;
const COMMIT_PAD_Y: f32 = 16.0;
const COMMIT_GAP: f32 = 12.0;
/// The message's line (`font-size: 12.5px; line-height: 1.6`).
const BODY_FONT: f32 = 12.5;
const BODY_LINE: f32 = 20.0;
/// The subject and the caption (`font-size: 12px`).
const SUBJECT_FONT: f32 = 12.0;

/// The test ids of the cells that are not the row itself: author, date and commit id.
const CELL_IDS: [Option<&str>; 4] = [
    None,
    Some("file-history-author"),
    Some("file-history-date"),
    Some("file-history-id"),
];

/// The four tabs, in the original's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Commit,
    Diff,
    View,
    Blame,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Commit, Tab::Diff, Tab::View, Tab::Blame];

    /// The tab's title.
    pub fn title(self) -> &'static str {
        match self {
            Tab::Commit => "Commit",
            Tab::Diff => "Diff",
            Tab::View => "View",
            Tab::Blame => "Blame",
        }
    }

    /// The tab's test id (`tab-${id}`).
    pub fn test_id(self) -> &'static str {
        match self {
            Tab::Commit => "tab-commit",
            Tab::Diff => "tab-diff",
            Tab::View => "tab-view",
            Tab::Blame => "tab-blame",
        }
    }

    /// The icon before the title (`CommitSummary`, `Diff`, `ViewFile`, `Blame`).
    pub fn icon(self) -> &'static str {
        match self {
            Tab::Commit => "check",
            Tab::Diff => "diff",
            Tab::View => "file-text",
            Tab::Blame => "text-search",
        }
    }
}

/// The widths of the four columns for a grid `total` wide: the three fixed ones, and the message with what is left (at least 120).
pub fn column_widths(total: f32) -> [f32; 4] {
    [
        MESSAGE_MIN.max(total - AUTHOR_WIDTH - DATE_WIDTH - ID_WIDTH),
        AUTHOR_WIDTH,
        DATE_WIDTH,
        ID_WIDTH,
    ]
}

/// The four cells of a history row (`renderCell`): the subject, the author, how long ago, and the first 8 characters of the id.
pub fn row_texts(revision: &GitRevision, now: i64) -> [String; 4] {
    [
        revision.subject.clone(),
        revision.author.clone().unwrap_or_default(),
        relative_date(revision.author_unix_time, now),
        short_id(revision.object_id.as_str(), ID_LENGTH),
    ]
}

/// The Commit tab's caption (`{shortId(id)} · {formatFullDate(time)}`); `offset` is the zone in seconds east of UTC.
pub fn caption(revision: &GitRevision, offset: i32) -> String {
    format!(
        "{} · {}",
        short_id(revision.object_id.as_str(), ID_LENGTH),
        format_full_date(revision.author_unix_time, offset)
    )
}

/// What the list shows (`getHistoryEmptyMessage` and the rows).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Nothing has answered yet: the grey bars.
    Loading,
    /// The read failed; the message and a Retry button.
    Failed(String),
    /// The file has no history: "No history for this file."
    Empty,
    /// This many rows.
    Rows(usize),
}

/// What the list shows for the answer of the read that was last asked (`None` while it runs).
pub fn shown(result: Option<&Result<Vec<GitRevision>, String>>) -> Shown {
    match result {
        None => Shown::Loading,
        Some(Err(error)) => Shown::Failed(error.clone()),
        Some(Ok(rows)) if rows.is_empty() => Shown::Empty,
        Some(Ok(rows)) => Shown::Rows(rows.len()),
    }
}

/// The row a key moves the active row to (`getNavigationTarget`): one down or up, a page, the first or the last; `None` for any other key
/// and for an empty list. `page` is the rows that fit less one.
pub fn navigation_target(key: Key, active: usize, count: usize, page: usize) -> Option<usize> {
    // 1. An empty list has nowhere to go.
    if count == 0 {
        return None;
    }
    let last = count - 1;
    match key {
        Key::ArrowDown => Some(last.min(active + 1)),
        Key::ArrowUp => Some(active.saturating_sub(1)),
        Key::PageDown => Some(last.min(active + page)),
        Key::PageUp => Some(active.saturating_sub(page)),
        Key::Home => Some(0),
        Key::End => Some(last),
        _ => None,
    }
}

/// The scroll offset after `index` was made the active row (`ensureVisible`): unchanged when its row is in view, otherwise the least
/// scroll that brings it to the near edge. `view` is the height of the rows' area (the grid less its header).
pub fn scroll_to_reveal(offset: f32, index: usize, view: f32) -> f32 {
    let top = index as f32 * ROW_HEIGHT;
    // 1. Above the view: the row's top becomes the top.
    if top < offset {
        return top;
    }
    // 2. Below it: the row's bottom becomes the bottom.
    let bottom = top + ROW_HEIGHT;
    if bottom > offset + view {
        return bottom - view;
    }
    offset
}

/// `getRevisions({ paths: [path], follow, … })` for the history list.
fn history_request(path: &str, follow: bool) -> serde_json::Value {
    json!({ "kind": "fileHistory", "path": path, "follow": follow })
}

/// What a row of the commit menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    Copy,
    Revert,
    CherryPick,
}

/// The rows of a commit's menu (`gridMenu`), in the original's order.
fn menu_entries() -> Vec<Entry> {
    let row = |id: &str, label: &str| {
        Entry::Row(Row {
            id: id.to_owned(),
            test_id: format!("history-menu-{id}"),
            label: label.to_owned(),
            lead: Lead::Check(false),
            shortcut: None,
            enabled: true,
            tooltip: None,
        })
    };
    vec![
        row("copy", "Copy commit hash"),
        row("revert", "Revert this commit…"),
        row("cherry", "Cherry pick this commit…"),
    ]
}

/// The row a menu id names.
fn pick_of(id: &str) -> Option<Pick> {
    match id {
        "copy" => Some(Pick::Copy),
        "revert" => Some(Pick::Revert),
        "cherry" => Some(Pick::CherryPick),
        _ => None,
    }
}

/// The intent of a revert or a cherry pick from the menu: the original calls `revertCommit(id)` and `cherryPick(id)` with no options, so
/// the commands' own defaults apply (commit at once, no reference line).
fn operation_intent(pick: Pick, object_id: &str, session: SessionId) -> Option<(Intent, &'static str)> {
    let (id, label) = match pick {
        Pick::Revert => ("history.revert", "Revert commit"),
        Pick::CherryPick => ("history.cherryPick", "Cherry pick"),
        Pick::Copy => return None,
    };
    Some((
        Intent::Run {
            id: id.to_owned(),
            params: json!({ "objectId": object_id }),
            repo: Some(session.0),
        },
        label,
    ))
}

/// The dialog's own state.
#[derive(Clone, Debug)]
pub struct FileHistoryState {
    path: String,
    /// "Detect and follow renames".
    follow: bool,
    /// The `follow` the last history read was made with (`None` before the first, or after Retry).
    asked: Option<bool>,
    /// The `follow` whose answer the selection was last reset for (`useEffect(() => setSelected(0), [history.data])`).
    reset_for: Option<bool>,
    selected: usize,
    tab: Tab,
    /// The grid's height, and the height being dragged.
    height: f32,
    resize: Option<f32>,
    /// The first frame reads the remembered height.
    started: bool,
    /// The grid has the keyboard (a click on it).
    focused: bool,
    /// The grid's scroll offset, and the one to jump to.
    scroll: f32,
    scroll_to: Option<f32>,
    /// The options of the Commit tab's viewer and of the Diff tab's.
    commit_view: DiffState,
    diff_view: DiffState,
    /// The diff and the content last asked for (`id|path|context`, `id|path`).
    diff_asked: Option<String>,
    content_asked: Option<String>,
    /// The Blame tab's view.
    blame: BlameState,
    /// The commit menu: where it opened and the row it is for.
    menu: Option<(Rect, usize)>,
}

impl FileHistoryState {
    /// The dialog for `path`.
    pub fn new(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            follow: true,
            asked: None,
            reset_for: None,
            selected: 0,
            tab: Tab::Commit,
            height: GRID_DEFAULT,
            resize: None,
            started: false,
            focused: false,
            scroll: 0.0,
            scroll_to: None,
            commit_view: DiffState::default(),
            diff_view: DiffState::default(),
            diff_asked: None,
            content_asked: None,
            blame: BlameState::new(path, None),
            menu: None,
        }
    }
}

/// The newest `fileHistory` answer when it is for this file and this `follow`.
fn history_of<'a>(
    view: &'a ReadView<'_>,
    session: SessionId,
    path: &str,
    follow: bool,
) -> Option<Result<&'a [GitRevision], &'a str>> {
    let answer = view.session::<FilesState>(session)?.answer("fileHistory")?;
    match (&answer.request, &answer.result) {
        (
            Request::FileHistory {
                path: asked,
                follow: asked_follow,
            },
            result,
        ) if asked == path && *asked_follow == follow => Some(match result {
            Ok(Output::History(rows)) => Ok(rows.as_slice()),
            Ok(_) => Ok(&[]),
            Err(error) => Err(error.as_str()),
        }),
        _ => None,
    }
}

/// The patch the Commit and Diff tabs show: the answer of the `historyDiff` read for this commit, file and context.
fn diff_of<'a>(
    view: &'a ReadView<'_>,
    session: SessionId,
    object_id: &str,
    path: &str,
    context: u32,
) -> Option<&'a Result<Output, String>> {
    let answer = view.session::<FilesState>(session)?.answer("historyDiff")?;
    match &answer.request {
        Request::HistoryDiff {
            object_id: asked,
            path: asked_path,
            text,
        } if asked == object_id && asked_path == path && text.context_lines == Some(context) => {
            Some(&answer.result)
        }
        _ => None,
    }
}

/// The file as the View tab shows it: the answer of the `historyContent` read for this commit and file.
fn content_of<'a>(
    view: &'a ReadView<'_>,
    session: SessionId,
    revision: &str,
    path: &str,
) -> Option<&'a Result<Output, String>> {
    let answer = view.session::<FilesState>(session)?.answer("historyContent")?;
    match &answer.request {
        Request::HistoryContent {
            revision: asked,
            path: asked_path,
        } if asked == revision && asked_path == path => Some(&answer.result),
        _ => None,
    }
}

/// Draws the dialog (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<FileHistoryState>,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The first frame reads the remembered height of the grid.
    if !st.started {
        st.started = true;
        let stored = view.slice::<UiPrefsState>().and_then(|p| p.get(HEIGHT_KEY));
        st.height = stored
            .and_then(serde_json::Value::as_f64)
            .filter(|h| *h > 0.0)
            .map_or(GRID_DEFAULT, |h| h.round() as f32);
    }
    // 2. The history is asked for once per setting of the box (Retry asks again).
    if st.asked != Some(st.follow) {
        st.asked = Some(st.follow);
        out.push(crate::file_tree_tab::read_request(
            session,
            history_request(&st.path, st.follow),
        ));
    }
    let answer = history_of(view, session, &st.path, st.follow);
    let rows: Option<Result<Vec<GitRevision>, String>> =
        answer.map(|a| a.map(<[GitRevision]>::to_vec).map_err(str::to_owned));
    // 3. A new answer selects the newest commit again.
    if rows.is_some() && st.reset_for != Some(st.follow) {
        st.reset_for = Some(st.follow);
        st.selected = 0;
        st.scroll = 0.0;
        st.scroll_to = Some(0.0);
    }
    let list: &[GitRevision] = match &rows {
        Some(Ok(list)) => list,
        _ => &[],
    };
    let current = list.get(st.selected);
    // 4. The reads of the tab that is showing: the file's change in the commit, or the file in it.
    //    The Diff tab's options are the remembered ones, the Commit tab's its own (`history-dialogs.tsx`).
    match st.tab {
        Tab::Commit => prepare_viewer(ctx, view, &mut st.commit_view, false, out),
        Tab::Diff => prepare_viewer(ctx, view, &mut st.diff_view, true, out),
        _ => {}
    }
    if let Some(revision) = current {
        ask_tab(&mut st, session, revision.object_id.as_str(), out);
    }
    // 5. The panel: only a Close button (Enter and Escape press it too; a menu above takes Escape first).
    let buttons = [FooterButton {
        label: "Close",
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    }];
    let title = format!("File history: {}", st.path);
    let keys = st.menu.is_none() && !crate::blame_dialog::menu_is_open(&st.blame);
    let spec = PanelSpec {
        test_id: "file-history-dialog",
        title: &title,
        icon: "file-history",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys,
        plain_body: true,
        footer_strip: Some(BUTTON_HEIGHT),
        over_dialog: false,
        covered: false,
    };
    let follow = st.follow;
    let mut toggled = false;
    let shown_now = shown(rows.as_ref());
    let outcome = show_panel_with_footer(
        ctx,
        &spec,
        |ui| draw(ui, view, session, &mut st, &shown_now, list, out),
        |ui, rect| {
            // The strip is the button row's height; the box is centred in it.
            let top = rect.min.y + (rect.height() - CHOICE_ROW) / 2.0;
            toggled = choice(
                ui,
                Pos2::new(rect.min.x, top),
                "Detect and follow renames",
                follow,
                false,
                "file-history-follow",
            )
            .clicked();
        },
    );
    if toggled {
        st.follow = !st.follow;
    }
    // 6. The commit menu, on a layer above the panel.
    show_menu(ctx, view, session, &mut st, list, sheet, out);
    // 7. Close, Escape, Enter and the close control close it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-ok") || outcome.escape || outcome.enter || outcome.close {
        return;
    }
    *slot = Some(st);
}

/// Sends the read the showing tab needs for the selected commit, once per commit, file and context.
fn ask_tab(st: &mut FileHistoryState, session: SessionId, object_id: &str, out: &mut Vec<Intent>) {
    match st.tab {
        // 1. Commit and Diff show the file's change in the commit.
        Tab::Commit | Tab::Diff => {
            let options = if st.tab == Tab::Commit {
                &st.commit_view
            } else {
                &st.diff_view
            };
            let key = format!("{object_id}|{}|{}", st.path, options.read_options());
            if st.diff_asked.as_deref() != Some(&key) {
                st.diff_asked = Some(key);
                out.push(crate::file_tree_tab::read_request(
                    session,
                    options.with_whitespace(json!({ "kind": "historyDiff", "objectId": object_id, "path": st.path, "contextLines": options.context })),
                ));
            }
        }
        // 2. View shows the file as it was.
        Tab::View => {
            let key = format!("{object_id}|{}", st.path);
            if st.content_asked.as_deref() != Some(&key) {
                st.content_asked = Some(key);
                out.push(crate::file_tree_tab::read_request(
                    session,
                    json!({ "kind": "historyContent", "revision": object_id, "path": st.path }),
                ));
            }
        }
        // 3. Blame asks for itself (it is the Blame view).
        Tab::Blame => {}
    }
}

/// The commit menu: a row copies the hash or starts a revert or a cherry pick of that commit; a press outside closes it.
fn show_menu(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut FileHistoryState,
    list: &[GitRevision],
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    let Some((anchor, index)) = st.menu else {
        return;
    };
    let entries = menu_entries();
    let width = crate::commit_dialog::menu_width(ctx, &entries);
    // The popover's fill is translucent: over the panel's text the words would be read through it, so it gets an opaque backing first.
    let size = popover_menu::popover_size(width, &entries);
    let origin = popover_menu::popover_origin(anchor, size, ctx.screen_rect().size());
    let backing = egui::LayerId::new(
        egui::Order::Debug,
        egui::Id::new(("popover-menu", "history-menu")),
    );
    ctx.layer_painter(backing).rect_filled(
        Rect::from_min_size(origin, size),
        CornerRadius::same(popover_menu::RADIUS as u8),
        Design::of(ctx.style().visuals.dark_mode).content,
    );
    let menu = popover_menu::show_ordered(
        ctx,
        "history-menu",
        anchor,
        width,
        &entries,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(id) = menu.chosen {
        st.menu = None;
        let Some(revision) = list.get(index) else {
            return;
        };
        let object_id = revision.object_id.as_str();
        match pick_of(&id) {
            Some(Pick::Copy) => ctx.copy_text(object_id.to_owned()),
            Some(pick) => {
                // `ui.operations.run` without `showOutput`: nothing shows unless it fails; the dialog stays open, so a failure's sheet dims and
                // blocks it too.
                if let Some((intent, label)) = operation_intent(pick, object_id, session) {
                    process_sheet::begin_quiet_above_dialogs(sheet, view, session, label);
                    out.push(intent);
                }
            }
            None => {}
        }
    } else if menu.close {
        st.menu = None;
    }
}

/// The body: the history grid, the splitter and the tabs under it.
fn draw(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut FileHistoryState,
    shown_now: &Shown,
    list: &[GitRevision],
    out: &mut Vec<Intent>,
) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let page = ui.max_rect().shrink(PAD);
    // 1. The grid takes its remembered (or dragged) height, kept inside its limits; a 1 px splitter; the tabs take the rest.
    let first = crate::splits::clamp_first(st.resize.unwrap_or(st.height), page.height(), GRID_MIN, TABS_MIN);
    let grid = Rect::from_min_size(page.min, Vec2::new(page.width(), first));
    let line = Rect::from_min_size(grid.left_bottom(), Vec2::new(page.width(), 1.0));
    let tabs = Rect::from_min_max(line.left_bottom(), page.max);
    ui.painter().rect_filled(line, 0.0, d.separator);
    row_splitter(
        ui,
        &d,
        "file-history-split",
        line,
        page,
        &mut st.height,
        &mut st.resize,
        (GRID_MIN, TABS_MIN),
        HEIGHT_KEY,
        out,
    );
    draw_grid(ui, &d, grid, st, shown_now, list);
    draw_tabs(ui, view, session, &d, tabs, st, list.get(st.selected), out);
}

/// The grid: its header, then the rows (or the one message there is) scrolled under it; a click selects, a right click selects and opens the
/// menu, and the arrow, page, Home and End keys move the active row while the grid has the keyboard.
fn draw_grid(
    ui: &mut Ui,
    d: &Design,
    grid: Rect,
    st: &mut FileHistoryState,
    shown_now: &Shown,
    list: &[GitRevision],
) {
    // 1. The grid is a node (`file-history-grid`); a press on it gives it the keyboard.
    let id = ui.id().with("file-history-grid");
    let node = ui.interact(grid, id, Sense::click());
    tag(ui.ctx(), &node, Some("file-history-grid"));
    name(ui.ctx(), &node, "File history");
    if node.clicked() || node.secondary_clicked() {
        node.request_focus();
    }
    st.focused = node.has_focus();
    ui.painter().rect_filled(grid, 0.0, d.content);
    // 2. The header: four small upper-case titles and a rule under them.
    let widths = column_widths(grid.width());
    let columns = column_rects(grid, &widths);
    draw_header(ui, d, grid, &columns);
    let body = Rect::from_min_max(
        Pos2::new(grid.min.x, grid.min.y + HEADER_HEIGHT + HEADER_BORDER),
        grid.max,
    );
    // 3. The keyboard.
    if st.focused {
        keys(ui, st, node.id, list.len(), body.height());
    }
    // 4. Under the header: the rows, or the message.
    match shown_now {
        Shown::Loading => draw_skeleton(ui, d, body),
        Shown::Failed(error) => draw_failed(ui, d, body, error, st),
        Shown::Empty => {
            let response = ui.interact(
                Rect::from_min_size(body.min, Vec2::new(body.width(), ROW_HEIGHT)),
                id.with("empty"),
                Sense::hover(),
            );
            tag(ui.ctx(), &response, Some("file-history-empty"));
            name(ui.ctx(), &response, "No history for this file.");
            put(
                ui,
                body.min.x,
                body.min.y + ROW_HEIGHT / 2.0,
                "No history for this file.",
                FontId::new(SUBJECT_FONT, weight_family(400)),
                d.label,
            );
        }
        Shown::Rows(_) => draw_rows(ui, d, body, &columns, st, list, node.id),
    }
}

/// The four column rectangles of a grid, side by side from its left edge.
fn column_rects(grid: Rect, widths: &[f32; 4]) -> [Rect; 4] {
    let mut x = grid.min.x;
    widths.map(|w| {
        let rect = Rect::from_min_size(Pos2::new(x, grid.min.y), Vec2::new(w, grid.height()));
        x += w;
        rect
    })
}

/// The header: the four titles (12 px, semibold, 0.4 px letter spacing, upper case) and the border under them.
fn draw_header(ui: &Ui, d: &Design, grid: Rect, columns: &[Rect; 4]) {
    for (rect, title) in columns
        .iter()
        .zip(["MESSAGE", "AUTHOR NAME", "DATE", "COMMIT ID"])
    {
        // 1. A title wider than its cell's content box is cut with an ellipsis (`.ui-grid-header-title`), "COMMIT ID" in an 80 px column.
        let font = FontId::new(12.0, weight_family(600));
        let limit = (rect.width() - 2.0 * CELL_PAD).max(0.0);
        let title = ellipsize(title, limit, |t| designed(ui, t, &font, 0.4));
        let mut job = LayoutJob::default();
        job.append(
            &title,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: d.label_3,
                extra_letter_spacing: 0.4,
                ..TextFormat::default()
            },
        );
        let galley = ui.painter().layout_job(job);
        let origin = Pos2::new(
            rect.min.x + CELL_PAD,
            grid.min.y + HEADER_HEIGHT / 2.0 - galley.size().y / 2.0,
        );
        ui.painter().galley(origin, galley, d.label_3);
    }
    let border = Rect::from_min_size(
        Pos2::new(grid.min.x, grid.min.y + HEADER_HEIGHT),
        Vec2::new(grid.width(), HEADER_BORDER),
    );
    ui.painter().rect_filled(border, 0.0, d.separator);
}

/// Six grey bars where the rows will be (`ListSkeleton`: widths 72, 54, 86, 63, 78 and 47 per cent, 10 px high, in 24 px rows).
fn draw_skeleton(ui: &mut Ui, d: &Design, body: Rect) {
    let response = ui.interact(body, ui.id().with("file-history-loading"), Sense::hover());
    tag(ui.ctx(), &response, Some("file-history-loading"));
    for (n, share) in [0.72_f32, 0.54, 0.86, 0.63, 0.78, 0.47].iter().enumerate() {
        let top = body.min.y + n as f32 * 24.0 + 7.0;
        let bar = Rect::from_min_size(
            Pos2::new(body.min.x + 8.0, top),
            Vec2::new((body.width() - 16.0) * share, 10.0),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(3), d.separator);
    }
}

/// The failure of the read, in the danger ink, with a Retry button after it (`LoadError`).
fn draw_failed(ui: &mut Ui, d: &Design, body: Rect, error: &str, st: &mut FileHistoryState) {
    let width = put(
        ui,
        body.min.x + 10.0,
        body.min.y + 18.0,
        error,
        FontId::new(SUBJECT_FONT, weight_family(400)),
        d.danger,
    );
    let response = ui.interact(
        Rect::from_min_size(
            Pos2::new(body.min.x + 10.0, body.min.y + 6.0),
            Vec2::new(width, 24.0),
        ),
        ui.id().with("file-history-error"),
        Sense::hover(),
    );
    tag(ui.ctx(), &response, Some("file-history-error"));
    name(ui.ctx(), &response, error);
    let retry = native_button_at(
        ui,
        Rect::from_min_size(
            Pos2::new(body.min.x + 10.0 + width + 10.0, body.min.y + 6.0),
            Vec2::new(56.0, 24.0),
        ),
        &NativeButton {
            label: Some("Retry"),
            width: Some(56.0),
            height: 24.0,
            font_size: 12.0,
            test_id: Some("file-history-retry"),
            ..NativeButton::default()
        },
    );
    // Retry asks for the history again.
    if retry.clicked() {
        st.asked = None;
        st.reset_for = None;
    }
}

/// The keys of a grid that has the keyboard: they move the active row, which is the selected one, and scroll it into view.
fn keys(ui: &mut Ui, st: &mut FileHistoryState, id: egui::Id, count: usize, view: f32) {
    // 1. The arrows are the grid's: egui would move the focus to another widget on them.
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            egui::EventFilter {
                vertical_arrows: true,
                ..Default::default()
            },
        );
    });
    // 2. A page is the rows that fit, less one (at least one).
    let page = ((view / ROW_HEIGHT).floor() as usize).saturating_sub(1).max(1);
    for key in [
        Key::ArrowDown,
        Key::ArrowUp,
        Key::PageDown,
        Key::PageUp,
        Key::Home,
        Key::End,
    ] {
        if !ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
            continue;
        }
        if let Some(target) = navigation_target(key, st.selected, count, page) {
            st.selected = target;
            st.scroll_to = Some(scroll_to_reveal(st.scroll, target, view));
        }
    }
}

/// The rows in view, scrolled under the header.
fn draw_rows(
    ui: &mut Ui,
    d: &Design,
    body: Rect,
    columns: &[Rect; 4],
    st: &mut FileHistoryState,
    list: &[GitRevision],
    grid: egui::Id,
) {
    // The relative dates read the clock once per frame.
    let now = crate::revision_grid::now_seconds();
    let mut inner = ui.new_child(UiBuilder::new().id_salt("file-history-body").max_rect(body));
    inner.set_clip_rect(body.intersect(ui.clip_rect()));
    // Rows touch each other: no item spacing between them.
    inner.spacing_mut().item_spacing.y = 0.0;
    let mut area = ScrollArea::vertical()
        .id_salt("file-history-scroll")
        .auto_shrink([false, false]);
    if let Some(offset) = st.scroll_to.take() {
        area = area.vertical_scroll_offset(offset);
    }
    let mut picked: Option<usize> = None;
    let mut menu_at: Option<(usize, Pos2)> = None;
    let output = area.show_rows(&mut inner, ROW_HEIGHT, list.len(), |ui, range| {
        for index in range {
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width().max(1.0), ROW_HEIGHT),
                Sense::hover(),
            );
            let response = ui.interact(rect, ui.id().with(("history-row", index)), Sense::CLICK);
            gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::Row);
            let selected = index == st.selected;
            // 1. The background: the selection's tint, or the hover layer.
            if selected {
                ui.painter().rect_filled(rect, 0.0, d.selection_tint);
            } else if response.hovered() {
                ui.painter().rect_filled(rect, 0.0, d.control_hover);
            }
            // 2. The four cells, each cut with an ellipsis before its right padding.
            let texts = row_texts(&list[index], now);
            for (n, text) in texts.iter().enumerate() {
                let cell = Rect::from_min_max(
                    Pos2::new(columns[n].min.x, rect.min.y),
                    Pos2::new(columns[n].max.x, rect.max.y),
                );
                cell_text(ui, d, cell, text);
                // The author, the date and the id are nodes too (the subject's is the row's), so the cells can be read and measured.
                if let Some(cell_id) = CELL_IDS[n] {
                    let node = ui.interact(cell, ui.id().with((cell_id, index)), Sense::hover());
                    tag(ui.ctx(), &node, Some(cell_id));
                    name(ui.ctx(), &node, text);
                }
            }
            // 3. The row is a node the tests and the screen reader find: the subject names it.
            tag(ui.ctx(), &response, Some("file-history-row"));
            name(ui.ctx(), &response, &texts[0]);
            if response.clicked() {
                picked = Some(index);
            }
            if let (true, Some(at)) = (response.secondary_clicked(), response.interact_pointer_pos()) {
                menu_at = Some((index, at));
            }
        }
    });
    st.scroll = output.state.offset.y;
    // 4. A click selects; a right click selects and opens the menu at the pointer. The rows lie over the grid, so a press on one gives the
    //    grid the keyboard (the arrow, page, Home and End keys act while it has it).
    if let Some(index) = picked {
        st.selected = index;
        ui.memory_mut(|m| m.request_focus(grid));
    }
    if let Some((index, at)) = menu_at {
        st.selected = index;
        ui.memory_mut(|m| m.request_focus(grid));
        st.menu = Some((Rect::from_min_size(at, Vec2::ZERO), index));
    }
}

/// One cell's text: 12 px, left-aligned 10 px in, cut with an ellipsis before the right padding.
fn cell_text(ui: &Ui, d: &Design, cell: Rect, text: &str) {
    let font = FontId::new(SUBJECT_FONT, weight_family(400));
    let limit = (cell.width() - 2.0 * CELL_PAD).max(0.0);
    // The text is cut where the reference's font would cut it, not where egui's wider step does.
    let measure = |t: &str| designed(ui, t, &font, 0.0);
    let shown = ellipsize(text, limit, measure);
    ui.painter().text(
        Pos2::new(cell.min.x + CELL_PAD, cell.center().y),
        Align2::LEFT_CENTER,
        shown,
        font,
        d.label,
    );
}

/// The width `text` has in the design's font (egui steps the font size up, so its own width is wider), with `spacing` more points after
/// each character (the header's letter spacing).
fn designed(ui: &Ui, text: &str, font: &FontId, spacing: f32) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    designed_width(galley.size().x, font.size, ui.ctx().pixels_per_point())
        + spacing * text.chars().count() as f32
}

/// The tabs: the strip with its four tabs, then the page of the selected one.
#[allow(clippy::too_many_arguments)]
fn draw_tabs(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    d: &Design,
    tabs: Rect,
    st: &mut FileHistoryState,
    current: Option<&GitRevision>,
    out: &mut Vec<Intent>,
) {
    // 1. The strip is 32 px high with its border under it; a press on a tab selects it.
    let strip = Rect::from_min_size(tabs.min, Vec2::new(tabs.width(), TAB_HEIGHT));
    let specs: Vec<TabSpec<'_>> = Tab::ALL
        .iter()
        .map(|t| TabSpec {
            label: t.title(),
            test_id: t.test_id(),
        })
        .collect();
    let icons: Vec<&str> = Tab::ALL.iter().map(|t| t.icon()).collect();
    let selected = Tab::ALL.iter().position(|t| *t == st.tab).unwrap_or(0);
    if let Some(index) = underline_tabs_with_icons(ui, strip, &specs, &icons, selected) {
        st.tab = Tab::ALL[index];
    }
    // 2. The page under the strip and its 1 px border.
    let page = Rect::from_min_max(Pos2::new(tabs.min.x, tabs.min.y + TAB_HEIGHT + 1.0), tabs.max);
    let node = ui.interact(page, ui.id().with("file-history-page"), Sense::hover());
    tag(ui.ctx(), &node, Some("file-history-page"));
    match st.tab {
        Tab::Commit => commit_tab(ui, view, session, d, page, st, current),
        Tab::Diff => diff_tab(ui, view, session, d, page, st, current),
        Tab::View => view_tab(ui, view, session, d, page, st, current),
        Tab::Blame => crate::blame_dialog::embedded(
            ui,
            view,
            session,
            page,
            &mut st.blame,
            current.map(|c| c.object_id.as_str()),
            out,
        ),
    }
}

/// A line of text where the original puts `.file-viewer-message` (padding 12, the secondary ink, 13 px).
fn message(ui: &mut Ui, d: &Design, area: Rect, text: &str, test_id: &'static str) {
    let font = FontId::new(13.0, weight_family(400));
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, d.label_2);
    let at = Pos2::new(area.min.x + PAD, area.min.y + PAD);
    let rect = Rect::from_min_size(at, galley.size());
    ui.painter().galley(at, galley, d.label_2);
    let response = ui.interact(rect, ui.id().with(test_id), Sense::hover());
    tag(ui.ctx(), &response, Some(test_id));
    name(ui.ctx(), &response, text);
}

/// The Commit tab: the message above the file's change in that commit.
fn commit_tab(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    d: &Design,
    page: Rect,
    st: &mut FileHistoryState,
    current: Option<&GitRevision>,
) {
    // 1. Without a commit there is only the hint.
    let Some(revision) = current else {
        message(ui, d, page, "Select a revision.", "history-select-revision");
        return;
    };
    let inner = page.shrink2(Vec2::new(COMMIT_PAD_X, COMMIT_PAD_Y));
    // 2. The header: the subject (12 px, semibold) over the caption (12 px, secondary ink).
    let subject = ui.painter().layout_no_wrap(
        revision.subject.clone(),
        FontId::new(SUBJECT_FONT, weight_family(600)),
        d.label,
    );
    let caption_text = caption(revision, local_offset_seconds(revision.author_unix_time));
    let caption_galley = ui.painter().layout_no_wrap(
        caption_text.clone(),
        FontId::new(SUBJECT_FONT, weight_family(400)),
        d.label_2,
    );
    let subject_rect = Rect::from_min_size(inner.min, subject.size());
    let caption_rect = Rect::from_min_size(Pos2::new(inner.min.x, subject_rect.max.y), caption_galley.size());
    ui.painter().galley(subject_rect.min, subject, d.label);
    ui.painter().galley(caption_rect.min, caption_galley, d.label_2);
    for (rect, id, text) in [
        (subject_rect, "history-commit-subject", revision.subject.as_str()),
        (caption_rect, "history-commit-caption", caption_text.as_str()),
    ] {
        let response = ui.interact(rect, ui.id().with(id), Sense::hover());
        tag(ui.ctx(), &response, Some(id));
        name(ui.ctx(), &response, text);
    }
    // 3. The message, as it is written, wrapped at the page (`white-space: pre-wrap`, 12.5 px on 20 px lines).
    let body_top = caption_rect.max.y + COMMIT_GAP;
    let mut job = LayoutJob::default();
    job.wrap.max_width = inner.width();
    job.append(
        revision.body.as_deref().unwrap_or(""),
        0.0,
        TextFormat {
            font_id: FontId::new(BODY_FONT, weight_family(400)),
            color: d.label,
            line_height: Some(BODY_LINE),
            ..TextFormat::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    let body_rect = Rect::from_min_size(Pos2::new(inner.min.x, body_top), galley.size());
    ui.painter().galley(body_rect.min, galley, d.label);
    let response = ui.interact(body_rect, ui.id().with("history-commit-body"), Sense::hover());
    tag(ui.ctx(), &response, Some("history-commit-body"));
    name(ui.ctx(), &response, revision.body.as_deref().unwrap_or(""));
    // 4. The viewer takes what is left.
    let viewer_top = body_rect.max.y + COMMIT_GAP;
    let viewer = Rect::from_min_max(Pos2::new(inner.min.x, viewer_top.min(inner.max.y)), inner.max);
    viewer_area(
        ui,
        view,
        session,
        d,
        viewer,
        revision,
        &st.path,
        &mut st.commit_view,
    );
}

/// The Diff tab: the file's change in the commit, in the viewer, edge to edge.
fn diff_tab(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    d: &Design,
    page: Rect,
    st: &mut FileHistoryState,
    current: Option<&GitRevision>,
) {
    let Some(revision) = current else {
        message(ui, d, page, "Select a revision.", "history-select-revision");
        return;
    };
    viewer_area(ui, view, session, d, page, revision, &st.path, &mut st.diff_view);
}

/// A file viewer (`FileViewer mode="readonly"`): the toolbar, then the patch of `revision`'s change to `path`, or "Loading…".
#[allow(clippy::too_many_arguments)]
fn viewer_area(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    d: &Design,
    viewer: Rect,
    revision: &GitRevision,
    path: &str,
    options: &mut DiffState,
) {
    let node = ui.interact(viewer, ui.id().with("history-file-viewer"), Sense::hover());
    tag(ui.ctx(), &node, Some("history-file-viewer"));
    viewer_toolbar(ui, d, viewer, TOOLBAR_PAD, 0.0, options, None);
    let body = Rect::from_min_max(Pos2::new(viewer.min.x, viewer.min.y + TOOLBAR_HEIGHT), viewer.max);
    let answer = diff_of(view, session, revision.object_id.as_str(), path, options.context);
    let hint = |ui: &Ui, text: &str| {
        put(
            ui,
            body.min.x + 12.0,
            body.min.y + 20.0,
            text,
            FontId::new(HINT_SIZE, weight_family(400)),
            d.label_2,
        );
    };
    match answer {
        Some(Ok(Output::Patch(text))) => {
            crate::file_viewer::draw(
                ui,
                d,
                body,
                &crate::file_viewer::Shown::read_only(path, &text.text),
                &mut options.shown,
            );
            // The patch is a node named by its text, so what the viewer shows can be read.
            let node = ui.interact(body, ui.id().with("history-patch"), Sense::hover());
            tag(ui.ctx(), &node, Some("history-patch"));
            name(ui.ctx(), &node, &text.text);
        }
        Some(Ok(Output::TooLarge { .. })) => hint(ui, "The change is too large to show."),
        Some(Ok(_)) => hint(ui, "No changes."),
        Some(Err(error)) => hint(ui, error),
        None => hint(ui, "Loading…"),
    }
}

/// The View tab: the file as it was in the commit, or "The file does not exist at this revision.".
fn view_tab(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    d: &Design,
    page: Rect,
    st: &mut FileHistoryState,
    current: Option<&GitRevision>,
) {
    let Some(revision) = current else {
        message(
            ui,
            d,
            page,
            "The file does not exist at this revision.",
            "history-view-message",
        );
        return;
    };
    match content_of(view, session, revision.object_id.as_str(), &st.path) {
        None => message(ui, d, page, "Loading file…", "history-view-loading"),
        Some(Ok(Output::Content(text))) if text.is_binary => {
            message(
                ui,
                d,
                page,
                "Binary file — no text preview.",
                "history-view-message",
            );
        }
        Some(Ok(Output::Content(text))) => {
            crate::file_tree_tab::text_lines_as(
                ui,
                d,
                page,
                &text.text,
                "history-content",
                "history-content-text",
            );
            // The file is a node named by its text, so what the tab shows can be read.
            let node = ui.interact(page, ui.id().with("history-view-text"), Sense::hover());
            tag(ui.ctx(), &node, Some("history-view-text"));
            name(ui.ctx(), &node, &text.text);
        }
        Some(Ok(Output::TooLarge { .. })) => {
            message(
                ui,
                d,
                page,
                "The file is too large to show.",
                "history-view-message",
            );
        }
        // The file is not there at that commit (git refuses the path): the original's `file.data` stays empty.
        Some(_) => message(
            ui,
            d,
            page,
            "The file does not exist at this revision.",
            "history-view-message",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::parse_object_id;

    fn revision(id: &str, subject: &str, author: &str, time: i64) -> GitRevision {
        GitRevision {
            object_id: parse_object_id(id).expect("an id"),
            refs: Vec::new(),
            parent_ids: None,
            tree_id: None,
            author: Some(author.to_owned()),
            author_email: None,
            author_unix_time: time,
            committer: None,
            committer_email: None,
            commit_unix_time: time,
            subject: subject.to_owned(),
            body: Some(format!("{subject}\n\nmore")),
            has_multi_line_message: true,
            is_body_truncated: false,
            notes: None,
            is_autostash: false,
            reflog_selector: None,
        }
    }

    const ID: &str = "0123456789abcdef0123456789abcdef01234567";

    /// Spec (`HISTORY_COLUMNS`): Message 400 (fill, min 120), Author Name 140, Date 130, Commit ID 80; the message takes what the three leave.
    #[test]
    fn the_message_column_takes_what_the_other_three_leave_and_keeps_120() {
        assert_eq!(column_widths(954.0), [604.0, 140.0, 130.0, 80.0]);
        assert_eq!(column_widths(500.0), [150.0, 140.0, 130.0, 80.0]);
        // 1. Too narrow for the three and the minimum: the message keeps its 120 and the grid scrolls.
        assert_eq!(column_widths(400.0)[0], 120.0);
    }

    /// Spec (`renderCell`): the subject, the author, the relative date, and `shortId` of the object id (8 characters).
    #[test]
    fn a_row_shows_the_subject_the_author_how_long_ago_and_eight_characters_of_the_id() {
        let row = revision(ID, "Fix login", "Ada Author", 1_000_000 - 7_200);
        assert_eq!(
            row_texts(&row, 1_000_000),
            ["Fix login", "Ada Author", "2 hours ago", "01234567"]
        );
        // 1. An author that is not known is an empty cell, not a word.
        let mut nobody = row;
        nobody.author = None;
        assert_eq!(row_texts(&nobody, 1_000_000)[1], "");
    }

    /// Spec (`CommitTab`): the caption is `{shortId} · {formatFullDate}` (a dot with a space each side).
    #[test]
    fn the_caption_is_the_short_id_a_dot_and_the_full_date() {
        let row = revision(ID, "Fix login", "Ada", 1_700_000_000);
        assert_eq!(caption(&row, 0), "01234567 · 11/14/2023, 10:13:20 PM");
        // 1. The zone moves the date: five hours east is the next morning.
        assert_eq!(caption(&row, 5 * 3600), "01234567 · 11/15/2023, 3:13:20 AM");
    }

    /// Spec (`getHistoryEmptyMessage`): loading while nothing answered, the error with Retry, "No history for this file." for none, else rows.
    #[test]
    fn the_list_is_loading_failed_empty_or_rows() {
        assert_eq!(shown(None), Shown::Loading);
        assert_eq!(
            shown(Some(&Err("boom".to_owned()))),
            Shown::Failed("boom".to_owned())
        );
        assert_eq!(shown(Some(&Ok(Vec::new()))), Shown::Empty);
        let rows = vec![revision(ID, "a", "b", 1), revision(ID, "c", "d", 2)];
        assert_eq!(shown(Some(&Ok(rows))), Shown::Rows(2));
    }

    /// Spec (`getNavigationTarget`): down and up by one and stop at the ends, a page, Home and End; nothing for another key or no rows.
    #[test]
    fn the_keys_move_the_active_row_and_stop_at_the_ends() {
        assert_eq!(navigation_target(Key::ArrowDown, 0, 5, 3), Some(1));
        assert_eq!(navigation_target(Key::ArrowDown, 4, 5, 3), Some(4));
        assert_eq!(navigation_target(Key::ArrowUp, 0, 5, 3), Some(0));
        assert_eq!(navigation_target(Key::ArrowUp, 3, 5, 3), Some(2));
        assert_eq!(navigation_target(Key::PageDown, 0, 5, 3), Some(3));
        assert_eq!(navigation_target(Key::PageDown, 3, 5, 3), Some(4));
        assert_eq!(navigation_target(Key::PageUp, 4, 5, 3), Some(1));
        assert_eq!(navigation_target(Key::PageUp, 1, 5, 3), Some(0));
        assert_eq!(navigation_target(Key::Home, 3, 5, 3), Some(0));
        assert_eq!(navigation_target(Key::End, 1, 5, 3), Some(4));
        assert_eq!(navigation_target(Key::A, 1, 5, 3), None);
        assert_eq!(navigation_target(Key::ArrowDown, 0, 0, 3), None);
    }

    /// Spec (`ensureVisible`): a row in view leaves the scroll alone; one above brings its top to the top; one below its bottom to the bottom.
    #[test]
    fn a_row_out_of_view_is_scrolled_to_the_near_edge() {
        // 1. A view of 110 px holds five 22 px rows.
        assert_eq!(scroll_to_reveal(0.0, 2, 110.0), 0.0);
        assert_eq!(scroll_to_reveal(44.0, 2, 110.0), 44.0);
        // 2. Row 10 is below a view at 0: its bottom (242) becomes the bottom of the view.
        assert_eq!(scroll_to_reveal(0.0, 10, 110.0), 132.0);
        // 3. Row 1 is above a view at 100: its top (22) becomes the top.
        assert_eq!(scroll_to_reveal(100.0, 1, 110.0), 22.0);
        // 4. A row that ends exactly at the bottom edge is in view.
        assert_eq!(scroll_to_reveal(0.0, 4, 110.0), 0.0);
    }

    /// Spec (`tabs`): Commit, Diff, View, Blame in that order, with their icons and test ids `tab-<id>`.
    #[test]
    fn the_tabs_are_commit_diff_view_and_blame() {
        let rows: Vec<(&str, &str, &str)> = Tab::ALL
            .iter()
            .map(|t| (t.title(), t.test_id(), t.icon()))
            .collect();
        assert_eq!(
            rows,
            [
                ("Commit", "tab-commit", "check"),
                ("Diff", "tab-diff", "diff"),
                ("View", "tab-view", "file-text"),
                ("Blame", "tab-blame", "text-search"),
            ]
        );
    }

    /// Spec (`gridMenu`): "Copy commit hash", "Revert this commit…", "Cherry pick this commit…", in that order.
    #[test]
    fn the_commit_menu_has_the_three_rows_in_order() {
        let labels: Vec<String> = menu_entries()
            .into_iter()
            .filter_map(|e| match e {
                Entry::Row(r) => Some(r.label),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            [
                "Copy commit hash",
                "Revert this commit…",
                "Cherry pick this commit…"
            ]
        );
        assert_eq!(pick_of("copy"), Some(Pick::Copy));
        assert_eq!(pick_of("revert"), Some(Pick::Revert));
        assert_eq!(pick_of("cherry"), Some(Pick::CherryPick));
        assert_eq!(pick_of("other"), None);
    }

    /// Spec (`revertCommit(id)`, `cherryPick(id)`: no options): the commands get the id alone, with the labels of the original's operations.
    #[test]
    fn revert_and_cherry_pick_send_the_id_alone() {
        let session = SessionId(4);
        let (intent, label) = operation_intent(Pick::Revert, ID, session).expect("a revert");
        assert_eq!(label, "Revert commit");
        assert!(matches!(
            intent,
            Intent::Run { ref id, ref params, repo: Some(4) } if id == "history.revert" && *params == json!({ "objectId": ID })
        ));
        let (intent, label) = operation_intent(Pick::CherryPick, ID, session).expect("a cherry pick");
        assert_eq!(label, "Cherry pick");
        assert!(matches!(
            intent,
            Intent::Run { ref id, ref params, repo: Some(4) } if id == "history.cherryPick" && *params == json!({ "objectId": ID })
        ));
        assert!(operation_intent(Pick::Copy, ID, session).is_none());
    }

    /// Spec (`getRevisions({ paths: [path], follow, … })`): the request names the path and the setting of the box.
    #[test]
    fn the_history_request_carries_the_path_and_the_box() {
        assert_eq!(
            history_request("src/a.ts", true),
            json!({ "kind": "fileHistory", "path": "src/a.ts", "follow": true })
        );
        assert_eq!(history_request("a", false)["follow"], json!(false));
    }

    /// Spec (`useState(0)`, `usePersistedState("filehistory.height", 260)`, `useState(true)`): the dialog opens on the newest commit, the
    /// Commit tab and "Detect and follow renames" ticked.
    #[test]
    fn the_dialog_opens_on_the_newest_commit_the_commit_tab_and_follow_on() {
        let st = FileHistoryState::new("a.txt");
        assert_eq!(
            (st.selected, st.tab, st.follow, st.height),
            (0, Tab::Commit, true, 260.0)
        );
        assert_eq!(st.asked, None);
    }
}
