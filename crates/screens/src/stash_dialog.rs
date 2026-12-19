//! The Stash dialog (spec: `dialogs/stash-patch-dialogs.tsx` `StashDialog`; CSS `mac.css` `.stash-left`, `.stash-list`, `.stash-new`,
//! `.stash-changed`, `skins/mac.css` `.ui-tabs-underline`, `.ui-list-item`, `.ui-splitter`): a 960 x 620 sheet with two tabs.
//! "Stashes" lists the stashes, the files of the chosen one and its patch, and applies, pops or drops it; "Stash changes" saves the
//! working tree (a message, keep index, untracked files, everything or only the files ticked).

use std::collections::BTreeSet;

use egui::{
    Align2, Context, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use gx_feature_files::{FilesState, Output, Request};
use gx_feature_stash::StashState;
use gx_feature_status::StatusState;
use gx_feature_ui_prefs::UiPrefsState;
use gx_git_model::Stash;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, text_box, underline_tabs, TabSpec, CHOICE_SIZE, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{button_auto_width, native_button_at, NativeButton, Tone, TEXT_NUDGE_Y};
use gx_ui_kit::widgets::sheet::{sheet_height, show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::commit_model::patch_summary;
use crate::confirm_dialog::{is_asked, Answer, Asking, ConfirmState, Confirmation};
use crate::diff_model::status_of;
use crate::diff_tab::DiffState;
use crate::diff_tab::{
    file_list, patch_view, put, viewer_toolbar, Entry, ListIds, HINT_SIZE, TOOLBAR_HEIGHT, TOOLBAR_PAD,
};
use crate::operation_dialog::{
    caption, error_box, error_height, Ended, Run, CAPTION_GAP, CAPTION_LINE, CHOICE_ROW,
};
use crate::splits::{KEY_STEP, SPLITTER};
use crate::Intent;

/// The sheet's size (`width={960} height={620}`).
pub const WIDTH: f32 = 960.0;
pub const HEIGHT: f32 = 620.0;
/// The body is the sheet less the borders and the 20 px sides.
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// The tab strip: 32 px of tabs and the 1 px rule under them.
const TABS_HEIGHT: f32 = 33.0;
/// `.ui-list-item { height: 30px }` and `.stash-list { max-height: 140px }`.
const ITEM_HEIGHT: f32 = 30.0;
const LIST_MAX_HEIGHT: f32 = 140.0;
/// `.stash-left { gap: 8px; padding: 4px }`.
const LEFT_GAP: f32 = 8.0;
const LEFT_PAD: f32 = 4.0;
/// `.inline-row { gap: 6px 10px; margin: 4px 0 }`, with 32 px buttons.
const BUTTON_HEIGHT: f32 = 32.0;
const BUTTON_GAP_X: f32 = 10.0;
const BUTTON_GAP_Y: f32 = 6.0;
const ROW_MARGIN: f32 = 4.0;
/// `.stash-new { gap: 10px; padding: 4px 2px }`.
const NEW_GAP: f32 = 10.0;
const NEW_PAD_Y: f32 = 4.0;
const NEW_PAD_X: f32 = 2.0;
/// `.stash-changed { gap: 2px; max-height: 220px; padding: 4px }`.
const CHANGED_GAP: f32 = 2.0;
const CHANGED_MAX_HEIGHT: f32 = 220.0;
const CHANGED_PAD: f32 = 4.0;
/// The list column's limits (`minFirst={180} minSecond={260}`) and the width before anything was remembered (`usePersistedState("stash.listWidth", 260)`).
const LIST_MIN: f32 = 180.0;
const VIEWER_MIN: f32 = 260.0;
const LIST_WIDTH_DEFAULT: f32 = 260.0;
/// The question before a drop is told by this token when it ended.
const DROP_TOKEN: &str = "drop-stash";
/// The test ids of the changed-files list of a stash (the Diff tab's list has its own).
const FILE_LIST: ListIds = ListIds {
    list: "stash-files",
    tree: "stash-files-tree",
    filter: "stash-file-filter",
    row: "stash-file-row",
    salt: "stash-filter",
};

/// `stashSave`'s options as core's `stash.save` takes them: `keepIndex` and `untracked` always, the message only when it holds
/// something (trimmed), and `selectedFiles` only when the person asked for the ticked files alone.
pub fn stash_params(message: &str, keep_index: bool, untracked: bool, selected: Option<&[String]>) -> Value {
    let mut options = json!({ "keepIndex": keep_index, "untracked": untracked });
    // 1. A message of only blanks is no message (`message.trim().length > 0`).
    let message = message.trim();
    if !message.is_empty() {
        options["message"] = json!(message);
    }
    // 2. Only the ticked files, when the person chose "Stash selected changes".
    if let Some(files) = selected {
        options["selectedFiles"] = json!(files);
    }
    options
}

/// "Stash selected changes" with nothing ticked says so and sends nothing.
pub fn selection_refusal(ticked: &BTreeSet<String>) -> Option<String> {
    ticked
        .is_empty()
        .then(|| "Select the files to stash first.".to_owned())
}

/// The stash the list keeps chosen after it was read again: the same one when it still exists, else the first, else none.
pub fn kept_selection(names: &[String], current: Option<&str>) -> Option<String> {
    // 1. The chosen stash is kept while it is still in the list.
    if let Some(current) = current.filter(|c| names.iter().any(|n| n == c)) {
        return Some(current.to_owned());
    }
    // 2. Otherwise the newest one, or nothing for an empty list.
    names.first().cloned()
}

/// The two revisions whose difference is a stash's content: its first parent and itself.
pub fn stash_range(name: &str) -> (String, String) {
    (format!("{name}^"), name.to_owned())
}

/// What the files list says when it has no rows.
pub fn files_empty_text(error: Option<&str>) -> String {
    match error {
        Some(error) => format!("Couldn't list the stash's files: {error}"),
        None => "No stashes.".to_owned(),
    }
}

/// The question before a drop: the stash is gone for good.
pub fn drop_question(name: &str) -> (String, String) {
    (
        format!("Drop {name}?"),
        "The stashed changes will be lost. This cannot be undone.".to_owned(),
    )
}

/// `apply`, `pop` take the stash's name; `drop` also says the person was asked (core refuses an unconfirmed drop).
pub fn name_params(name: &str, confirmed: bool) -> Value {
    if confirmed {
        json!({ "name": name, "confirmed": true })
    } else {
        json!({ "name": name })
    }
}

/// The `files.read` request for a stash's changed files.
pub fn files_request(name: &str) -> Value {
    let (from, to) = stash_range(name);
    json!({ "kind": "filesBetween", "from": from, "to": to })
}

/// The `files.read` request for one file's patch.
pub fn diff_request(name: &str, path: &str, context: u32) -> Value {
    let (from, to) = stash_range(name);
    json!({ "kind": "diffBetween", "from": from, "to": to, "path": path, "contextLines": context })
}

/// The list column's width kept inside its limits: the list keeps 180 px, the viewer 260 px and the splitter its 5 px.
pub fn clamp_list_width(size: f32, total: f32) -> f32 {
    // 1. The viewer's minimum and the splitter leave this much to the list; a window too small for both keeps the list's own minimum.
    let max = LIST_MIN.max(total - VIEWER_MIN - SPLITTER);
    size.max(LIST_MIN).min(max)
}

/// The width when the pointer is `along` px from the container's start: rounded and clamped (`sizeFromPointer`).
pub fn list_width_from_pointer(along: f32, total: f32) -> f32 {
    // The pointer is in the middle of the splitter, which the list's width does not include.
    clamp_list_width(along - SPLITTER / 2.0, total).round()
}

/// The width after an arrow key: the one toward the end grows the list by 16 px, the other shrinks it.
pub fn list_width_after_key(toward_end: bool, size: f32, total: f32) -> f32 {
    let delta = if toward_end { KEY_STEP } else { -KEY_STEP };
    clamp_list_width(size + delta, total).round()
}

/// Where a wrapping row of buttons puts each: `(line, x)`, a button that does not fit after the one before starts a new line
/// (`.inline-row { flex-wrap: wrap; gap: 6px 10px }`).
pub fn flow(widths: &[f32], total: f32) -> Vec<(usize, f32)> {
    let mut places = Vec::with_capacity(widths.len());
    let (mut line, mut x) = (0, 0.0_f32);
    for &width in widths {
        // 1. A button that does not fit after the one before goes to the next line (the first of a line always stays).
        if x > 0.0 && x + width > total {
            line += 1;
            x = 0.0;
        }
        places.push((line, x));
        x += width + BUTTON_GAP_X;
    }
    places
}

/// What the dialog remembers between runs (`usePersistedState`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Remembered {
    pub keep_index: bool,
    pub untracked: bool,
    pub list_width: f32,
}

impl Remembered {
    /// The remembered values (`get` reads a preference); a missing one, or one of the wrong kind, is the original's default
    /// (`stash.keepIndex` false, `stash.includeUntracked` true, `stash.listWidth` 260).
    pub fn from_prefs<'a>(get: impl Fn(&str) -> Option<&'a Value>) -> Remembered {
        let boolean = |key: &str, default: bool| get(key).and_then(Value::as_bool).unwrap_or(default);
        // A width is a positive number; the stored one is rounded (the original stores whole pixels).
        let list_width = get("stash.listWidth")
            .and_then(Value::as_f64)
            .filter(|n| *n > 0.0 && n.is_finite())
            .map_or(LIST_WIDTH_DEFAULT, |n| (n as f32).round());
        Remembered {
            keep_index: boolean("stash.keepIndex", false),
            untracked: boolean("stash.includeUntracked", true),
            list_width,
        }
    }
}

