//! The in-progress banner under the toolbar (spec: `browse/banners.tsx` `RepoStateBannerView`, `getTone`, `getIcon`, `getMessage`,
//! `getDetail`, `getStepText`, `getActions`, `useBannerRunner`; `browse/commands.tsx` `continueOperation`, `abortOperation`,
//! `skipOperation`; `skins/mac.css` `.ui-banner`): while a merge, rebase, cherry-pick, revert or mailbox apply is under way the strip says
//! so and offers Resolve…, Continue, Skip (rebase and mailbox only) and Abort. It reads the repository's state, so it shows the moment
//! git leaves the repository in the middle of an operation, whoever started it.
//!
//! A bisect has its own banner (P7-05; `bisect-banner`): the good, current and bad dots, "Bisect in progress — mark the checked-out
//! revision, or pick one in the list." and the buttons Good, Bad, Skip and Stop bisect, which mark the checked-out revision.
//!
//! The rules here are pure and tested from the spec; the drawing comes after them.

use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use gx_feature_status::StatusState;
use gx_git_model::models::repo_state::{has_unresolved_conflicts, RepoState};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::{token_rgba, Design};
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::{
    button_auto_width, native_button_at, paint_icon_at, NativeButton, TEXT_NUDGE_Y,
};

use crate::confirm_dialog::{Answer, Asking, ConfirmState, Confirmation};
use crate::operation_dialog::{newest_operation, Run};
use crate::process_sheet::{self, SheetState};
use crate::Intent;

/// `.ui-banner` (mac skin) and `.ui-button-sm`, in points: 10 px above and below the row, 12 px at the sides, a 1 px border, the 15 px
/// icon, 9 px between the parts, 6 px between the buttons, the buttons 26 px high with 11 px at their sides.
const PAD_Y: f32 = 10.0;
const PAD_X: f32 = 12.0;
const BORDER: f32 = 1.0;
const ICON: f32 = 15.0;
const GAP: f32 = 9.0;
const BUTTON_GAP: f32 = 6.0;
const BUTTON_HEIGHT: f32 = 26.0;
const BUTTON_PAD: f32 = 11.0;
const FONT: f32 = 12.5;
/// The text's line height (`line-height: 1.35` of the page).
const LINE: f32 = 16.875;
const RADIUS: u8 = 8;
/// Names the abort question so the banner can take its answer.
const TOKEN: &str = "repo-banner-abort";

/// The bisect's dot strip (`.bisect-progress`, `.bisect-dot`, `.bisect-progress-line` of the mac skin): three 9 px dots (good, current with
/// a 3 px halo, bad) joined by two 20 x 2 lines, 4 px between the parts, and 10 px between the strip and the message.
const DOT: f32 = 9.0;
const LINE_WIDTH: f32 = 20.0;
const LINE_HEIGHT: f32 = 2.0;
const STRIP_GAP: f32 = 4.0;
const HALO: f32 = 3.0;
const PROGRESS_WIDTH: f32 = 3.0 * DOT + 2.0 * LINE_WIDTH + 4.0 * STRIP_GAP;
const PROGRESS_GAP: f32 = 10.0;

/// The operation the banner is about (`Operation` in `commands.tsx`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Merge,
    Rebase,
    CherryPick,
    Revert,
    /// A mailbox apply (`git am`).
    Am,
    /// A bisect (its banner has no Resolve, Continue or Abort).
    Bisect,
}

impl Operation {
    /// The word the original puts in its titles and questions (`Abort ${operation}`).
    pub fn word(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
            Self::Am => "am",
            Self::Bisect => "bisect",
        }
    }
}

/// The banner's tone (`getTone`; the mac skin's: conflicts are the danger tone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Danger,
}

/// A button of the banner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Resolve,
    Continue,
    Skip,
    Abort,
    /// The bisect banner's buttons (`bisect-good`, `bisect-bad`, `bisect-skip`, `bisect-stop`).
    BisectGood,
    BisectBad,
    BisectSkip,
    BisectStop,
}

impl Kind {
    /// The button's id suffix (`banner-resolve`, …) and its label.
    pub fn id(self) -> &'static str {
        match self {
            Self::Resolve => "resolve",
            Self::Continue => "continue",
            Self::Skip => "skip",
            Self::Abort => "abort",
            Self::BisectGood => "bisect-good",
            Self::BisectBad => "bisect-bad",
            Self::BisectSkip => "bisect-skip",
            Self::BisectStop => "bisect-stop",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Resolve => "Resolve…",
            Self::Continue => "Continue",
            Self::Skip => "Skip",
            Self::Abort => "Abort",
            Self::BisectGood => "Good",
            Self::BisectBad => "Bad",
            Self::BisectSkip => "Skip",
            Self::BisectStop => "Stop bisect",
        }
    }
}

/// One button with whether it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Action {
    pub kind: Kind,
    pub disabled: bool,
}

/// What the banner shows for a repository state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    pub operation: Operation,
    pub tone: Tone,
    pub icon: &'static str,
    /// The bold lead ("Merge in progress") and what follows the dash.
    pub lead: String,
    pub detail: &'static str,
    pub actions: Vec<Action>,
    /// The node's test id (`repo-state-banner`, or `bisect-banner`).
    pub test_id: &'static str,
    /// The good, current and bad dots before the text (the bisect banner).
    pub progress: bool,
}

/// The bisect's banner (`kind === "bisecting"` of `RepoStateBannerView`).
fn bisect_spec() -> Spec {
    Spec {
        operation: Operation::Bisect,
        tone: Tone::Info,
        icon: "information",
        lead: "Bisect in progress".to_owned(),
        detail: "mark the checked-out revision, or pick one in the list.",
        actions: [
            Kind::BisectGood,
            Kind::BisectBad,
            Kind::BisectSkip,
            Kind::BisectStop,
        ]
        .into_iter()
        .map(|kind| Action {
            kind,
            disabled: false,
        })
        .collect(),
        test_id: "bisect-banner",
        progress: true,
    }
}

