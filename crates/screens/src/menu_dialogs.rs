//! Four dialogs that open from the menu bar: "Cleanup repository" (`CleanupDialog`), "Sparse working copy" (`SparseCheckoutDialog`),
//! "Bisect" (`BisectDialog`) and "Reflog" (`ReflogDialog`).
//!
//! Not built: the dialogs' resize corner, the Reflog's suggestions under the reference box, and working in the window behind the Reflog
//! while it is open (every dialog here is modal).

use egui::{Context, FontId, Pos2, Rect, Ui, Vec2};
use gx_feature_files::{FilesState, Output, Request as FileRequest};
use gx_feature_repo_tools::RepoToolsState;
use gx_feature_reset_clean::ResetCleanState;
use gx_feature_status::StatusState;
use gx_git_model::models::repo_state::RepoState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice, choice_enabled, text_area, text_area_mono, CHOICE_SIZE};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton, Tone};
use gx_ui_kit::widgets::popover_menu::{self, menu_origin, popover_size, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{keep_enter, show_sheet, FooterButton, SheetOutcome, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::confirm_dialog::{Answer, Asking, ConfirmState, Confirmation};
use crate::operation_dialog::{error_box, Ended, Run};
use crate::tool_panel::{
    act_width, content_box, draw_act, form_row, grid_head, show_tool, Act, Tool, FORM_ROW,
};
use crate::Intent;

/// The sheet's borders and 20 px sides.
const SIDES: f32 = 42.0;
const LINE: f32 = 18.0;
/// A busy dialog looks for its answer this often.
const POLL: std::time::Duration = std::time::Duration::from_millis(50);

fn run_on(session: SessionId, id: &str, params: Value) -> Intent {
    Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    }
}

fn button<'a>(label: &'a str, test_id: &'a str, primary: bool, enabled: bool) -> FooterButton<'a> {
    FooterButton {
        label,
        test_id,
        primary,
        enabled,
    }
}

fn sheet<'a>(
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

fn closed(outcome: &SheetOutcome) -> bool {
    outcome.escape || outcome.close || outcome.pressed.as_deref() == Some("dialog-cancel")
}

/// `text.split("\n")`, trimmed, without the empty ones.
fn lines(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect()
}

/// Wrapped text from `at`; its height. With an id it is a node of its own.
fn words(ui: &mut Ui, at: Pos2, width: f32, text: &str, mono: bool, id: Option<&str>) -> f32 {
    let d = Design::of(ui.visuals().dark_mode);
    let font = if mono {
        FontId::monospace(12.0)
    } else {
        FontId::new(13.0, weight_family(400))
    };
    let galley = ui.painter().layout(text.to_owned(), font, d.label, width);
    let height = galley.size().y.max(LINE);
    ui.painter().galley(at, galley, d.label);
    if let Some(id) = id {
        let area = Rect::from_min_size(at, Vec2::new(width, height));
        let node = ui.interact(area, ui.id().with(id), egui::Sense::hover());
        tag(ui.ctx(), &node, Some(id));
        name(ui.ctx(), &node, text);
    }
    height
}

// ---------------------------------------------------------------------------------------------------------------
// Cleanup
// ---------------------------------------------------------------------------------------------------------------

const CLEAN_SIZE: Vec2 = Vec2::new(620.0, 700.0);
/// Between the middles of two rows of the switches (picture `mac-light-changes-clean`).
const CLEAN_STEP: f32 = 21.55;
/// A path list: three lines. The original's style sheet squeezes every multi-line box to one 24 px line although its source asks for
/// rows; the rows are kept here.
const PATHS_HEIGHT: f32 = 62.0;
const CLEAN_TOKEN: &str = "cleanup";
/// The modes: core's name, the label and the node.
const MODES: [(&str, &str, &str); 3] = [
    ("all", "Remove all untracked files", "cleanup-mode-all"),
    (
        "only-non-ignored",
        "Remove only non-ignored untracked files",
        "cleanup-mode-non-ignored",
    ),
    (
        "only-ignored",
        "Remove only ignored untracked files",
        "cleanup-mode-ignored",
    ),
];

/// The Cleanup dialog.
#[derive(Clone, Debug)]
pub struct CleanupState {
    mode: usize,
    directories: bool,
    use_paths: bool,
    paths: String,
    use_exclude: bool,
    exclude: String,
    output: String,
    /// The preview that was asked for: the number of answers before it.
    previewing: Option<u64>,
    cleaning: Run,
}

impl Default for CleanupState {
    fn default() -> Self {
        Self {
            mode: 0,
            directories: true,
            use_paths: false,
            paths: String::new(),
            use_exclude: false,
            exclude: String::new(),
            output: String::new(),
            previewing: None,
            cleaning: Run::default(),
        }
    }
}

impl CleanupState {
    /// What is asked of core; a path list counts only while its box is ticked.
    pub fn params(&self, confirmed: bool) -> Value {
        let listed = |on: bool, text: &str| if on { json!(lines(text)) } else { json!([]) };
        json!({
            "mode": MODES[self.mode].0,
            "directories": self.directories,
            "paths": listed(self.use_paths, &self.paths),
            "exclude": listed(self.use_exclude, &self.exclude),
            "confirmed": confirmed,
        })
    }
}

/// The preview's text: git's own lines, or that there is nothing.
pub fn preview_text(paths: &[String]) -> String {
    if paths.is_empty() {
        return "Nothing to clean.".to_owned();
    }
    let rows: Vec<String> = paths.iter().map(|path| format!("Would remove {path}")).collect();
    rows.join("\n")
}

/// Draws the dialog; `false` once it is done.
pub fn show_cleanup(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut CleanupState,
    confirm: &mut ConfirmState,
    out: &mut Vec<Intent>,
) -> bool {
    // 1. The answers: the preview's list, or what the clean printed.
    let held = view.session::<ResetCleanState>(session);
    if let (Some(before), Some(state)) = (st.previewing, held) {
        if state.answers() > before {
            st.previewing = None;
            st.output = match state.error() {
                Some(why) => why.to_owned(),
                None => preview_text(state.preview().unwrap_or_default()),
            };
        }
    }
    if let Some(ended) = st.cleaning.settle_finished(view, session) {
        let printed = format!("{}{}", ended.stdout, ended.stderr);
        st.output = match printed.trim() {
            "" => "Done.".to_owned(),
            text => text.to_owned(),
        };
    }
    // 2. A yes to the question deletes.
    if confirm.take_answer(CLEAN_TOKEN) == Some(Answer::Yes) {
        clean(view, session, st, out);
    }
    let busy = st.previewing.is_some() || st.cleaning.is_busy();
    let left = [Act::new("Close", "dialog-cancel", Tone::Default, true)];
    let right = [
        Act::new("Preview", "cleanup-preview", Tone::Default, !busy).icon("eye"),
        Act::new("Cleanup", "dialog-ok", Tone::Danger, !busy),
    ];
    let tool = Tool {
        test_id: "cleanup-dialog",
        title: "Cleanup repository",
        icon: "eraser",
        size: CLEAN_SIZE,
        left: &left,
        right: &right,
    };
    let mut typing = false;
    let outcome = show_tool(
        ctx,
        &tool,
        |ui, area| typing = draw_cleanup(ui, area, st),
        |_, _| {},
    );
    keep_enter(ctx, "cleanup-dialog", typing);
    if outcome.dismissed {
        return false;
    }
    // 3. Preview lists; Cleanup asks first unless the person switched that question off (settings unread: it asks).
    if !busy && outcome.is("cleanup-preview") {
        st.previewing = Some(held.map_or(0, ResetCleanState::answers));
        out.push(run_on(session, "resetClean.cleanPreview", st.params(false)));
    } else if !busy && (outcome.is("dialog-ok") || outcome.enter) {
        if crate::confirm_dialog::is_asked(view, Asking::CleanUntracked) {
            confirm.ask(Confirmation {
                question: "Delete the untracked files?".to_owned(),
                message: "They are permanently deleted, not moved to the Trash. This cannot be undone."
                    .to_owned(),
                ok_label: "Delete Files".to_owned(),
                cancel_label: "Cancel".to_owned(),
                danger: true,
                asking: Asking::CleanUntracked,
                on_ok: Vec::new(),
                token: Some(CLEAN_TOKEN),
            });
        } else {
            clean(view, session, st, out);
        }
    }
    if busy {
        ctx.request_repaint_after(POLL);
    }
    true
}

fn clean(view: &ReadView<'_>, session: SessionId, st: &mut CleanupState, out: &mut Vec<Intent>) {
    out.push(run_on(session, "resetClean.clean", st.params(true)));
    st.cleaning.start(view, session);
}

/// Draws the body; whether one of its multi-line boxes has the keyboard.
fn draw_cleanup(ui: &mut Ui, area: Rect, st: &mut CleanupState) -> bool {
    let d = Design::of(ui.visuals().dark_mode);
    let width = area.width();
    // Places are the middles of the rows, from the top of the content.
    let spot = |middle: f32| Pos2::new(area.min.x, area.min.y + middle - CHOICE_SIZE / 2.0);
    // 1. The group: its rule, its name, which files.
    ui.painter().hline(
        area.x_range(),
        area.min.y + 10.5,
        egui::Stroke::new(1.0_f32, d.separator),
    );
    ui.painter().text(
        Pos2::new(area.min.x, area.min.y + 27.5),
        egui::Align2::LEFT_CENTER,
        "Remove untracked files from working directory",
        FontId::new(13.0, weight_family(600)),
        d.label,
    );
    let mut middle = 50.5;
    for (index, (_, label, id)) in MODES.into_iter().enumerate() {
        if choice(ui, spot(middle), label, st.mode == index, true, id).clicked() {
            st.mode = index;
        }
        middle += CLEAN_STEP;
    }
    // 2. The switches; a path list is off until its box is ticked.
    let tick = |ui: &mut Ui, middle: f32, label: &str, on: &mut bool, id: &str| {
        if choice(ui, spot(middle), label, *on, false, id).clicked() {
            *on = !*on;
        }
    };
    tick(
        ui,
        middle,
        "Remove untracked directories",
        &mut st.directories,
        "cleanup-directories",
    );
    middle += 21.0;
    let mut typing = false;
    for (label, on, text, id, box_id) in [
        (
            "Affect the following directory path(s) only:",
            &mut st.use_paths,
            &mut st.paths,
            "cleanup-use-paths",
            "cleanup-paths",
        ),
        (
            "Exclude the following file path(s):",
            &mut st.use_exclude,
            &mut st.exclude,
            "cleanup-use-exclude",
            "cleanup-exclude",
        ),
    ] {
        tick(ui, middle, label, on, id);
        let top = area.min.y + middle + 12.0;
        let rect = Rect::from_min_size(Pos2::new(area.min.x, top), Vec2::new(width, PATHS_HEIGHT));
        typing |= text_area(ui, rect, text, *on, Some(box_id)).has_focus();
        middle += 12.0 + PATHS_HEIGHT + 16.0;
    }
    // 3. The log: a box down to the footer whose text scrolls.
    let label = Pos2::new(area.min.x, area.min.y + middle - LINE / 2.0);
    words(ui, label, width, "Log:", false, None);
    let log = Rect::from_min_max(Pos2::new(area.min.x, area.min.y + middle + 14.0), area.max);
    content_box(ui, log, 0);
    let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(log.shrink(8.0)));
    egui::ScrollArea::vertical()
        .id_salt("cleanup-log")
        .auto_shrink([false, false])
        .show(&mut inside, |ui| {
            if st.output.is_empty() {
                return;
            }
            let (from, wide) = (ui.cursor().min, ui.available_width());
            let used = words(ui, from, wide, &st.output, true, Some("cleanup-output"));
            ui.allocate_space(Vec2::new(wide, used));
        });
    typing
}