/// The two tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Stashes,
    New,
}

/// What the operation in flight is, so the dialog knows what to do when it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pending {
    Save,
    Apply,
    Pop,
    Drop,
}

/// A press of one of the dialog's buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Apply,
    Pop,
    Drop,
    SaveAll,
    SaveTicked,
}

/// The dialog's own state: what is chosen, typed and ticked, and the operation it is waiting for.
#[derive(Clone, Debug)]
pub struct StashDialogState {
    tab: Tab,
    /// The chosen stash (`stash@{n}`).
    selected: Option<String>,
    /// The file list's filter and chosen file, and the patch's context lines.
    files: DiffState,
    message: String,
    keep_index: bool,
    untracked: bool,
    ticked: BTreeSet<String>,
    list_width: f32,
    /// The width while the splitter is held.
    resize: Option<f32>,
    error: Option<String>,
    run: Run,
    pending: Option<Pending>,
    /// The question before a drop is open.
    asking: bool,
    /// The first frame read what was remembered and asked for the list.
    started: bool,
    /// The stash (name and commit) the files were asked for, and the file and context the patch was asked for.
    files_key: Option<String>,
    patch_key: Option<String>,
}

impl StashDialogState {
    /// The dialog as it opens: on the stashes, nothing chosen yet, the remembered boxes are read on the first frame.
    pub fn new() -> Self {
        Self {
            tab: Tab::Stashes,
            selected: None,
            files: DiffState::default(),
            message: String::new(),
            keep_index: false,
            untracked: true,
            ticked: BTreeSet::new(),
            list_width: LIST_WIDTH_DEFAULT,
            resize: None,
            error: None,
            run: Run::default(),
            pending: None,
            asking: false,
            started: false,
            files_key: None,
            patch_key: None,
        }
    }
}

