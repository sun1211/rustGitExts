//! The Diff tab: the changed-file list on the left, the file viewer on the right (spec: `diff-tab.tsx`, `file-status-list.tsx`,
//! `file-viewer.tsx`; numbers from `005-lower-tab-diff.layout.json` and `mac.css`).

use egui::{Color32, FontId, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2};
use gx_feature_files::{FilesState, Output, Request};
use gx_feature_status::StatusState;
use gx_git_model::models::status::StagedStatus;
use gx_git_model::GitItemStatus;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::{designed_width, weight_family};
use gx_ui_kit::theme::design::{css_color, token_rgba, Design};
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::{native_button_at, search_input_boxed, EditBox, NativeButton};
use gx_ui_kit::widgets::segmented_tabs::{segmented_group, SegTab};

use crate::diff_model::{
    context_label, filter_is_invalid, filter_names, less_context, more_context, patch_lines, split_path,
    status_of, toggle_entire_file, FileStatus, LineKind, Tone, DEFAULT_CONTEXT,
};
use crate::revision_grid::Primary;
use crate::Intent;

/// The file list's width; the viewer takes the rest after the 1 px divider.
pub const LIST_WIDTH: f32 = 280.0;
/// The viewer's toolbar: 8 px padding around 32 px buttons, a 1 px rule under it.
pub(crate) const TOOLBAR_HEIGHT: f32 = 48.0;
pub(crate) const TOOLBAR_PAD: f32 = 8.0;
/// A changed-files list's filter: the hint's ink starts 29 px in (pictures 005 and 020), two pixels before the left panel's field.
const FILTER_EDIT: EditBox = EditBox {
    left: 28.0,
    right: 8.0,
    height: 18.0,
};
/// Space between the toolbar's buttons.
const BUTTON_GAP: f32 = 10.0;
/// A file row's height.
const ROW_HEIGHT: f32 = 24.0;
/// A patch line's height.
const LINE_HEIGHT: f32 = 18.0;
/// The size of the empty-state hints and the context count (the reference draws them at 12 px; egui's step makes 12 and 12.5 equal).
pub(crate) const HINT_SIZE: f32 = 12.0;

/// UI-only state of the Diff tab.
#[derive(Clone, Debug)]
pub struct DiffState {
    /// The file list's filter text.
    pub filter: String,
    /// The path of the file whose diff is shown.
    pub selected: Option<String>,
    /// Lines of context around each change.
    pub context: u32,
    /// 0 = unified, 1 = split.
    pub layout: usize,
    /// Which source the file list was last requested for, and which file diff.
    files_for: Option<String>,
    diff_for: Option<String>,
    /// Delay those two requests while the selection keeps moving.
    files_burst: crate::load_burst::LoadBurst,
    diff_burst: crate::load_burst::LoadBurst,
    /// Where the file menu is open, and the file it is for.
    pub menu: Option<(String, Pos2)>,
    /// A row of the menu that the window carries out (a dialog, or a run it reports on): the file and its commit.
    pub asked: Option<(crate::diff_file_menu::Pick, String, Option<String>)>,
}

impl Default for DiffState {
    fn default() -> Self {
        Self {
            filter: String::new(),
            selected: None,
            context: DEFAULT_CONTEXT,
            layout: 0,
            files_for: None,
            diff_for: None,
            files_burst: Default::default(),
            diff_burst: Default::default(),
            menu: None,
            asked: None,
        }
    }
}

/// One row of the file list.
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) status: FileStatus,
}

/// The test ids (and the egui salt) of one changed-files list: the Diff tab's and the Stash dialog's lists are the same component, and a
/// test must be able to tell them apart while the dialog is open over the tab.
pub(crate) struct ListIds {
    pub(crate) list: &'static str,
    pub(crate) tree: &'static str,
    pub(crate) filter: &'static str,
    pub(crate) row: &'static str,
    pub(crate) salt: &'static str,
}

/// The Diff tab's list.
const DIFF_LIST: ListIds = ListIds {
    list: "diff-file-list",
    tree: "diff-file-list-tree",
    filter: "diff-file-filter",
    row: "diff-file-row",
    salt: "diff-filter",
};