// ---------------------------------------------------------------------------------------------------------------
// Sparse checkout
// ---------------------------------------------------------------------------------------------------------------

const SPARSE_SIZE: Vec2 = Vec2::new(720.0, 520.0);
/// The rules' box: twelve lines.
const RULES_HEIGHT: f32 = 228.0;

/// What the dialog is waiting for: git runs one sparse-checkout command at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SparseStep {
    /// `init` before the rules are set.
    Init,
    /// The last command of a Save.
    Last,
    /// "Disable for this repository": the dialog stays.
    Disable,
}

/// The Sparse working copy dialog.
#[derive(Clone, Debug)]
pub struct SparseState {
    enabled: bool,
    cone: bool,
    rules: String,
    /// The answer number before the read; `Some` once it was asked for.
    reading: Option<Option<u64>>,
    loaded: bool,
    step: Option<SparseStep>,
    run: Run,
    error: Option<String>,
}

impl Default for SparseState {
    fn default() -> Self {
        Self {
            enabled: false,
            cone: true,
            rules: String::new(),
            reading: None,
            loaded: false,
            step: None,
            run: Run::default(),
            error: None,
        }
    }
}

/// Draws the dialog; `false` once it is done.
pub fn show_sparse(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut SparseState,
    out: &mut Vec<Intent>,
) -> bool {
    let answer = view
        .session::<RepoToolsState>(session)
        .and_then(|state| state.answer("sparseList"));
    // 1. The rules are read when it opens; saving before that would overwrite them with an empty list.
    match st.reading {
        None => {
            st.reading = Some(answer.map(|a| a.seq));
            out.push(run_on(
                session,
                "repoTools.read",
                json!({ "request": { "kind": "sparseList" } }),
            ));
        }
        Some(before) if !st.loaded && st.error.is_none() => {
            match answer.filter(|a| Some(a.seq) != before).map(|a| &a.result) {
                Some(Ok(list)) => {
                    let rules: Vec<&str> = list
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    st.enabled = !rules.is_empty();
                    st.rules = rules.join("\n");
                    st.loaded = true;
                }
                Some(Err(why)) => st.error = Some(format!("Couldn't read the sparse checkout rules: {why}")),
                None => {}
            }
        }
        Some(_) => {}
    }
    // 2. The command that ended: after `init` come the rules, after the last one the dialog closes.
    let send = |st: &mut SparseState, step: SparseStep, params: Value, out: &mut Vec<Intent>| {
        out.push(run_on(session, "repoTools.git", params));
        st.step = Some(step);
        st.run.start(view, session);
    };
    match st.run.settle(view, session) {
        Some(Ended::Failed(why)) => {
            st.error = Some(why);
            st.step = None;
        }
        Some(Ended::Succeeded) => match st.step.take() {
            Some(SparseStep::Init) => {
                let rules = json!({ "action": "sparseSet", "patterns": lines(&st.rules) });
                send(st, SparseStep::Last, rules, out);
            }
            Some(SparseStep::Disable) => {
                st.enabled = false;
                st.rules.clear();
            }
            _ => return false,
        },
        None => {}
    }
    let busy = st.run.is_busy();
    let can = st.loaded && !busy;
    let right = [
        Act::new("Cancel", "dialog-cancel", Tone::Default, true),
        Act::new("Save", "dialog-ok", Tone::Primary, can),
    ];
    // The original's title bar has no icon here.
    let tool = Tool {
        test_id: "sparse-dialog",
        title: "Sparse working copy",
        icon: "",
        size: SPARSE_SIZE,
        left: &[],
        right: &right,
    };
    let (mut disable, mut typing) = (false, false);
    let outcome = show_tool(
        ctx,
        &tool,
        |ui, area| typing = draw_sparse(ui, area, st, busy, &mut disable),
        |_, _| {},
    );
    keep_enter(ctx, "sparse-dialog", typing);
    if outcome.dismissed {
        return false;
    }
    // 3. Save: on sets the rules (init first), off gives every file back.
    if disable && !busy {
        st.error = None;
        send(st, SparseStep::Disable, json!({ "action": "sparseDisable" }), out);
    } else if can && outcome.is("dialog-ok") {
        st.error = None;
        if st.enabled {
            let init = json!({ "action": "sparseInit", "cone": st.cone });
            send(st, SparseStep::Init, init, out);
        } else {
            send(st, SparseStep::Last, json!({ "action": "sparseDisable" }), out);
        }
    }
    if busy || !st.loaded {
        ctx.request_repaint_after(POLL);
    }
    true
}

