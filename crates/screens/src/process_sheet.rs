//! The process sheet (`ProgressSheet` in `dialogs/basic-dialogs.tsx`): what the Fetch, Push and Pull buttons show while git works
//! and after it finished. The rules here are pure; the drawing is [`show`].

use std::collections::BTreeSet;

use egui::{Context, FontId, Pos2, Rect, Sense, Vec2};
use gx_feature_operations::{Finished, OperationsState, Outcome};
use gx_feature_remote::{CloneResult, CloneState};
use gx_git_parsers::GitProgress;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::{token_rgba, Design};
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::over;
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, Leading, SheetSpec, Tint};

use crate::Intent;

/// The sheet's width (`width={420}`).
const WIDTH: f32 = 420.0;
/// The status line's height (11 px text, line box of the flex row).
const STATUS_HEIGHT: f32 = 15.0;
/// The gap between the status line and the log.
const BODY_GAP: f32 = 12.0;
/// The log's padding (`6px 8px`), font size and line height (1.5), radius and highest size.
const LOG_PAD: Vec2 = Vec2::new(8.0, 6.0);
const LOG_FONT: f32 = 11.0;
const LOG_LINE: f32 = 16.5;
const LOG_RADIUS: u8 = 6;
const LOG_MAX_HEIGHT: f32 = 220.0;

/// The log's rows as `white-space: pre-wrap` lays them out in a well `width` px wide: one row per line of the log, a line longer than
/// the well wraps, and a carriage return counts as a space (CSS treats U+000D like U+0020).
pub fn log_rows(ctx: &Context, log: &str, width: f32) -> Vec<String> {
    let mut rows = Vec::new();
    for line in log.lines() {
        // 1. A carriage return (git's progress lines rewrite themselves with one) is a space, as the browser shows it.
        let line = line.replace('\r', " ");
        // 2. The line wraps at the well's width; a blank line is a row of its own.
        let galley =
            ctx.fonts(|fonts| fonts.layout(line, FontId::monospace(LOG_FONT), egui::Color32::BLACK, width));
        if galley.rows.is_empty() {
            rows.push(String::new());
        }
        rows.extend(galley.rows.iter().map(egui::epaint::text::Row::text));
    }
    rows
}

/// What the sheet shows about its operation.
#[derive(Clone, Debug, PartialEq)]
pub enum ProcessState {
    /// Running, with the newest progress line git printed (if any).
    Running(Option<GitProgress>),
    /// Ended.
    Done(Finished),
}

/// A running operation as far as the sheet cares.
#[derive(Clone, Debug, PartialEq)]
pub struct RunningView {
    pub id: String,
    pub progress: Option<GitProgress>,
}

/// How the status line is coloured (`.process-succeeded`, `.process-failed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineTone {
    Plain,
    Success,
    Danger,
}

/// The title as the design words it (`progress-title.ts`): the first matching pattern wins, otherwise the name and an ellipsis.
pub fn progress_title(label: &str) -> String {
    // 1. The specific forms come before the bare verbs.
    for (prefix, with_rest, bare) in [
        ("Push tag ", "Pushing tag {}…", ""),
        ("Push ", "Pushing to {}…", "Pushing…"),
        ("Pull ", "Pulling from {}…", "Pulling…"),
    ] {
        if label == prefix.trim_end() && !bare.is_empty() {
            return bare.to_owned();
        }
        if let Some(rest) = label.strip_prefix(prefix) {
            if !rest.is_empty() {
                return with_rest.replace("{}", rest);
            }
        }
    }
    // 2. Fetch has two fixed phrases before its "from <remote>" form.
    match label {
        "Fetch and prune all" => return "Fetching and pruning all remotes…".to_owned(),
        "Fetch all" => return "Fetching all remotes…".to_owned(),
        "Fetch" => return "Fetching…".to_owned(),
        "Clone" => return "Cloning…".to_owned(),
        _ => {}
    }
    if let Some(rest) = label.strip_prefix("Fetch ") {
        return format!("Fetching from {rest}…");
    }
    // 3. No known verb: the name and the ellipsis of work in progress.
    format!("{label}…")
}