/// The changed files of the selection and the commit (or `None`) their diffs are read from.
fn changed_files(view: &ReadView<'_>, session: SessionId, primary: &Primary) -> (Vec<Entry>, Option<String>) {
    let entry = |item: &GitItemStatus| Entry {
        name: item.name.clone(),
        status: status_of(item),
    };
    match primary {
        // 1. A commit: the answer of its `commitFiles` read, when it is the one for this commit.
        Primary::Commit { revision, .. } => {
            let id = revision.object_id.as_str();
            let files = view
                .session::<FilesState>(session)
                .and_then(|s| s.answer("commitFiles"))
                .and_then(|answer| {
                    let current =
                        matches!(&answer.request, Request::CommitFiles { object_id } if object_id == id);
                    match (&answer.result, current) {
                        (Ok(Output::Files(files)), true) => Some(files.iter().map(entry).collect()),
                        _ => None,
                    }
                });
            (files.unwrap_or_default(), Some(id.to_owned()))
        }
        // 2. The working tree and the index: the status snapshot's unstaged or staged files.
        Primary::Worktree(_) | Primary::Index(_) => {
            let staged = matches!(primary, Primary::Index(_));
            let snapshot = view.session::<StatusState>(session).and_then(|s| s.snapshot());
            let files = snapshot.map_or_else(Vec::new, |snap| {
                snap.files
                    .iter()
                    .filter(|f| (f.staged == StagedStatus::Index) == staged)
                    .map(entry)
                    .collect()
            });
            (files, None)
        }
    }
}

/// The Diff tab in `body` (the lower pane under its tab strip).
pub fn diff_tab(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    body: Rect,
    primary: Option<&Primary>,
    state: &mut DiffState,
    out: &mut Vec<Intent>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    let list = Rect::from_min_size(body.min, Vec2::new(LIST_WIDTH, body.height()));
    let divider = Rect::from_min_size(list.right_top(), Vec2::new(1.0, body.height()));
    let viewer = Rect::from_min_max(divider.right_top(), body.max);
    ui.painter().rect_filled(divider, 0.0, d.separator);
    // 1. The source's files, and a request for them when the source changed.
    let (entries, commit) = primary.map_or((Vec::new(), None), |p| changed_files(view, session, p));
    if let Some(Primary::Commit { revision, .. }) = primary {
        let key = revision.object_id.as_str().to_owned();
        if state.files_for.as_deref() != Some(&key) && state.files_burst.pass(ui, &key) {
            state.files_for = Some(key.clone());
            state.selected = None;
            out.push(read_request(
                session,
                serde_json::json!({ "kind": "commitFiles", "objectId": key }),
            ));
        }
    }
    // 2. The list on the left, the viewer on the right.
    file_list(ui, &d, list, &entries, "No file changes.", state, &DIFF_LIST);
    file_menu(ui, view, session, primary, &entries, state, out);
    file_viewer(ui, view, session, &d, viewer, commit.as_deref(), state, out);
}

/// The menu of the right-clicked file, and what its chosen row does.
fn file_menu(
    ui: &Ui,
    view: &ReadView<'_>,
    session: SessionId,
    primary: Option<&Primary>,
    entries: &[Entry],
    state: &mut DiffState,
    out: &mut Vec<Intent>,
) {
    use crate::diff_file_menu::{Outcome, Pick, Source};
    let Some((path, at)) = state.menu.clone() else {
        return;
    };
    // The file is gone from the list (another commit, a refresh): so is its menu.
    let (Some(entry), Some(primary)) = (entries.iter().find(|e| e.name == path), primary) else {
        state.menu = None;
        return;
    };
    let commit = match primary {
        Primary::Commit { revision, .. } => Some(revision.object_id.as_str().to_owned()),
        _ => None,
    };
    let source = match (primary, &commit) {
        (Primary::Commit { .. }, Some(id)) => Source::Commit(id),
        (Primary::Index(_), _) => Source::Index,
        _ => Source::Worktree,
    };
    let change = crate::diff_file_menu::Change {
        deleted: entry.status == FileStatus::Removed,
        new: matches!(entry.status, FileStatus::Added | FileStatus::Untracked),
    };
    let outcome = crate::diff_file_menu::show(ui.ctx(), at, source, change);
    if outcome == Outcome::Open {
        return;
    }
    state.menu = None;
    let Outcome::Picked(pick) = outcome else {
        return;
    };
    let mut run = |id: &str, params: serde_json::Value| {
        out.push(Intent::Run {
            id: id.to_owned(),
            params,
            repo: Some(session.0),
        });
    };
    let paths = serde_json::json!({ "paths": [path] });
    let flagged = serde_json::json!({ "paths": [path], "value": true });
    match pick {
        Pick::Stage => run("commit.stageFiles", paths),
        Pick::Unstage => run("commit.unstageFiles", paths),
        Pick::Assume => run("commit.assumeUnchanged", flagged),
        Pick::Skip => run("commit.skipWorktree", flagged),
        Pick::StopTracking => run("commit.stopTracking", serde_json::json!({ "path": path })),
        Pick::Reveal => {
            if let Some(repo) = gx_feature_workspace::current_path(view) {
                let file = std::path::Path::new(&repo).join(&path);
                run(
                    "external.reveal",
                    serde_json::json!({ "path": file.to_string_lossy() }),
                );
            }
        }
        Pick::CopyPath => ui.ctx().copy_text(path),
        Pick::Difftool | Pick::Reset | Pick::History | Pick::Blame | Pick::Ignore => {
            state.asked = Some((pick, path, commit))
        }
    }
}