/// Draws the body; whether the rules' box has the keyboard.
fn draw_sparse(ui: &mut Ui, area: Rect, st: &mut SparseState, busy: bool, disable: &mut bool) -> bool {
    let width = area.width();
    let at = |y: f32| Pos2::new(area.min.x, area.min.y + y);
    let intro = "Need only a small part of a large repository? Sparse checkout limits the working copy to the paths you list.";
    let mut y = 4.0;
    y += words(ui, at(y), width, intro, false, None) + 3.0;
    if !st.loaded && st.error.is_none() {
        let reading = "Reading sparse checkout rules…";
        y += words(ui, at(y), width, reading, false, Some("sparse-loading")) + 6.0;
    }
    // 1. Whether it is on, and right after it the button that changes it.
    let (state, label, id) = if st.enabled {
        (
            "Git sparse checkout is currently enabled.",
            "Disable for this repository",
            "sparse-disable",
        )
    } else {
        (
            "Git sparse checkout has not been enabled for this repository.",
            "Enable",
            "sparse-enable",
        )
    };
    let d = Design::of(ui.visuals().dark_mode);
    let shown = ui.painter().text(
        at(y + 16.0),
        egui::Align2::LEFT_CENTER,
        state,
        FontId::new(13.0, weight_family(400)),
        d.label,
    );
    let act = Act::new(label, id, Tone::Default, !busy);
    let wide = act_width(ui, &act);
    let mut pressed = None;
    draw_act(
        ui,
        Pos2::new(shown.max.x + 4.0, area.min.y + y),
        wide,
        &act,
        &mut pressed,
    );
    if pressed.is_some() && st.enabled {
        *disable = true;
    } else if pressed.is_some() {
        st.enabled = true;
    }
    y += 32.0 + 5.0;
    // 2. Cone mode can be chosen only before it is on, as in the original.
    let cone = "Cone mode (list directories, not patterns)";
    if choice_enabled(ui, at(y), cone, st.cone, "sparse-cone", !st.enabled).clicked() {
        st.cone = !st.cone;
    }
    y += CHOICE_SIZE + 5.0;
    // 3. The rules.
    let rect = Rect::from_min_size(at(y), Vec2::new(width, RULES_HEIGHT));
    let typing = text_area_mono(ui, rect, &mut st.rules, st.enabled, Some("sparse-rules")).has_focus();
    y += RULES_HEIGHT + 7.0;
    let hint = "One directory (cone mode) or pattern per line.";
    y += crate::patch_dialogs::line(ui, at(y), width, hint, true, None);
    error_box(ui, at(y), width, st.error.as_deref());
    typing
}

