//! The Resolve merge conflicts dialog (spec: `dialogs/rebase-dialogs.tsx` `ResolveConflictsDialog`, `describeConflict`,
//! `getConflictsEmptyMessage`, `finish`; `styles.css` `.conflicts-tab`, `.conflict-list`, `.inline-row`; `mac.css` `.conflict-list`,
//! `.inline-row`, `skins/mac.css` `.ui-tabs-underline`, `.ui-list-item`): a 720 x 560 panel with two tabs. "Conflicted files" lists the
//! files git could not merge, says what kind of conflict the chosen one is, and resolves it with the local side, the remote side, "Mark
//! as solved" (what is in the file now) or by deleting it; "Manual merge" is a text box with the file as git left it, markers and all,
//! that "Save and mark resolved" writes back and stages.
//!
//! The rules (what each kind of conflict is called, which buttons are on, what is sent) are pure and tested from the spec; the drawing
//! comes after them.

use egui::{Align2, Context, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use gx_feature_history_ops::HistoryState;
use gx_feature_repo_tools::RepoToolsState;
use gx_git_model::Conflict;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{text_area_mono, underline_tabs, TabSpec};
use gx_ui_kit::widgets::native::{
    button_auto_width, native_button_at, NativeButton, Tone, DIALOG_LABEL_DY, TEXT_NUDGE_Y,
};
use gx_ui_kit::widgets::panel::{show_panel, PanelSpec};
use gx_ui_kit::widgets::sheet::FooterButton;
use serde_json::{json, Value};

use crate::operation_dialog::{error_box, error_height, Ended, Run};
use crate::Intent;

/// How a conflict is settled (`resolveSelected`'s argument).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution {
    /// "Choose local (ours)".
    Ours,
    /// "Choose remote (theirs)".
    Theirs,
    /// "Mark as solved": the file is taken as it is.
    Manual,
    /// "Delete file".
    Delete,
}

impl Resolution {
    /// The word core's `history.resolve` reads.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ours => "ours",
            Self::Theirs => "theirs",
            Self::Manual => "manual",
            Self::Delete => "delete",
        }
    }
}

/// The params of `history.resolve` for `path`.
pub fn resolve_params(path: &str, resolution: Resolution) -> Value {
    json!({ "path": path, "resolution": resolution.name() })
}

/// What the line under the list says about the chosen conflict (`describeConflict`).
pub fn describe_conflict(conflict: Option<&Conflict>) -> &'static str {
    // 1. Nothing chosen.
    let Some(conflict) = conflict else {
        return "Select a file.";
    };
    // 2. Stage 2 (ours) missing: our side deleted it; stage 3 (theirs) missing: their side did. The order is the original's.
    if conflict.local.is_none() {
        return "Deleted locally, modified remotely.";
    }
    if conflict.remote.is_none() {
        return "Modified locally, deleted remotely.";
    }
    // 3. Both sides have it but there is no common ancestor (stage 1): both added the file.
    if conflict.base.is_none() {
        return "Added on both sides.";
    }
    "Modified on both sides."
}

/// The file chosen after a list arrives: the same one when it is still listed, otherwise the first (`reload`).
pub fn selection_after(list: &[Conflict], current: Option<&str>) -> Option<String> {
    // 1. The chosen file stays chosen while the new list still has it.
    if let Some(current) = current {
        if list.iter().any(|c| c.filename.as_str() == current) {
            return Some(current.to_owned());
        }
    }
    // 2. Otherwise the first file of the list, or none for an empty list.
    list.first().map(|c| c.filename.as_str().to_owned())
}

/// What an empty list says (`getConflictsEmptyMessage`): nothing until a listing has really come back.
pub fn empty_message(listed: bool) -> Option<&'static str> {
    // Before the first listing the list is blank (the original shows a skeleton), so "resolved" is never claimed while loading.
    listed.then_some("All conflicts are resolved.")
}

/// Which buttons are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enabled {
    /// The ones that act on the chosen file: the four resolutions and "Edit manually".
    pub on_file: bool,
    /// "Start mergetool" and "Rescan merge conflicts".
    pub general: bool,
}

/// The buttons' state: the file ones need a chosen file, all of them wait for a running action (`anyOf(current === undefined, isBusy)`).
pub fn enabled(has_file: bool, busy: bool) -> Enabled {
    Enabled {
        on_file: has_file && !busy,
        general: !busy,
    }
}

/// What a press asks of core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// `history.loadConflicts`.
    Reload,
    /// `history.resolve` for one file.
    Resolve { path: String, resolution: Resolution },
    /// `external.mergetool`: for the chosen file, or for all of them when none is chosen.
    Mergetool { path: Option<String> },
    /// `repoTools.write` of the edited text (then the file is marked resolved).
    Write { path: String, content: String },
}