impl Default for StashDialogState {
    fn default() -> Self {
        Self::new()
    }
}

/// What the views say, read once per frame.
struct Facts {
    stashes: Vec<Stash>,
    /// The changed files of the chosen stash and the sentence of their empty list.
    entries: Vec<Entry>,
    empty: String,
    /// The chosen file's patch, once it arrived.
    patch: Option<String>,
    /// The working tree's changed files, each name once.
    changes: Vec<String>,
}

fn on_repo(session: SessionId, id: &str, params: Value) -> Intent {
    Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    }
}

/// Remembers a value (`uiPrefs.set`).
fn remember(key: &str, value: Value) -> Intent {
    Intent::Run {
        id: "uiPrefs.set".to_owned(),
        params: json!({ "key": key, "value": value }),
        repo: None,
    }
}

/// Reads the stash list again (the original reloads after every action).
fn reload(session: SessionId) -> Intent {
    on_repo(session, "stash.load", Value::Null)
}

/// The working tree's changed files, each name once, in the order git lists them.
fn changed_names(view: &ReadView<'_>, session: SessionId) -> Vec<String> {
    let Some(snapshot) = view.session::<StatusState>(session).and_then(|s| s.snapshot()) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    snapshot
        .files
        .iter()
        .filter(|f| seen.insert(f.name.clone()))
        .map(|f| f.name.clone())
        .collect()
}

/// The chosen stash's files and the sentence for an empty list.
fn files_of(view: &ReadView<'_>, session: SessionId, stash: Option<&str>) -> (Vec<Entry>, String) {
    let answer = stash.and_then(|name| {
        let (from, to) = stash_range(name);
        view.session::<FilesState>(session)
            .and_then(|s| s.answer("filesBetween"))
            .filter(
                |a| matches!(&a.request, Request::FilesBetween { from: f, to: t } if *f == from && *t == to),
            )
    });
    match answer.map(|a| &a.result) {
        Some(Ok(Output::Files(files))) => (
            files
                .iter()
                .map(|item| Entry {
                    name: item.name.clone(),
                    status: status_of(item),
                })
                .collect(),
            files_empty_text(None),
        ),
        Some(Err(error)) => (Vec::new(), files_empty_text(Some(error))),
        _ => (Vec::new(), files_empty_text(None)),
    }
}

/// The chosen file's patch, when the answer is the one for this stash and file.
fn patch_of(
    view: &ReadView<'_>,
    session: SessionId,
    stash: Option<&str>,
    path: Option<&str>,
) -> Option<String> {
    let (name, path) = (stash?, path?);
    let (from, to) = stash_range(name);
    let answer = view
        .session::<FilesState>(session)
        .and_then(|s| s.answer("diffBetween"))?;
    let current = matches!(
        &answer.request,
        Request::DiffBetween { from: f, to: t, path: p, .. } if *f == from && *t == to && p == path
    );
    match (&answer.result, current) {
        (Ok(Output::Patch(text)), true) => Some(text.text.clone()),
        _ => None,
    }
}

/// Draws the open dialog and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<StashDialogState>,
    confirm: &mut ConfirmState,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The first frame: what was remembered, and the list asked for.
    if !st.started {
        st.started = true;
        let prefs = view.slice::<UiPrefsState>();
        let remembered = Remembered::from_prefs(|key| prefs.and_then(|p| p.get(key)));
        st.keep_index = remembered.keep_index;
        st.untracked = remembered.untracked;
        st.list_width = remembered.list_width;
        out.push(reload(session));
        // The changes to stash are read fresh, as `getStatus()` does when the dialog opens (forced: a snapshot under 30 s old is not
        // good enough for a list the person is about to act on).
        out.push(on_repo(session, "status.refresh", json!({ "force": true })));
    }
    // 2. The operation it sent ended: the list is read again; a save that worked clears the message and shows the stashes; a refusal
    //    stays in the red box.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => {
            if st.pending == Some(Pending::Save) {
                st.message.clear();
                st.tab = Tab::Stashes;
            }
            st.pending = None;
            out.push(reload(session));
        }
        Some(Ended::Failed(words)) => {
            st.error = Some(words);
            st.pending = None;
            out.push(reload(session));
        }
        None => {}
    }
    // 3. The answer to "Drop stash@{n}?": yes runs the drop (the question's OK sent it), no sends nothing.
    if st.asking {
        match confirm.take_answer(DROP_TOKEN) {
            Some(Answer::Yes) => st.asking = false,
            Some(Answer::No) => {
                st.asking = false;
                st.run = Run::default();
                st.pending = None;
            }
            None => {}
        }
    }
    // 4. The list, and the chosen stash that stays chosen across a reload.
    let stashes: Vec<Stash> = view
        .session::<StashState>(session)
        .map(|s| s.list().to_vec())
        .unwrap_or_default();
    let names: Vec<String> = stashes.iter().map(|s| s.reflog_selector.clone()).collect();
    let kept = kept_selection(&names, st.selected.as_deref());
    if kept != st.selected {
        st.selected = kept;
        st.files.selected = None;
    }
    // 5. The files of the chosen stash are asked for once per stash (a stash with the same name but another commit is another stash:
    //    after a drop `stash@{0}` is the next one), and the patch once per file and context setting.
    let commit = stashes
        .iter()
        .find(|s| Some(&s.reflog_selector) == st.selected.as_ref())
        .map(|s| s.object_id.to_string());
    let key = st.selected.as_ref().zip(commit).map(|(n, c)| format!("{n}|{c}"));
    if st.files_key != key {
        st.files_key = key;
        st.patch_key = None;
        st.files.selected = None;
        if let Some(name) = &st.selected {
            out.push(on_repo(
                session,
                "files.read",
                json!({ "request": files_request(name) }),
            ));
        }
    }
    if let (Some(name), Some(path)) = (&st.selected, &st.files.selected) {
        let wanted = format!(
            "{}|{path}|{}",
            st.files_key.as_deref().unwrap_or(""),
            st.files.context
        );
        if st.patch_key.as_deref() != Some(&wanted) {
            st.patch_key = Some(wanted);
            out.push(on_repo(
                session,
                "files.read",
                json!({ "request": diff_request(name, path, st.files.context) }),
            ));
        }
    }
    let (entries, empty) = files_of(view, session, st.selected.as_deref());
    let facts = Facts {
        patch: patch_of(
            view,
            session,
            st.selected.as_deref(),
            st.files.selected.as_deref(),
        ),
        stashes,
        entries,
        empty,
        changes: changed_names(view, session),
    };
    // 6. The sheet: only a Close button, which Enter and Escape press too (the original's `onSubmit` closes).
    let buttons = [FooterButton {
        label: "Close",
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    }];
    let spec = SheetSpec {
        test_id: "stash-dialog",
        title: "Stash",
        icon: "stash",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let mut actions = Vec::new();
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st, &facts, out, &mut actions));
    if outcome.pressed.as_deref() == Some("dialog-ok") || outcome.escape || outcome.enter || outcome.close {
        return;
    }
    for action in actions {
        start(&mut st, view, session, action, confirm, out);
    }
    *slot = Some(st);
}