// ---------------------------------------------------------------------------------------------------------------
// Bisect
// ---------------------------------------------------------------------------------------------------------------

/// The steps: core's action, the button, its node, and the title of the operation.
const STEPS: [(&str, &str, &str, &str); 5] = [
    ("start", "Start bisect", "bisect-start", "Bisect start"),
    ("bad", "Mark current revision bad", "bisect-bad", "Mark bad"),
    ("good", "Mark current revision good", "bisect-good", "Mark good"),
    ("skip", "Skip current revision", "bisect-skip", "Skip"),
    ("stop", "Stop bisect", "bisect-stop", "Stop bisect"),
];

/// Start only outside a bisect, the others only inside one, and nothing while git works.
pub fn step_enabled(action: &str, bisecting: bool, running: bool) -> bool {
    !running && (action == "start") != bisecting
}

/// Draws the dialog; `false` once it is done. A step runs like the banner's: nothing shows unless it fails.
pub fn show_bisect(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    process: &mut crate::process_sheet::SheetState,
    out: &mut Vec<Intent>,
) -> bool {
    let bisecting = matches!(
        view.session::<StatusState>(session)
            .and_then(StatusState::repo_state),
        Some(RepoState::Bisecting)
    );
    let running = view
        .session::<gx_feature_operations::OperationsState>(session)
        .is_some_and(|operations| !operations.running().is_empty());
    let buttons = [button("Close", "dialog-ok", true, true)];
    let spec = sheet("bisect-dialog", "Bisect", "split", 320.0, &buttons);
    // The process window lies above: Escape and Enter are its own.
    gx_ui_kit::widgets::sheet::hold_keys(ctx, "bisect-dialog", process.is_open());
    let mut chosen = None;
    let outcome = show_sheet(ctx, &spec, |ui| {
        let o = ui.cursor().min;
        let width = 320.0 - SIDES;
        for (index, step) in STEPS.into_iter().enumerate() {
            let rect = Rect::from_min_size(Pos2::new(o.x, o.y + index as f32 * 40.0), Vec2::new(width, 32.0));
            let spec = NativeButton {
                label: Some(step.1),
                enabled: step_enabled(step.0, bisecting, running),
                test_id: Some(step.2),
                ..NativeButton::default()
            };
            if native_button_at(ui, rect, &spec).clicked() {
                chosen = Some(step);
            }
        }
        ui.allocate_space(Vec2::new(width, 5.0 * 40.0 - 8.0));
    });
    if let Some((action, _, _, title)) = chosen {
        crate::process_sheet::begin_quiet_above_dialogs(process, view, session, title);
        out.push(run_on(session, "history.bisect", json!({ "action": action })));
        // Start stays open for the first marks; every other step closes.
        return action == "start";
    }
    !(closed(&outcome) || outcome.enter || outcome.pressed.is_some())
}

