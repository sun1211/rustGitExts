//! "Format patch", "Apply patch", "View patch file" (`dialogs/stash-patch-dialogs.tsx`) and "Recover lost objects" (`VerifyDialog`).
//!
//! Not built: the dialogs' resize corner, View patch's movable divider, and working in the window behind View patch while it is open
//! (every sheet here is modal).

use std::collections::BTreeSet;

use egui::{Context, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_feature_files::{FilesState, Output, Request as FileRequest};
use gx_feature_repo_tools::RepoToolsState;
use gx_feature_revisions::{RecentEntry, RevisionsState};
use gx_feature_status::StatusState;
use gx_feature_ui_prefs::UiPrefsState;
use gx_git_model::models::repo_state::{has_unresolved_conflicts, RepoState};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, choice_enabled, text_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton, Tone};
use gx_ui_kit::widgets::sheet::{sheet_height, show_sheet, FooterButton, SheetOutcome, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::confirm_dialog::{Answer, Asking, ConfirmState, Confirmation};
use crate::operation_dialog::{caption, error_box, Ended, Run, BODY_GAP, CHOICE_ROW};
use crate::process_sheet::SheetState;
use crate::{BrowseField, Intent};

/// The sheet's borders and 20 px sides.
pub(crate) const SIDES: f32 = 42.0;
pub(crate) const LINE: f32 = 18.0;
const ROW: f32 = 26.0;
/// A form row's caption above its box.
pub(crate) const CAPTION: f32 = 22.0;
const BROWSE: f32 = 80.0;
/// A busy dialog looks for its answer this often.
const POLL: std::time::Duration = std::time::Duration::from_millis(50);
/// How many commits Format patch lists (`maxCount: 500`).
const LISTED: usize = 500;
/// Where Format patch remembers its folder.
const OUTPUT_KEY: &str = "formatpatch.dir";

fn run_on(session: SessionId, id: &str, params: Value) -> Intent {
    Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    }
}

fn read(session: SessionId, request: Value) -> Intent {
    run_on(session, "repoTools.read", json!({ "request": request }))
}

fn short(id: &str) -> String {
    id.chars().take(8).collect()
}

pub(crate) fn button<'a>(label: &'a str, test_id: &'a str, primary: bool, enabled: bool) -> FooterButton<'a> {
    FooterButton {
        label,
        test_id,
        primary,
        enabled,
    }
}

pub(crate) fn sheet<'a>(
    test_id: &'a str,
    title: &'a str,
    icon: &'a str,
    width: f32,
    buttons: &'a [FooterButton<'a>],
) -> SheetSpec<'a> {
    SheetSpec {
        test_id,
        title,
        icon,
        tint: Tint::Accent,
        width,
        leading: None,
        buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    }
}

pub(crate) fn closed(outcome: &SheetOutcome) -> bool {
    outcome.escape || outcome.close || outcome.pressed.as_deref() == Some("dialog-cancel")
}

/// The number of the last answer of `kind`.
fn answered(view: &ReadView<'_>, session: SessionId, kind: &str) -> Option<u64> {
    let state = view.session::<RepoToolsState>(session)?;
    state.answer(kind).map(|answer| answer.seq)
}

/// The answer of `kind` that came after the one `waiting` holds; it is then no longer waited for.
fn arrived(
    view: &ReadView<'_>,
    session: SessionId,
    kind: &str,
    waiting: &mut Option<Option<u64>>,
) -> Option<Result<Value, String>> {
    let before = (*waiting)?;
    let answer = view.session::<RepoToolsState>(session)?.answer(kind)?;
    if Some(answer.seq) == before {
        return None;
    }
    *waiting = None;
    Some(answer.result.clone())
}

/// One line of text; with an id it is a node of its own.
pub(crate) fn line(ui: &mut Ui, at: Pos2, width: f32, text: &str, faint: bool, id: Option<&str>) -> f32 {
    let d = Design::of(ui.visuals().dark_mode);
    let color = if faint { d.label_2 } else { d.label };
    let font = FontId::new(13.0, weight_family(400));
    let galley = ui.painter().layout(text.to_owned(), font, color, width);
    let height = galley.size().y.max(LINE);
    ui.painter().galley(at, galley, color);
    if let Some(id) = id {
        let node = ui.interact(
            Rect::from_min_size(at, Vec2::new(width, height)),
            ui.id().with(id),
            Sense::hover(),
        );
        tag(ui.ctx(), &node, Some(id));
        name(ui.ctx(), &node, text);
    }
    height
}