/// What the buttons that reach core send. One action at a time (`runExclusive`): while another runs, a press starts nothing.
pub fn request_of(
    button: Button,
    selected: Option<&str>,
    content: &str,
    file_loaded: bool,
    idle: bool,
) -> Option<Request> {
    // 1. Something is under way: nothing else starts.
    if !idle {
        return None;
    }
    let selected = selected.map(str::to_owned);
    match button {
        // 2. "Rescan merge conflicts" reads the list again.
        Button::Rescan => Some(Request::Reload),
        // 3. "Start mergetool" hands the chosen file over (every file when none is chosen: `startMergetool(selected)`).
        Button::Mergetool => Some(Request::Mergetool { path: selected }),
        // 4. A resolution is for the chosen file.
        Button::Resolve(resolution) => selected.map(|path| Request::Resolve { path, resolution }),
        // 5. Saving needs the file's text (saving "" would wipe the file) and a file.
        Button::Save => {
            if !can_save(file_loaded) {
                return None;
            }
            selected.map(|path| Request::Write {
                path,
                content: content.to_owned(),
            })
        }
    }
}

/// The buttons that reach core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Resolve(Resolution),
    Mergetool,
    Rescan,
    Save,
}

/// Whether the "Manual merge" tab is listed (`hidden: current === undefined`).
pub fn manual_tab_shown(has_file: bool) -> bool {
    has_file
}

/// Whether "Save and mark resolved" may be pressed: not before the file's text has loaded (saving "" would wipe the file).
pub fn can_save(file_loaded: bool) -> bool {
    file_loaded
}

// ---------------------------------------------------------------------------------------------------------------------------------
// state
// ---------------------------------------------------------------------------------------------------------------------------------

/// The two pages (`TabControl`: "Conflicted files" is `list`, "Manual merge" is `edit`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    List,
    Edit,
}

/// What happens when an operation of the queue ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    /// Read the list again (the merge tool may have settled files).
    Reload,
    /// Read the list again and go back to the list (`resolveSelected`: `await reload(); setTab("list")`).
    ReloadAndList,
}

/// What the dialog waits for before anything else may start (`isBusy`, `runExclusive`: one action at a time).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Wait {
    #[default]
    Nothing,
    /// A list was asked for; it has come once the state has taken more than this many.
    Listing(u64),
    /// An operation of core's queue (`history.resolve`, `external.mergetool`): `run` follows it.
    Operation(Then),
    /// The edited file is being written; the answer is new once it is not this one (`None` = no write answered yet).
    Writing(Option<u64>),
}

/// The text of the file for the "Manual merge" tab (`useAsyncValue(readWorkingFile)`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum File {
    #[default]
    NotAsked,
    /// Asked; the answer is new once it is not this one (`None` = no read answered yet).
    Loading(Option<u64>),
    /// The text is in the editor.
    Loaded,
}

/// UI state of the dialog.
#[derive(Clone, Debug, Default)]
pub struct ConflictsState {
    pub open: bool,
    /// The file chosen in the list.
    selected: Option<String>,
    tab: Tab,
    /// The editor's text.
    content: String,
    file: File,
    /// How many lists the state had taken when the dialog opened, and how many this dialog has looked at.
    opened_at: u64,
    seen: u64,
    /// The red box under the tabs (`ErrorBox`).
    error: Option<String>,
    wait: Wait,
    run: Run,
    /// Whatever had the keyboard under the dialog let go of it (once per opening).
    released: bool,
    /// Escape was pressed while it was open and not yet read by [`show`] (taken before the dialog under it could see it).
    escape: bool,
}

/// One thing the person did in a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Choose(String),
    Resolve(Resolution),
    Edit,
    Mergetool,
    Rescan,
    Save,
    Back,
    ShowList,
    ShowEdit,
}

/// Takes Escape while the dialog is open, before anything else is drawn, and makes whatever had the keyboard under it let go of it
/// (once): the Commit dialog below must neither close itself on the Escape nor type into its message box.
pub fn take_keys(ctx: &Context, state: &mut ConflictsState) {
    if !state.open {
        return;
    }
    if !state.released {
        state.released = true;
        ctx.memory_mut(|m| {
            if let Some(focused) = m.focused() {
                m.surrender_focus(focused);
            }
        });
    }
    state.escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
}

/// Opens the dialog and asks for the list (`useEffect(() => void runExclusive(reload), [])`).
pub fn open(state: &mut ConflictsState, view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) {
    *state = ConflictsState {
        open: true,
        opened_at: listings(view, session),
        ..ConflictsState::default()
    };
    state.seen = state.opened_at;
    reload(state, view, session, out);
}

/// How many lists the session's state has taken.
fn listings(view: &ReadView<'_>, session: SessionId) -> u64 {
    view.session::<HistoryState>(session)
        .map_or(0, HistoryState::listings)
}

/// `reload`: asks for the list and waits for it.
fn reload(state: &mut ConflictsState, view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) {
    state.wait = Wait::Listing(listings(view, session));
    out.push(on_repo("history.loadConflicts", Value::Null, session));
}

