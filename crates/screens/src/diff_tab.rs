//! The Diff tab: the changed-file list on the left, the file viewer on the right (spec: `diff-tab.tsx`, `file-status-list.tsx`,
//! `file-viewer.tsx`; numbers from `005-lower-tab-diff.layout.json` and `mac.css`).

use std::collections::BTreeSet;

use egui::{Color32, FontId, Pos2, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2};
use gx_feature_files::{FilesState, Output, Request, StatTarget};
use gx_feature_hotkeys::HotkeyState;
use gx_feature_operations::{OperationsState, Outcome};
use gx_feature_status::StatusState;
use gx_feature_ui_prefs::UiPrefsState;
use gx_git_model::models::status::StagedStatus;
use gx_git_model::GitItemStatus;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::{designed_width, weight_family};
use gx_ui_kit::theme::design::{css_color, token_rgba, Design};
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::{
    button_auto_width, native_button_at, search_input_boxed, EditBox, NativeButton,
};
use gx_ui_kit::widgets::popover_menu;
use gx_ui_kit::widgets::segmented_tabs::{segmented_group, SegTab};
use gx_ui_kit::widgets::tree_view::{tree_keys, KeyRow, TreeMove};

use crate::commit_dialog::asked_patch;
use crate::commit_model::{rows, shown, summary, Item, Row};
use crate::commit_patch::Mode;
use crate::diff_model::{
    context_label, filter_is_invalid, less_context, more_context, patch_lines, status_of, toggle_entire_file,
    FileStatus, LineKind, Tone, DEFAULT_CONTEXT, ENTIRE_FILE_CONTEXT,
};
use crate::file_grouping::{dense_key, mode_key, pref_of, Grouping};
use crate::file_rows::{
    check_menu, draw_empty, draw_summary, group_menu, paint_row, totals, Extra, GroupMenu, Stat, Stats, ROW,
    SUMMARY_HEIGHT,
};
use crate::file_viewer::{Shown, ViewerState};
use crate::operation_dialog::{failure_text_or, newest_operation, operation_number};
use crate::patch_apply::{apply_params, hunk_patch};
use crate::revision_grid::Primary;
use crate::Intent;

/// The file list's width; the viewer takes the rest after the 1 px divider.
pub const LIST_WIDTH: f32 = 280.0;
/// Where it is remembered (`usePersistedState("diff.listWidth", 280)`), and how narrow the two columns may get (`minFirst`, `minSecond`).
const LIST_PREF: &str = "diff.listWidth";
pub(crate) const COLUMN_MINS: (f32, f32) = (140.0, 200.0);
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
    /// How whitespace changes are treated: "none" shows them, else a `DiffWhitespaceMode`.
    whitespace: &'static str,
    /// The whitespace button while its menu is open.
    whitespace_menu: Option<Rect>,
    /// The remembered options as last read, and as last kept: a difference to what is on show is the person's own change.
    options_read: Option<Option<serde_json::Value>>,
    options_kept: serde_json::Value,
    /// Which source the file list was last requested for, and which file diff.
    files_for: Option<String>,
    diff_for: Option<String>,
    /// Delay those two requests while the selection keeps moving.
    files_burst: crate::load_burst::LoadBurst,
    diff_burst: crate::load_burst::LoadBurst,
    /// The list's width.
    column: crate::splits::Column,
    /// Where the file menu is open, and the file it is for.
    pub menu: Option<(String, Pos2)>,
    /// How the list is grouped (the preferences', read every frame) and its folders folded away, by id.
    grouping: Grouping,
    collapsed: BTreeSet<String>,
    /// The "Group files" button while its menu is open.
    group_menu: Option<Rect>,
    /// The parsed diff on show and its ticked lines.
    pub(crate) shown: ViewerState,
    /// The newest operation when an apply was sent: it runs until a later one of its kind ended.
    applying: Option<u64>,
    /// The hunk "Discard hunk" was pressed on: its file and its patch. The window asks, then [`DiffState::discard`] runs it.
    pub(crate) discard_asked: Option<(String, String)>,
    /// Git's words when an apply failed, for the window's notice.
    pub(crate) notice: Option<String>,
    /// The repository's file states the chosen file belongs to (`statusSignature`).
    signature: Option<String>,
    /// What the line counts were last asked for.
    stats_for: Option<String>,
    stats_burst: crate::load_burst::LoadBurst,
    /// A row of the menu that the window carries out (a dialog, or a run it reports on): the file and its commit.
    pub asked: Option<(crate::diff_file_menu::Pick, String, Option<String>)>,
}

impl Default for DiffState {
    fn default() -> Self {
        Self {
            filter: String::new(),
            selected: None,
            context: DEFAULT_CONTEXT,
            whitespace: "none",
            whitespace_menu: None,
            options_read: None,
            options_kept: serde_json::Value::Null,
            files_for: None,
            diff_for: None,
            files_burst: Default::default(),
            diff_burst: Default::default(),
            column: Default::default(),
            menu: None,
            grouping: Grouping::default(),
            collapsed: BTreeSet::new(),
            group_menu: None,
            shown: ViewerState::default(),
            applying: None,
            discard_asked: None,
            notice: None,
            signature: None,
            stats_for: None,
            stats_burst: Default::default(),
            asked: None,
        }
    }
}