/// A caption, its box and Browse; whether Browse was pressed.
fn path_row(ui: &mut Ui, at: Pos2, width: f32, label: &str, text: &mut String, on: bool, id: &str) -> bool {
    caption(ui, at, width, label);
    let top = at.y + CAPTION;
    let field = Rect::from_min_size(
        Pos2::new(at.x, top),
        Vec2::new(width - BROWSE - 8.0, FIELD_HEIGHT),
    );
    text_box(ui, field, text, on, Some(id));
    let browse = Rect::from_min_size(
        Pos2::new(at.x + width - BROWSE, top),
        Vec2::new(BROWSE, FIELD_HEIGHT),
    );
    let spec = NativeButton {
        label: Some("Browse"),
        height: FIELD_HEIGHT,
        enabled: on,
        test_id: Some("patch-browse"),
        ..NativeButton::default()
    };
    native_button_at(ui, browse, &spec).clicked()
}

/// A selectable row that fills the width of a list.
pub(crate) fn list_row(ui: &mut Ui, width: f32, text: &str, selected: bool, id: &str) -> egui::Response {
    let d = Design::of(ui.visuals().dark_mode);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, 4.0, d.selection);
    }
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).text(
        Pos2::new(rect.min.x + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        FontId::new(12.5, weight_family(400)),
        d.label,
    );
    tag(ui.ctx(), &response, Some(id));
    name(ui.ctx(), &response, text);
    response
}

/// A list `height` high at the cursor.
pub(crate) fn list(ui: &mut Ui, salt: &str, size: Vec2, count: usize, mut row: impl FnMut(&mut Ui, usize)) {
    ui.allocate_ui(size, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::ScrollArea::vertical()
            .id_salt(salt)
            .max_height(size.y)
            .auto_shrink([false, false])
            .show_rows(ui, ROW, count, |ui, range| range.for_each(|index| row(ui, index)));
    });
}

// ---------------------------------------------------------------------------------------------------------------
// Format patch
// ---------------------------------------------------------------------------------------------------------------

const FORMAT_WIDTH: f32 = 780.0;
const FORMAT_HEIGHT: f32 = 560.0;

/// The Format patch dialog.
#[derive(Clone, Debug, Default)]
pub struct FormatState {
    pub output: String,
    selected: BTreeSet<String>,
    /// The row a Shift click extends from.
    anchor: Option<usize>,
    asked: bool,
    error: Option<String>,
}

/// What Create asks git for: one commit alone, or the range from the oldest chosen one to the newest (`ids` newest first).
pub fn format_params(ids: &[&str], output: &str) -> Result<Value, &'static str> {
    let (Some(newest), Some(oldest)) = (ids.first(), ids.last()) else {
        return Err("You need to select at least one revision.");
    };
    let output = output.trim();
    if output.is_empty() {
        return Err("Choose the folder to save the patches in.");
    }
    let single = ids.len() == 1;
    let range = if single {
        (*newest).to_owned()
    } else {
        format!("{oldest}^..{newest}")
    };
    Ok(json!({ "action": "formatPatch", "revisionRange": range, "outputDir": output, "single": single }))
}