fn on_repo(id: &str, params: Value, session: SessionId) -> Intent {
    Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    }
}

/// The sequence number of the newest answer of `kind` core's repo tools gave.
fn answer_seq(view: &ReadView<'_>, session: SessionId, kind: &str) -> Option<u64> {
    view.session::<RepoToolsState>(session)
        .and_then(|s| s.answer(kind))
        .map(|a| a.seq)
}

/// Starts an operation of the queue and waits for its end.
fn start(
    state: &mut ConflictsState,
    view: &ReadView<'_>,
    session: SessionId,
    then: Then,
    intent: Intent,
    out: &mut Vec<Intent>,
) {
    state.error = None;
    state.run.start(view, session);
    state.wait = Wait::Operation(then);
    out.push(intent);
}

/// Moves what the dialog waits for forward: a list that arrived, an operation that ended, a file that was written or read.
fn advance(state: &mut ConflictsState, view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) {
    // 1. A list: the chosen file is kept when it is still there, otherwise the first one is chosen; a failed read says why.
    let taken = listings(view, session);
    if taken != state.seen {
        state.seen = taken;
        if taken > state.opened_at {
            let list = view
                .session::<HistoryState>(session)
                .map_or(&[][..], HistoryState::conflicts);
            state.selected = selection_after(list, state.selected.as_deref());
        }
        if let Some(why) = view
            .session::<HistoryState>(session)
            .and_then(HistoryState::error)
        {
            state.error = Some(why.to_owned());
        }
    }
    // 2. The thing waited for.
    match state.wait {
        Wait::Nothing => {}
        Wait::Listing(before) => {
            if taken > before {
                state.wait = Wait::Nothing;
            }
        }
        Wait::Operation(then) => {
            if let Some(ended) = state.run.settle(view, session) {
                state.wait = Wait::Nothing;
                match ended {
                    Ended::Succeeded => {
                        if then == Then::ReloadAndList {
                            state.tab = Tab::List;
                        }
                        reload(state, view, session, out);
                    }
                    // A resolution that failed keeps the list as it is (`setError(result.stderr.trim())`); a merge tool that failed
                    // may still have settled some files, so the list is read again.
                    Ended::Failed(text) => {
                        state.error = Some(text.trim().to_owned());
                        if then == Then::Reload {
                            reload(state, view, session, out);
                        }
                    }
                }
            }
        }
        Wait::Writing(before) => {
            if let Some(answer) = view
                .session::<RepoToolsState>(session)
                .and_then(|s| s.answer("write"))
                .filter(|a| Some(a.seq) != before)
            {
                state.wait = Wait::Nothing;
                match &answer.result {
                    // The file is written: mark it resolved, then back to the list.
                    Ok(_) => {
                        if let Some(path) = state.selected.clone() {
                            let intent = on_repo(
                                "history.resolve",
                                resolve_params(&path, Resolution::Manual),
                                session,
                            );
                            start(state, view, session, Then::ReloadAndList, intent, out);
                        }
                    }
                    Err(why) => state.error = Some(why.clone()),
                }
            }
        }
    }
    // 3. The file of the "Manual merge" tab: asked once when the tab shows, taken when the answer comes.
    advance_file(state, view, session, out);
}

/// The editor's text: asked when the page shows, put into the editor when the answer comes.
fn advance_file(state: &mut ConflictsState, view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) {
    let Some(path) = state.selected.clone().filter(|_| state.tab == Tab::Edit) else {
        return;
    };
    match state.file {
        File::NotAsked => {
            state.file = File::Loading(answer_seq(view, session, "workingFile"));
            out.push(on_repo(
                "repoTools.read",
                json!({ "request": { "kind": "workingFile", "path": path } }),
                session,
            ));
        }
        File::Loading(before) => {
            let answer = view
                .session::<RepoToolsState>(session)
                .and_then(|s| s.answer("workingFile"))
                .filter(|a| Some(a.seq) != before);
            if let Some(answer) = answer {
                match &answer.result {
                    Ok(text) => {
                        state.content = text.as_str().unwrap_or_default().to_owned();
                        state.file = File::Loaded;
                    }
                    Err(why) => {
                        state.error = Some(why.clone());
                        state.file = File::NotAsked;
                        state.tab = Tab::List;
                    }
                }
            }
        }
        File::Loaded => {}
    }
}