/// One row of the file list.
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) status: FileStatus,
    /// The path a renamed file had.
    pub(crate) old: Option<String>,
    /// Git does not know the file.
    pub(crate) untracked: bool,
}

impl Entry {
    pub(crate) fn of(item: &GitItemStatus) -> Entry {
        Entry {
            name: item.name.clone(),
            status: status_of(item),
            old: item.old_name.clone().filter(|_| item.is_renamed),
            untracked: !item.is_tracked,
        }
    }
}

/// The test ids (and the egui salt) of one changed-files list: the Diff tab's and the Stash dialog's lists are the same component, and a
/// test must be able to tell them apart while the dialog is open over the tab.
pub(crate) struct ListIds {
    pub(crate) list: &'static str,
    pub(crate) tree: &'static str,
    pub(crate) filter: &'static str,
    pub(crate) row: &'static str,
    pub(crate) folder: &'static str,
    pub(crate) stat: &'static str,
    pub(crate) empty: &'static str,
    pub(crate) summary: &'static str,
    pub(crate) group_by: &'static str,
    pub(crate) group_menu: &'static str,
    pub(crate) salt: &'static str,
    /// The list's `persistKey`: its grouping is remembered as `<pref>.groupBy` and `<pref>.dense`.
    pub(crate) pref: &'static str,
}

/// The Diff tab's list.
const DIFF_LIST: ListIds = ListIds {
    list: "diff-file-list",
    tree: "diff-file-list-tree",
    filter: "diff-file-filter",
    row: "diff-file-row",
    folder: "diff-folder-row",
    stat: "diff-file-stat",
    empty: "diff-file-list-empty",
    summary: "diff-files-summary",
    group_by: "toolbar-group-by",
    group_menu: "diff-group-menu",
    salt: "diff-filter",
    pref: "diff.files",
};

/// The changed files of the selection.
fn changed_files(view: &ReadView<'_>, session: SessionId, primary: &Primary) -> Vec<Entry> {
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
                        (Ok(Output::Files(files)), true) => Some(files.iter().map(Entry::of).collect()),
                        _ => None,
                    }
                });
            files.unwrap_or_default()
        }
        // 2. Two commits: the answer for exactly this pair.
        Primary::Compare { from, to } => {
            let answer = view
                .session::<FilesState>(session)
                .and_then(|s| s.answer("filesBetween"))
                .filter(|a| matches!(&a.request, Request::FilesBetween { from: f, to: t } if f == from && t == to));
            match answer.map(|a| &a.result) {
                Some(Ok(Output::Files(files))) => files.iter().map(Entry::of).collect(),
                _ => Vec::new(),
            }
        }
        // 3. The working tree and the index: the status snapshot's unstaged or staged files.
        Primary::Worktree(_) | Primary::Index(_) => {
            let staged = matches!(primary, Primary::Index(_));
            let snapshot = view.session::<StatusState>(session).and_then(|s| s.snapshot());
            snapshot.map_or_else(Vec::new, |snap| {
                snap.files
                    .iter()
                    .filter(|f| (f.staged == StagedStatus::Index) == staged)
                    .map(Entry::of)
                    .collect()
            })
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
    let prefs = view.slice::<UiPrefsState>();
    let stored = prefs.and_then(|p| p.get(LIST_PREF));
    let width = state.column.fitted(stored, LIST_WIDTH, body.width(), COLUMN_MINS);
    let list = Rect::from_min_size(body.min, Vec2::new(width, body.height()));
    let divider = Rect::from_min_size(list.right_top(), Vec2::new(1.0, body.height()));
    let viewer = Rect::from_min_max(divider.right_top(), body.max);
    ui.painter().rect_filled(divider, 0.0, d.separator);
    // 1. The source's files, and a request for them when the source changed.
    settle_apply(view, session, state);
    let entries = primary.map_or_else(Vec::new, |p| changed_files(view, session, p));
    let wanted = match primary {
        Some(Primary::Commit { revision, .. }) => {
            let id = revision.object_id.as_str();
            Some((
                id.to_owned(),
                serde_json::json!({ "kind": "commitFiles", "objectId": id }),
            ))
        }
        Some(Primary::Compare { from, to }) => Some((
            format!("{from}:{to}"),
            serde_json::json!({ "kind": "filesBetween", "from": from, "to": to }),
        )),
        _ => None,
    };
    if let Some((key, request)) = wanted {
        if state.files_for.as_deref() != Some(&key) && state.files_burst.pass(ui, &key) {
            state.files_for = Some(key.clone());
            state.signature = None;
            state.selected = None;
            out.push(read_request(session, request));
        }
    }
    // 1b. The files' states changed (something was staged, a file came or went): the list starts over with no file chosen.
    if matches!(primary, Some(Primary::Worktree(_) | Primary::Index(_))) {
        let signature = status_signature(view, session, primary);
        if state.signature.as_ref() != Some(&signature) {
            state.signature = Some(signature);
            state.files_for = None;
            state.selected = None;
        }
    }
    // 2. The list on the left, the viewer on the right.
    ask_stats(ui, session, primary, &entries, state, out);
    let stats = primary.map_or_else(Stats::new, |p| stats_of(view, session, p));
    // Nothing chosen has its own sentence (`getEmptyMessage`).
    let empty = if primary.is_some() {
        "No file changes."
    } else {
        "Select a commit to see its changes."
    };
    prepare_list(ui.ctx(), view, state, &DIFF_LIST, out);
    prepare_viewer(ui.ctx(), view, state, true, out);
    file_list(ui, &d, list, &entries, &stats, empty, state, &DIFF_LIST);
    quick_look_on_space(ui, primary, &entries, state);
    file_menu(ui, view, session, primary, &entries, state, out);
    let source = primary.map(stat_target);
    let entry = state
        .selected
        .as_ref()
        .and_then(|path| entries.iter().find(|e| e.name == *path));
    file_viewer(
        ui,
        view,
        session,
        &d,
        viewer,
        source.as_ref(),
        entry,
        &entries,
        state,
        out,
    );
    // 3. The divider between them, over both.
    crate::splits::column_splitter(
        ui,
        &d,
        "diff-split",
        divider,
        body,
        &mut state.column.width,
        &mut state.column.resize,
        COLUMN_MINS,
        LIST_PREF,
        out,
    );
}