/// Draws the dialog; `false` once it is done.
pub fn show_format(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut FormatState,
    process: &mut SheetState,
    out: &mut Vec<Intent>,
) -> bool {
    // 1. It opens with the remembered folder and asks for the newest commits.
    let first = !st.asked;
    if first {
        st.asked = true;
        out.push(run_on(session, "revisions.recent", json!({})));
        let kept = view
            .slice::<UiPrefsState>()
            .and_then(|prefs| prefs.get(OUTPUT_KEY));
        st.output = kept.and_then(Value::as_str).unwrap_or_default().to_owned();
    }
    let answer = view
        .session::<RevisionsState>(session)
        .and_then(RevisionsState::recent)
        .filter(|_| !first);
    let entries: Vec<&RecentEntry> = answer
        .iter()
        .flat_map(|a| a.entries.iter())
        .take(LISTED)
        .collect();
    let buttons = [
        button("Cancel", "dialog-cancel", false, true),
        button("Create patch(es)", "dialog-ok", true, answer.is_some()),
    ];
    let spec = sheet(
        "format-patch-dialog",
        "Format patch",
        "file-output",
        FORMAT_WIDTH,
        &buttons,
    );
    let mut browse = false;
    let outcome = show_sheet(ctx, &spec, |ui| {
        let o = ui.cursor().min;
        let width = FORMAT_WIDTH - SIDES;
        let room = FORMAT_HEIGHT - sheet_height(0.0);
        browse = path_row(ui, o, width, "Patch", &mut st.output, true, "format-patch-dir");
        let mut y = CAPTION + FIELD_HEIGHT + BODY_GAP;
        y += error_box(ui, Pos2::new(o.x, o.y + y), width, st.error.as_deref());
        ui.allocate_space(Vec2::new(width, y));
        // 2. The commits: a click picks one, ⌘ adds or takes away, Shift extends.
        list(
            ui,
            "format-patch-list",
            Vec2::new(width, room - y),
            entries.len(),
            |ui, index| {
                let entry = entries[index];
                let text = format!("{} {}", short(&entry.object_id), entry.subject);
                let on = st.selected.contains(&entry.object_id);
                if !list_row(ui, width, &text, on, "format-patch-row").clicked() {
                    return;
                }
                let keys = ui.input(|i| i.modifiers);
                if keys.shift {
                    let from = st.anchor.unwrap_or(index);
                    let span = &entries[from.min(index)..=from.max(index)];
                    st.selected = span.iter().map(|e| e.object_id.clone()).collect();
                    return;
                }
                st.anchor = Some(index);
                if !keys.command {
                    st.selected.clear();
                }
                if on && keys.command {
                    st.selected.remove(&entry.object_id);
                } else {
                    st.selected.insert(entry.object_id.clone());
                }
            },
        );
    });
    if closed(&outcome) {
        return false;
    }
    if browse {
        out.push(Intent::Browse {
            field: BrowseField::PatchOutput,
        });
    }
    // 3. Create: the folder is remembered and git's work shows in the process window.
    if answer.is_some() && (outcome.pressed.as_deref() == Some("dialog-ok") || outcome.enter) {
        let chosen: Vec<&str> = entries
            .iter()
            .map(|e| e.object_id.as_str())
            .filter(|id| st.selected.contains(*id))
            .collect();
        match format_params(&chosen, &st.output) {
            Err(why) => st.error = Some(why.to_owned()),
            Ok(params) => {
                out.push(Intent::run(
                    "uiPrefs.set",
                    json!({ "key": OUTPUT_KEY, "value": st.output }),
                ));
                crate::process_sheet::begin(process, view, session, "Create patches");
                out.push(run_on(session, "repoTools.git", params));
                return false;
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------------------------------------------
// Apply patch
// ---------------------------------------------------------------------------------------------------------------

const APPLY_WIDTH: f32 = 700.0;

/// The Apply patch dialog.
#[derive(Clone, Debug, Default)]
pub struct ApplyState {
    directory: bool,
    /// The two boxes keep their own text.
    paths: [String; 2],
    ignore_whitespace: bool,
    sign_off: bool,
    /// The look at the path before git runs.
    planning: Option<Option<u64>>,
    run: Run,
    error: Option<String>,
}

impl ApplyState {
    pub fn set_path(&mut self, path: String) {
        self.paths[usize::from(self.directory)] = path;
    }
}

/// Draws the dialog; `false` once it is done. It stays open after a patch, as the original does.
pub fn show_apply(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut ApplyState,
    process: &mut SheetState,
    out: &mut Vec<Intent>,
) -> bool {
    // 1. The plan of the path: which files, and whether each is a mail or a plain diff.
    match arrived(view, session, "patchPlan", &mut st.planning) {
        Some(Err(why)) => st.error = Some(why),
        Some(Ok(plan)) if plan.as_array().is_some_and(Vec::is_empty) => {
            st.error = Some("There are no patch files in this folder.".to_owned());
        }
        Some(Ok(plan)) => {
            crate::process_sheet::begin_above_dialogs(process, view, session, "Apply patch");
            out.push(run_on(
                session,
                "repoTools.git",
                json!({ "action": "applyPatches", "files": plan,
                    "options": { "signOff": st.sign_off, "ignoreWhitespace": st.ignore_whitespace } }),
            ));
            st.run.start(view, session);
        }
        None => {}
    }
    // The process window says how it went.
    let _ = st.run.settle_finished(view, session);
    let state = view
        .session::<StatusState>(session)
        .and_then(StatusState::repo_state);
    let half_way = matches!(state, Some(RepoState::ApplyingMailbox { .. }));
    let conflicted = state.is_some_and(has_unresolved_conflicts);
    let busy = st.planning.is_some() || st.run.is_busy();
    let can = !busy && !half_way;
    let buttons = [
        button("Close", "dialog-cancel", false, true),
        button("Apply patch", "dialog-ok", true, can),
    ];
    let spec = sheet(
        "apply-patch-dialog",
        "Apply patch",
        "file-check",
        APPLY_WIDTH,
        &buttons,
    );
    // The process window lies above: Escape and Enter are its own.
    gx_ui_kit::widgets::sheet::hold_keys(ctx, "apply-patch-dialog", process.is_open());
    let mut browse = false;
    let outcome = show_sheet(ctx, &spec, |ui| {
        let o = ui.cursor().min;
        let width = APPLY_WIDTH - SIDES;
        let at = |y: f32| Pos2::new(o.x, o.y + y);
        let mut y = 0.0;
        for (label, id, directory) in [
            ("Patch file", "patch-mode-file", false),
            ("Patch directory", "patch-mode-directory", true),
        ] {
            let pressed = choice(ui, at(y), label, st.directory == directory, true, id).clicked();
            if pressed && !half_way {
                st.directory = directory;
            }
            y += CHOICE_ROW + 6.0;
        }
        y += 6.0;
        let label = if st.directory {
            "Patch directory"
        } else {
            "Patch file"
        };
        let text = &mut st.paths[usize::from(st.directory)];
        browse = path_row(ui, at(y), width, label, text, !half_way, "patch-path");
        y += CAPTION + FIELD_HEIGHT + BODY_GAP;
        for (label, on, id) in [
            ("Ignore whitespace", &mut st.ignore_whitespace, "patch-ignore-ws"),
            ("Sign-off", &mut st.sign_off, "patch-signoff"),
        ] {
            if choice_enabled(ui, at(y), label, *on, id, true).clicked() {
                *on = !*on;
            }
            y += CHOICE_ROW + 6.0;
        }
        if half_way {
            let next = if conflicted {
                "There are unresolved conflicts — resolve them, then continue from the banner in the main window."
            } else {
                "Continue, skip or abort from the banner in the main window."
            };
            let words = format!("A patch is being applied. {next}");
            y += line(ui, at(y), width, &words, true, Some("patch-in-progress")) + BODY_GAP;
        }
        y += error_box(ui, at(y), width, st.error.as_deref());
        ui.allocate_space(Vec2::new(width, y));
    });
    if closed(&outcome) {
        return false;
    }
    if browse {
        out.push(Intent::Browse {
            field: if st.directory {
                BrowseField::PatchDirectory
            } else {
                BrowseField::PatchFile
            },
        });
    }
    if can && (outcome.pressed.as_deref() == Some("dialog-ok") || outcome.enter) {
        let path = st.paths[usize::from(st.directory)].trim().to_owned();
        st.error = path
            .is_empty()
            .then(|| "Choose a patch file or directory.".to_owned());
        if !path.is_empty() {
            st.planning = Some(answered(view, session, "patchPlan"));
            out.push(read(session, json!({ "kind": "patchPlan", "path": path })));
        }
    }
    if busy {
        ctx.request_repaint_after(POLL);
    }
    true
}

// ---------------------------------------------------------------------------------------------------------------
// View patch
// ---------------------------------------------------------------------------------------------------------------

const VIEW_WIDTH: f32 = 860.0;
const VIEW_HEIGHT: f32 = 560.0;
const VIEW_LIST: f32 = 280.0;

/// One file of a patch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchPart {
    pub path: String,
    pub change: &'static str,
    pub text: String,
}

/// `splitPatch`: one part per `diff --git` line that starts a line.
pub fn split_patch(text: &str) -> Vec<PatchPart> {
    let mut blocks: Vec<String> = Vec::new();
    for row in text.split_inclusive('\n') {
        if row.starts_with("diff --git ") {
            blocks.push(String::new());
        }
        // What comes before the first file (a mail's headers) belongs to none.
        if let Some(block) = blocks.last_mut() {
            block.push_str(row);
        }
    }
    blocks
        .into_iter()
        .map(|text| {
            // `diff --git a/<old> b/<new>`: the shortest old name, then the new one.
            let header = text.lines().next().unwrap_or_default();
            let path = header
                .strip_prefix("diff --git a/")
                .and_then(|names| names.split_once(" b/"))
                .map_or("(unknown)", |(_, new)| new)
                .to_owned();
            let has = |start: &str| text.lines().any(|l| l.starts_with(start));
            let change = if has("new file mode") {
                "Added"
            } else if has("deleted file mode") {
                "Deleted"
            } else if has("rename from") {
                "Renamed"
            } else {
                "Modified"
            };
            PatchPart { path, change, text }
        })
        .collect()
}

/// The View patch dialog.
#[derive(Clone, Debug, Default)]
pub struct ViewState {
    path: String,
    parts: Vec<PatchPart>,
    selected: usize,
    loading: Option<Option<u64>>,
    /// Browse picked a file: it is loaded at once.
    load_now: bool,
    error: Option<String>,
}

impl ViewState {
    pub fn browsed(&mut self, path: String) {
        self.path = path;
        self.load_now = true;
    }
}

/// Draws the dialog; `false` once it is done.
pub fn show_view(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut ViewState,
    out: &mut Vec<Intent>,
) -> bool {
    match arrived(view, session, "patchText", &mut st.loading) {
        Some(Ok(text)) => {
            st.parts = split_patch(text.as_str().unwrap_or_default());
            st.selected = 0;
        }
        Some(Err(why)) => {
            st.parts.clear();
            st.error = Some(why);
        }
        None => {}
    }
    let busy = st.loading.is_some();
    let buttons = [
        button("Close", "dialog-cancel", false, true),
        button("Load", "dialog-ok", true, !busy),
    ];
    let spec = sheet(
        "view-patch-dialog",
        "View patch file",
        "file-search",
        VIEW_WIDTH,
        &buttons,
    );
    let mut browse = false;
    let outcome = show_sheet(ctx, &spec, |ui| {
        let o = ui.cursor().min;
        let d = Design::of(ui.visuals().dark_mode);
        let width = VIEW_WIDTH - SIDES;
        let room = VIEW_HEIGHT - sheet_height(0.0);
        browse = path_row(ui, o, width, "Patch", &mut st.path, true, "view-patch-path");
        let mut y = CAPTION + FIELD_HEIGHT + BODY_GAP;
        y += error_box(ui, Pos2::new(o.x, o.y + y), width, st.error.as_deref());
        let top = o.y + y;
        // The files at the left, the chosen one's patch at the right.
        let right = Rect::from_min_max(
            Pos2::new(o.x + VIEW_LIST + 8.0, top),
            Pos2::new(o.x + width, o.y + room),
        );
        match st.parts.get(st.selected) {
            Some(part) => {
                crate::diff_tab::patch_view(ui, &d, right, &part.text);
                let node = ui.interact(right, ui.id().with("view-patch-text"), Sense::hover());
                tag(ui.ctx(), &node, Some("view-patch-text"));
                name(ui.ctx(), &node, &part.text);
            }
            None => {
                line(
                    ui,
                    right.min,
                    right.width(),
                    "Select a file of the patch.",
                    true,
                    None,
                );
                let at = Pos2::new(o.x, top);
                line(
                    ui,
                    at,
                    VIEW_LIST,
                    "No patch loaded.",
                    true,
                    Some("view-patch-empty"),
                );
            }
        }
        ui.allocate_space(Vec2::new(width, y));
        list(
            ui,
            "view-patch-files",
            Vec2::new(VIEW_LIST, room - y),
            st.parts.len(),
            |ui, index| {
                let part = &st.parts[index];
                let file = part.path.rsplit('/').next().unwrap_or(&part.path);
                let text = format!("{file} ({})", part.change);
                if list_row(ui, VIEW_LIST, &text, st.selected == index, "view-patch-file").clicked() {
                    st.selected = index;
                }
            },
        );
    });
    if closed(&outcome) {
        return false;
    }
    if browse {
        out.push(Intent::Browse {
            field: BrowseField::PatchFile,
        });
    }
    let load = outcome.pressed.as_deref() == Some("dialog-ok") || outcome.enter;
    if !busy && (load || std::mem::take(&mut st.load_now)) {
        st.error = None;
        st.loading = Some(answered(view, session, "patchText"));
        out.push(read(session, json!({ "kind": "patchText", "path": st.path })));
    }
    if busy {
        ctx.request_repaint_after(POLL);
    }
    true
}

// ---------------------------------------------------------------------------------------------------------------
// Recover lost objects
// ---------------------------------------------------------------------------------------------------------------

const VERIFY_WIDTH: f32 = 900.0;
const VERIFY_HEIGHT: f32 = 640.0;
const PRUNE_TOKEN: &str = "prune";
/// Where the columns after the check box start: Type, Subject, Author, Hash.
const COLUMNS: [f32; 4] = [30.0, 100.0, 560.0, 760.0];

/// One object git reports.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Lost {
    id: String,
    kind: String,
    subject: String,
    author: String,
}

/// The Recover lost objects dialog.
#[derive(Clone, Debug)]
pub struct VerifyState {
    /// Commits and tags, blobs and trees, no reflogs, unreachable, full.
    options: [bool; 5],
    /// Everything git reported, and the kinds the boxes let through at that scan.
    objects: Vec<Lost>,
    checked: BTreeSet<String>,
    opened: bool,
    scanning: Option<Option<u64>>,
    recovering: Run,
    pruning: Run,
    preview: Option<String>,
    error: Option<String>,
}

impl Default for VerifyState {
    fn default() -> Self {
        Self {
            options: [true, false, true, false, false],
            objects: Vec::new(),
            checked: BTreeSet::new(),
            opened: false,
            scanning: None,
            recovering: Run::default(),
            pruning: Run::default(),
            preview: None,
            error: None,
        }
    }
}

/// The objects of an answer whose kind is wanted.
fn wanted(answer: &Value, commits: bool, other: bool) -> Vec<Lost> {
    let text = |object: &Value, key: &str| object[key].as_str().unwrap_or_default().to_owned();
    let all = answer.as_array().into_iter().flatten();
    all.map(|object| Lost {
        id: text(object, "objectId"),
        kind: text(object, "type"),
        subject: text(object, "subject"),
        author: text(object, "author"),
    })
    .filter(|lost| match lost.kind.as_str() {
        "commit" | "tag" => commits,
        _ => other,
    })
    .collect()
}

fn scan(view: &ReadView<'_>, session: SessionId, st: &mut VerifyState, out: &mut Vec<Intent>) {
    let [_, _, no_reflogs, unreachable, full] = st.options;
    st.error = None;
    st.scanning = Some(answered(view, session, "lostObjects"));
    let options = json!({ "noReflogs": no_reflogs, "unreachable": unreachable, "full": full });
    out.push(read(
        session,
        json!({ "kind": "lostObjects", "options": options }),
    ));
}

/// Draws the dialog; `false` once it is done.
pub fn show_verify(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut VerifyState,
    confirm: &mut ConfirmState,
    out: &mut Vec<Intent>,
) -> bool {
    // 1. It scans when it opens, and again after a prune; the boxes count from the next Refresh.
    if !std::mem::replace(&mut st.opened, true) {
        scan(view, session, st, out);
    }
    match arrived(view, session, "lostObjects", &mut st.scanning) {
        Some(Ok(found)) => {
            st.objects = wanted(&found, st.options[0], st.options[1]);
            st.checked.clear();
        }
        Some(Err(why)) => st.error = Some(why),
        None => {}
    }
    if let Some(Ended::Failed(why)) = st.recovering.settle(view, session) {
        st.error = Some(why);
    }
    match st.pruning.settle(view, session) {
        Some(Ended::Succeeded) => scan(view, session, st, out),
        Some(Ended::Failed(why)) => st.error = Some(why),
        None => {}
    }
    if confirm.take_answer(PRUNE_TOKEN) == Some(Answer::Yes) {
        out.push(run_on(
            session,
            "repoTools.git",
            json!({ "action": "prune", "confirmed": true }),
        ));
        st.pruning.start(view, session);
    }
    let scanning = st.scanning.is_some();
    let busy = scanning || st.recovering.is_busy() || st.pruning.is_busy();
    let picked = !busy && !st.checked.is_empty();
    let buttons = [button("Close", "dialog-ok", true, true)];
    let spec = sheet(
        "verify-dialog",
        "Recover lost objects",
        "life-buoy",
        VERIFY_WIDTH,
        &buttons,
    );
    let shown = st
        .preview
        .as_deref()
        .and_then(|id| object_text(view, session, id));
    let mut pressed = None;
    let outcome = show_sheet(ctx, &spec, |ui| {
        pressed = draw_verify(ui, st, shown, scanning, busy, picked);
    });
    // 2. The buttons.
    match pressed {
        Some("verify-refresh") => scan(view, session, st, out),
        Some(kind @ ("verify-recover-branch" | "verify-recover-tag")) => {
            st.error = None;
            let ids: Vec<&str> = st
                .objects
                .iter()
                .map(|o| o.id.as_str())
                .filter(|id| st.checked.contains(*id))
                .collect();
            let tags = kind == "verify-recover-tag";
            out.push(run_on(
                session,
                "repoTools.git",
                json!({ "action": "recover", "objectIds": ids, "tags": tags }),
            ));
            st.recovering.start(view, session);
        }
        Some("verify-remove") => confirm.ask(Confirmation {
            question: "Remove all dangling objects?".to_owned(),
            message: "Every unreachable object is permanently deleted. This cannot be undone.".to_owned(),
            ok_label: "Remove Objects".to_owned(),
            cancel_label: "Cancel".to_owned(),
            danger: true,
            asking: Asking::Always,
            on_ok: Vec::new(),
            token: Some(PRUNE_TOKEN),
        }),
        Some("preview") => {
            let request = json!({ "request": { "kind": "showObject", "objectId": st.preview } });
            out.push(run_on(session, "files.read", request));
        }
        _ => {}
    }
    if busy {
        ctx.request_repaint_after(POLL);
    }
    !(closed(&outcome) || outcome.enter || outcome.pressed.is_some())
}

/// The text of the object being looked at, once it was read (an object that cannot be read shows nothing).
fn object_text<'a>(view: &ReadView<'a>, session: SessionId, id: &str) -> Option<&'a str> {
    let answer = view.session::<FilesState>(session)?.answer("showObject")?;
    match (&answer.request, &answer.result) {
        (FileRequest::ShowObject { object_id }, Ok(Output::Object(text))) if object_id == id => Some(text),
        _ => None,
    }
}