// ---------------------------------------------------------------------------------------------------------------
// Reflog
// ---------------------------------------------------------------------------------------------------------------

const REFLOG_SIZE: Vec2 = Vec2::new(780.0, 520.0);
const REFLOG_ROW: f32 = 22.0;
/// Where the text of the three columns starts.
const SHA_X: f32 = 10.0;
const REF_X: f32 = 110.0;
const ACTION_X: f32 = 220.0;

/// The Reflog dialog.
#[derive(Clone, Debug)]
pub struct ReflogState {
    reference: String,
    /// The reference that was last asked for.
    asked: Option<String>,
    selected: Option<usize>,
    /// The row menu's corner, while it is open.
    menu: Option<Pos2>,
}

impl Default for ReflogState {
    fn default() -> Self {
        Self {
            reference: "HEAD".to_owned(),
            asked: None,
            selected: None,
            menu: None,
        }
    }
}

/// What a row's menu opens: another dialog, for this commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReflogAsk {
    CreateBranch(String),
    ResetTo(String),
}

const ROW_MENU: [(&str, &str); 3] = [
    ("copy", "Copy SHA-1"),
    ("branch", "Create a branch on this commit…"),
    ("reset", "Reset current branch to this commit…"),
];

/// Draws the dialog; `false` once it is done.
pub fn show_reflog(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut ReflogState,
    asks: &mut Vec<ReflogAsk>,
    out: &mut Vec<Intent>,
) -> bool {
    // 1. Every change of the reference asks again; the newest request wins.
    if st.asked.as_deref() != Some(st.reference.as_str()) {
        st.asked = Some(st.reference.clone());
        st.selected = None;
        out.push(run_on(
            session,
            "files.read",
            json!({ "request": { "kind": "reflog", "reference": st.reference } }),
        ));
    }
    // 2. The answer for this reference, or why there is none.
    let answer = view
        .session::<FilesState>(session)
        .and_then(|files| files.answer("reflog"))
        .filter(|a| matches!(&a.request, FileRequest::Reflog { reference } if reference.as_deref() == Some(st.reference.as_str())));
    let (entries, note) = match answer.map(|a| &a.result) {
        None => (&[][..], "Reading the reflog…"),
        Some(Err(why)) => (&[][..], why.as_str()),
        Some(Ok(Output::Reflog(list))) => (list.as_slice(), "No reflog entries."),
        Some(Ok(_)) => (&[][..], "No reflog entries."),
    };
    let menu_open = st.menu.is_some();
    let right = [Act::new("Close", "dialog-ok", Tone::Primary, true)];
    let tool = Tool {
        test_id: "reflog-dialog",
        title: "Reflog",
        icon: "book-open",
        size: REFLOG_SIZE,
        left: &[],
        right: &right,
    };
    let draw = |ui: &mut Ui, area: Rect| {
        let d = Design::of(ui.visuals().dark_mode);
        let width = area.width();
        // 3. The reference box, then the grid's heads.
        form_row(ui, area.min, width, "Reference", &mut st.reference, "reflog-ref");
        let grid = Rect::from_min_max(Pos2::new(area.min.x, area.min.y + FORM_ROW), area.max);
        let head = Rect::from_min_size(grid.min, Vec2::new(width, REFLOG_ROW));
        grid_head(
            ui,
            head,
            &[(SHA_X, "SHA-1"), (REF_X, "Ref"), (ACTION_X, "Action")],
        );
        let rows = Rect::from_min_max(head.left_bottom(), grid.max);
        if entries.is_empty() {
            let at = rows.min + Vec2::new(SHA_X, 8.0);
            words(ui, at, width - 2.0 * SHA_X, note, false, Some("reflog-empty"));
            return;
        }
        let filled = (entries.len() as f32 * REFLOG_ROW).min(rows.height());
        let paper = Rect::from_min_size(rows.min, Vec2::new(width, filled));
        ui.painter().rect_filled(paper, 0.0, d.content);
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rows));
        // 4. The rows; only those in sight are drawn.
        let font = FontId::new(12.0, weight_family(400));
        egui::ScrollArea::vertical()
            .id_salt("reflog-grid")
            .max_height(rows.height())
            .auto_shrink([false, false])
            .show_rows(ui, REFLOG_ROW, entries.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for index in range {
                    let entry = &entries[index];
                    let sha: String = entry.object_id.to_string().chars().take(10).collect();
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(width, REFLOG_ROW), egui::Sense::click());
                    gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
                    if st.selected == Some(index) {
                        ui.painter().rect_filled(rect, 4.0, d.selection);
                    }
                    let clip = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    for (x, text) in [
                        (SHA_X, sha.as_str()),
                        (REF_X, &entry.selector),
                        (ACTION_X, &entry.message),
                    ] {
                        let at = Pos2::new(rect.min.x + x, rect.center().y);
                        clip.text(at, egui::Align2::LEFT_CENTER, text, font.clone(), d.label);
                    }
                    tag(ui.ctx(), &response, Some("reflog-row"));
                    name(
                        ui.ctx(),
                        &response,
                        &format!("{sha} {} {}", entry.selector, entry.message),
                    );
                    if response.clicked() || response.secondary_clicked() {
                        st.selected = Some(index);
                    }
                    if response.secondary_clicked() {
                        st.menu = response.interact_pointer_pos();
                    }
                }
            });
    };
    let outcome = show_tool(ctx, &tool, draw, |_, _| {});
    // 5. The row's menu; its keys are its own, so the sheet's Escape does not count while it is open.
    if let (Some(at), Some(entry)) = (st.menu, st.selected.and_then(|i| entries.get(i))) {
        let id = entry.object_id.to_string();
        match row_menu(ctx, at) {
            Some("copy") => ctx.copy_text(id),
            Some("branch") => asks.push(ReflogAsk::CreateBranch(id)),
            Some("reset") => asks.push(ReflogAsk::ResetTo(id)),
            Some(_) => {}
            None => return true,
        }
        st.menu = None;
        // The other dialog takes this one's place.
        return asks.is_empty();
    }
    menu_open || !(outcome.dismissed || outcome.enter || outcome.pressed.is_some())
}