/// A `files.read` intent.
fn read_request(session: SessionId, request: serde_json::Value) -> Intent {
    Intent::Run {
        id: "files.read".into(),
        params: serde_json::json!({ "request": request }),
        repo: Some(session.0),
    }
}

/// The list: group-by button, filter field, and the rows (or "No file changes.").
pub(crate) fn file_list(
    ui: &mut Ui,
    d: &Design,
    list: Rect,
    entries: &[Entry],
    empty: &str,
    state: &mut DiffState,
    ids: &ListIds,
) {
    let node = ui.interact(list, ui.id().with(ids.list), Sense::hover());
    tag(ui.ctx(), &node, Some(ids.list));
    // 1. The group-by button and the filter field.
    let (filter_bottom, _group_by) = list_head(ui, list, &mut state.filter, ids.salt, ids.filter, false);
    // 2. The tree area under the filter, 8 px below it.
    let area = Rect::from_min_max(Pos2::new(list.min.x, filter_bottom + 8.0), list.max);
    let tree = ui.interact(area, ui.id().with(ids.tree), Sense::hover());
    tag(ui.ctx(), &tree, Some(ids.tree));
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    let shown = filter_names(&names, &state.filter);
    if shown.is_empty() {
        let text = if entries.is_empty() {
            empty
        } else {
            "No files match the filter."
        };
        put(
            ui,
            area.min.x + 18.0,
            area.min.y + 18.0,
            text,
            FontId::new(HINT_SIZE, weight_family(400)),
            d.label_2,
        );
        return;
    }
    // 4. One row per shown file, scrolled inside the area.
    let mut inner = ui.new_child(UiBuilder::new().id_salt("diff-files").max_rect(area));
    // Rows are exactly 24 px apart: no item spacing between them.
    inner.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical().id_salt("diff-files-scroll").show_rows(
        &mut inner,
        ROW_HEIGHT,
        shown.len(),
        |ui, range| {
            for position in range {
                file_row(ui, d, area, &entries[shown[position]], position, state, ids.row);
            }
        },
    );
}