/// The body; the button that was pressed, or `preview` for a double-clicked row.
fn draw_verify(
    ui: &mut Ui,
    st: &mut VerifyState,
    shown: Option<&str>,
    scanning: bool,
    busy: bool,
    picked: bool,
) -> Option<&'static str> {
    let d = Design::of(ui.visuals().dark_mode);
    let o = ui.cursor().min;
    let width = VERIFY_WIDTH - SIDES;
    let room = VERIFY_HEIGHT - sheet_height(0.0);
    let mut pressed = None;
    let mut y = 0.0;
    // 1. What to look for.
    let boxes = [
        ("Show commits and annotated tags", "verify-show-commits"),
        ("Show blobs and trees", "verify-show-other"),
        (
            "Do not consider commits referenced only by a reflog entry to be reachable",
            "verify-no-reflogs",
        ),
        ("Print unreachable objects", "verify-unreachable"),
        ("Full check", "verify-full"),
    ];
    for (on, (label, id)) in st.options.iter_mut().zip(boxes) {
        if choice(ui, Pos2::new(o.x, o.y + y), label, *on, false, id).clicked() {
            *on = !*on;
        }
        y += CHOICE_ROW + 5.0;
    }
    // 2. What to do with it.
    let mut x = o.x;
    for (label, id, wide, enabled, tone) in [
        ("Refresh", "verify-refresh", 90.0, !busy, Tone::Default),
        (
            "Recover selected as branches",
            "verify-recover-branch",
            220.0,
            picked,
            Tone::Default,
        ),
        (
            "Recover selected as tags",
            "verify-recover-tag",
            195.0,
            picked,
            Tone::Default,
        ),
        (
            "Remove all dangling objects",
            "verify-remove",
            215.0,
            !busy,
            Tone::Danger,
        ),
    ] {
        let rect = Rect::from_min_size(Pos2::new(x, o.y + y + 4.0), Vec2::new(wide, 30.0));
        let spec = NativeButton {
            label: Some(label),
            height: 30.0,
            enabled,
            tone,
            test_id: Some(id),
            ..NativeButton::default()
        };
        if native_button_at(ui, rect, &spec).clicked() {
            pressed = Some(id);
        }
        x += wide + 8.0;
    }
    y += 34.0 + BODY_GAP;
    // 3. How many, git's refusal, and the heads of the columns.
    let words = if scanning {
        "Scanning…".to_owned()
    } else {
        let count = st.objects.len();
        format!("{count} object(s). Double-click a row for a quick view.")
    };
    y += line(
        ui,
        Pos2::new(o.x, o.y + y),
        width,
        &words,
        true,
        Some("verify-status"),
    ) + 6.0;
    y += error_box(ui, Pos2::new(o.x, o.y + y), width, st.error.as_deref());
    for (head, x) in ["Type", "Subject", "Author", "Hash"].into_iter().zip(COLUMNS) {
        line(ui, Pos2::new(o.x + x, o.y + y), 200.0, head, true, None);
    }
    y += LINE + 4.0;
    ui.allocate_space(Vec2::new(width, y));
    // 4. The objects; with one opened its text takes the lower half.
    let preview = if st.preview.is_some() {
        (room - y) / 2.0
    } else {
        0.0
    };
    let table = Vec2::new(width, room - y - preview);
    let objects = &st.objects;
    let (checked, looked_at) = (&mut st.checked, &mut st.preview);
    list(ui, "verify-grid", table, objects.len(), |ui, index| {
        let object = &objects[index];
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::click());
        let hash = short(&object.id);
        let clip = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        for (i, text) in [&object.kind, &object.subject, &object.author, &hash]
            .into_iter()
            .enumerate()
        {
            let end = COLUMNS.get(i + 1).copied().unwrap_or(width);
            let cell = Rect::from_min_max(
                Pos2::new(rect.min.x + COLUMNS[i], rect.min.y),
                Pos2::new(rect.min.x + end - 8.0, rect.max.y),
            );
            clip.with_clip_rect(cell.intersect(clip.clip_rect())).text(
                cell.left_center(),
                egui::Align2::LEFT_CENTER,
                text,
                FontId::new(12.5, weight_family(400)),
                d.label,
            );
        }
        tag(ui.ctx(), &response, Some("verify-row"));
        let label = format!("{} {} {} {hash}", object.kind, object.subject, object.author);
        name(ui.ctx(), &response, &label);
        if response.double_clicked() {
            *looked_at = Some(object.id.clone());
            pressed = Some("preview");
        }
        let on = checked.contains(&object.id);
        let box_at = Pos2::new(rect.min.x + 6.0, rect.center().y - 7.5);
        let mark = choice(ui, box_at, "", on, false, "verify-check");
        name(ui.ctx(), &mark, &format!("Select {}", object.id));
        if mark.clicked() {
            if on {
                checked.remove(&object.id);
            } else {
                checked.insert(object.id.clone());
            }
        }
    });
    if st.preview.is_some() {
        let rect = Rect::from_min_size(
            Pos2::new(o.x, o.y + room - preview + 6.0),
            Vec2::new(width, preview - 6.0),
        );
        let text = shown.unwrap_or_default();
        crate::diff_tab::patch_view(ui, &d, rect, text);
        let node = ui.interact(rect, ui.id().with("verify-preview"), Sense::hover());
        tag(ui.ctx(), &node, Some("verify-preview"));
        name(ui.ctx(), &node, text);
    }
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_commit_is_single_and_several_are_a_range() {
        assert_eq!(
            format_params(&["a"], " /out "),
            Ok(json!({ "action": "formatPatch", "revisionRange": "a", "outputDir": "/out", "single": true }))
        );
        let range = format_params(&["c", "b", "a"], "/out").unwrap();
        assert_eq!(range["revisionRange"], "a^..c");
        assert_eq!(range["single"], false);
        assert_eq!(
            format_params(&[], "/out"),
            Err("You need to select at least one revision.")
        );
        assert_eq!(
            format_params(&["a"], "  "),
            Err("Choose the folder to save the patches in.")
        );
    }

    #[test]
    fn a_patch_is_split_into_its_files() {
        let text = "From abc\nSubject: x\n\ndiff --git a/a.txt b/a.txt\n+diff --git a/no b/no\ndiff --git a/old.txt b/dir/new.txt\nrename from old.txt\ndiff --git a/n b/n\nnew file mode 100644\n";
        let parts = split_patch(text);
        let seen: Vec<_> = parts.iter().map(|p| (p.path.as_str(), p.change)).collect();
        assert_eq!(
            seen,
            [("a.txt", "Modified"), ("dir/new.txt", "Renamed"), ("n", "Added")]
        );
        assert!(parts[0].text.contains("+diff --git a/no"));
        assert!(split_patch("no patch").is_empty());
    }

    #[test]
    fn the_boxes_choose_the_kinds() {
        let found = json!([{ "type": "commit", "objectId": "1" }, { "type": "blob", "objectId": "2" }]);
        let ids = |c, o| -> Vec<String> { wanted(&found, c, o).into_iter().map(|l| l.id).collect() };
        assert_eq!(ids(true, false), ["1"]);
        assert_eq!(ids(false, true), ["2"]);
    }
}