/// Draws the menu: the row chosen, an empty text when it was closed, nothing while it is open.
fn row_menu(ctx: &Context, at: Pos2) -> Option<&'static str> {
    let entries: Vec<Entry> = ROW_MENU
        .iter()
        .map(|(id, label)| {
            Entry::Row(Row {
                id: (*id).to_owned(),
                test_id: format!("reflog-menu-{id}"),
                label: (*label).to_owned(),
                lead: Lead::Check(false),
                shortcut: None,
                enabled: true,
                tooltip: None,
            })
        })
        .collect();
    let width = crate::commit_dialog::menu_width(ctx, &entries);
    let size = popover_size(width, &entries);
    let shown = popover_menu::show_placed(
        ctx,
        "reflog-menu",
        menu_origin(at, size, ctx.screen_rect().size(), None),
        Rect::from_min_size(at, Vec2::ZERO),
        width,
        &entries,
        &mut [],
        false,
        egui::Order::Debug,
    );
    match shown.chosen {
        Some(id) => ROW_MENU.iter().map(|(row, _)| *row).find(|row| *row == id),
        None if shown.close => Some(""),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_list_counts_only_while_its_box_is_ticked() {
        let mut st = CleanupState {
            paths: " src \n\nlib".to_owned(),
            exclude: "keep".to_owned(),
            ..CleanupState::default()
        };
        assert_eq!(
            st.params(false),
            json!({ "mode": "all", "directories": true, "paths": [], "exclude": [], "confirmed": false })
        );
        st.use_paths = true;
        assert_eq!(st.params(true)["paths"], json!(["src", "lib"]));
        assert_eq!(st.params(true)["exclude"], json!([]));
    }

    #[test]
    fn the_preview_says_when_there_is_nothing() {
        assert_eq!(preview_text(&[]), "Nothing to clean.");
        assert_eq!(
            preview_text(&["a".into(), "b/".into()]),
            "Would remove a\nWould remove b/"
        );
    }

    #[test]
    fn bisect_starts_outside_and_marks_inside() {
        assert!(step_enabled("start", false, false) && !step_enabled("start", true, false));
        assert!(step_enabled("bad", true, false) && !step_enabled("bad", false, false));
        assert!(!step_enabled("start", false, true) && !step_enabled("stop", true, true));
    }
}