/// The banner of `state`, or none: a clean repository shows nothing, and a bisect has its own.
pub fn spec_of(state: Option<RepoState>) -> Option<Spec> {
    // 1. Nothing read yet and a clean repository show no banner; a bisect shows its own.
    let state = state?;
    let operation = match state {
        RepoState::Clean => return None,
        RepoState::Bisecting => return Some(bisect_spec()),
        RepoState::Merging { .. } => Operation::Merge,
        RepoState::Rebasing { .. } | RepoState::RebasingInteractive { .. } => Operation::Rebase,
        RepoState::CherryPicking { .. } => Operation::CherryPick,
        RepoState::Reverting { .. } => Operation::Revert,
        RepoState::ApplyingMailbox { .. } => Operation::Am,
    };
    let conflicts = has_unresolved_conflicts(state);
    // 2. Conflicts are the danger tone with the error badge; an operation that is only paused is information (`getTone`, `getIcon`).
    let (tone, icon) = if conflicts {
        (Tone::Danger, "status-badge-error")
    } else {
        (Tone::Info, "information")
    };
    // 3. The words: the bold lead (a rebase says which step it is on, when git said how many there are), then what to do.
    let lead = match state {
        RepoState::Rebasing { step, total, .. } | RepoState::RebasingInteractive { step, total, .. }
            if total > 0 =>
        {
            format!("Rebase in progress (step {step} of {total})")
        }
        _ => lead_of(operation).to_owned(),
    };
    let detail = if conflicts {
        "there are unresolved merge conflicts. Resolve them before continuing."
    } else {
        "continue when you are ready, or abort to go back."
    };
    // 4. The buttons: only Continue waits for the conflicts; Skip exists for a rebase and a mailbox apply.
    let mut actions = vec![
        Action {
            kind: Kind::Resolve,
            disabled: false,
        },
        Action {
            kind: Kind::Continue,
            disabled: conflicts,
        },
    ];
    if matches!(operation, Operation::Rebase | Operation::Am) {
        actions.push(Action {
            kind: Kind::Skip,
            disabled: false,
        });
    }
    actions.push(Action {
        kind: Kind::Abort,
        disabled: false,
    });
    Some(Spec {
        operation,
        tone,
        icon,
        lead,
        detail,
        actions,
        test_id: "repo-state-banner",
        progress: false,
    })
}

/// The bold lead of an operation without a step count (`getMessage`).
fn lead_of(operation: Operation) -> &'static str {
    match operation {
        Operation::Merge => "Merge in progress",
        Operation::Rebase => "Rebase in progress",
        Operation::CherryPick => "Cherry-pick in progress",
        Operation::Revert => "Revert in progress",
        Operation::Am => "Applying patches (git am)",
        Operation::Bisect => "Bisect in progress",
    }
}

/// The command id a press sends, per operation (`continueFor`, `abortFor`, `skip`).
pub fn command_of(operation: Operation, kind: Kind) -> Option<&'static str> {
    use Kind::{Abort, BisectBad, BisectGood, BisectSkip, BisectStop, Continue, Resolve, Skip};
    use Operation::{Am, Bisect, CherryPick, Merge, Rebase, Revert};
    Some(match (operation, kind) {
        // The bisect's buttons are one command with an action (`params_of`); the other buttons are not the bisect's.
        (Bisect, BisectGood | BisectBad | BisectSkip | BisectStop) => "history.bisect",
        (Bisect, _) | (_, BisectGood | BisectBad | BisectSkip | BisectStop) => return None,
        // Resolve… opens the resolver: no command. Only a rebase and a mailbox apply have a skip (`skipOperation`).
        (_, Resolve) | (Merge | CherryPick | Revert, Skip) => return None,
        (Merge, Continue) => "history.mergeContinue",
        (Merge, Abort) => "history.mergeAbort",
        (Rebase, Continue) => "history.rebaseContinue",
        (Rebase, Skip) => "history.rebaseSkip",
        (Rebase, Abort) => "history.rebaseAbort",
        (CherryPick, Continue) => "history.cherryPickContinue",
        (CherryPick, Abort) => "history.cherryPickAbort",
        (Revert, Continue) => "history.revertContinue",
        (Revert, Abort) => "history.revertAbort",
        (Am, Continue) => "history.applyMailboxContinue",
        (Am, Skip) => "history.applyMailboxSkip",
        (Am, Abort) => "history.applyMailboxAbort",
    })
}

/// The question before an abort (`abortOperation`): title, question, message and the OK button's label.
pub fn abort_question(operation: Operation) -> (String, String, String, String) {
    let word = operation.word();
    (
        format!("Abort {word}"),
        format!("Abort the {word}?"),
        format!("The {word} in progress is stopped and the work done so far in it is discarded."),
        format!("Abort {word}"),
    )
}

/// The title the operation's process sheet and failure carry (`run("Continue merge", …)`).
pub fn run_label(operation: Operation, kind: Kind) -> String {
    let word = operation.word();
    match kind {
        // `commands.bisectGood()` and the others title their operations themselves.
        Kind::BisectGood => "Mark good".to_owned(),
        Kind::BisectBad => "Mark bad".to_owned(),
        Kind::BisectSkip => "Skip revision".to_owned(),
        Kind::BisectStop => "Stop bisect".to_owned(),
        // `Skip (${operation})`: the parenthesis is the original's.
        Kind::Skip => format!("Skip ({word})"),
        other => format!("{} {word}", other.label().trim_end_matches('…')),
    }
}