/// What the counts of a source are asked for (`toStatRequest`).
fn stat_target(primary: &Primary) -> StatTarget {
    match primary {
        Primary::Commit { revision, .. } => StatTarget::Commit {
            object_id: revision.object_id.as_str().to_owned(),
        },
        Primary::Compare { from, to } => StatTarget::Compare {
            from: from.clone(),
            to: to.clone(),
        },
        Primary::Worktree(_) => StatTarget::Worktree,
        Primary::Index(_) => StatTarget::Index,
    }
}

/// Asks for the line counts when the source or its files changed (`[source, statusSignature]`), with the delay of a moving selection.
fn ask_stats(
    ui: &Ui,
    session: SessionId,
    primary: Option<&Primary>,
    entries: &[Entry],
    state: &mut DiffState,
    out: &mut Vec<Intent>,
) {
    let Some(primary) = primary else {
        state.stats_for = None;
        return;
    };
    // 1. Commits never change; the uncommitted files do.
    let (key, stat) = match stat_target(primary) {
        StatTarget::Compare { from, to } => (
            format!("{from}:{to}"),
            serde_json::json!({ "target": "compare", "from": from, "to": to }),
        ),
        StatTarget::Commit { object_id } => (
            object_id.clone(),
            serde_json::json!({ "target": "commit", "objectId": object_id }),
        ),
        uncommitted => {
            let target = if uncommitted == StatTarget::Index {
                "index"
            } else {
                "worktree"
            };
            let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
            (
                format!("{target}|{}", names.join("|")),
                serde_json::json!({ "target": target }),
            )
        }
    };
    // 2. Once per change.
    if state.stats_for.as_deref() != Some(&key) && state.stats_burst.pass(ui, &key) {
        state.stats_for = Some(key);
        out.push(read_request(
            session,
            serde_json::json!({ "kind": "diffStat", "stat": stat }),
        ));
    }
}

/// The counts of the source's files, when the newest answer is for this source; a failure just leaves the list without them.
fn stats_of(view: &ReadView<'_>, session: SessionId, primary: &Primary) -> Stats {
    let target = stat_target(primary);
    let answer = view
        .session::<FilesState>(session)
        .and_then(|s| s.answer("diffStat"))
        .filter(|a| matches!(&a.request, Request::DiffStat { stat } if *stat == target));
    match answer.map(|a| &a.result) {
        Some(Ok(Output::Stat(entries))) => entries
            .iter()
            .map(|e| {
                let stat = Stat {
                    added: e.added,
                    removed: e.removed,
                };
                (e.path.clone(), stat)
            })
            .collect(),
        _ => Stats::new(),
    }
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
        (Primary::Compare { from, to }, _) => Source::Compare { from, to },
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
        Pick::QuickLook
        | Pick::Open
        | Pick::Difftool
        | Pick::Reset
        | Pick::History
        | Pick::Blame
        | Pick::Ignore => state.asked = Some((pick, path, commit)),
    }
}