/// What a press did to the dialog and to git.
fn apply(
    action: Action,
    state: &mut ConflictsState,
    view: &ReadView<'_>,
    session: SessionId,
    out: &mut Vec<Intent>,
) {
    // 1. The presses that only change what the dialog shows.
    let button = match action {
        Action::Choose(path) => {
            state.selected = Some(path);
            return;
        }
        Action::ShowList | Action::Back => {
            state.tab = Tab::List;
            return;
        }
        Action::ShowEdit | Action::Edit => {
            if manual_tab_shown(state.selected.is_some()) {
                state.tab = Tab::Edit;
            }
            return;
        }
        Action::Resolve(resolution) => Button::Resolve(resolution),
        Action::Mergetool => Button::Mergetool,
        Action::Rescan => Button::Rescan,
        Action::Save => Button::Save,
    };
    // 2. The presses that reach core: what they send is `request_of`'s rule.
    let request = request_of(
        button,
        state.selected.as_deref(),
        &state.content,
        state.file == File::Loaded,
        state.wait == Wait::Nothing,
    );
    match request {
        None => {}
        Some(Request::Reload) => {
            state.error = None;
            reload(state, view, session, out);
        }
        Some(Request::Resolve { path, resolution }) => {
            let intent = on_repo("history.resolve", resolve_params(&path, resolution), session);
            start(state, view, session, Then::ReloadAndList, intent, out);
        }
        Some(Request::Mergetool { path }) => {
            let params = path.map_or_else(|| json!({}), |path| json!({ "path": path }));
            let intent = on_repo("external.mergetool", params, session);
            start(state, view, session, Then::Reload, intent, out);
        }
        Some(Request::Write { path, content }) => {
            state.error = None;
            state.wait = Wait::Writing(answer_seq(view, session, "write"));
            out.push(on_repo(
                "repoTools.write",
                json!({ "request": { "kind": "workingFile", "path": path, "content": content } }),
                session,
            ));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// drawing
// ---------------------------------------------------------------------------------------------------------------------------------

/// The panel (`width={720} height={560}`) and the content in it: 12 px of padding, 24 on the right for the scrollbar's lane, and the
/// 38 px title bar and 57 px footer taken from the height.
const WIDTH: f32 = 720.0;
const HEIGHT: f32 = 560.0;
const CONTENT_WIDTH: f32 = 682.0;
const CONTENT_HEIGHT: f32 = 439.0;
const DIALOG_ID: &str = "resolve-conflicts-dialog";
/// The tab strip: 32 px of tabs and the 1 px rule under them.
const TABS_HEIGHT: f32 = 33.0;
/// `.conflicts-tab { padding: 8px; gap: 4px }`.
const PAGE_PAD: f32 = 8.0;
const PAGE_GAP: f32 = 4.0;
/// `p { margin: 4px 0 }` around a 13 px line on the page's 1.35 line height.
const P_MARGIN: f32 = 4.0;
const P_LINE: f32 = 17.55;
const P_BLOCK: f32 = 2.0 * P_MARGIN + P_LINE;
/// `.inline-row` (mac): 4 px above, a 1 px rule, 8 px, a 32 px button, 4 px below.
const BUTTON_HEIGHT: f32 = 32.0;
const BUTTON_GAP: f32 = 8.0;
const ROW_BLOCK: f32 = 4.0 + 1.0 + 8.0 + BUTTON_HEIGHT + 4.0;
/// `.ui-list-item { height: 30px; padding: 0 10px; border-radius: 6px; font-size: 12.5px }`.
const ITEM_HEIGHT: f32 = 30.0;
const ITEM_PAD: f32 = 10.0;
const ITEM_FONT: f32 = 12.5;

/// Draws the dialog when it is open and applies what the person did: Close, the close control, Escape and Enter close it (`onSubmit`:
/// the original also says "All conflicts resolved. Use Continue in the banner…" in a toast when nothing is left; the app has no
/// toast yet, so it closes without saying it).
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut ConflictsState,
    out: &mut Vec<Intent>,
) {
    if !state.open {
        return;
    }
    advance(state, view, session, out);
    let history = view.session::<HistoryState>(session);
    let list: Vec<Conflict> = history.map(|h| h.conflicts().to_vec()).unwrap_or_default();
    let listed = listings(view, session) > state.opened_at;
    let buttons = [FooterButton {
        label: "Close",
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    }];
    let spec = PanelSpec {
        test_id: DIALOG_ID,
        title: "Resolve merge conflicts",
        icon: "solve-merge",
        width: WIDTH,
        height: HEIGHT,
        buttons: &buttons,
        keys: true,
        plain_body: false,
        footer_strip: None,
        over_dialog: true,
        covered: false,
    };
    let mut actions = Vec::new();
    let outcome = show_panel(ctx, &spec, |ui| draw_body(ui, state, &list, listed, &mut actions));
    // The Enter of the editor is a line break, not the dialog's `onSubmit`.
    let enter = outcome.enter && state.tab != Tab::Edit;
    let escape = std::mem::take(&mut state.escape) || outcome.escape;
    if outcome.close || escape || enter || outcome.pressed.as_deref() == Some("dialog-ok") {
        state.open = false;
        return;
    }
    for action in actions {
        apply(action, state, view, session, out);
    }
}

/// A line of text with its left edge at `x` and its vertical middle at `cy`; returns its width.
fn text_at(ui: &Ui, x: f32, cy: f32, text: &str, size: f32, weight: u16, color: egui::Color32) -> f32 {
    let font = FontId::new(size, weight_family(weight));
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color)
        .size()
        .x;
    ui.painter().text(
        Pos2::new(x, cy + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        text,
        font,
        color,
    );
    width
}

/// A dialog button (14 px, 32 px high) at `rect`; true when pressed.
fn button(ui: &mut Ui, rect: Rect, label: &str, enabled: bool, id: &str, tone: Tone) -> bool {
    native_button_at(
        ui,
        rect,
        &NativeButton {
            label: Some(label),
            tone,
            width: Some(rect.width()),
            height: rect.height(),
            font_size: 14.0,
            padding_x: 15.0,
            label_dy: DIALOG_LABEL_DY,
            enabled,
            test_id: Some(id),
            ..NativeButton::default()
        },
    )
    .clicked()
}

/// A row of buttons (`.inline-row`: a rule, 8 px, the buttons 8 px apart) whose block starts at `top`; returns the id pressed, if any.
fn button_row(
    ui: &mut Ui,
    d: &Design,
    x: f32,
    top: f32,
    width: f32,
    buttons: &[(&str, &str, bool, Tone)],
) -> Option<String> {
    // 1. The rule, 4 px under the block's top.
    ui.painter()
        .hline(x..=x + width, top + 4.0, Stroke::new(1.0_f32, d.separator));
    // 2. The buttons, 9 px under the rule (its pixel and the 8 px of padding), each as wide as its label wants.
    let mut at = x;
    let mut pressed = None;
    for (label, id, enabled, tone) in buttons {
        let probe = NativeButton {
            label: Some(label),
            font_size: 14.0,
            padding_x: 15.0,
            height: BUTTON_HEIGHT,
            ..NativeButton::default()
        };
        let w = button_auto_width(ui, &probe);
        let rect = Rect::from_min_size(Pos2::new(at, top + 13.0), Vec2::new(w, BUTTON_HEIGHT));
        if button(ui, rect, label, *enabled, id, *tone) {
            pressed = Some((*id).to_owned());
        }
        at += w + BUTTON_GAP;
    }
    pressed
}

fn draw_body(
    ui: &mut Ui,
    state: &mut ConflictsState,
    list: &[Conflict],
    listed: bool,
    actions: &mut Vec<Action>,
) {
    let d = Design::of(ui.visuals().dark_mode);
    // 1. The content's box: every offset below starts at its corner.
    let (area, _) = ui.allocate_exact_size(Vec2::new(CONTENT_WIDTH, CONTENT_HEIGHT), Sense::hover());
    let o = area.min;
    // 2. The tabs: "Manual merge" only while a file is chosen.
    let manual = manual_tab_shown(state.selected.is_some());
    let mut tabs = vec![TabSpec {
        label: "Conflicted files",
        test_id: "tab-list",
    }];
    if manual {
        tabs.push(TabSpec {
            label: "Manual merge",
            test_id: "tab-edit",
        });
    }
    let selected_tab = usize::from(state.tab == Tab::Edit && manual);
    let strip = Rect::from_min_size(o, Vec2::new(CONTENT_WIDTH, TABS_HEIGHT));
    if let Some(index) = underline_tabs(ui, strip, &tabs, selected_tab) {
        actions.push(if index == 0 {
            Action::ShowList
        } else {
            Action::ShowEdit
        });
    }
    // 3. The red box under the tabs takes room from the page.
    let error_h = error_height(ui, CONTENT_WIDTH, state.error.as_deref());
    let page = Rect::from_min_max(
        Pos2::new(o.x, o.y + TABS_HEIGHT),
        Pos2::new(o.x + CONTENT_WIDTH, o.y + CONTENT_HEIGHT - error_h),
    );
    if state.tab == Tab::Edit && manual {
        draw_edit(ui, &d, state, page, actions);
    } else {
        draw_list(ui, &d, state, list, listed, page, actions);
    }
    error_box(
        ui,
        Pos2::new(o.x, page.max.y),
        CONTENT_WIDTH,
        state.error.as_deref(),
    );
}

/// The "Conflicted files" page: the list, what the chosen file's conflict is, and the two rows of buttons.
fn draw_list(
    ui: &mut Ui,
    d: &Design,
    state: &ConflictsState,
    list: &[Conflict],
    listed: bool,
    page: Rect,
    actions: &mut Vec<Action>,
) {
    let x = page.min.x + PAGE_PAD;
    let width = page.width() - 2.0 * PAGE_PAD;
    let top = page.min.y + PAGE_PAD;
    // 1. "Unresolved merge conflicts".
    text_at(
        ui,
        x,
        top + P_MARGIN + P_LINE / 2.0,
        "Unresolved merge conflicts",
        13.0,
        400,
        d.label,
    );
    // 2. The list takes what the rest leaves (`flex: 1`).
    let list_top = top + P_BLOCK + PAGE_GAP;
    let list_bottom = page.max.y - PAGE_PAD - 2.0 * ROW_BLOCK - 2.0 * PAGE_GAP - P_BLOCK - PAGE_GAP;
    let frame = Rect::from_min_max(Pos2::new(x, list_top), Pos2::new(x + width, list_bottom));
    draw_files(ui, d, state, list, listed, frame, actions);
    // 3. The kind of conflict the chosen file is.
    let chosen = state
        .selected
        .as_deref()
        .and_then(|name| list.iter().find(|c| c.filename.as_str() == name));
    let sentence = describe_conflict(chosen);
    let line = list_bottom + PAGE_GAP + P_MARGIN + P_LINE / 2.0;
    text_at(ui, x, line, sentence, 13.0, 400, d.label_2);
    let node_rect = Rect::from_min_size(Pos2::new(x, list_bottom + PAGE_GAP), Vec2::new(width, P_BLOCK));
    let node = ui.interact(node_rect, ui.id().with("conflict-description"), Sense::hover());
    tag(ui.ctx(), &node, Some("conflict-description"));
    name(ui.ctx(), &node, sentence);
    // 4. The two rows of buttons.
    let on = enabled(chosen.is_some(), state.wait != Wait::Nothing);
    let first = list_bottom + PAGE_GAP + P_BLOCK + PAGE_GAP;
    let pressed = button_row(
        ui,
        d,
        x,
        first,
        width,
        &[
            ("Choose local (ours)", "conflict-ours", on.on_file, Tone::Default),
            (
                "Choose remote (theirs)",
                "conflict-theirs",
                on.on_file,
                Tone::Default,
            ),
            ("Mark as solved", "conflict-manual", on.on_file, Tone::Default),
            ("Delete file", "conflict-delete", on.on_file, Tone::Default),
        ],
    );
    let second = button_row(
        ui,
        d,
        x,
        first + ROW_BLOCK + PAGE_GAP,
        width,
        &[
            ("Edit manually", "conflict-edit", on.on_file, Tone::Default),
            ("Start mergetool", "conflict-mergetool", on.general, Tone::Default),
            (
                "Rescan merge conflicts",
                "conflict-rescan",
                on.general,
                Tone::Default,
            ),
        ],
    );
    match pressed.as_deref().or(second.as_deref()) {
        Some("conflict-ours") => actions.push(Action::Resolve(Resolution::Ours)),
        Some("conflict-theirs") => actions.push(Action::Resolve(Resolution::Theirs)),
        Some("conflict-manual") => actions.push(Action::Resolve(Resolution::Manual)),
        Some("conflict-delete") => actions.push(Action::Resolve(Resolution::Delete)),
        Some("conflict-edit") => actions.push(Action::Edit),
        Some("conflict-mergetool") => actions.push(Action::Mergetool),
        Some("conflict-rescan") => actions.push(Action::Rescan),
        _ => {}
    }
}

/// The list of files (`ListBox`, `.conflict-list`): a bordered, rounded box of 30 px rows; a click chooses one, the arrows move.
fn draw_files(
    ui: &mut Ui,
    d: &Design,
    state: &ConflictsState,
    list: &[Conflict],
    listed: bool,
    frame: Rect,
    actions: &mut Vec<Action>,
) {
    let radius = CornerRadius::same(8);
    ui.painter().rect_filled(frame, radius, d.content);
    ui.painter().rect_stroke(
        frame,
        radius,
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
    let node = ui.interact(frame, ui.id().with("conflict-list"), Sense::click());
    tag(ui.ctx(), &node, Some("conflict-list"));
    name(ui.ctx(), &node, "Unresolved merge conflicts");
    // 1. Empty: nothing before the first listing, then "All conflicts are resolved.".
    if list.is_empty() {
        if let Some(message) = empty_message(listed) {
            text_at(
                ui,
                frame.min.x + 10.0,
                frame.min.y + 4.0 + ITEM_HEIGHT / 2.0,
                message,
                12.0,
                400,
                d.label_2,
            );
            // A node of its own, so that a test and a screen reader can read what the empty list says.
            let line = Rect::from_min_size(
                frame.min + Vec2::new(1.0, 1.0),
                Vec2::new(frame.width() - 2.0, ITEM_HEIGHT + 6.0),
            );
            let said = ui.interact(line, ui.id().with("conflict-empty"), Sense::hover());
            tag(ui.ctx(), &said, Some("conflict-empty"));
            name(ui.ctx(), &said, message);
        }
        return;
    }
    // 2. The arrows move the choice while the list has the keyboard.
    if node.has_focus() {
        let down = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
        let up = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        let at = list
            .iter()
            .position(|c| Some(c.filename.as_str()) == state.selected.as_deref())
            .unwrap_or(0);
        let next = if down {
            (at + 1).min(list.len() - 1)
        } else if up {
            at.saturating_sub(1)
        } else {
            at
        };
        if next != at {
            actions.push(Action::Choose(list[next].filename.as_str().to_owned()));
        }
    }
    // 3. The rows.
    let inner = frame.shrink(1.0);
    for (index, conflict) in list.iter().enumerate() {
        let row = Rect::from_min_size(
            Pos2::new(inner.min.x, inner.min.y + ITEM_HEIGHT * index as f32),
            Vec2::new(inner.width(), ITEM_HEIGHT),
        );
        if row.max.y > inner.max.y {
            break;
        }
        let response = ui.interact(row, ui.id().with(("conflict-item", index)), Sense::CLICK);
        gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
        let path = conflict.filename.as_str();
        let chosen = state.selected.as_deref() == Some(path);
        if chosen {
            ui.painter()
                .rect_filled(row, CornerRadius::same(6), d.selection_tint);
        } else if response.hovered() {
            ui.painter()
                .rect_filled(row, CornerRadius::same(6), d.control_hover);
        }
        let clip = ui.painter().with_clip_rect(row.shrink2(Vec2::new(ITEM_PAD, 0.0)));
        clip.text(
            Pos2::new(row.min.x + ITEM_PAD, row.center().y + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            path,
            FontId::new(ITEM_FONT, weight_family(400)),
            d.label,
        );
        tag(ui.ctx(), &response, Some(&format!("conflict-item:{path}")));
        name(ui.ctx(), &response, path);
        if response.clicked() {
            node.request_focus();
            if !chosen {
                actions.push(Action::Choose(path.to_owned()));
            }
        }
    }
}

/// The "Manual merge" page: what to do, the file as git left it, "Save and mark resolved" and "Back".
fn draw_edit(ui: &mut Ui, d: &Design, state: &mut ConflictsState, page: Rect, actions: &mut Vec<Action>) {
    let x = page.min.x + PAGE_PAD;
    let width = page.width() - 2.0 * PAGE_PAD;
    let top = page.min.y + PAGE_PAD;
    // 1. "Edit <file>; remove the conflict markers, then save to mark it as resolved." with the file's name in bold.
    let cy = top + P_MARGIN + P_LINE / 2.0;
    let file = state.selected.clone().unwrap_or_default();
    let mut at = x;
    at += text_at(ui, at, cy, "Edit ", 13.0, 400, d.label);
    at += text_at(ui, at, cy, &file, 13.0, 600, d.label);
    text_at(
        ui,
        at,
        cy,
        "; remove the conflict markers, then save to mark it as resolved.",
        13.0,
        400,
        d.label,
    );
    // 2. The editor takes what the buttons leave (the textarea shrinks, `rows={18}` is only its wish).
    let area_top = top + P_BLOCK + PAGE_GAP;
    let area_bottom = page.max.y - PAGE_PAD - ROW_BLOCK - PAGE_GAP;
    let editor = Rect::from_min_max(Pos2::new(x, area_top), Pos2::new(x + width, area_bottom));
    if state.file == File::Loaded {
        text_area_mono(ui, editor, &mut state.content, true, Some("conflict-editor"));
    } else {
        // The original shows "Loading file…" in its place.
        text_at(ui, x, area_top + 10.0, "Loading file…", 13.0, 400, d.label_2);
        let node = ui.interact(editor, ui.id().with("conflict-loading"), Sense::hover());
        tag(ui.ctx(), &node, Some("conflict-loading"));
    }
    // 3. The buttons.
    let busy = state.wait != Wait::Nothing;
    let pressed = button_row(
        ui,
        d,
        x,
        area_bottom + PAGE_GAP,
        width,
        &[
            (
                "Save and mark resolved",
                "conflict-save",
                can_save(state.file == File::Loaded) && !busy,
                Tone::Primary,
            ),
            ("Back", "conflict-back", !busy, Tone::Default),
        ],
    );
    match pressed.as_deref() {
        Some("conflict-save") => actions.push(Action::Save),
        Some("conflict-back") => actions.push(Action::Back),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::{parse_object_id, to_relative_path, ConflictedFile};

    fn side() -> Option<ConflictedFile> {
        Some(ConflictedFile {
            object_id: parse_object_id(&"a".repeat(40)).unwrap(),
            mode: "100644".to_owned(),
        })
    }

    fn conflict(name: &str, base: bool, local: bool, remote: bool) -> Conflict {
        Conflict {
            filename: to_relative_path(name),
            base: base.then(side).flatten(),
            local: local.then(side).flatten(),
            remote: remote.then(side).flatten(),
        }
    }

    /// Spec (`describeConflict`): nothing chosen, deleted here, deleted there, added on both sides, changed on both.
    #[test]
    fn each_kind_of_conflict_has_its_sentence() {
        assert_eq!(describe_conflict(None), "Select a file.");
        assert_eq!(
            describe_conflict(Some(&conflict("a", true, false, true))),
            "Deleted locally, modified remotely."
        );
        assert_eq!(
            describe_conflict(Some(&conflict("a", true, true, false))),
            "Modified locally, deleted remotely."
        );
        assert_eq!(
            describe_conflict(Some(&conflict("a", false, true, true))),
            "Added on both sides."
        );
        assert_eq!(
            describe_conflict(Some(&conflict("a", true, true, true))),
            "Modified on both sides."
        );
    }

    /// Spec (`reload`): the chosen file stays chosen while it is still listed; otherwise the first one is.
    #[test]
    fn the_choice_survives_a_reload_when_the_file_is_still_there() {
        let list = [
            conflict("a.txt", true, true, true),
            conflict("b.txt", true, true, true),
        ];
        assert_eq!(selection_after(&list, Some("b.txt")).as_deref(), Some("b.txt"));
        assert_eq!(selection_after(&list, Some("gone.txt")).as_deref(), Some("a.txt"));
        assert_eq!(selection_after(&list, None).as_deref(), Some("a.txt"));
        assert_eq!(selection_after(&[], Some("a.txt")), None);
    }

    /// Spec (`resolveSelected`): the four words core reads, with the path.
    #[test]
    fn the_resolve_command_carries_the_path_and_the_word() {
        for (resolution, word) in [
            (Resolution::Ours, "ours"),
            (Resolution::Theirs, "theirs"),
            (Resolution::Manual, "manual"),
            (Resolution::Delete, "delete"),
        ] {
            assert_eq!(
                resolve_params("src/a.txt", resolution),
                json!({ "path": "src/a.txt", "resolution": word })
            );
        }
    }

    /// Spec (`getConflictsEmptyMessage`): "All conflicts are resolved." only once a listing really came back, never while loading.
    #[test]
    fn the_list_says_all_resolved_only_after_a_listing() {
        assert_eq!(empty_message(false), None);
        assert_eq!(empty_message(true), Some("All conflicts are resolved."));
    }

    /// Spec (`disabled={anyOf(current === undefined, isBusy)}`): the file buttons need a file; every button waits for a running action;
    /// "Start mergetool" and "Rescan" need only that nothing is running.
    #[test]
    fn the_buttons_need_a_file_and_an_idle_dialog() {
        assert_eq!(
            enabled(true, false),
            Enabled {
                on_file: true,
                general: true
            }
        );
        assert_eq!(
            enabled(false, false),
            Enabled {
                on_file: false,
                general: true
            }
        );
        assert_eq!(
            enabled(true, true),
            Enabled {
                on_file: false,
                general: false
            }
        );
        assert_eq!(
            enabled(false, true),
            Enabled {
                on_file: false,
                general: false
            }
        );
    }

    /// Spec (`runExclusive(reload)`, `startMergetool(selected)`, `resolveSelected`, `saveEdited`): what each button sends, and that one
    /// action at a time runs: nothing starts while another action is under way.
    #[test]
    fn each_button_sends_its_command_and_only_when_idle() {
        let ask =
            |button, selected: Option<&str>, loaded, idle| request_of(button, selected, "text", loaded, idle);
        // 1. Rescan reads the list again, with or without a chosen file.
        assert_eq!(
            ask(Button::Rescan, Some("a.txt"), false, true),
            Some(Request::Reload)
        );
        assert_eq!(ask(Button::Rescan, None, false, true), Some(Request::Reload));
        // 2. The merge tool gets the chosen file, or every file when none is chosen.
        assert_eq!(
            ask(Button::Mergetool, Some("a.txt"), false, true),
            Some(Request::Mergetool {
                path: Some("a.txt".to_owned())
            })
        );
        assert_eq!(
            ask(Button::Mergetool, None, false, true),
            Some(Request::Mergetool { path: None })
        );
        // 3. A resolution needs a chosen file.
        assert_eq!(
            ask(Button::Resolve(Resolution::Theirs), Some("a.txt"), false, true),
            Some(Request::Resolve {
                path: "a.txt".to_owned(),
                resolution: Resolution::Theirs
            })
        );
        assert_eq!(ask(Button::Resolve(Resolution::Theirs), None, false, true), None);
        // 4. Saving needs the file's text to have loaded (saving "" would wipe the file) and a chosen file.
        assert_eq!(ask(Button::Save, Some("a.txt"), false, true), None);
        assert_eq!(
            ask(Button::Save, Some("a.txt"), true, true),
            Some(Request::Write {
                path: "a.txt".to_owned(),
                content: "text".to_owned()
            })
        );
        assert_eq!(ask(Button::Save, None, true, true), None);
        // 5. While an action runs nothing else starts.
        for button in [
            Button::Rescan,
            Button::Mergetool,
            Button::Save,
            Button::Resolve(Resolution::Ours),
        ] {
            assert_eq!(ask(button, Some("a.txt"), true, false), None, "{button:?}");
        }
    }

    /// Spec (`hidden: current === undefined`, `saveEdited`): no file, no "Manual merge" tab; no text loaded, nothing to save.
    #[test]
    fn the_manual_tab_and_the_save_wait_for_what_they_need() {
        assert!(manual_tab_shown(true));
        assert!(!manual_tab_shown(false));
        assert!(can_save(true));
        assert!(!can_save(false));
    }
}