/// The head of a changed-files list: the group-by button and the filter field. Returns the filter's bottom edge and the button's
/// response (the Commit dialog opens the "Group files" menu from it; the Diff tab has none yet). `salt` keeps both widgets' egui ids apart from another list's; `filter_id` is the field's test id; `focus` gives the field the
/// keyboard (the Commit dialog's first list has it on opening).
pub(crate) fn list_head(
    ui: &mut Ui,
    list: Rect,
    filter: &mut String,
    salt: &str,
    filter_id: &str,
    focus: bool,
) -> (f32, egui::Response) {
    // 1. The toolbar's one button: 49 x 24 at the toolbar's 8 px / 6 px padding.
    let group_by = Rect::from_min_size(
        Pos2::new(list.min.x + 8.0, list.min.y + 6.0),
        Vec2::new(49.0, 24.0),
    );
    // Why: the button's id comes from its test id and position, so two lists at the same x would share it; a child with the list's salt
    // keeps them apart.
    let mut head = ui.new_child(UiBuilder::new().id_salt((salt, "group-by")).max_rect(list));
    let group_by_button = native_button_at(
        &mut head,
        group_by,
        &NativeButton {
            icon: Some("file-text"),
            trailing_icon: Some("chevron-down"),
            tone: gx_ui_kit::widgets::native::Tone::Ghost,
            width: Some(49.0),
            height: 24.0,
            icon_size: 14.0,
            // 14 px icon at 9 px, a 10 px caret at 30 px (pictures 005 and 020: ink at 10 and 32 from the button's edge).
            gap: 7.0,
            trailing_size: 10.0,
            test_id: Some("toolbar-group-by"),
            ..NativeButton::default()
        },
    );
    // 2. The filter field: 24 px high with 12 px side margins, 8 px under the toolbar.
    let field = Rect::from_min_size(
        Pos2::new(list.min.x + 12.0, group_by.max.y + 8.0),
        Vec2::new(list.width() - 24.0, 24.0),
    );
    let mut child = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(field));
    let response = search_input_boxed(
        &mut child,
        filter,
        "Filter files…",
        field.size(),
        FILTER_EDIT,
        Some(filter_id),
        // Text that is not a regular expression turns the field red (`invalid={isFilterInvalid}`).
        filter_is_invalid(filter),
    );
    // 3. The keyboard goes to the field once, when asked.
    if focus {
        response.request_focus();
    }
    (field.max.y, group_by_button)
}

/// One file row: status icon, name, folder, letter pill; a click selects the file.
fn file_row(
    ui: &mut Ui,
    d: &Design,
    area: Rect,
    entry: &Entry,
    position: usize,
    state: &mut DiffState,
    row_id: &str,
) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(area.width(), ROW_HEIGHT), Sense::click());
    let selected = state.selected.as_deref() == Some(entry.name.as_str());
    // 1. Selection or hover background, inset by the list's 8 px padding.
    let inset = Rect::from_min_max(
        Pos2::new(rect.min.x + 8.0, rect.min.y),
        Pos2::new(rect.max.x - 8.0, rect.max.y),
    );
    if selected {
        ui.painter().rect_filled(inset, 6.0, d.selection_tint);
    } else if response.hovered() {
        ui.painter().rect_filled(inset, 6.0, d.control_hover);
    }
    // 2. Icon, file name, then the folder in a quieter colour.
    let cy = rect.center().y;
    let (file, dir) = split_path(&entry.name);
    let icon_x = inset.min.x + 8.0;
    gx_ui_kit::widgets::native::paint_icon_at(
        ui,
        entry.status.icon(),
        Pos2::new(icon_x, cy),
        14.0,
        if selected { d.label_2 } else { d.label_3 },
    );
    let mut x = icon_x + 14.0 + 6.0;
    x += put(ui, x, cy, file, FontId::new(12.5, weight_family(400)), d.label) + 6.0;
    if !dir.is_empty() {
        put(ui, x, cy, dir, FontId::new(12.0, weight_family(400)), d.label_3);
    }
    // 3. The status letter in a 16 px pill on the right.
    pill_letter(ui, d, Pos2::new(inset.max.x - 8.0, cy), entry.status);
    name(ui.ctx(), &response, &entry.name);
    tag(ui.ctx(), &response, Some(row_id));
    let _ = position;
    if response.clicked() {
        state.selected = Some(entry.name.clone());
    }
    // A right click selects the file and asks for its menu where the pointer is.
    if response.secondary_clicked() {
        state.selected = Some(entry.name.clone());
        state.menu = response.interact_pointer_pos().map(|at| (entry.name.clone(), at));
    }
}

/// The M / A / D pill (`.file-badge`): 16 px high, 10 px bold, tinted by the status' tone; right edge at `right_centre`.
pub(crate) fn pill_letter(ui: &Ui, d: &Design, right_centre: Pos2, status: FileStatus) {
    let dark = ui.visuals().dark_mode;
    let tint =
        |token: &str| token_rgba(dark, token).map_or(Color32::TRANSPARENT, |c| css_color(c.r, c.g, c.b, c.a));
    let (ink, fill) = match status.tone() {
        Tone::Modified => (d.warning, tint("warning-tint")),
        Tone::Added => (d.success, tint("success-tint")),
        Tone::Removed => (d.danger, tint("danger-tint")),
        Tone::Neutral => (d.label_2, d.label_4),
    };
    let rect = Rect::from_min_max(
        Pos2::new(right_centre.x - 16.0, right_centre.y - 8.0),
        Pos2::new(right_centre.x, right_centre.y + 8.0),
    );
    ui.painter().rect_filled(rect, 8.0, fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        status.letter(),
        FontId::new(10.0, weight_family(700)),
        ink,
    );
}