/// The glyph that leads the title (`getOperationIcon`): push, pull or fetch, clone, otherwise a waiting badge.
pub fn operation_icon(label: &str) -> &'static str {
    let lower = label.to_lowercase();
    if lower.contains("push") {
        "push"
    } else if lower.contains("pull") || lower.contains("fetch") {
        "pull-fetch"
    } else if lower.contains("clone") {
        "clone"
    } else {
        "status-waiting"
    }
}

/// The one status line and its tone (`renderProgressStatus`, `renderResultStatus`).
pub fn status_line(state: &ProcessState) -> (String, LineTone) {
    match state {
        // 1. Running: git's own words once it printed a progress line, otherwise a plain "Working…".
        ProcessState::Running(Some(progress)) => (format_progress(progress), LineTone::Plain),
        ProcessState::Running(None) => ("Working…".to_owned(), LineTone::Plain),
        // 2. Ended: how it went.
        ProcessState::Done(done) => match done.outcome {
            Outcome::Succeeded => ("Done".to_owned(), LineTone::Success),
            Outcome::Cancelled => ("Stopped".to_owned(), LineTone::Plain),
            Outcome::Failed | Outcome::Blocked => {
                (format!("Failed (exit code {})", done.exit_code), LineTone::Danger)
            }
        },
    }
}

/// "Writing objects: 62% (186/300)", or "Receiving: 5%" without counts.
fn format_progress(progress: &GitProgress) -> String {
    match (progress.current, progress.total) {
        (Some(current), Some(total)) => {
            format!("{}: {}% ({current}/{total})", progress.stage, progress.percent)
        }
        _ => format!("{}: {}%", progress.stage, progress.percent),
    }
}

/// The title icon's tint (`getProcessTone`): accent while running, success when it succeeded, danger otherwise.
pub fn tint_of(state: &ProcessState) -> Tint {
    match state {
        ProcessState::Running(_) => Tint::Accent,
        ProcessState::Done(done) if done.outcome == Outcome::Succeeded => Tint::Success,
        ProcessState::Done(_) => Tint::Danger,
    }
}