/// A button was pressed: the operation it stands for starts (or the question before it opens).
fn start(
    st: &mut StashDialogState,
    view: &ReadView<'_>,
    session: SessionId,
    action: Action,
    confirm: &mut ConfirmState,
    out: &mut Vec<Intent>,
) {
    // A second press while one operation runs, or while the question is open, is ignored (single flight).
    if st.run.is_busy() || st.asking {
        return;
    }
    st.error = None;
    let chosen = st.selected.clone();
    let (pending, command) = match action {
        Action::SaveAll => (
            Pending::Save,
            on_repo(
                session,
                "stash.save",
                stash_params(&st.message, st.keep_index, st.untracked, None),
            ),
        ),
        Action::SaveTicked => {
            if let Some(sentence) = selection_refusal(&st.ticked) {
                st.error = Some(sentence);
                return;
            }
            let files: Vec<String> = st.ticked.iter().cloned().collect();
            (
                Pending::Save,
                on_repo(
                    session,
                    "stash.save",
                    stash_params(&st.message, st.keep_index, st.untracked, Some(&files)),
                ),
            )
        }
        Action::Apply | Action::Pop | Action::Drop => {
            let Some(name) = chosen else {
                return;
            };
            match action {
                Action::Apply => (
                    Pending::Apply,
                    on_repo(session, "stash.apply", name_params(&name, false)),
                ),
                Action::Pop => (
                    Pending::Pop,
                    on_repo(session, "stash.pop", name_params(&name, false)),
                ),
                _ => (
                    Pending::Drop,
                    on_repo(session, "stash.drop", name_params(&name, true)),
                ),
            }
        }
    };
    st.run.start(view, session);
    st.pending = Some(pending);
    // A drop asks first, unless the person turned the question off; the question's yes sends it.
    if pending == Pending::Drop && is_asked(view, Asking::DropStash) {
        let (question, message) = drop_question(st.selected.as_deref().unwrap_or(""));
        confirm.ask(Confirmation {
            question,
            message,
            ok_label: "Drop Stash".to_owned(),
            cancel_label: "Cancel".to_owned(),
            danger: true,
            asking: Asking::Always,
            on_ok: vec![command],
            token: Some(DROP_TOKEN),
        });
        st.asking = true;
        return;
    }
    out.push(command);
}

/// The sheet's body: the tabs, the page of the chosen one, and git's words under them.
fn draw(
    ui: &mut Ui,
    st: &mut StashDialogState,
    facts: &Facts,
    out: &mut Vec<Intent>,
    actions: &mut Vec<Action>,
) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let origin = ui.cursor().min;
    let body_height = HEIGHT - sheet_height(0.0);
    // 1. The tabs; the red box under the page keeps its own room, so the page is what is left.
    let tabs = [
        TabSpec {
            label: "Stashes",
            test_id: "stash-tab-stashes",
        },
        TabSpec {
            label: "Stash changes",
            test_id: "stash-tab-new",
        },
    ];
    let selected = usize::from(st.tab == Tab::New);
    let strip = Rect::from_min_size(origin, Vec2::new(BODY_WIDTH, TABS_HEIGHT));
    if let Some(index) = underline_tabs(ui, strip, &tabs, selected) {
        st.tab = if index == 0 { Tab::Stashes } else { Tab::New };
    }
    let error_room = error_height(ui, BODY_WIDTH, st.error.as_deref());
    let page = Rect::from_min_size(
        Pos2::new(origin.x, origin.y + TABS_HEIGHT),
        Vec2::new(BODY_WIDTH, body_height - TABS_HEIGHT - error_room),
    );
    // 2. The page.
    match st.tab {
        Tab::Stashes => draw_stashes(ui, &d, st, facts, page, out, actions),
        Tab::New => draw_new(ui, &d, st, facts, page, out, actions),
    }
    // 3. Git's words (or the sheet's own sentence) under the page.
    error_box(
        ui,
        Pos2::new(origin.x, page.max.y),
        BODY_WIDTH,
        st.error.as_deref(),
    );
    ui.allocate_space(Vec2::new(BODY_WIDTH, body_height));
}