/// What a button sends with its command: nothing for the merge, rebase and the like; the action for the bisect's buttons (`history.bisect`
/// marks the checked-out revision when it is given no commit).
pub fn params_of(kind: Kind) -> serde_json::Value {
    match kind {
        Kind::BisectGood => serde_json::json!({ "action": "good" }),
        Kind::BisectBad => serde_json::json!({ "action": "bad" }),
        Kind::BisectSkip => serde_json::json!({ "action": "skip" }),
        Kind::BisectStop => serde_json::json!({ "action": "stop" }),
        Kind::Resolve | Kind::Continue | Kind::Skip | Kind::Abort => serde_json::json!({}),
    }
}

/// The parameters and the title of a bisect mark from the grid's menu (`commands.bisectGood(id)`, `bisectBad(id)`, `bisectSkip()`,
/// `bisectStop()`): good and bad name the clicked commit, skip and stop name none.
pub fn bisect_call(action: &str, revision: Option<&str>) -> (serde_json::Value, &'static str) {
    let label = match action {
        "start" => "Bisect start",
        "good" => "Mark good",
        "bad" => "Mark bad",
        "skip" => "Skip revision",
        _ => "Stop bisect",
    };
    // 1. Only a mark of a commit carries it; without one git marks the checked-out revision.
    let params = match (action, revision) {
        ("good" | "bad", Some(revision)) => serde_json::json!({ "action": action, "revision": revision }),
        _ => serde_json::json!({ "action": action }),
    };
    (params, label)
}

/// The label of a button while its operation runs: "Continue…" on the one that was pressed (`getRunningLabel`).
pub fn running_label(kind: Kind, running: Option<Kind>) -> String {
    if running == Some(kind) {
        // `${spec.label}…`: the original appends the ellipsis even to a label that has one ("Resolve……" is never shown: it never runs).
        return format!("{}…", kind.label());
    }
    kind.label().to_owned()
}

/// What a press of a banner button asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    /// "Resolve…": the resolver opens.
    Resolve,
    /// Continue and Skip (and the bisect's buttons): the command runs at once, its process window quiet unless it fails.
    Send {
        command: &'static str,
        label: String,
        params: serde_json::Value,
    },
    /// Abort: the question comes first.
    Ask(Operation),
}

/// What pressing `kind` does while `running` is the button whose operation still goes (`withRunner`, `useBannerRunner`): nothing when a
/// button is disabled or another one is running (single flight: a double click or an Abort while Continue runs must not start twice).
pub fn press_of(spec: &Spec, running: Option<Kind>, kind: Kind) -> Option<Press> {
    // 1. The button must exist for this operation, be on, and nothing else may be running.
    let action = spec.actions.iter().find(|a| a.kind == kind)?;
    if action.disabled || running.is_some() {
        return None;
    }
    // 2. Resolve… opens a dialog, Abort asks, the others send their command.
    match kind {
        Kind::Resolve => Some(Press::Resolve),
        Kind::Abort => Some(Press::Ask(spec.operation)),
        Kind::Continue
        | Kind::Skip
        | Kind::BisectGood
        | Kind::BisectBad
        | Kind::BisectSkip
        | Kind::BisectStop => Some(Press::Send {
            command: command_of(spec.operation, kind)?,
            label: run_label(spec.operation, kind),
            params: params_of(kind),
        }),
    }
}

/// A button as drawn: its label (with the ellipsis while it runs) and whether it takes presses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub kind: Kind,
    pub label: String,
    pub enabled: bool,
}

/// The buttons of `spec` while `running` is going (`withRunner`): every one is off while any runs.
pub fn shown(spec: &Spec, running: Option<Kind>) -> Vec<Shown> {
    spec.actions
        .iter()
        .map(|a| Shown {
            kind: a.kind,
            label: running_label(a.kind, running),
            enabled: !a.disabled && running.is_none(),
        })
        .collect()
}

/// Whether the single-flight lock still holds: while the question is open, and from the command being sent until its operation ended
/// or `gave_up` (core refused the command, so no operation will ever come: the buttons must not stay off for ever).
pub fn still_locked(asking: bool, ended: bool, gave_up: bool) -> bool {
    asking || !(ended || gave_up)
}

/// The height of a banner whose text is `text_height` high (`.ui-banner` on the mac skin: 10 px above and below, a 1 px border, the
/// 26 px small buttons in the row).
pub fn banner_height(text_height: f32) -> f32 {
    text_height.max(BUTTON_HEIGHT) + 2.0 * PAD_Y + 2.0 * BORDER
}

/// Where the parts of one banner row sit across `width` when the buttons take `actions_width`: the icon's left edge, the text's left
/// edge and width, the buttons' left edge (offsets from the banner's left edge).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Columns {
    pub icon_x: f32,
    pub text_x: f32,
    pub text_width: f32,
    pub actions_x: f32,
}

pub fn columns(width: f32, actions_width: f32) -> Columns {
    let icon_x = BORDER + PAD_X;
    let text_x = icon_x + ICON + GAP;
    let actions_x = width - BORDER - PAD_X - actions_width;
    Columns {
        icon_x,
        text_x,
        text_width: actions_x - GAP - text_x,
        actions_x,
    }
}

/// What the banner remembers between frames.
#[derive(Clone, Debug, Default)]
pub struct BannerState {
    /// A button the menu bar asked for; it is pressed when the banner shows it enabled.
    pub menu_press: Option<Kind>,
    /// The button whose operation is still going: every button waits for it (`useBannerRunner`).
    running: Option<Kind>,
    /// The abort question is open for this operation.
    asking: Option<Operation>,
    /// The operation that was sent, to be told when it ended.
    run: Run,
    /// The newest operation that existed when the command was sent: a newer one is the command's own.
    after: u64,
    /// When the command was sent (seconds of the window clock), for giving up on a command core refused.
    sent_at: f64,
    /// "Resolve…" was pressed: the window opens the resolver and clears this.
    pub resolve_asked: bool,
}

