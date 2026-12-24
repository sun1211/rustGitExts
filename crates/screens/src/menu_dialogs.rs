//! Four dialogs that open from the menu bar: "Cleanup repository" (`CleanupDialog`), "Sparse working copy" (`SparseCheckoutDialog`),
//! "Bisect" (`BisectDialog`) and "Reflog" (`ReflogDialog`).
//!
//! Not built: the dialogs' resize corner, the Reflog's suggestions under the reference box, and working in the window behind the Reflog
//! while it is open (every sheet here is modal).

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
use gx_ui_kit::widgets::form::{choice, choice_enabled, text_area, text_area_mono, text_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::{native_button_at, NativeButton};
use gx_ui_kit::widgets::popover_menu::{self, menu_origin, popover_size, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetOutcome, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::confirm_dialog::{Answer, Asking, ConfirmState, Confirmation};
use crate::operation_dialog::{caption, error_box, fixed_body, radio, Ended, Run, BODY_GAP, CHOICE_ROW};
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

const CLEAN_WIDTH: f32 = 620.0;
const CLEAN_HEIGHT: f32 = 700.0;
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
    let buttons = [
        button("Close", "dialog-cancel", false, true),
        button("Preview", "cleanup-preview", false, !busy),
        button("Cleanup", "dialog-ok", true, !busy),
    ];
    let mut spec = sheet(
        "cleanup-dialog",
        "Cleanup repository",
        "eraser",
        CLEAN_WIDTH,
        &buttons,
    );
    spec.danger_ok = true;
    let outcome = show_sheet(ctx, &spec, |ui| {
        fixed_body(ui, CLEAN_HEIGHT, CLEAN_WIDTH - SIDES, "cleanup", |ui| {
            draw_cleanup(ui, st)
        });
    });
    if closed(&outcome) {
        return false;
    }
    // 3. Preview lists; Cleanup asks first unless the person switched that question off (settings unread: it asks).
    let pressed = outcome.pressed.as_deref();
    if !busy && pressed == Some("cleanup-preview") {
        st.previewing = Some(held.map_or(0, ResetCleanState::answers));
        out.push(run_on(session, "resetClean.cleanPreview", st.params(false)));
    } else if !busy && (pressed == Some("dialog-ok") || outcome.enter) {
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

fn draw_cleanup(ui: &mut Ui, st: &mut CleanupState) -> f32 {
    let o = ui.cursor().min;
    let width = CLEAN_WIDTH - SIDES;
    let mut y = 0.0;
    // 1. Which files.
    words(
        ui,
        o,
        width,
        "Remove untracked files from working directory",
        false,
        None,
    );
    y += LINE + 8.0;
    for (index, (_, label, id)) in MODES.into_iter().enumerate() {
        let (clicked, _) = radio(ui, Pos2::new(o.x, o.y + y), label, st.mode == index, id);
        if clicked {
            st.mode = index;
        }
        y += CHOICE_ROW + 6.0;
    }
    y += 6.0;
    // 2. The switches; a path list is off until its box is ticked.
    let tick = |ui: &mut Ui, y: f32, label: &str, on: &mut bool, id: &str| {
        if choice(ui, Pos2::new(o.x, o.y + y), label, *on, false, id).clicked() {
            *on = !*on;
        }
    };
    tick(
        ui,
        y,
        "Remove untracked directories",
        &mut st.directories,
        "cleanup-directories",
    );
    y += LINE + BODY_GAP;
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
        tick(ui, y, label, on, id);
        y += LINE + 6.0;
        let rect = Rect::from_min_size(Pos2::new(o.x, o.y + y), Vec2::new(width, 62.0));
        text_area(ui, rect, text, *on, Some(box_id));
        y += 62.0 + BODY_GAP;
    }
    // 3. The log.
    words(ui, Pos2::new(o.x, o.y + y), width, "Log:", false, None);
    y += LINE + 6.0;
    if !st.output.is_empty() {
        y += words(
            ui,
            Pos2::new(o.x, o.y + y),
            width,
            &st.output,
            true,
            Some("cleanup-output"),
        );
    }
    y
}

// ---------------------------------------------------------------------------------------------------------------
// Sparse checkout
// ---------------------------------------------------------------------------------------------------------------

const SPARSE_WIDTH: f32 = 720.0;
const SPARSE_HEIGHT: f32 = 520.0;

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
    let buttons = [
        button("Cancel", "dialog-cancel", false, true),
        button("Save", "dialog-ok", true, can),
    ];
    let spec = sheet(
        "sparse-dialog",
        "Sparse working copy",
        "list-tree",
        SPARSE_WIDTH,
        &buttons,
    );
    let mut disable = false;
    let outcome = show_sheet(ctx, &spec, |ui| {
        fixed_body(ui, SPARSE_HEIGHT, SPARSE_WIDTH - SIDES, "sparse", |ui| {
            draw_sparse(ui, st, busy, &mut disable)
        });
    });
    if closed(&outcome) {
        return false;
    }
    // 3. Save: on sets the rules (init first), off gives every file back.
    if disable && !busy {
        st.error = None;
        send(st, SparseStep::Disable, json!({ "action": "sparseDisable" }), out);
    } else if can && outcome.pressed.as_deref() == Some("dialog-ok") {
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

fn draw_sparse(ui: &mut Ui, st: &mut SparseState, busy: bool, disable: &mut bool) -> f32 {
    let o = ui.cursor().min;
    let width = SPARSE_WIDTH - SIDES;
    let at = |y: f32| Pos2::new(o.x, o.y + y);
    let intro = "Need only a small part of a large repository? Sparse checkout limits the working copy to the paths you list.";
    let mut y = words(ui, o, width, intro, false, None) + BODY_GAP;
    if !st.loaded && st.error.is_none() {
        y += words(
            ui,
            at(y),
            width,
            "Reading sparse checkout rules…",
            false,
            Some("sparse-loading"),
        ) + BODY_GAP;
    }
    // 1. Whether it is on, and the button that changes it.
    let (state, label, id, wide) = if st.enabled {
        (
            "Git sparse checkout is currently enabled.",
            "Disable for this repository",
            "sparse-disable",
            200.0,
        )
    } else {
        (
            "Git sparse checkout has not been enabled for this repository.",
            "Enable",
            "sparse-enable",
            80.0,
        )
    };
    words(ui, at(y + 6.0), width, state, false, None);
    let pressed = native_button_at(
        ui,
        Rect::from_min_size(Pos2::new(o.x + width - wide, o.y + y), Vec2::new(wide, 30.0)),
        &NativeButton {
            label: Some(label),
            height: 30.0,
            enabled: !busy,
            test_id: Some(id),
            ..NativeButton::default()
        },
    )
    .clicked();
    if pressed && st.enabled {
        *disable = true;
    } else if pressed {
        st.enabled = true;
    }
    y += 30.0 + BODY_GAP;
    // 2. Cone mode can be chosen only before it is on, as in the original.
    if choice_enabled(
        ui,
        at(y),
        "Cone mode (list directories, not patterns)",
        st.cone,
        "sparse-cone",
        !st.enabled,
    )
    .clicked()
    {
        st.cone = !st.cone;
    }
    y += LINE + BODY_GAP;
    // 3. The rules.
    let rect = Rect::from_min_size(at(y), Vec2::new(width, 190.0));
    text_area_mono(ui, rect, &mut st.rules, st.enabled, Some("sparse-rules"));
    y += 190.0 + 8.0;
    y += words(
        ui,
        at(y),
        width,
        "One directory (cone mode) or pattern per line.",
        false,
        None,
    ) + BODY_GAP;
    y + error_box(ui, at(y), width, st.error.as_deref())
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
            let rect = Rect::from_min_size(Pos2::new(o.x, o.y + index as f32 * 38.0), Vec2::new(width, 32.0));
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
        ui.allocate_space(Vec2::new(width, 5.0 * 38.0 - 6.0));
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

const REFLOG_WIDTH: f32 = 780.0;
const REFLOG_HEIGHT: f32 = 520.0;
const REFLOG_ROW: f32 = 22.0;
/// Where the Ref and Action columns start.
const REF_X: f32 = 100.0;
const ACTION_X: f32 = 210.0;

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
    let buttons = [button("Close", "dialog-ok", true, true)];
    let spec = sheet("reflog-dialog", "Reflog", "book-open", REFLOG_WIDTH, &buttons);
    let outcome = show_sheet(ctx, &spec, |ui| {
        let o = ui.cursor().min;
        let d = Design::of(ui.visuals().dark_mode);
        let width = REFLOG_WIDTH - SIDES;
        let room = REFLOG_HEIGHT - gx_ui_kit::widgets::sheet::sheet_height(0.0);
        // 3. The reference box.
        caption(ui, o, width, "Reference");
        let field = Rect::from_min_size(Pos2::new(o.x, o.y + 22.0), Vec2::new(260.0, FIELD_HEIGHT));
        text_box(ui, field, &mut st.reference, true, Some("reflog-ref"));
        let top = 22.0 + FIELD_HEIGHT + BODY_GAP;
        ui.allocate_space(Vec2::new(width, top));
        if entries.is_empty() {
            words(
                ui,
                Pos2::new(o.x, o.y + top),
                width,
                note,
                false,
                Some("reflog-empty"),
            );
            ui.allocate_space(Vec2::new(width, room - top));
            return;
        }
        // 4. The rows; only those in sight are drawn.
        let font = FontId::new(12.0, weight_family(400));
        egui::ScrollArea::vertical()
            .id_salt("reflog-grid")
            .max_height(room - top)
            .auto_shrink([false, false])
            .show_rows(ui, REFLOG_ROW, entries.len(), |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for index in range {
                    let entry = &entries[index];
                    let sha: String = entry.object_id.to_string().chars().take(10).collect();
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(width, REFLOG_ROW), egui::Sense::click());
                    if st.selected == Some(index) {
                        ui.painter().rect_filled(rect, 4.0, d.selection);
                    }
                    let clip = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    for (x, text) in [
                        (4.0, sha.as_str()),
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
    });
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
    menu_open || !(closed(&outcome) || outcome.enter || outcome.pressed.is_some())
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