/// Text at `x`, vertically centred on `cy`, in the dialog's way of placing it; returns the width.
fn text_at(ui: &Ui, x: f32, cy: f32, text: &str, size: f32, weight: u16, color: egui::Color32) -> f32 {
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_owned(), FontId::new(size, weight_family(weight)), color);
    let width = galley.size().x;
    ui.painter().text(
        Pos2::new(x, cy + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        text,
        FontId::new(size, weight_family(weight)),
        color,
    );
    width
}

/// A text button (32 px high) at `rect`; `enabled` false keeps its look and takes no press.
fn button(ui: &mut Ui, rect: Rect, spec: &NativeButton<'_>) -> bool {
    native_button_at(ui, rect, spec).clicked()
}

/// The "Stashes" tab: the list column on the left, the splitter, the viewer on the right.
fn draw_stashes(
    ui: &mut Ui,
    d: &Design,
    st: &mut StashDialogState,
    facts: &Facts,
    page: Rect,
    out: &mut Vec<Intent>,
    actions: &mut Vec<Action>,
) {
    let width = st.resize.unwrap_or(st.list_width);
    let width = clamp_list_width(width, page.width());
    let left = Rect::from_min_size(page.min, Vec2::new(width, page.height()));
    let line = Rect::from_min_size(left.right_top(), Vec2::new(1.0, page.height()));
    let viewer = Rect::from_min_max(line.right_top(), page.max);
    ui.painter().rect_filled(line, 0.0, d.separator);
    // 1. The splitter, over its line.
    draw_splitter(ui, d, st, line, page, out);
    // 2. The list column: the stashes (at most 140 px), the files, then the three buttons; `.stash-left` has 4 px padding and 8 px gaps.
    let inner = left.shrink(LEFT_PAD);
    let busy = st.run.is_busy() || st.asking;
    let can = st.selected.is_some() && !busy;
    let labels = [
        (
            "stash-apply",
            "Apply selected stash",
            Action::Apply,
            Tone::Default,
        ),
        ("stash-pop", "Pop", Action::Pop, Tone::Default),
        ("stash-drop", "Drop selected stash", Action::Drop, Tone::Danger),
    ];
    let specs: Vec<NativeButton<'_>> = labels
        .iter()
        .map(|(test_id, label, _, tone)| NativeButton {
            label: Some(label),
            tone: *tone,
            height: BUTTON_HEIGHT,
            enabled: can,
            test_id: Some(test_id),
            ..NativeButton::default()
        })
        .collect();
    let widths: Vec<f32> = specs.iter().map(|spec| button_auto_width(ui, spec)).collect();
    let places = flow(&widths, inner.width());
    let lines = places.last().map_or(0, |(line, _)| line + 1);
    let row_height = if lines == 0 {
        0.0
    } else {
        lines as f32 * BUTTON_HEIGHT + (lines - 1) as f32 * BUTTON_GAP_Y + 2.0 * ROW_MARGIN
    };
    let list_height =
        (facts.stashes.len() as f32 * ITEM_HEIGHT + 2.0).clamp(ITEM_HEIGHT + 8.0, LIST_MAX_HEIGHT);
    let list = Rect::from_min_size(inner.min, Vec2::new(inner.width(), list_height));
    draw_stash_list(ui, d, st, list, &facts.stashes);
    let files_top = list.max.y + LEFT_GAP;
    let buttons_top = inner.max.y - row_height;
    let files = Rect::from_min_max(
        Pos2::new(inner.min.x, files_top),
        Pos2::new(inner.max.x, (buttons_top - LEFT_GAP).max(files_top)),
    );
    ui.painter().rect_filled(files, 0.0, d.content);
    ui.painter()
        .rect_stroke(files, 0.0, Stroke::new(1.0_f32, d.separator), StrokeKind::Inside);
    file_list(
        ui,
        d,
        files.shrink(1.0),
        &facts.entries,
        &facts.empty,
        &mut st.files,
        &FILE_LIST,
    );
    for (index, spec) in specs.iter().enumerate() {
        let (line_no, x) = places[index];
        let top = buttons_top + ROW_MARGIN + line_no as f32 * (BUTTON_HEIGHT + BUTTON_GAP_Y);
        let rect = Rect::from_min_size(
            Pos2::new(inner.min.x + x, top),
            Vec2::new(widths[index], BUTTON_HEIGHT),
        );
        if button(ui, rect, spec) {
            actions.push(labels[index].2);
            ui.ctx().request_repaint();
        }
    }
    // 3. The viewer: its toolbar, then the chosen file's patch or the hint.
    let node = ui.interact(viewer, ui.id().with("stash-viewer"), Sense::hover());
    tag(ui.ctx(), &node, Some("stash-viewer"));
    viewer_toolbar(ui, d, viewer, TOOLBAR_PAD, 0.0, &mut st.files);
    let body = Rect::from_min_max(Pos2::new(viewer.min.x, viewer.min.y + TOOLBAR_HEIGHT), viewer.max);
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
    match (&st.files.selected, &facts.patch) {
        (None, _) => hint(ui, "Select a stash file to preview."),
        (Some(_), None) => hint(ui, "Loading…"),
        (Some(path), Some(patch)) => {
            patch_view(ui, d, body, patch);
            // The patch is a node that names the file and counts its lines, so a test and a screen reader can tell which one is shown.
            let node = ui.interact(body, ui.id().with("stash-patch"), Sense::hover());
            tag(ui.ctx(), &node, Some("stash-patch"));
            name(ui.ctx(), &node, &patch_summary(path, patch));
        }
    }
}