/// The two dialogs the banner talks to: the abort question and the process window of what it sends.
pub struct Dialogs<'a> {
    pub confirm: &'a mut ConfirmState,
    pub sheet: &'a mut SheetState,
}

/// Sends `command` as an operation of its own (`what` is the command and the title of its process window): the window shows nothing
/// unless the operation fails (`ui.operations.run`).
fn send(
    state: &mut BannerState,
    view: &ReadView<'_>,
    session: SessionId,
    (sheet, now): (&mut SheetState, f64),
    what: (&str, &str, serde_json::Value),
    out: &mut Vec<Intent>,
) {
    let (command, label, params) = what;
    process_sheet::begin_quiet(sheet, view, session, label);
    state.run.start(view, session);
    state.after = newest_operation(view, session);
    state.sent_at = now;
    out.push(Intent::Run {
        id: command.to_owned(),
        params,
        repo: Some(session.0),
    });
}

/// Moves forward what the banner waits for: the answer to the abort question, then the operation that was sent.
fn follow(
    ctx: &egui::Context,
    state: &mut BannerState,
    view: &ReadView<'_>,
    session: SessionId,
    dialogs: &mut Dialogs<'_>,
    now: f64,
    out: &mut Vec<Intent>,
) {
    // 1. The question: yes sends the abort (its own quiet process window), no frees the buttons.
    if let Some(operation) = state.asking {
        match dialogs.confirm.take_answer(TOKEN) {
            Some(Answer::Yes) => {
                state.asking = None;
                if let Some(command) = command_of(operation, Kind::Abort) {
                    let label = run_label(operation, Kind::Abort);
                    send(
                        state,
                        view,
                        session,
                        (&mut *dialogs.sheet, now),
                        (command, &label, params_of(Kind::Abort)),
                        out,
                    );
                }
            }
            Some(Answer::No) => {
                state.asking = None;
                state.running = None;
            }
            None => {}
        }
    }
    // 2. The operation: the buttons stay off until it ended (or, for a command core refused, until no operation showed up).
    if state.running.is_some() {
        let ended = state.run.settle(view, session).is_some();
        let seen = newest_operation(view, session) > state.after;
        let gave_up = state.asking.is_none() && process_sheet::gave_up(seen, now - state.sent_at);
        if state.asking.is_none() && !still_locked(false, ended, gave_up) {
            state.running = None;
            state.run = Run::default();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

/// A token colour with its alpha, as the CSS writes it.
fn token_colour(dark: bool, token: &str) -> Color32 {
    token_rgba(dark, token).map_or(Color32::TRANSPARENT, |c| {
        Color32::from_rgba_unmultiplied(c.r, c.g, c.b, (c.a * 255.0).round() as u8)
    })
}

/// The bold lead and the plain rest of the message, laid out in `width`.
fn lay_out_message(ui: &Ui, spec: &Spec, colour: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    // `<b>{lead}</b> — {detail}`: the lead in the semi-bold face, the rest regular.
    for (text, weight) in [(spec.lead.as_str(), 600_u16), (" — ", 400), (spec.detail, 400)] {
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: FontId::new(FONT, weight_family(weight)),
                color: colour,
                line_height: Some(LINE),
                ..egui::TextFormat::default()
            },
        );
    }
    ui.painter().layout_job(job)
}

/// Draws the bisect's strip with its left edge at `origin.x` and its middle at `origin.y`: good (green), current (accent, in its halo), bad
/// (red), the lines between them in the strong separator colour. The strip and each dot are nodes, so their places can be read.
fn paint_progress(ui: &Ui, d: &Design, origin: Pos2) {
    let painter = ui.painter();
    let mut x = origin.x;
    let dots = [d.success, d.accent, d.danger];
    for (index, colour) in dots.into_iter().enumerate() {
        let dot = Rect::from_min_size(Pos2::new(x, origin.y - DOT / 2.0), Vec2::splat(DOT));
        // The current dot's `box-shadow: 0 0 0 3px` is a ring of the tint round it, painted under the dot.
        if index == 1 {
            painter.circle_filled(dot.center(), DOT / 2.0 + HALO, d.accent_tint);
        }
        painter.circle_filled(dot.center(), DOT / 2.0, colour);
        let response = ui.interact(dot, ui.id().with(("bisect-dot", index)), Sense::hover());
        tag(ui.ctx(), &response, Some("bisect-dot"));
        x += DOT;
        // A line and its gaps follow the first two dots.
        if index < 2 {
            x += STRIP_GAP;
            let line = Rect::from_min_size(
                Pos2::new(x, origin.y - LINE_HEIGHT / 2.0),
                Vec2::new(LINE_WIDTH, LINE_HEIGHT),
            );
            painter.rect_filled(line, 0.0, d.separator_strong);
            x += LINE_WIDTH + STRIP_GAP;
        }
    }
    let strip = Rect::from_min_size(
        Pos2::new(origin.x, origin.y - DOT / 2.0),
        Vec2::new(PROGRESS_WIDTH, DOT),
    );
    let response = ui.interact(strip, ui.id().with("bisect-progress"), Sense::hover());
    tag(ui.ctx(), &response, Some("bisect-progress"));
}

/// Draws the banner under the toolbar when an operation is in progress, takes what it was asked, and returns the height it took (0 when
/// there is nothing to show): the window's body starts under it.
pub fn show(
    ui: &mut Ui,
    view: &ReadView<'_>,
    session: SessionId,
    state: &mut BannerState,
    dialogs: &mut Dialogs<'_>,
    top_left: Pos2,
    out: &mut Vec<Intent>,
) -> f32 {
    // The banner is as wide as the window it sits in.
    let width = ui.max_rect().width();
    let now = ui.ctx().input(|i| i.time);
    follow(ui.ctx(), state, view, session, dialogs, now, out);
    // 1. What the repository is in the middle of, read from its state (so a merge started elsewhere shows too).
    let repo_state = view
        .session::<StatusState>(session)
        .and_then(StatusState::repo_state);
    let Some(spec) = spec_of(repo_state) else {
        return 0.0;
    };
    let d = Design::of(ui.visuals().dark_mode);
    let (text_colour, fill, border) = match spec.tone {
        Tone::Danger => (
            d.danger,
            d.danger_tint,
            token_colour(ui.visuals().dark_mode, "danger-border"),
        ),
        Tone::Info => (d.accent_strong, d.accent_tint, Color32::TRANSPARENT),
    };
    // 2. The buttons first: their width decides how much the text gets.
    let buttons = shown(&spec, state.running);
    let ids: Vec<String> = buttons
        .iter()
        .map(|b| format!("banner-{}", b.kind.id()))
        .collect();
    let specs: Vec<NativeButton<'_>> = buttons
        .iter()
        .zip(&ids)
        .map(|(b, id)| NativeButton {
            label: Some(&b.label),
            height: BUTTON_HEIGHT,
            font_size: 13.0,
            padding_x: BUTTON_PAD,
            enabled: b.enabled,
            test_id: Some(id),
            ..NativeButton::default()
        })
        .collect();
    let widths: Vec<f32> = specs.iter().map(|s| button_auto_width(ui, s)).collect();
    let actions_width = widths.iter().sum::<f32>() + BUTTON_GAP * widths.len().saturating_sub(1) as f32;
    let cols = columns(width, actions_width);
    // 3. The text, wrapped in its column (less the dot strip and its margin when there is one); the row is as high as the taller of the
    //    text and the buttons.
    let strip = if spec.progress {
        PROGRESS_WIDTH + PROGRESS_GAP
    } else {
        0.0
    };
    let galley = lay_out_message(ui, &spec, text_colour, cols.text_width - strip);
    let height = banner_height(galley.size().y);
    let rect = Rect::from_min_size(top_left, Vec2::new(width, height));
    // 4. The box: the tint over the window, the border, the 8 px corners.
    let radius = CornerRadius::same(RADIUS);
    ui.painter().rect_filled(rect, radius, d.window);
    ui.painter().rect_filled(rect, radius, fill);
    ui.painter()
        .rect_stroke(rect, radius, Stroke::new(BORDER, border), StrokeKind::Inside);
    let middle = rect.center().y;
    paint_icon_at(
        ui,
        spec.icon,
        Pos2::new(rect.min.x + cols.icon_x, middle),
        ICON,
        text_colour,
    );
    ui.painter().galley(
        Pos2::new(
            rect.min.x + cols.text_x + strip,
            middle - galley.size().y / 2.0 + TEXT_NUDGE_Y,
        ),
        galley,
        text_colour,
    );
    if spec.progress {
        paint_progress(ui, &d, Pos2::new(rect.min.x + cols.text_x, middle));
    }
    // 5. The node a test and a screen reader read, then the buttons, left to right.
    let node = ui.interact(rect, ui.id().with(spec.test_id), Sense::hover());
    tag(ui.ctx(), &node, Some(spec.test_id));
    name(ui.ctx(), &node, &format!("{} — {}", spec.lead, spec.detail));
    let mut x = rect.min.x + cols.actions_x;
    let mut pressed = None;
    for ((button, spec_of_button), width) in buttons.iter().zip(&specs).zip(&widths) {
        let at = Rect::from_min_size(
            Pos2::new(x, middle - BUTTON_HEIGHT / 2.0),
            Vec2::new(*width, BUTTON_HEIGHT),
        );
        if native_button_at(ui, at, spec_of_button).clicked() {
            pressed = Some(button.kind);
        }
        x += width + BUTTON_GAP;
    }
    // The menu bar's press: only a button that is there and enabled.
    if let Some(kind) = state.menu_press.take() {
        pressed = pressed.or_else(|| {
            buttons
                .iter()
                .find(|b| b.kind == kind && b.enabled)
                .map(|b| b.kind)
        });
    }
    // 6. What the press asks for.
    if let Some(kind) = pressed.and_then(|k| press_of(&spec, state.running, k).map(|p| (k, p))) {
        apply(state, view, session, dialogs, now, kind, out);
    }
    height
}

/// Carries out a press.
fn apply(
    state: &mut BannerState,
    view: &ReadView<'_>,
    session: SessionId,
    dialogs: &mut Dialogs<'_>,
    now: f64,
    (kind, press): (Kind, Press),
    out: &mut Vec<Intent>,
) {
    match press {
        // Resolve… is no operation: the window opens the resolver, and no button waits.
        Press::Resolve => state.resolve_asked = true,
        Press::Send {
            command,
            label,
            params,
        } => {
            state.running = Some(kind);
            send(
                state,
                view,
                session,
                (&mut *dialogs.sheet, now),
                (command, &label, params),
                out,
            );
        }
        // The question comes first; the buttons wait while it is open (the original's click promise is pending until the answer).
        Press::Ask(operation) => {
            let (_title, question, message, ok_label) = abort_question(operation);
            state.running = Some(kind);
            state.asking = Some(operation);
            dialogs.confirm.ask(Confirmation {
                question,
                message,
                ok_label,
                cancel_label: "Cancel".to_owned(),
                danger: true,
                asking: Asking::Always,
                on_ok: Vec::new(),
                token: Some(TOKEN),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn merging(has_conflicts: bool) -> Option<RepoState> {
        Some(RepoState::Merging { has_conflicts })
    }

    fn kinds(spec: &Spec) -> Vec<Kind> {
        spec.actions.iter().map(|a| a.kind).collect()
    }

    /// Spec (`RepoStateBannerView`: `repoState === undefined || kind === "clean"` → nothing; bisecting has the bisect banner).
    #[test]
    fn a_clean_repository_and_an_unread_state_show_no_banner() {
        assert_eq!(spec_of(None), None);
        assert_eq!(spec_of(Some(RepoState::Clean)), None);
    }

    /// Spec (`RepoStateBannerView`, `kind === "bisecting"`): an info banner `bisect-banner` with the information icon, the dot strip
    /// (`renderBisectMessage`), "**Bisect in progress** — mark the checked-out revision, or pick one in the list." and the actions Good, Bad,
    /// Skip and Stop bisect (ids `bisect-good`, `bisect-bad`, `bisect-skip`, `bisect-stop`), all on.
    #[test]
    fn a_bisect_has_its_own_banner() {
        let bisect = spec_of(Some(RepoState::Bisecting)).expect("a bisect shows a banner");
        assert_eq!(bisect.test_id, "bisect-banner");
        assert_eq!(bisect.tone, Tone::Info);
        assert_eq!(bisect.icon, "information");
        assert!(bisect.progress, "the good, current and bad dots");
        assert_eq!(bisect.lead, "Bisect in progress");
        assert_eq!(
            bisect.detail,
            "mark the checked-out revision, or pick one in the list."
        );
        assert_eq!(
            kinds(&bisect),
            [
                Kind::BisectGood,
                Kind::BisectBad,
                Kind::BisectSkip,
                Kind::BisectStop
            ]
        );
        assert!(bisect.actions.iter().all(|a| !a.disabled));
        let shown_labels: Vec<String> = shown(&bisect, None).into_iter().map(|b| b.label).collect();
        assert_eq!(shown_labels, ["Good", "Bad", "Skip", "Stop bisect"]);
        let ids: Vec<&str> = bisect.actions.iter().map(|a| a.kind.id()).collect();
        assert_eq!(ids, ["bisect-good", "bisect-bad", "bisect-skip", "bisect-stop"]);
        // The other banners have neither the strip nor the bisect's id.
        let merge = spec(RepoState::Merging { has_conflicts: false });
        assert_eq!(merge.test_id, "repo-state-banner");
        assert!(!merge.progress);
    }

    /// Spec (`commands.bisectGood()` etc.): a press sends `history.bisect` with its action and the operation's own title
    /// (`run("Mark good", …)`, `run("Mark bad", …)`, `run("Skip revision", …)`, `run("Stop bisect", …)`); the banner marks the checked-out
    /// revision, so it names no commit.
    #[test]
    fn the_bisect_buttons_send_their_action() {
        let bisect = spec(RepoState::Bisecting);
        for (kind, action, label) in [
            (Kind::BisectGood, "good", "Mark good"),
            (Kind::BisectBad, "bad", "Mark bad"),
            (Kind::BisectSkip, "skip", "Skip revision"),
            (Kind::BisectStop, "stop", "Stop bisect"),
        ] {
            assert_eq!(
                press_of(&bisect, None, kind),
                Some(Press::Send {
                    command: "history.bisect",
                    label: label.to_owned(),
                    params: serde_json::json!({ "action": action }),
                }),
                "{kind:?}"
            );
        }
        // While one runs, none can be pressed (`withRunner`), and the running one says so.
        assert_eq!(press_of(&bisect, Some(Kind::BisectGood), Kind::BisectBad), None);
        assert_eq!(running_label(Kind::BisectGood, Some(Kind::BisectGood)), "Good…");
    }

    /// Spec (`commands.bisectGood(id)`, `bisectSkip()`): the grid menu's marks name the clicked commit, skip and stop name none; the run
    /// carries the same titles as the banner's.
    #[test]
    fn a_menu_mark_names_its_commit_for_good_and_bad_only() {
        assert_eq!(
            bisect_call("good", Some("abc")),
            (
                serde_json::json!({ "action": "good", "revision": "abc" }),
                "Mark good"
            )
        );
        assert_eq!(
            bisect_call("bad", Some("abc")),
            (
                serde_json::json!({ "action": "bad", "revision": "abc" }),
                "Mark bad"
            )
        );
        assert_eq!(
            bisect_call("skip", Some("abc")),
            (serde_json::json!({ "action": "skip" }), "Skip revision")
        );
        assert_eq!(
            bisect_call("stop", None),
            (serde_json::json!({ "action": "stop" }), "Stop bisect")
        );
    }

    /// Spec (`.bisect-progress`, `.bisect-dot` 9 px, `.bisect-progress-line` 20 x 2, `gap: 4px`, `margin-right: 10px`): three dots and two
    /// lines in a row of 83 points, 10 points before the text; the message column loses that much.
    #[test]
    fn the_dot_strip_is_eighty_three_points_with_ten_before_the_text() {
        assert_eq!(PROGRESS_WIDTH, 3.0 * 9.0 + 2.0 * 20.0 + 4.0 * 4.0);
        assert_eq!(PROGRESS_WIDTH, 83.0);
        assert_eq!(PROGRESS_WIDTH + PROGRESS_GAP, 93.0);
    }

    /// Spec (`getMessage`, `getDetail`, `getStepText`): the bold lead per operation, the step of a rebase, the detail by conflicts.
    #[test]
    fn the_message_names_the_operation_and_what_to_do() {
        let lead = |state| spec_of(Some(state)).unwrap().lead;
        assert_eq!(
            lead(RepoState::Merging { has_conflicts: false }),
            "Merge in progress"
        );
        assert_eq!(
            lead(RepoState::CherryPicking { has_conflicts: false }),
            "Cherry-pick in progress"
        );
        assert_eq!(
            lead(RepoState::Reverting { has_conflicts: false }),
            "Revert in progress"
        );
        assert_eq!(
            lead(RepoState::ApplyingMailbox { has_conflicts: false }),
            "Applying patches (git am)"
        );
        // A rebase says which step it is on, for both kinds, and says nothing when the total is not known.
        assert_eq!(
            lead(RepoState::Rebasing {
                step: 2,
                total: 4,
                has_conflicts: false
            }),
            "Rebase in progress (step 2 of 4)"
        );
        assert_eq!(
            lead(RepoState::RebasingInteractive {
                step: 1,
                total: 3,
                has_conflicts: true
            }),
            "Rebase in progress (step 1 of 3)"
        );
        assert_eq!(
            lead(RepoState::Rebasing {
                step: 0,
                total: 0,
                has_conflicts: false
            }),
            "Rebase in progress"
        );
        // The detail depends on conflicts only.
        let spec = spec_of(merging(true)).unwrap();
        assert_eq!(
            spec.detail,
            "there are unresolved merge conflicts. Resolve them before continuing."
        );
        let spec = spec_of(merging(false)).unwrap();
        assert_eq!(spec.detail, "continue when you are ready, or abort to go back.");
    }

    /// Spec (`getTone`, `getIcon` on the mac skin): conflicts are the danger tone with the error badge, anything else the info tone.
    #[test]
    fn conflicts_are_the_danger_tone_and_the_rest_is_info() {
        let with = spec_of(merging(true)).unwrap();
        assert_eq!((with.tone, with.icon), (Tone::Danger, "status-badge-error"));
        let without = spec_of(merging(false)).unwrap();
        assert_eq!((without.tone, without.icon), (Tone::Info, "information"));
    }

    /// Spec (`getActions`): Resolve…, Continue (off while conflicts remain), Skip for a rebase and a mailbox apply only, Abort.
    #[test]
    fn the_buttons_per_operation_and_continue_waits_for_the_conflicts() {
        let cases = [
            (
                RepoState::Merging { has_conflicts: true },
                vec![Kind::Resolve, Kind::Continue, Kind::Abort],
            ),
            (
                RepoState::CherryPicking { has_conflicts: true },
                vec![Kind::Resolve, Kind::Continue, Kind::Abort],
            ),
            (
                RepoState::Reverting { has_conflicts: true },
                vec![Kind::Resolve, Kind::Continue, Kind::Abort],
            ),
            (
                RepoState::Rebasing {
                    step: 1,
                    total: 2,
                    has_conflicts: true,
                },
                vec![Kind::Resolve, Kind::Continue, Kind::Skip, Kind::Abort],
            ),
            (
                RepoState::RebasingInteractive {
                    step: 1,
                    total: 2,
                    has_conflicts: true,
                },
                vec![Kind::Resolve, Kind::Continue, Kind::Skip, Kind::Abort],
            ),
            (
                RepoState::ApplyingMailbox { has_conflicts: true },
                vec![Kind::Resolve, Kind::Continue, Kind::Skip, Kind::Abort],
            ),
        ];
        for (state, expected) in cases {
            let spec = spec_of(Some(state)).unwrap();
            assert_eq!(kinds(&spec), expected, "{state:?}");
            // Only Continue waits for the conflicts.
            for action in &spec.actions {
                assert_eq!(
                    action.disabled,
                    action.kind == Kind::Continue,
                    "{state:?} {:?}",
                    action.kind
                );
            }
        }
        // With the conflicts settled, Continue is on.
        let spec = spec_of(merging(false)).unwrap();
        assert!(spec.actions.iter().all(|a| !a.disabled));
    }

    /// Spec (`id`, `label` of `getActions`; `testId` is `banner-<id>`).
    #[test]
    fn the_buttons_are_named_as_the_original_names_them() {
        assert_eq!(
            [Kind::Resolve, Kind::Continue, Kind::Skip, Kind::Abort].map(|k| (k.id(), k.label())),
            [
                ("resolve", "Resolve…"),
                ("continue", "Continue"),
                ("skip", "Skip"),
                ("abort", "Abort")
            ]
        );
    }

    /// Spec (`continueFor`, `abortFor`, `skipOperation`): each operation has its own commands; only a rebase and a mailbox apply skip.
    #[test]
    fn each_operation_has_its_own_commands() {
        use Kind::{Abort, Continue, Resolve, Skip};
        use Operation::{Am, CherryPick, Merge, Rebase, Revert};
        for (op, cont, abort, skip) in [
            (Merge, "history.mergeContinue", "history.mergeAbort", None),
            (
                Rebase,
                "history.rebaseContinue",
                "history.rebaseAbort",
                Some("history.rebaseSkip"),
            ),
            (
                CherryPick,
                "history.cherryPickContinue",
                "history.cherryPickAbort",
                None,
            ),
            (Revert, "history.revertContinue", "history.revertAbort", None),
            (
                Am,
                "history.applyMailboxContinue",
                "history.applyMailboxAbort",
                Some("history.applyMailboxSkip"),
            ),
        ] {
            assert_eq!(command_of(op, Continue), Some(cont), "{op:?}");
            assert_eq!(command_of(op, Abort), Some(abort), "{op:?}");
            assert_eq!(command_of(op, Skip), skip, "{op:?}");
            // Resolve opens a dialog; it is no command.
            assert_eq!(command_of(op, Resolve), None, "{op:?}");
        }
    }

    /// Spec (`abortOperation`'s `confirm`; `run` titles): the words of the question and of the operation's title.
    #[test]
    fn the_abort_question_and_the_titles_use_the_operations_word() {
        assert_eq!(
            abort_question(Operation::Merge),
            (
                "Abort merge".to_owned(),
                "Abort the merge?".to_owned(),
                "The merge in progress is stopped and the work done so far in it is discarded.".to_owned(),
                "Abort merge".to_owned()
            )
        );
        assert_eq!(abort_question(Operation::CherryPick).1, "Abort the cherry-pick?");
        assert_eq!(abort_question(Operation::Am).3, "Abort am");
        assert_eq!(run_label(Operation::Merge, Kind::Continue), "Continue merge");
        assert_eq!(run_label(Operation::Rebase, Kind::Abort), "Abort rebase");
        assert_eq!(run_label(Operation::Rebase, Kind::Skip), "Skip (rebase)");
        assert_eq!(run_label(Operation::Am, Kind::Skip), "Skip (am)");
    }

    /// Spec (`getRunningLabel`): the pressed button reads "<label>…"; the others keep theirs.
    #[test]
    fn the_pressed_button_shows_an_ellipsis_while_it_runs() {
        assert_eq!(running_label(Kind::Continue, Some(Kind::Continue)), "Continue…");
        assert_eq!(running_label(Kind::Abort, Some(Kind::Continue)), "Abort");
        assert_eq!(running_label(Kind::Continue, None), "Continue");
    }

    fn spec(state: RepoState) -> Spec {
        spec_of(Some(state)).unwrap()
    }

    /// Spec (`withRunner`): a press means its button's job; Resolve opens the resolver, Abort asks first.
    #[test]
    fn a_press_means_the_buttons_job() {
        let spec = spec(RepoState::Rebasing {
            step: 1,
            total: 2,
            has_conflicts: false,
        });
        assert_eq!(press_of(&spec, None, Kind::Resolve), Some(Press::Resolve));
        assert_eq!(
            press_of(&spec, None, Kind::Continue),
            Some(Press::Send {
                command: "history.rebaseContinue",
                label: "Continue rebase".to_owned(),
                params: serde_json::json!({})
            })
        );
        assert_eq!(
            press_of(&spec, None, Kind::Skip),
            Some(Press::Send {
                command: "history.rebaseSkip",
                label: "Skip (rebase)".to_owned(),
                params: serde_json::json!({})
            })
        );
        assert_eq!(
            press_of(&spec, None, Kind::Abort),
            Some(Press::Ask(Operation::Rebase))
        );
    }

    /// Spec (`disabled: spec.disabled === true || isBusy`): a disabled Continue sends nothing, and a button the operation does not
    /// have (Skip of a merge) cannot be pressed.
    #[test]
    fn a_disabled_or_missing_button_does_nothing() {
        let conflicted = spec(RepoState::Merging { has_conflicts: true });
        assert_eq!(press_of(&conflicted, None, Kind::Continue), None);
        assert_eq!(press_of(&conflicted, None, Kind::Skip), None);
        // Resolve and Abort still work with conflicts.
        assert_eq!(press_of(&conflicted, None, Kind::Resolve), Some(Press::Resolve));
        assert_eq!(
            press_of(&conflicted, None, Kind::Abort),
            Some(Press::Ask(Operation::Merge))
        );
    }

    /// Spec (`useBannerRunner`): while one operation runs no button starts another, Resolve… included.
    #[test]
    fn nothing_starts_while_one_button_runs() {
        let spec = spec(RepoState::Merging { has_conflicts: false });
        for kind in [Kind::Resolve, Kind::Continue, Kind::Abort] {
            assert_eq!(press_of(&spec, Some(Kind::Continue), kind), None, "{kind:?}");
        }
        let shown = shown(&spec, Some(Kind::Continue));
        assert!(shown.iter().all(|s| !s.enabled));
        assert_eq!(
            shown.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(),
            ["Resolve…", "Continue…", "Abort"]
        );
    }

    /// Spec: with nothing running, a button is on unless the spec turned it off.
    #[test]
    fn buttons_are_on_unless_the_spec_turns_them_off() {
        let shown = shown(&spec(RepoState::Merging { has_conflicts: true }), None);
        assert_eq!(
            shown
                .iter()
                .map(|s| (s.label.as_str(), s.enabled))
                .collect::<Vec<_>>(),
            [("Resolve…", true), ("Continue", false), ("Abort", true)]
        );
    }

    /// The lock holds while the question is open and until the operation ended; a command core refused starts no operation, so the
    /// wait gives up rather than leave the buttons off for ever.
    #[test]
    fn the_lock_holds_until_the_operation_ends_or_the_wait_gives_up() {
        assert!(still_locked(true, false, false), "the question is open");
        assert!(still_locked(false, false, false), "the operation goes on");
        assert!(!still_locked(false, true, false), "the operation ended");
        assert!(!still_locked(false, false, true), "no operation ever came");
    }

    /// Spec (`.ui-banner` mac: padding 10px 12px, border 1px, `.ui-button-sm` 26px): one line of text is shorter than the buttons, so
    /// the row is 26 + 20 + 2 = 48 high; a long message that wraps makes it taller.
    #[test]
    fn the_banner_is_as_high_as_its_tallest_part() {
        assert_eq!(banner_height(16.9), 48.0);
        assert_eq!(banner_height(50.0), 72.0);
    }

    /// Spec (`.ui-banner`: border 1, padding 12, icon 15, gap 9; `.ui-banner-text { flex: 1 }`; the buttons keep their size, right).
    #[test]
    fn the_text_takes_what_the_icon_and_buttons_leave() {
        let c = columns(1280.0, 200.0);
        assert_eq!(c.icon_x, 13.0, "1 border + 12 padding");
        assert_eq!(c.text_x, 37.0, "after the 15 px icon and the 9 px gap");
        assert_eq!(
            c.actions_x, 1067.0,
            "200 px of buttons, 12 padding and 1 border from the right edge"
        );
        assert_eq!(c.text_width, 1021.0, "up to the 9 px gap before the buttons");
    }
}