/// Space previews the chosen file while the list has the keyboard (`quickLookOnSpace`); a deleted one has nothing to show.
fn quick_look_on_space(ui: &Ui, primary: Option<&Primary>, entries: &[Entry], state: &mut DiffState) {
    let tree = ui.id().with(DIFF_LIST.tree);
    if !cfg!(target_os = "macos") || !ui.memory(|m| m.has_focus(tree)) {
        return;
    }
    let chosen = state.selected.as_ref().filter(|path| {
        entries
            .iter()
            .any(|e| e.name == **path && e.status != FileStatus::Removed)
    });
    let Some(path) = chosen.cloned() else {
        return;
    };
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space)) {
        let commit = match primary {
            Some(Primary::Commit { revision, .. }) => Some(revision.object_id.as_str().to_owned()),
            _ => None,
        };
        state.asked = Some((crate::diff_file_menu::Pick::QuickLook, path, commit));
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

/// Where the viewers' options are remembered (`usePersistedState("diff.options")`).
const OPTIONS_PREF: &str = "diff.options";
/// How many lines a gap's button adds.
const GAP_STEP: u32 = 10;
/// The rows of the whitespace menu: id, words, mode.
const WHITESPACE: [(&str, &str, &str); 4] = [
    ("ws-none", "Show whitespace changes", "none"),
    ("ws-eol", "Ignore whitespace at end of line", "eol"),
    ("ws-change", "Ignore changes in amount of whitespace", "change"),
    ("ws-all", "Ignore all whitespace", "all"),
];

impl DiffState {
    /// `DiffViewOptions`.
    fn options(&self) -> serde_json::Value {
        serde_json::json!({ "contextLines": self.context, "whitespace": self.whitespace, "wordWrap": self.shown.wrap })
    }

    /// Takes over remembered options; a value that is missing or makes no sense is the default.
    fn take_options(&mut self, value: &serde_json::Value) {
        self.context = value["contextLines"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(DEFAULT_CONTEXT);
        self.whitespace = WHITESPACE
            .iter()
            .map(|(_, _, mode)| *mode)
            .find(|mode| value["whitespace"].as_str() == Some(mode))
            .unwrap_or("none");
        self.shown.wrap = value["wordWrap"].as_bool().unwrap_or(false);
    }

    /// What of the options the read of a diff depends on, for the key it is asked once per.
    pub(crate) fn read_options(&self) -> String {
        format!("{}|{}", self.context, self.whitespace)
    }

    /// The read of a diff with the whitespace mode, which git is only told when one is chosen.
    pub(crate) fn with_whitespace(&self, mut request: serde_json::Value) -> serde_json::Value {
        if self.whitespace != "none" {
            request["whitespace"] = self.whitespace.into();
        }
        request
    }
}

/// Alt+Down and Alt+Up while the pointer is over this viewer's hunks. The window calls it before the commit list reads the arrows.
pub(crate) fn take_hunk_keys(ctx: &egui::Context, view: &ReadView<'_>, state: &mut DiffState) {
    if !state.shown.hovered || state.shown.jump.is_some() {
        return;
    }
    let platform = crate::commit_keys::platform();
    let keymap = view.slice::<HotkeyState>().map_or_else(
        || gx_hotkeys_model::default_hotkeys_for(platform).to_vec(),
        HotkeyState::keymap,
    );
    state.shown.jump = crate::commit_keys::take_hunk_key(ctx, &keymap, platform);
}

/// Before a viewer is drawn: its options (remembered ones are shared by all the viewers that remember), its whitespace menu, which takes
/// Escape before the window under it does, and the hunk keys while the pointer is over its hunks.
pub(crate) fn prepare_viewer(
    ctx: &egui::Context,
    view: &ReadView<'_>,
    state: &mut DiffState,
    remember: bool,
    out: &mut Vec<Intent>,
) {
    // 1. The menu.
    if let Some(anchor) = state.whitespace_menu {
        let rows: Vec<popover_menu::Entry> = WHITESPACE
            .iter()
            .map(|(id, label, mode)| {
                popover_menu::Entry::Row(popover_menu::Row {
                    id: (*id).to_owned(),
                    test_id: (*id).to_owned(),
                    label: (*label).to_owned(),
                    lead: popover_menu::Lead::Check(state.whitespace == *mode),
                    shortcut: None,
                    enabled: true,
                    tooltip: None,
                })
            })
            .collect();
        match check_menu(ctx, "whitespace-menu", anchor, &rows) {
            GroupMenu::Open => {}
            GroupMenu::Closed => state.whitespace_menu = None,
            GroupMenu::Chosen(id) => {
                state.whitespace_menu = None;
                if let Some((_, _, mode)) = WHITESPACE.iter().find(|(row, _, _)| *row == id) {
                    state.whitespace = mode;
                }
            }
        }
    }
    // 2. A gap's button.
    if std::mem::take(&mut state.shown.expand) {
        state.context += GAP_STEP;
    }
    // 3. The hunk keys.
    take_hunk_keys(ctx, view, state);
    // 4. The remembered options: a new value is taken over, otherwise what the person changed here is kept.
    if !remember {
        return;
    }
    let stored = view
        .slice::<UiPrefsState>()
        .and_then(|prefs| prefs.get(OPTIONS_PREF))
        .cloned();
    if state.options_read.as_ref() != Some(&stored) {
        if let Some(value) = &stored {
            state.take_options(value);
        }
        state.options_read = Some(stored);
        state.options_kept = state.options();
    } else if state.options() != state.options_kept {
        state.options_kept = state.options();
        out.push(Intent::Run {
            id: "uiPrefs.set".to_owned(),
            params: serde_json::json!({ "key": OPTIONS_PREF, "value": state.options_kept }),
            repo: None,
        });
    }
}

/// Before a list is drawn: its remembered grouping, and its open "Group files" menu, which takes Escape before the window under it does.
pub(crate) fn prepare_list(
    ctx: &egui::Context,
    view: &ReadView<'_>,
    state: &mut DiffState,
    ids: &ListIds,
    out: &mut Vec<Intent>,
) {
    let prefs = view.slice::<UiPrefsState>();
    state.grouping = Grouping::from_prefs(
        prefs.and_then(|p| p.get(&mode_key(ids.pref))),
        prefs.and_then(|p| p.get(&dense_key(ids.pref))),
    );
    let Some(anchor) = state.group_menu else {
        return;
    };
    match group_menu(ctx, ids.group_menu, anchor, &state.grouping) {
        GroupMenu::Open => {}
        GroupMenu::Closed => state.group_menu = None,
        GroupMenu::Chosen(id) => {
            state.group_menu = None;
            if let Some(change) = state.grouping.choose(&id) {
                let (key, value) = pref_of(ids.pref, change);
                out.push(Intent::Run {
                    id: "uiPrefs.set".to_owned(),
                    params: serde_json::json!({ "key": key, "value": value }),
                    repo: None,
                });
            }
        }
    }
}

/// The list: group-by button, filter field, the tree (or the sentence of an empty list) and the footer.
#[allow(clippy::too_many_arguments)]
pub(crate) fn file_list(
    ui: &mut Ui,
    d: &Design,
    list: Rect,
    entries: &[Entry],
    stats: &Stats,
    empty: &str,
    state: &mut DiffState,
    ids: &ListIds,
) {
    let node = ui.interact(list, ui.id().with(ids.list), Sense::hover());
    tag(ui.ctx(), &node, Some(ids.list));
    // 1. The group-by button, which opens its menu and closes it again, and the filter field.
    let (filter_bottom, group_by) = list_head(
        ui,
        list,
        &mut state.filter,
        ids.salt,
        ids.filter,
        ids.group_by,
        false,
    );
    if group_by.clicked() {
        state.group_menu = match state.group_menu {
            Some(_) => None,
            None => Some(group_by.rect),
        };
    }
    // 2. The files the filter leaves, and the rows they make.
    let items: Vec<Item> = entries
        .iter()
        .map(|e| Item {
            key: e.name.clone(),
            name: e.name.clone(),
            status: e.status,
        })
        .collect();
    let matching = shown(&items, &state.filter);
    let rows = rows(&items, &state.filter, &state.collapsed, &state.grouping);
    // 3. The footer, only when there are files.
    let foot = summary(matching.len());
    if let Some(text) = &foot {
        let totals = totals(matching.iter().map(|i| i.name.as_str()), stats);
        draw_summary(ui, d, list, ids.summary, text, totals.as_ref());
    }
    let foot_height = foot.map_or(0.0, |_| SUMMARY_HEIGHT);
    // 4. The tree, 8 px under the filter.
    let area = Rect::from_min_max(
        Pos2::new(list.min.x, filter_bottom + 8.0),
        Pos2::new(list.max.x, list.max.y - foot_height),
    );
    let tree = ui.interact(area, ui.id().with(ids.tree), Sense::focusable_noninteractive());
    tag(ui.ctx(), &tree, Some(ids.tree));
    gx_ui_kit::widgets::a11y::speak(ui.ctx(), &tree, egui::accesskit::Role::Tree, "Changed files");
    if rows.is_empty() {
        let node = ui.interact(area, ui.id().with(ids.empty), Sense::hover());
        name(ui.ctx(), &node, empty);
        tag(ui.ctx(), &node, Some(ids.empty));
        draw_empty(ui, d, area, empty);
        return;
    }
    // 4b. The keys: the list is one stop for the Tab key. A folder is never the chosen row, so a key that would choose one goes on to the
    //     next file (in the original the keyboard stays stuck above a first folder).
    let current = rows
        .iter()
        .position(|row| matches!(row, Row::File { name, .. } if state.selected.as_deref() == Some(name)));
    if let Some(TreeMove::Select(at)) = tree_keys(ui.ctx(), &tree, &key_rows(&rows), current, false) {
        let file = rows[at..].iter().find_map(|row| match row {
            Row::File { name, .. } => Some(name.clone()),
            _ => None,
        });
        if file.is_some() {
            state.selected = file;
        }
    }
    let mut pressed = false;
    // 5. One line per row, scrolled inside the area, exactly 24 px apart.
    let mut inner = ui.new_child(UiBuilder::new().id_salt("diff-files").max_rect(area));
    inner.spacing_mut().item_spacing.y = 0.0;
    ScrollArea::vertical()
        .id_salt("diff-files-scroll")
        .auto_shrink([false, false])
        .show_rows(&mut inner, ROW, rows.len(), |ui, range| {
            for row in &rows[range] {
                pressed |= file_row(ui, d, area, row, entries, stats, state, ids);
            }
        });
    // A press on a row gives the list the keyboard.
    if pressed {
        tree.request_focus();
    }
}

/// The head of a changed-files list: the group-by button and the filter field. Returns the filter's bottom edge and the button's
/// response, from which the "Group files" menu opens. `salt` keeps both widgets' egui ids apart from another list's; `filter_id` is the field's test id; `focus` gives the field the
/// keyboard (the Commit dialog's first list has it on opening).
pub(crate) fn list_head(
    ui: &mut Ui,
    list: Rect,
    filter: &mut String,
    salt: &str,
    filter_id: &str,
    group_by_id: &str,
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
            test_id: Some(group_by_id),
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

/// What the keys need to know of the rows of a file list.
pub(crate) fn key_rows(rows: &[Row]) -> Vec<KeyRow> {
    rows.iter()
        .map(|row| match row {
            Row::Folder { depth, expanded, .. } => KeyRow {
                depth: *depth,
                selectable: false,
                expanded: Some(*expanded),
            },
            Row::Group { expanded, .. } => KeyRow {
                depth: 0,
                selectable: false,
                expanded: Some(*expanded),
            },
            Row::File { depth, .. } => KeyRow {
                depth: *depth,
                selectable: true,
                expanded: None,
            },
        })
        .collect()
}

/// One row: a press on a folder or a group folds it, on a file selects it; a right click asks for the file's menu. Returns whether it was
/// pressed.
#[allow(clippy::too_many_arguments)]
fn file_row(
    ui: &mut Ui,
    d: &Design,
    area: Rect,
    row: &Row,
    entries: &[Entry],
    stats: &Stats,
    state: &mut DiffState,
    ids: &ListIds,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(area.width(), ROW), Sense::CLICK);
    gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::TreeItem);
    let mut extra = Extra {
        hovered: response.hovered(),
        stat_id: ids.stat,
        ..Extra::default()
    };
    match row {
        // 1. A folder or a group: its label, and a press folds or unfolds it.
        Row::Folder {
            id, label, expanded, ..
        }
        | Row::Group {
            id, label, expanded, ..
        } => {
            paint_row(ui, d, rect, row, extra);
            name(ui.ctx(), &response, label);
            tag(ui.ctx(), &response, Some(ids.folder));
            if response.clicked() {
                if *expanded {
                    state.collapsed.insert(id.clone());
                } else {
                    state.collapsed.remove(id);
                }
            }
        }
        // 2. A file: named by its whole path, whatever part of it the grouping shows.
        Row::File { name: path, .. } => {
            extra.selected = state.selected.as_deref() == Some(path.as_str());
            extra.stat = stats.get(path).copied();
            extra.old = entries
                .iter()
                .find(|e| e.name == *path)
                .and_then(|e| e.old.as_deref());
            paint_row(ui, d, rect, row, extra);
            name(ui.ctx(), &response, path);
            tag(ui.ctx(), &response, Some(ids.row));
            if response.clicked() {
                state.selected = Some(path.clone());
            }
            // A right click selects the file and asks for its menu where the pointer is.
            if response.secondary_clicked() {
                state.selected = Some(path.clone());
                state.menu = response.interact_pointer_pos().map(|at| (path.clone(), at));
            }
        }
    }
    response.clicked()
}

/// The M / A / D pill (`.file-badge`): 16 px high, 10 px bold, tinted by the status' tone; right edge at `right_centre`.
pub(crate) fn pill_letter(ui: &Ui, d: &Design, right_centre: Pos2, status: FileStatus) {
    let (ink, fill) = pill_colours(ui, d, status);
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

/// A status' ink and tint (`.file-badge-*`, `.file-status-badge-*`).
pub(crate) fn pill_colours(ui: &Ui, d: &Design, status: FileStatus) -> (Color32, Color32) {
    let dark = ui.visuals().dark_mode;
    let tint =
        |token: &str| token_rgba(dark, token).map_or(Color32::TRANSPARENT, |c| css_color(c.r, c.g, c.b, c.a));
    match status.tone() {
        Tone::Modified => (d.warning, tint("warning-tint")),
        Tone::Added => (d.success, tint("success-tint")),
        Tone::Removed => (d.danger, tint("danger-tint")),
        Tone::Neutral => (d.label_2, d.label_4),
    }
}

/// Draws `text` with its left edge at `x`, centred on `cy`; returns the width the design gives it.
pub(crate) fn put(ui: &Ui, x: f32, cy: f32, text: &str, font: FontId, color: Color32) -> f32 {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), color);
    let width = designed_width(galley.size().x, font.size, ui.ctx().pixels_per_point());
    ui.painter()
        .galley(Pos2::new(x, cy - galley.size().y / 2.0), galley, color);
    width
}