/// Draws `text` with its left edge at `x`, centred on `cy`; returns the width the design gives it.
pub(crate) fn put(ui: &Ui, x: f32, cy: f32, text: &str, font: FontId, color: Color32) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), color);
    let width = designed_width(galley.size().x, font.size, ui.ctx().pixels_per_point());
    ui.painter()
        .galley(Pos2::new(x, cy - galley.size().y / 2.0), galley, color);
    width
}

/// The viewer: its toolbar, then the selected file's patch or the empty hint.
#[allow(clippy::too_many_arguments)]
fn file_viewer(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    d: &Design,
    viewer: Rect,
    commit: Option<&str>,
    state: &mut DiffState,
    out: &mut Vec<Intent>,
) {
    let node = ui.interact(viewer, ui.id().with("file-viewer"), Sense::hover());
    tag(ui.ctx(), &node, Some("file-viewer"));
    viewer_toolbar(ui, d, viewer, TOOLBAR_PAD, 0.0, state);
    let body = Rect::from_min_max(Pos2::new(viewer.min.x, viewer.min.y + TOOLBAR_HEIGHT), viewer.max);
    // 1. Without a selected file there is only the hint.
    let (Some(path), Some(commit)) = (state.selected.clone(), commit) else {
        put(
            ui,
            body.min.x + 12.0,
            body.min.y + 20.0,
            "Select a file to see its diff.",
            FontId::new(HINT_SIZE, weight_family(400)),
            d.label_2,
        );
        return;
    };
    // 2. Ask for the diff once per file and context setting.
    let key = format!("{commit}|{path}|{}", state.context);
    if state.diff_for.as_deref() != Some(&key) && state.diff_burst.pass(ui, &key) {
        state.diff_for = Some(key);
        out.push(read_request(
            session,
            serde_json::json!({ "kind": "commitFileDiff", "objectId": commit, "path": path, "contextLines": state.context }),
        ));
    }
    // 3. Its answer, when it is the one for this file.
    let patch = view.session::<FilesState>(session).and_then(|s| s.answer("commitFileDiff")).and_then(|answer| {
        let current = matches!(&answer.request, Request::CommitFileDiff { object_id, path: p, .. } if object_id == commit && *p == path);
        match (&answer.result, current) {
            (Ok(Output::Patch(text)), true) => Some(text.text.clone()),
            _ => None,
        }
    });
    match patch {
        Some(text) => patch_view(ui, d, body, &text),
        None => {
            put(
                ui,
                body.min.x + 12.0,
                body.min.y + 20.0,
                "Loading…",
                FontId::new(HINT_SIZE, weight_family(400)),
                d.label_2,
            );
        }
    }
}