/// The splitter between the list column and the viewer (`.ui-splitter`): a 1 px line with a 4 px grab area on each side, accent while
/// hovered, dragged or holding the keyboard; the width is remembered when the pointer lets go, or at once for an arrow key.
fn draw_splitter(
    ui: &mut Ui,
    d: &Design,
    st: &mut StashDialogState,
    line: Rect,
    page: Rect,
    out: &mut Vec<Intent>,
) {
    let grab = line.expand2(Vec2::new(4.0, 0.0));
    let response = ui.interact(grab, ui.id().with("stash-split"), Sense::click_and_drag());
    tag(ui.ctx(), &response, Some("stash-split"));
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if let (true, Some(at)) = (response.dragged(), response.interact_pointer_pos()) {
        st.resize = Some(list_width_from_pointer(at.x - page.min.x, page.width()));
    }
    if response.drag_stopped() {
        if let Some(width) = st.resize.take() {
            st.list_width = width;
            out.push(remember("stash.listWidth", json!(width)));
        }
    }
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        for (key, toward_end) in [(egui::Key::ArrowLeft, false), (egui::Key::ArrowRight, true)] {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                let width = list_width_after_key(toward_end, st.list_width, page.width());
                st.list_width = width;
                out.push(remember("stash.listWidth", json!(width)));
            }
        }
    }
    if response.hovered() || response.dragged() || response.has_focus() {
        ui.painter().rect_filled(line, 0.0, d.accent);
    }
}

/// The stashes (`ListBox`, `.stash-list`): a bordered, rounded list of 30 px rows "stash@{n}: message"; a click chooses one.
fn draw_stash_list(ui: &mut Ui, d: &Design, st: &mut StashDialogState, rect: Rect, stashes: &[Stash]) {
    let radius = CornerRadius::same(8);
    ui.painter().rect_filled(rect, radius, d.content);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
    let node = ui.interact(rect, ui.id().with("stash-list"), Sense::hover());
    tag(ui.ctx(), &node, Some("stash-list"));
    name(ui.ctx(), &node, "Stashes");
    if stashes.is_empty() {
        text_at(
            ui,
            rect.min.x + 10.0,
            rect.min.y + 4.0 + ITEM_HEIGHT / 2.0,
            "No stashes.",
            12.0,
            400,
            d.label_2,
        );
        return;
    }
    let inner = rect.shrink(1.0);
    let mut scope = ui.new_child(UiBuilder::new().id_salt("stash-list-rows").max_rect(inner));
    scope.set_clip_rect(inner.intersect(ui.clip_rect()));
    scope.spacing_mut().item_spacing = Vec2::ZERO;
    egui::ScrollArea::vertical()
        .id_salt("stash-list-scroll")
        .auto_shrink([false, false])
        .show(&mut scope, |ui| {
            for stash in stashes {
                let (row, response) =
                    ui.allocate_exact_size(Vec2::new(inner.width(), ITEM_HEIGHT), Sense::click());
                let chosen = st.selected.as_deref() == Some(stash.reflog_selector.as_str());
                if chosen {
                    ui.painter()
                        .rect_filled(row, CornerRadius::same(6), d.selection_tint);
                } else if response.hovered() {
                    ui.painter()
                        .rect_filled(row, CornerRadius::same(6), d.control_hover);
                }
                let text = format!("{}: {}", stash.reflog_selector, stash.message);
                let clip = ui.painter().with_clip_rect(row.shrink2(Vec2::new(10.0, 0.0)));
                clip.text(
                    Pos2::new(row.min.x + 10.0, row.center().y + TEXT_NUDGE_Y),
                    Align2::LEFT_CENTER,
                    &text,
                    FontId::new(12.5, weight_family(400)),
                    d.label,
                );
                tag(
                    ui.ctx(),
                    &response,
                    Some(&format!("stash-item:{}", stash.reflog_selector)),
                );
                name(ui.ctx(), &response, &text);
                if response.clicked() && !chosen {
                    st.selected = Some(stash.reflog_selector.clone());
                    st.files.selected = None;
                }
            }
        });
}