/// `${file.staged}:${file.name}` of every changed file, and which of the two rows is chosen.
fn status_signature(view: &ReadView<'_>, session: SessionId, primary: Option<&Primary>) -> String {
    let row = if matches!(primary, Some(Primary::Index(_))) {
        "index"
    } else {
        "worktree"
    };
    let snapshot = view.session::<StatusState>(session).and_then(|s| s.snapshot());
    let files = snapshot.map_or_else(Vec::new, |snap| {
        snap.files
            .iter()
            .map(|f| format!("{:?}:{}", f.staged, f.name))
            .collect()
    });
    format!("{row}|{}", files.join("|"))
}

impl DiffState {
    /// The person said yes to "Discard this hunk?": the core checks the patch still fits before it takes it out of the file.
    pub(crate) fn discard(
        &mut self,
        view: &ReadView<'_>,
        session: SessionId,
        patch: &str,
        out: &mut Vec<Intent>,
    ) {
        let params = serde_json::json!({ "action": "discard", "patch": patch, "confirmed": true });
        self.apply(view, session, params, out);
    }

    /// Sends `commit.lines` and waits for its end (one apply at a time).
    fn apply(
        &mut self,
        view: &ReadView<'_>,
        session: SessionId,
        params: serde_json::Value,
        out: &mut Vec<Intent>,
    ) {
        if self.applying.is_some() {
            return;
        }
        self.applying = Some(newest_operation(view, session));
        self.shown.picked().clear();
        out.push(Intent::Run {
            id: "commit.lines".to_owned(),
            params,
            repo: Some(session.0),
        });
    }
}