/// What the log shows (`getRawOutput`): once ended, stdout and stderr with text, one per line; nothing while running (the live
/// output is not read yet).
pub fn log_text(state: &ProcessState) -> String {
    match state {
        ProcessState::Running(_) => String::new(),
        ProcessState::Done(done) => [done.stdout.as_str(), done.stderr.as_str()]
            .into_iter()
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

/// The operation the sheet follows: one whose id was not known when the sheet opened. A running one wins; a finished one is the
/// newest of those; with neither the press has not reached the operations queue yet, which reads as running.
pub fn follow(known: &BTreeSet<String>, running: &[RunningView], finished: &[Finished]) -> ProcessState {
    if let Some(live) = running.iter().find(|r| !known.contains(&r.id)) {
        return ProcessState::Running(live.progress.clone());
    }
    match finished.iter().rev().find(|f| !known.contains(&f.id)) {
        Some(done) => ProcessState::Done(done.clone()),
        None => ProcessState::Running(None),
    }
}

/// What a clone's sheet shows: the clone is running until a result newer than the one the sheet opened with (`known` ended clones)
/// exists; then that result. A clone has no repository, so no operation of a session: its state is the app-wide [`CloneState`].
pub fn clone_process(known: u64, completed: u64, last: Option<&CloneResult>) -> ProcessState {
    // 1. Nothing newer than what the sheet opened with: the press may not even have reached the kernel yet, which reads as running.
    if completed <= known {
        return ProcessState::Running(None);
    }
    // 2. A newer result: how it ended, with git's words as the log (a stopped clone has none).
    match last {
        Some(result) => ProcessState::Done(Finished {
            id: "clone".to_owned(),
            label: "Clone".to_owned(),
            outcome: if result.ok {
                Outcome::Succeeded
            } else if result.cancelled {
                Outcome::Cancelled
            } else {
                Outcome::Failed
            },
            exit_code: result.exit_code,
            stdout: String::new(),
            stderr: result.message.clone(),
        }),
        None => ProcessState::Running(None),
    }
}

/// What a quiet sheet does with the state of its operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuietStep {
    /// Nothing is drawn: the operation still runs.
    Hidden,
    /// The operation ended without a failure: the sheet is forgotten and nothing was shown.
    Dismiss,
    /// Draw the sheet.
    Show,
}

/// A quiet operation (`ui.operations.run` without `showOutput`) shows nothing while it runs and when it succeeds; only a failure opens
/// the process window with the output (`reportFailure`), and a stopped one only says so in a toast (not built, so nothing is shown).
pub fn quiet_step(quiet: bool, process: &ProcessState) -> QuietStep {
    // 1. A sheet that is not quiet always shows.
    if !quiet {
        return QuietStep::Show;
    }
    match process {
        // 2. Still running: nothing yet.
        ProcessState::Running(_) => QuietStep::Hidden,
        // 3. Ended: a failure shows its output; success and a stop leave nothing to say.
        ProcessState::Done(done) => match done.outcome {
            Outcome::Failed | Outcome::Blocked => QuietStep::Show,
            Outcome::Succeeded | Outcome::Cancelled => QuietStep::Dismiss,
        },
    }
}

/// How long a quiet sheet waits for its operation to show up in the queue before it gives up: a command that core refused starts no
/// operation, and a sheet nobody can see must not wait for it for ever (the same 5 s as the Refresh's wait).
pub const QUIET_WAIT: f64 = 5.0;

/// Whether a quiet sheet stops waiting: no operation of its own was ever seen and `waited` seconds have passed.
pub fn gave_up(seen_operation: bool, waited: f64) -> bool {
    !seen_operation && waited >= QUIET_WAIT
}

/// UI state of the process sheet.
#[derive(Clone, Debug)]
pub struct SheetState {
    open: Option<Open>,
    /// "Hide details" is showing: the log is visible (`usePersistedState("process.details", true)`).
    pub details: bool,
}

impl Default for SheetState {
    fn default() -> Self {
        Self {
            open: None,
            details: true,
        }
    }
}

/// An open sheet: the operation's label and the operations that existed when it opened.
#[derive(Clone, Debug)]
struct Open {
    label: String,
    known: BTreeSet<String>,
    /// The operation was started from a dialog that stays open (Prune in the Remotes dialog): the sheet goes over it.
    above_dialogs: bool,
    /// How many clones had ended when a clone's sheet opened (0 for the sheets of a repository's operations).
    clones_ended: u64,
    /// Nothing shows unless the operation fails ([`quiet_step`]).
    quiet: bool,
    /// The time of the first frame that looked for the operation (set by [`show`]), for [`gave_up`].
    looked_since: Option<f64>,
}

impl SheetState {
    /// Whether the sheet is showing.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// Opens the sheet for the operation `label` that a press is about to start: every operation that exists now is not its own.
pub fn begin(state: &mut SheetState, view: &ReadView<'_>, session: SessionId, label: &str) {
    begin_with(state, view, session, label, false, false);
}

/// [`begin`] for an operation that shows nothing unless it fails (Cherry pick and Revert: `ui.operations.run` without `showOutput`).
pub fn begin_quiet(state: &mut SheetState, view: &ReadView<'_>, session: SessionId, label: &str) {
    begin_with(state, view, session, label, false, true);
}

/// [`begin`] for an operation started from a dialog that stays open: the sheet dims and blocks that dialog too.
pub fn begin_above_dialogs(state: &mut SheetState, view: &ReadView<'_>, session: SessionId, label: &str) {
    begin_with(state, view, session, label, true, false);
}

/// [`begin_quiet`] for an operation started from a dialog that stays open (the File history menu's Revert and Cherry pick): nothing shows
/// unless it fails, and then the sheet dims and blocks that dialog too.
pub fn begin_quiet_above_dialogs(
    state: &mut SheetState,
    view: &ReadView<'_>,
    session: SessionId,
    label: &str,
) {
    begin_with(state, view, session, label, true, true);
}

fn begin_with(
    state: &mut SheetState,
    view: &ReadView<'_>,
    session: SessionId,
    label: &str,
    above_dialogs: bool,
    quiet: bool,
) {
    let known = view
        .session::<OperationsState>(session)
        .map(|ops| {
            ops.running()
                .iter()
                .map(|r| r.id.clone())
                .chain(ops.finished().iter().map(|f| f.id.clone()))
                .collect()
        })
        .unwrap_or_default();
    state.open = Some(Open {
        label: label.to_owned(),
        known,
        above_dialogs,
        clones_ended: 0,
        quiet,
        looked_since: None,
    });
}

/// Opens the sheet for the clone `label` that a press is about to start: every clone that ended by now is not its own.
pub fn begin_clone(state: &mut SheetState, view: &ReadView<'_>, label: &str) {
    state.open = Some(Open {
        label: label.to_owned(),
        known: BTreeSet::new(),
        above_dialogs: false,
        clones_ended: view.slice::<CloneState>().map_or(0, CloneState::completed),
        quiet: false,
        looked_since: None,
    });
}

/// Draws the sheet when one is open and applies what the user did: Close, the close control, Escape and Enter (once ended) close
/// it, the toggle shows or hides the log, Stop cancels what runs.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    let Some(open) = state.open.clone() else {
        return;
    };
    // 1. What the operation is doing now.
    let (running, finished) = view.session::<OperationsState>(session).map_or_else(
        || (Vec::new(), Vec::new()),
        |ops| {
            (
                ops.running()
                    .iter()
                    .map(|r| RunningView {
                        id: r.id.clone(),
                        progress: r.live().progress,
                    })
                    .collect::<Vec<_>>(),
                ops.finished().iter().cloned().collect::<Vec<_>>(),
            )
        },
    );
    let process = follow(&open.known, &running, &finished);
    // A quiet sheet stays out of sight until the operation fails, and is forgotten when it ends well.
    match quiet_step(open.quiet, &process) {
        QuietStep::Hidden => {
            // 1. Nothing of its own in the queue for a while: the command was refused, there is nothing to wait for.
            let now = ctx.input(|i| i.time);
            let since = match state.open.as_mut() {
                Some(sheet) => *sheet.looked_since.get_or_insert(now),
                None => now,
            };
            let seen = running.iter().any(|r| !open.known.contains(&r.id));
            if gave_up(seen, now - since) {
                state.open = None;
                return;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }
        QuietStep::Dismiss => {
            state.open = None;
            return;
        }
        QuietStep::Show => {}
    }
    // The Stop button cancels the repository's operation.
    let stop = Intent::Run {
        id: "operations.cancel".to_owned(),
        params: serde_json::Value::Null,
        repo: Some(session.0),
    };
    draw_sheet(ctx, state, &open, &process, stop, out);
}

/// Draws the sheet of a clone when one is open (it lives in the window, not in a screen: the new repository opens behind it) and applies
/// what the user did; Stop cancels the clone.
pub fn show_clone(ctx: &Context, view: &ReadView<'_>, state: &mut SheetState, out: &mut Vec<Intent>) {
    let Some(open) = state.open.clone() else {
        return;
    };
    let clone = view.slice::<CloneState>();
    let process = clone_process(
        open.clones_ended,
        clone.map_or(0, CloneState::completed),
        clone.and_then(CloneState::last),
    );
    // The Stop button cancels the clone in flight (there is no repository to name).
    let stop = Intent::run("remote.cancelClone", serde_json::Value::Null);
    draw_sheet(ctx, state, &open, &process, stop, out);
}

/// The sheet itself: title and body for `process`, Stop (running) or Close (ended) below, and what the person did with them.
fn draw_sheet(
    ctx: &Context,
    state: &mut SheetState,
    open: &Open,
    process: &ProcessState,
    stop_intent: Intent,
    out: &mut Vec<Intent>,
) {
    let running_now = matches!(process, ProcessState::Running(_));
    // 2. The sheet: running has Stop, ended has Close.
    let title = progress_title(&open.label);
    let stop = [FooterButton {
        label: "Stop",
        test_id: "process-stop",
        primary: false,
        enabled: true,
    }];
    let close = [FooterButton {
        label: "Close",
        test_id: "dialog-ok",
        primary: true,
        enabled: true,
    }];
    let toggle_label = if state.details {
        "Hide details"
    } else {
        "Show details"
    };
    let spec = SheetSpec {
        test_id: "process-dialog",
        title: &title,
        icon: operation_icon(&open.label),
        tint: tint_of(process),
        width: WIDTH,
        leading: Some(Leading {
            test_id: "process-details-toggle",
            label: toggle_label,
            open: state.details,
            check: None,
        }),
        buttons: if running_now { &stop } else { &close },
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: open.above_dialogs,
    };
    let dark = ctx.style().visuals.dark_mode;
    let details = state.details;
    let outcome = show_sheet(ctx, &spec, |ui| draw_body(ui, dark, process, details));
    // What the user did.
    if outcome.leading {
        state.details = !state.details;
    }
    let ended = !running_now;
    let closes = outcome.close
        || outcome.escape
        || (ended && outcome.enter)
        || outcome.pressed.as_deref() == Some("dialog-ok");
    if closes {
        state.open = None;
    }
    if outcome.pressed.as_deref() == Some("process-stop") {
        out.push(stop_intent);
    }
}

/// The body: the status line and, when details are on, the log in its quiet well.
fn draw_body(ui: &mut egui::Ui, dark: bool, process: &ProcessState, details: bool) {
    let d = Design::of(dark);
    let width = ui.max_rect().width();
    // 1. The status line, 11 px.
    let (text, tone) = status_line(process);
    let ink = match tone {
        LineTone::Plain => d.label_2,
        LineTone::Success => d.success,
        LineTone::Danger => d.danger,
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, STATUS_HEIGHT), Sense::hover());
    tag(ui.ctx(), &response, Some("process-status"));
    name(ui.ctx(), &response, &text);
    let galley = ui
        .painter()
        .layout_no_wrap(text, FontId::new(11.0, weight_family(400)), ink);
    // No `TEXT_NUDGE_Y`: picture 017 has "Done" 0.92 px lower than the standard placement puts it (`ui_s9_04`).
    ui.painter().galley(
        Pos2::new(rect.min.x, rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
    if !details {
        return;
    }
    // 2. The log: padding 6/8, 11 px monospace at 1.5 line height, on `--diff-gutter-bg`; empty it is just its padding.
    ui.add_space(BODY_GAP);
    let log = log_text(process);
    let rows = log_rows(ui.ctx(), &log, width - 2.0 * LOG_PAD.x);
    let height = (2.0 * LOG_PAD.y + rows.len() as f32 * LOG_LINE).min(LOG_MAX_HEIGHT);
    let (well, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    tag(ui.ctx(), &response, Some("process-output"));
    name(ui.ctx(), &response, &log);
    let fill = token_rgba(dark, "diff-gutter-bg").map_or(d.window, |layer| over(d.window, layer));
    ui.painter()
        .rect_filled(well, egui::CornerRadius::same(LOG_RADIUS), fill);
    let clip = Rect::from_min_max(well.min, well.max);
    let painter = ui.painter().with_clip_rect(clip);
    for (index, line) in rows.iter().enumerate() {
        painter.text(
            Pos2::new(
                well.min.x + LOG_PAD.x,
                well.min.y + LOG_PAD.y + index as f32 * LOG_LINE + LOG_LINE / 2.0,
            ),
            egui::Align2::LEFT_CENTER,
            line.as_str(),
            FontId::monospace(LOG_FONT),
            d.label_2,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_feature_operations::{Finished, Outcome};
    use gx_git_parsers::GitProgress;
    use std::collections::BTreeSet;

    fn finished(id: &str, outcome: Outcome, exit_code: i32, stdout: &str, stderr: &str) -> Finished {
        Finished {
            id: id.to_owned(),
            label: "Fetch".to_owned(),
            outcome,
            exit_code,
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
        }
    }

    /// Spec (`runOperation` / `reportFailure` in `app-context.tsx`): without `showOutput` nothing shows while the operation runs or when it
    /// succeeded or was stopped; a failure (or a refused start) shows the process window; a sheet that is not quiet always shows.
    #[test]
    fn a_quiet_sheet_opens_only_for_a_failure() {
        let ended = |outcome| ProcessState::Done(finished("1", outcome, 1, "", "boom"));
        assert_eq!(quiet_step(true, &ProcessState::Running(None)), QuietStep::Hidden);
        assert_eq!(quiet_step(true, &ended(Outcome::Succeeded)), QuietStep::Dismiss);
        assert_eq!(quiet_step(true, &ended(Outcome::Cancelled)), QuietStep::Dismiss);
        assert_eq!(quiet_step(true, &ended(Outcome::Failed)), QuietStep::Show);
        assert_eq!(quiet_step(true, &ended(Outcome::Blocked)), QuietStep::Show);
        for state in [
            ProcessState::Running(None),
            ended(Outcome::Succeeded),
            ended(Outcome::Failed),
        ] {
            assert_eq!(quiet_step(false, &state), QuietStep::Show);
        }
    }

    /// A quiet sheet that never sees an operation of its own gives up after 5 s; one that sees it keeps waiting however long it runs.
    #[test]
    fn a_quiet_sheet_gives_up_only_when_no_operation_ever_showed_up() {
        assert!(!gave_up(false, 4.9));
        assert!(gave_up(false, 5.0));
        assert!(gave_up(false, 60.0));
        assert!(!gave_up(true, 60.0));
    }

    /// The rows `log_rows` makes for `log` in a well of `width` px, with the real fonts.
    fn rows_of(log: &str, width: f32) -> Vec<String> {
        let ctx = egui::Context::default();
        gx_ui_kit::fonts::install(&ctx);
        let mut rows = Vec::new();
        let _ = ctx.run(Default::default(), |ctx| rows = log_rows(ctx, log, width));
        rows
    }

    /// Spec (`.process-output { white-space: pre-wrap }`): a long line wraps inside the well instead of running out of it, and nothing is
    /// lost by the wrapping; short lines stay one row each; a carriage return is a space; an empty log has no rows.
    #[test]
    fn the_log_wraps_long_lines_and_keeps_short_ones() {
        let sentence = "fatal: destination path '/work/copy' already exists and is not an empty directory because git says so. ".repeat(3);
        let rows = rows_of(sentence.trim_end(), 200.0);
        assert!(
            rows.len() >= 4,
            "a 300 character line in 200 px is one row: {rows:?}"
        );
        let joined: String = rows.concat();
        assert_eq!(
            joined.split_whitespace().collect::<Vec<_>>(),
            sentence.split_whitespace().collect::<Vec<_>>()
        );
        assert_eq!(
            rows_of("one\ntwo\n", 200.0),
            vec!["one".to_owned(), "two".to_owned()]
        );
        assert_eq!(rows_of("a\rb", 200.0), vec!["a b".to_owned()]);
        assert_eq!(rows_of("", 200.0), Vec::<String>::new());
        // A blank line in the middle is a row of its own, as in a `<pre>`.
        assert_eq!(
            rows_of("a\n\nb", 200.0),
            vec!["a".to_owned(), String::new(), "b".to_owned()]
        );
    }

    fn clone_result(ok: bool, cancelled: bool, exit_code: i32, message: &str) -> CloneResult {
        CloneResult {
            path: "/work/copy".to_owned(),
            ok,
            cancelled,
            message: message.to_owned(),
            exit_code,
        }
    }

    /// Spec (`runWithProcessWindow`): the sheet is there at once and "running" until the clone settles; an older clone's result (one that
    /// ended before the sheet opened) is not this clone's, whatever it was.
    #[test]
    fn a_clone_runs_until_a_newer_result_exists() {
        let old = clone_result(false, false, 128, "fatal: old");
        assert_eq!(clone_process(3, 3, None), ProcessState::Running(None));
        assert_eq!(clone_process(3, 3, Some(&old)), ProcessState::Running(None));
        // A counter that is ahead but no result (cannot happen) still reads as running rather than inventing one.
        assert_eq!(clone_process(3, 4, None), ProcessState::Running(None));
    }

    /// Spec (`renderResultStatus`, `getRawOutput`): a clone that ended says "Done" / "Failed (exit code N)" / "Stopped" and the log is
    /// git's words.
    #[test]
    fn a_clone_that_ended_says_how_it_went_with_git_s_words() {
        let worked = clone_result(true, false, 0, "Cloning into 'copy'...\n");
        let done = clone_process(0, 1, Some(&worked));
        assert_eq!(status_line(&done), ("Done".to_owned(), LineTone::Success));
        assert_eq!(log_text(&done), "Cloning into 'copy'...\n");
        assert_eq!(tint_of(&done), Tint::Success);
        let refused = clone_result(false, false, 128, "fatal: destination path 'copy' already exists");
        let failed = clone_process(1, 2, Some(&refused));
        assert_eq!(
            status_line(&failed),
            ("Failed (exit code 128)".to_owned(), LineTone::Danger)
        );
        assert_eq!(log_text(&failed), "fatal: destination path 'copy' already exists");
        assert_eq!(tint_of(&failed), Tint::Danger);
        let stopped = clone_process(0, 1, Some(&clone_result(false, true, -1, "")));
        assert_eq!(status_line(&stopped), ("Stopped".to_owned(), LineTone::Plain));
        assert_eq!(log_text(&stopped), "");
    }

    /// `progress-title.ts` PATTERNS: the title words the operation ("Fetch" → "Fetching…"); anything else gains an ellipsis.
    #[test]
    fn the_title_words_the_operation() {
        for (label, title) in [
            ("Fetch", "Fetching…"),
            ("Fetch all", "Fetching all remotes…"),
            ("Fetch and prune all", "Fetching and pruning all remotes…"),
            ("Fetch origin", "Fetching from origin…"),
            ("Push", "Pushing…"),
            ("Push origin/main", "Pushing to origin/main…"),
            ("Push tag v1", "Pushing tag v1…"),
            ("Pull", "Pulling…"),
            ("Pull origin/main", "Pulling from origin/main…"),
            ("Clone", "Cloning…"),
            ("Stash", "Stash…"),
        ] {
            assert_eq!(progress_title(label), title, "{label}");
        }
    }

    /// `getOperationIcon`: push, pull/fetch and clone have their own glyph; anything else a waiting badge.
    #[test]
    fn the_icon_follows_the_verb() {
        assert_eq!(operation_icon("Push origin/main"), "push");
        assert_eq!(operation_icon("Fetch"), "pull-fetch");
        assert_eq!(operation_icon("Pull"), "pull-fetch");
        assert_eq!(operation_icon("Clone"), "clone");
        assert_eq!(operation_icon("Stash"), "status-waiting");
    }

    /// `renderResultStatus` / `renderProgressStatus`: the one status line, its tone (CSS `.process-succeeded` / `.process-failed`).
    #[test]
    fn the_status_line_says_how_it_went() {
        let ok = ProcessState::Done(finished("op-1", Outcome::Succeeded, 0, "", ""));
        assert_eq!(status_line(&ok), ("Done".to_owned(), LineTone::Success));
        let failed = ProcessState::Done(finished("op-1", Outcome::Failed, 128, "", "fatal"));
        assert_eq!(
            status_line(&failed),
            ("Failed (exit code 128)".to_owned(), LineTone::Danger)
        );
        let stopped = ProcessState::Done(finished("op-1", Outcome::Cancelled, 143, "", ""));
        assert_eq!(status_line(&stopped), ("Stopped".to_owned(), LineTone::Plain));
        assert_eq!(
            status_line(&ProcessState::Running(None)),
            ("Working…".to_owned(), LineTone::Plain)
        );
    }

    /// `formatProgress`: git's own words, the percentage and the counts when it printed them.
    #[test]
    fn the_running_line_quotes_gits_progress() {
        let with_counts = GitProgress {
            stage: "Writing objects".to_owned(),
            percent: 62,
            current: Some(186),
            total: Some(300),
        };
        assert_eq!(
            status_line(&ProcessState::Running(Some(with_counts))).0,
            "Writing objects: 62% (186/300)"
        );
        let bare = GitProgress {
            stage: "Receiving".to_owned(),
            percent: 5,
            current: None,
            total: None,
        };
        assert_eq!(status_line(&ProcessState::Running(Some(bare))).0, "Receiving: 5%");
    }

    /// `getProcessTone`: accent while running, success when it succeeded, danger for everything else.
    #[test]
    fn the_icon_is_tinted_by_how_it_went() {
        assert_eq!(
            tint_of(&ProcessState::Running(None)),
            gx_ui_kit::widgets::sheet::Tint::Accent
        );
        let ok = ProcessState::Done(finished("op-1", Outcome::Succeeded, 0, "", ""));
        assert_eq!(tint_of(&ok), gx_ui_kit::widgets::sheet::Tint::Success);
        let stopped = ProcessState::Done(finished("op-1", Outcome::Cancelled, 143, "", ""));
        assert_eq!(tint_of(&stopped), gx_ui_kit::widgets::sheet::Tint::Danger);
    }

    /// `getRawOutput`: stdout and stderr together, only the parts that have text, one per line.
    #[test]
    fn the_log_joins_what_git_wrote() {
        let both = ProcessState::Done(finished("op-1", Outcome::Succeeded, 0, "a\n", "b\n"));
        assert_eq!(log_text(&both), "a\n\nb\n");
        let quiet = ProcessState::Done(finished("op-1", Outcome::Succeeded, 0, "  \n", ""));
        assert_eq!(log_text(&quiet), "");
        assert_eq!(log_text(&ProcessState::Running(None)), "");
    }

    /// The sheet follows the operation its press started: one whose id was not known when it opened; a running one first.
    #[test]
    fn the_sheet_follows_the_operation_it_started() {
        let known: BTreeSet<String> = ["op-1".to_owned()].into();
        let old = finished("op-1", Outcome::Succeeded, 0, "", "");
        let new = finished("op-2", Outcome::Failed, 1, "", "x");
        // Nothing new yet: the press has not reached the operations queue.
        assert_eq!(
            follow(&known, &[], std::slice::from_ref(&old)),
            ProcessState::Running(None)
        );
        // Finished: the new one, not the old one.
        assert_eq!(
            follow(&known, &[], &[old.clone(), new.clone()]),
            ProcessState::Done(new)
        );
        // Running and not finished: still running.
        let running = [RunningView {
            id: "op-3".to_owned(),
            progress: None,
        }];
        assert_eq!(follow(&known, &running, &[old]), ProcessState::Running(None));
    }
}