/// The "Stash changes" tab: the message, the two boxes, the changed files with a box each, and the two buttons.
fn draw_new(
    ui: &mut Ui,
    d: &Design,
    st: &mut StashDialogState,
    facts: &Facts,
    page: Rect,
    out: &mut Vec<Intent>,
    actions: &mut Vec<Action>,
) {
    let x = page.min.x + NEW_PAD_X;
    let width = page.width() - 2.0 * NEW_PAD_X;
    let mut y = page.min.y + NEW_PAD_Y;
    let busy = st.run.is_busy() || st.asking;
    // 1. "Message": the caption over a 24 px box.
    caption(ui, Pos2::new(x, y), width, "Message");
    let field = Rect::from_min_size(
        Pos2::new(x, y + CAPTION_LINE + CAPTION_GAP),
        Vec2::new(width, FIELD_HEIGHT),
    );
    text_box(ui, field, &mut st.message, true, Some("stash-new-message"));
    y = field.max.y + NEW_GAP;
    // 2. The two boxes side by side (`.inline-row`, 4 px above and below).
    y += ROW_MARGIN;
    let mut at = x;
    for (label, test_id, key, on) in [
        ("Keep index", "stash-keep-index", "stash.keepIndex", st.keep_index),
        (
            "Include untracked files",
            "stash-untracked",
            "stash.includeUntracked",
            st.untracked,
        ),
    ] {
        let response = choice(
            ui,
            Pos2::new(at, y + (CHOICE_ROW - CHOICE_SIZE) / 2.0),
            label,
            on,
            false,
            test_id,
        );
        if response.clicked() {
            let now = !on;
            if key == "stash.keepIndex" {
                st.keep_index = now;
            } else {
                st.untracked = now;
            }
            out.push(remember(key, json!(now)));
        }
        at += response.rect.width() + BUTTON_GAP_X;
    }
    y += CHOICE_ROW + ROW_MARGIN + NEW_GAP;
    // 3. The sentence over the list (`<p>`, 4 px above and below).
    y += ROW_MARGIN;
    text_at(
        ui,
        x,
        y + CHOICE_ROW / 2.0,
        "Changes to stash (leave unchecked to stash everything):",
        13.0,
        400,
        d.label,
    );
    y += CHOICE_ROW + ROW_MARGIN + NEW_GAP;
    // 4. The changed files: a bordered list with a box before each name.
    let rows = facts.changes.len() as f32;
    let content = rows * CHOICE_ROW + rows * 2.0 + (rows - 1.0).max(0.0) * CHANGED_GAP;
    let height = (content + 2.0 * CHANGED_PAD + 2.0).min(CHANGED_MAX_HEIGHT);
    let list = Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, height));
    draw_changed(ui, d, st, list, &facts.changes);
    y = list.max.y + NEW_GAP;
    // 5. The two buttons (`.inline-row`).
    y += ROW_MARGIN;
    let buttons = [
        ("stash-all", "Stash all changes", Tone::Primary, Action::SaveAll),
        (
            "stash-selected",
            "Stash selected changes",
            Tone::Default,
            Action::SaveTicked,
        ),
    ];
    let mut at = x;
    for (test_id, label, tone, action) in buttons {
        let spec = NativeButton {
            label: Some(label),
            tone,
            height: BUTTON_HEIGHT,
            enabled: !busy,
            test_id: Some(test_id),
            ..NativeButton::default()
        };
        let width = button_auto_width(ui, &spec);
        if button(
            ui,
            Rect::from_min_size(Pos2::new(at, y), Vec2::new(width, BUTTON_HEIGHT)),
            &spec,
        ) {
            actions.push(action);
            ui.ctx().request_repaint();
        }
        at += width + BUTTON_GAP_X;
    }
}