/// An apply ended: the diff is read again whatever happened, and a failure's words go to the window's notice.
fn settle_apply(view: &ReadView<'_>, session: SessionId, state: &mut DiffState) {
    let Some(after) = state.applying else {
        return;
    };
    let ended = view.session::<OperationsState>(session).and_then(|operations| {
        operations.finished().iter().find(|f| {
            ["Stage lines", "Unstage lines", "Discard lines"].contains(&f.label.as_str())
                && operation_number(&f.id).is_some_and(|n| n > after)
        })
    });
    if let Some(ended) = ended {
        state.applying = None;
        state.diff_for = None;
        if ended.outcome != Outcome::Succeeded {
            state.notice = Some(failure_text_or(ended, "The lines were not applied."));
        }
    }
}

/// The read of one file's diff in a source (`fetchDiff`).
fn diff_request(source: &StatTarget, entry: &Entry, context: u32) -> serde_json::Value {
    match source {
        StatTarget::Commit { object_id } => {
            serde_json::json!({ "kind": "commitFileDiff", "objectId": object_id, "path": entry.name, "contextLines": context })
        }
        StatTarget::Compare { from, to } => {
            serde_json::json!({ "kind": "diffBetween", "from": from, "to": to, "path": entry.name, "contextLines": context })
        }
        // A file git does not track has nothing to compare with: its diff is the whole file.
        _ => serde_json::json!({
            "kind": "fileDiff",
            "path": entry.name,
            "staged": *source == StatTarget::Index,
            "untracked": *source != StatTarget::Index && entry.untracked,
            "contextLines": context,
        }),
    }
}