/// The toolbar: context buttons and count on the left; layout, whitespace and wrap on the right; a rule under it.
pub(crate) fn viewer_toolbar(
    ui: &mut Ui,
    d: &Design,
    viewer: Rect,
    pad: f32,
    label_dy: f32,
    state: &mut DiffState,
) {
    let rule = Rect::from_min_size(
        Pos2::new(viewer.min.x, viewer.min.y + TOOLBAR_HEIGHT - 1.0),
        Vec2::new(viewer.width(), 1.0),
    );
    ui.painter().rect_filled(rule, 0.0, d.separator);
    let top = viewer.min.y + pad;
    let square = |id: &'static str, icon: &'static str| NativeButton {
        icon: Some(icon),
        width: Some(32.0),
        height: 32.0,
        // `.ui-toolstrip-button-icon .ui-icon` is 15 px (mac.css).
        icon_size: 15.0,
        test_id: Some(id),
        ..NativeButton::default()
    };
    // 1. Left group: less, the count, more, entire file (the count box is 34 px wide, buttons 10 px apart).
    let mut x = viewer.min.x + 16.0;
    if native_button_at(
        ui,
        Rect::from_min_size(Pos2::new(x, top), Vec2::splat(32.0)),
        &square("toolbar-context-less", "minus"),
    )
    .clicked()
    {
        state.context = less_context(state.context);
    }
    x += 32.0;
    put_centered(
        ui,
        Rect::from_min_size(Pos2::new(x, top + label_dy), Vec2::new(34.0, 32.0)),
        &context_label(state.context),
        d.label_2,
    );
    x += 34.0;
    if native_button_at(
        ui,
        Rect::from_min_size(Pos2::new(x, top), Vec2::splat(32.0)),
        &square("toolbar-context-more", "plus"),
    )
    .clicked()
    {
        state.context = more_context(state.context);
    }
    x += 32.0 + BUTTON_GAP;
    if native_button_at(
        ui,
        Rect::from_min_size(Pos2::new(x, top), Vec2::splat(32.0)),
        &square("toolbar-entire-file", "show-entire-file"),
    )
    .clicked()
    {
        state.context = toggle_entire_file(state.context);
    }
    // 2. Right group, laid out from the right edge (16 px in): wrap, whitespace (53 wide), then the layout control.
    let mut right = viewer.max.x - 16.0;
    right -= 32.0;
    native_button_at(
        ui,
        Rect::from_min_size(Pos2::new(right, top), Vec2::splat(32.0)),
        &square("toolbar-wrap", "wrap"),
    );
    right -= BUTTON_GAP + 53.0;
    native_button_at(
        ui,
        Rect::from_min_size(Pos2::new(right, top), Vec2::new(53.0, 32.0)),
        &NativeButton {
            icon: Some("whitespace-ignore"),
            trailing_icon: Some("chevron-down"),
            width: Some(53.0),
            height: 32.0,
            icon_size: 14.0,
            test_id: Some("toolbar-whitespace"),
            ..NativeButton::default()
        },
    );
    // 3. The Unified / Split control: its track is 130 x 30, 10 px left of the whitespace button, 1 px below the buttons' top.
    let tabs = [
        SegTab {
            id: "diff-layout-unified",
            title: "Unified",
            icon: "",
        },
        SegTab {
            id: "diff-layout-split",
            title: "Split",
            icon: "",
        },
    ];
    let track_left = right - BUTTON_GAP - 130.0;
    let (clicked, track) = segmented_group(
        ui,
        Pos2::new(track_left, top + 1.0),
        &tabs,
        state.layout,
        label_dy,
    );
    if let Some(index) = clicked {
        state.layout = index;
    }
    let group = ui.interact(track, ui.id().with("diff-layout"), Sense::hover());
    tag(ui.ctx(), &group, Some("diff-layout"));
}

/// Centres `text` (the toolbar's 12 px caption) in `rect`.
fn put_centered(ui: &Ui, rect: Rect, text: &str, color: Color32) {
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::new(HINT_SIZE, weight_family(400)),
        color,
    );
}

/// The patch as coloured monospace lines in a scroll area (unified layout; the split layout is a later step).
pub(crate) fn patch_view(ui: &mut Ui, d: &Design, body: Rect, patch: &str) {
    let lines = patch_lines(patch);
    let dark = ui.visuals().dark_mode;
    let tint =
        |token: &str| token_rgba(dark, token).map_or(Color32::TRANSPARENT, |c| css_color(c.r, c.g, c.b, c.a));
    let (added, removed) = (tint("success-tint"), tint("danger-tint"));
    let mut inner = ui.new_child(UiBuilder::new().id_salt("diff-patch").max_rect(body));
    // Lines touch each other: no item spacing between them.
    inner.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::both()
        .id_salt("diff-patch-scroll")
        .auto_shrink([false, false])
        .show_rows(&mut inner, LINE_HEIGHT, lines.len(), |ui, range| {
            for index in range {
                let (kind, text) = lines[index];
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width().max(1.0), LINE_HEIGHT),
                    Sense::hover(),
                );
                let (fill, ink) = match kind {
                    LineKind::Added => (added, d.label),
                    LineKind::Removed => (removed, d.label),
                    LineKind::Hunk => (d.accent_tint, d.accent),
                    LineKind::Meta => (Color32::TRANSPARENT, d.label_3),
                    LineKind::Context => (Color32::TRANSPARENT, d.label),
                };
                ui.painter().rect_filled(rect, 0.0, fill);
                ui.painter().text(
                    Pos2::new(rect.min.x + 12.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    text,
                    FontId::monospace(12.0),
                    ink,
                );
            }
        });
}