/// The working tree's changed files (`.stash-changed`): a box and a name per row, ticked ones are the ones "Stash selected changes" takes.
fn draw_changed(ui: &mut Ui, d: &Design, st: &mut StashDialogState, rect: Rect, names: &[String]) {
    let radius = CornerRadius::same(8);
    ui.painter().rect_filled(rect, radius, d.content);
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
    let node = ui.interact(rect, ui.id().with("stash-changed"), Sense::hover());
    tag(ui.ctx(), &node, Some("stash-changed"));
    let inner = rect.shrink(1.0 + CHANGED_PAD);
    let mut scope = ui.new_child(UiBuilder::new().id_salt("stash-changed-rows").max_rect(inner));
    scope.set_clip_rect(inner.intersect(ui.clip_rect()));
    scope.spacing_mut().item_spacing = Vec2::ZERO;
    egui::ScrollArea::vertical()
        .id_salt("stash-changed-scroll")
        .auto_shrink([false, false])
        .show(&mut scope, |ui| {
            for (index, file) in names.iter().enumerate() {
                let top = ui.cursor().min;
                let ticked = st.ticked.contains(file);
                // `.multi-branch-row { padding: 1px 0 }` in a column with a 2 px gap.
                let response = choice(
                    ui,
                    Pos2::new(top.x, top.y + 1.0 + (CHOICE_ROW - CHOICE_SIZE) / 2.0),
                    file,
                    ticked,
                    false,
                    &format!("stash-changed-choice:{file}"),
                );
                if response.clicked() {
                    if ticked {
                        st.ticked.remove(file);
                    } else {
                        st.ticked.insert(file.clone());
                    }
                }
                let gap = if index + 1 < names.len() { CHANGED_GAP } else { 0.0 };
                ui.allocate_space(Vec2::new(inner.width(), CHOICE_ROW + 2.0 + gap));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(of: &[&str]) -> Vec<String> {
        of.iter().map(|s| (*s).to_owned()).collect()
    }

    /// `stashAll`: `{ keepIndex, untracked: includeUntracked, message?: trimmed, selectedFiles? }`.
    #[test]
    fn the_save_options_carry_the_boxes_the_trimmed_message_and_the_ticked_files() {
        assert_eq!(
            stash_params("  my stash message \n", true, false, None),
            json!({ "keepIndex": true, "untracked": false, "message": "my stash message" })
        );
        assert_eq!(
            stash_params("   ", false, true, None),
            json!({ "keepIndex": false, "untracked": true }),
            "a blank message is left out"
        );
        let files = names(&["a.txt", "dir/b.txt"]);
        assert_eq!(
            stash_params("", false, true, Some(&files)),
            json!({ "keepIndex": false, "untracked": true, "selectedFiles": ["a.txt", "dir/b.txt"] })
        );
    }

    #[test]
    fn stashing_the_ticked_files_needs_a_tick() {
        assert_eq!(
            selection_refusal(&BTreeSet::new()).as_deref(),
            Some("Select the files to stash first.")
        );
        assert_eq!(selection_refusal(&names(&["a"]).into_iter().collect()), None);
    }

    /// The selection stays on a stash that still exists, otherwise the first one is chosen.
    #[test]
    fn the_chosen_stash_survives_a_reload_or_falls_back_to_the_first() {
        let list = names(&["stash@{0}", "stash@{1}"]);
        assert_eq!(
            kept_selection(&list, Some("stash@{1}")).as_deref(),
            Some("stash@{1}")
        );
        assert_eq!(
            kept_selection(&list, Some("stash@{7}")).as_deref(),
            Some("stash@{0}")
        );
        assert_eq!(kept_selection(&list, None).as_deref(), Some("stash@{0}"));
        assert_eq!(kept_selection(&[], Some("stash@{0}")), None);
    }

    /// `getFilesBetween(`${selected}^`, selected)`.
    #[test]
    fn a_stashs_content_is_its_difference_from_its_first_parent() {
        assert_eq!(
            stash_range("stash@{2}"),
            ("stash@{2}^".to_owned(), "stash@{2}".to_owned())
        );
        assert_eq!(
            files_request("stash@{2}"),
            json!({ "kind": "filesBetween", "from": "stash@{2}^", "to": "stash@{2}" })
        );
        assert_eq!(
            diff_request("stash@{2}", "src/app.ts", 3),
            json!({ "kind": "diffBetween", "from": "stash@{2}^", "to": "stash@{2}", "path": "src/app.ts", "contextLines": 3 })
        );
    }

    #[test]
    fn the_files_list_says_why_it_is_empty() {
        assert_eq!(files_empty_text(None), "No stashes.");
        assert_eq!(
            files_empty_text(Some("bad revision")),
            "Couldn't list the stash's files: bad revision"
        );
    }

    /// `confirm({ question: `Drop ${selected}?`, message: "The stashed changes will be lost. This cannot be undone." })`.
    #[test]
    fn dropping_asks_in_the_originals_words_and_says_it_was_asked() {
        assert_eq!(
            drop_question("stash@{0}"),
            (
                "Drop stash@{0}?".to_owned(),
                "The stashed changes will be lost. This cannot be undone.".to_owned()
            )
        );
        assert_eq!(name_params("stash@{0}", false), json!({ "name": "stash@{0}" }));
        assert_eq!(
            name_params("stash@{0}", true),
            json!({ "name": "stash@{0}", "confirmed": true })
        );
    }

    #[test]
    fn the_list_column_keeps_its_minimum_and_leaves_the_viewer_its_own() {
        assert_eq!(clamp_list_width(260.0, 918.0), 260.0);
        assert_eq!(clamp_list_width(100.0, 918.0), 180.0, "the list keeps 180 px");
        assert_eq!(
            clamp_list_width(800.0, 918.0),
            918.0 - 260.0 - 5.0,
            "the viewer keeps 260 px and the splitter 5"
        );
        assert_eq!(
            clamp_list_width(260.0, 300.0),
            180.0,
            "a window too small for both: the list's minimum wins"
        );
        assert_eq!(
            list_width_from_pointer(302.6, 918.0),
            300.0,
            "the pointer is the middle of the 5 px splitter, rounded"
        );
    }

    #[test]
    fn an_arrow_key_moves_the_splitter_16_px_and_stays_inside_the_limits() {
        assert_eq!(list_width_after_key(true, 260.0, 918.0), 276.0);
        assert_eq!(list_width_after_key(false, 260.0, 918.0), 244.0);
        assert_eq!(list_width_after_key(false, 180.0, 918.0), 180.0);
        assert_eq!(list_width_after_key(true, 653.0, 918.0), 653.0);
    }

    /// `.inline-row`: the buttons sit side by side and wrap onto the next line when the next one does not fit.
    #[test]
    fn buttons_wrap_when_the_next_one_does_not_fit() {
        assert_eq!(
            flow(&[100.0, 50.0, 100.0], 260.0),
            vec![(0, 0.0), (0, 110.0), (1, 0.0)]
        );
        assert_eq!(flow(&[100.0, 50.0], 400.0), vec![(0, 0.0), (0, 110.0)]);
        assert_eq!(
            flow(&[300.0, 50.0], 260.0),
            vec![(0, 0.0), (1, 0.0)],
            "a button wider than the row still takes the first place"
        );
        assert!(flow(&[], 260.0).is_empty());
    }

    #[test]
    fn what_was_remembered_wins_and_anything_odd_is_the_default() {
        let none = |_: &str| None;
        assert_eq!(
            Remembered::from_prefs(none),
            Remembered {
                keep_index: false,
                untracked: true,
                list_width: 260.0
            }
        );
        let values = [
            ("stash.keepIndex", json!(true)),
            ("stash.includeUntracked", json!(false)),
            ("stash.listWidth", json!(301.4)),
        ];
        let get = |key: &str| values.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
        assert_eq!(
            Remembered::from_prefs(get),
            Remembered {
                keep_index: true,
                untracked: false,
                list_width: 301.0
            }
        );
        let odd = [
            ("stash.keepIndex", json!("yes")),
            ("stash.includeUntracked", json!(0)),
            ("stash.listWidth", json!(-5)),
        ];
        let get = |key: &str| odd.iter().find(|(k, _)| *k == key).map(|(_, v)| v);
        assert_eq!(
            Remembered::from_prefs(get),
            Remembered {
                keep_index: false,
                untracked: true,
                list_width: 260.0
            }
        );
    }
}