/// The newest diff read, when it is the one for this file of this source.
fn diff_answer<'a>(
    view: &'a ReadView<'_>,
    session: SessionId,
    source: &StatTarget,
    path: &str,
) -> Option<&'a Result<Output, String>> {
    let files = view.session::<FilesState>(session)?;
    let answer = match source {
        StatTarget::Commit { .. } => files.answer("commitFileDiff"),
        StatTarget::Compare { .. } => files.answer("diffBetween"),
        _ => files.answer("fileDiff"),
    }?;
    let current = match (&answer.request, source) {
        (
            Request::CommitFileDiff {
                object_id, path: p, ..
            },
            StatTarget::Commit { object_id: id },
        ) => object_id == id && p == path,
        (
            Request::DiffBetween {
                from: f,
                to: t,
                path: p,
                ..
            },
            StatTarget::Compare { from, to },
        ) => f == from && t == to && p == path,
        (Request::FileDiff { path: p, staged, .. }, _) => {
            *staged == (*source == StatTarget::Index) && p == path
        }
        _ => false,
    };
    current.then_some(&answer.result)
}

/// The viewer: its toolbar, then the selected file's diff with the controls its row has, or the empty hint.
#[allow(clippy::too_many_arguments)]
fn file_viewer(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    d: &Design,
    viewer: Rect,
    source: Option<&StatTarget>,
    entry: Option<&Entry>,
    entries: &[Entry],
    state: &mut DiffState,
    out: &mut Vec<Intent>,
) {
    let node = ui.interact(viewer, ui.id().with("file-viewer"), Sense::hover());
    tag(ui.ctx(), &node, Some("file-viewer"));
    // 1. What the row can do (`getViewerMode`); "Stage all" and "Unstage all" act on every file of the list.
    let mode = match source {
        Some(StatTarget::Worktree) => Mode::Stage,
        Some(StatTarget::Index) => Mode::Unstage,
        _ => Mode::ReadOnly,
    };
    let command = if mode == Mode::Unstage {
        "commit.unstageFiles"
    } else {
        "commit.stageFiles"
    };
    let whole = |paths: Vec<&str>| Intent::Run {
        id: command.to_owned(),
        params: serde_json::json!({ "paths": paths }),
        repo: Some(session.0),
    };
    let bulk = match mode {
        Mode::Stage if !entries.is_empty() => Some("Stage all"),
        Mode::Unstage if !entries.is_empty() => Some("Unstage all"),
        _ => None,
    };
    if viewer_toolbar(ui, d, viewer, TOOLBAR_PAD, 0.0, state, bulk) {
        out.push(whole(entries.iter().map(|e| e.name.as_str()).collect()));
    }
    let body = Rect::from_min_max(Pos2::new(viewer.min.x, viewer.min.y + TOOLBAR_HEIGHT), viewer.max);
    let hint = |ui: &Ui, text: &str| {
        let font = FontId::new(HINT_SIZE, weight_family(400));
        put(ui, body.min.x + 12.0, body.min.y + 20.0, text, font, d.label_2);
    };
    // 2. Without a selected file there is only the hint.
    let (Some(source), Some(entry)) = (source, entry) else {
        hint(ui, "Select a file to see its diff.");
        return;
    };
    // 3. Ask for the diff once per file and context setting.
    let request = state.with_whitespace(diff_request(source, entry, state.context));
    let key = request.to_string();
    if state.diff_for.as_deref() != Some(&key) && state.diff_burst.pass(ui, &key) {
        state.diff_for = Some(key);
        out.push(read_request(session, request));
    }
    // 4. Its answer: the diff, or why there is none.
    let patch = match diff_answer(view, session, source, &entry.name) {
        Some(Ok(Output::Patch(text))) => &text.text,
        Some(Ok(Output::TooLarge { .. })) => {
            hint(ui, "The change is too large to show.");
            return;
        }
        Some(Err(error)) => {
            // Retry forgets what was asked, so the next frame asks again.
            if crate::loading::load_error(ui, d, body, error) {
                state.diff_for = None;
            }
            return;
        }
        _ => {
            hint(ui, "Loading…");
            return;
        }
    };
    let shown = Shown {
        path: &entry.name,
        status: Some(entry.status),
        patch,
        mode,
        file_box: true,
        discard: true,
        busy: state.applying.is_some(),
    };
    let (drawn, toggled) = crate::file_viewer::draw(ui, d, body, &shown, &mut state.shown);
    // 5. The header's box moves the whole file; a hunk's button or the bar's its lines; Discard waits for the window's question.
    if toggled {
        out.push(whole(vec![entry.name.as_str()]));
    }
    if let Some(patch) = asked_patch(&mut state.shown, &entry.name, &drawn, mode == Mode::Unstage) {
        state.apply(view, session, apply_params(mode == Mode::Unstage, &patch), out);
    }
    if let (Some(hunk), Some(diff)) = (drawn.discard, state.shown.diff()) {
        state.discard_asked = hunk_patch(diff, &entry.name, hunk).map(|patch| (entry.name.clone(), patch));
    }
}

