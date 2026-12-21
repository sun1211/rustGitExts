//! The process sheet (`ProgressSheet` in `dialogs/basic-dialogs.tsx`): what the Fetch, Push and Pull buttons show while git works
//! and after it finished. The rules here are pure; the drawing is [`show`].

use std::collections::BTreeSet;

use egui::{Context, FontId, Pos2, Rect, Sense, Vec2};
use gx_feature_operations::{Finished, OperationsState, Outcome};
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
}

impl SheetState {
    /// Whether the sheet is showing.
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// Opens the sheet for the operation `label` that a press is about to start: every operation that exists now is not its own.
pub fn begin(state: &mut SheetState, view: &ReadView<'_>, session: SessionId, label: &str) {
    begin_with(state, view, session, label, false);
}

/// [`begin`] for an operation started from a dialog that stays open: the sheet dims and blocks that dialog too.
pub fn begin_above_dialogs(state: &mut SheetState, view: &ReadView<'_>, session: SessionId, label: &str) {
    begin_with(state, view, session, label, true);
}

fn begin_with(
    state: &mut SheetState,
    view: &ReadView<'_>,
    session: SessionId,
    label: &str,
    above_dialogs: bool,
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
        tint: tint_of(&process),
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
    let outcome = show_sheet(ctx, &spec, |ui| draw_body(ui, dark, &process, details));
    // 3. What the user did.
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
        out.push(Intent::Run {
            id: "operations.cancel".to_owned(),
            params: serde_json::Value::Null,
            repo: Some(session.0),
        });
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
    let lines = log.lines().count().max(usize::from(!log.is_empty()));
    let height = (2.0 * LOG_PAD.y + lines as f32 * LOG_LINE).min(LOG_MAX_HEIGHT);
    let (well, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    tag(ui.ctx(), &response, Some("process-output"));
    name(ui.ctx(), &response, &log);
    let fill = token_rgba(dark, "diff-gutter-bg").map_or(d.window, |layer| over(d.window, layer));
    ui.painter()
        .rect_filled(well, egui::CornerRadius::same(LOG_RADIUS), fill);
    let clip = Rect::from_min_max(well.min, well.max);
    let painter = ui.painter().with_clip_rect(clip);
    for (index, line) in log.lines().enumerate() {
        painter.text(
            Pos2::new(
                well.min.x + LOG_PAD.x,
                well.min.y + LOG_PAD.y + index as f32 * LOG_LINE + LOG_LINE / 2.0,
            ),
            egui::Align2::LEFT_CENTER,
            line,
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