/// The toolbar: context buttons and count on the left; layout, whitespace, wrap and, where given, the whole list's button ("Stage all") on
/// the right; a rule under it. Whether that last button was pressed.
pub(crate) fn viewer_toolbar(
    ui: &mut Ui,
    d: &Design,
    viewer: Rect,
    pad: f32,
    label_dy: f32,
    state: &mut DiffState,
    bulk: Option<&str>,
) -> bool {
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
        &NativeButton {
            checked: state.context >= ENTIRE_FILE_CONTEXT,
            ..square("toolbar-entire-file", "show-entire-file")
        },
    )
    .clicked()
    {
        state.context = toggle_entire_file(state.context);
    }
    // 2. Right group, laid out from the right edge (16 px in): wrap, whitespace (53 wide), then the layout control.
    let mut right = viewer.max.x - 16.0;
    let mut pressed = false;
    if let Some(label) = bulk {
        let spec = NativeButton {
            icon: Some("circle-plus"),
            label: Some(label),
            height: 32.0,
            font_size: 12.0,
            // `[data-testid="toolbar-bulk-action"]`: 9 px of padding and the border.
            padding_x: 10.0,
            icon_size: 15.0,
            test_id: Some("toolbar-bulk-action"),
            ..NativeButton::default()
        };
        let width = button_auto_width(ui, &spec);
        let rect = Rect::from_min_size(Pos2::new(right - width, top), Vec2::new(width, 32.0));
        pressed = native_button_at(ui, rect, &spec).clicked();
        right -= width + BUTTON_GAP;
    }
    right -= 32.0;
    if native_button_at(
        ui,
        Rect::from_min_size(Pos2::new(right, top), Vec2::splat(32.0)),
        &NativeButton {
            checked: state.shown.wrap,
            ..square("toolbar-wrap", "wrap")
        },
    )
    .clicked()
    {
        state.shown.wrap = !state.shown.wrap;
    }
    right -= BUTTON_GAP + 53.0;
    let whitespace_at = Rect::from_min_size(Pos2::new(right, top), Vec2::new(53.0, 32.0));
    if native_button_at(
        ui,
        whitespace_at,
        &NativeButton {
            icon: Some("whitespace-ignore"),
            trailing_icon: Some("chevron-down"),
            width: Some(53.0),
            height: 32.0,
            icon_size: 14.0,
            held: state.whitespace_menu.is_some(),
            test_id: Some("toolbar-whitespace"),
            ..NativeButton::default()
        },
    )
    .clicked()
    {
        state.whitespace_menu = Some(whitespace_at);
    }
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
        usize::from(state.shown.split),
        label_dy,
    );
    if let Some(index) = clicked {
        state.shown.split = index == 1;
    }
    let group = ui.interact(track, ui.id().with("diff-layout"), Sense::hover());
    tag(ui.ctx(), &group, Some("diff-layout"));
    pressed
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
