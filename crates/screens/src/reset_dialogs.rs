//! The Reset current branch and Reset another branch dialogs (spec: `dialogs/revision-dialogs.tsx` `ResetBranchDialog`,
//! `ResetAnotherBranchDialog`, `dialogs/pickers.tsx` `CommitSummary`, `dialogs/dialog-kit.tsx` `OperationDialog`, `skins/mac.css`
//! `.ui-radio`, `.ui-form-row`).
//!
//! Reset current branch: a 520 px sheet "Reset current branch" with the sentence "Reset the current branch to `<first ten characters>`:",
//! three radios (Soft, Mixed — the one it starts with —, Hard), the card of the commit, Cancel and "Reset". The button is red while Hard is
//! chosen. "Reset" sends `resetClean.reset`; the sheet stays open while it runs, closes when it worked and shows git's words in the red
//! box when it did not. The original asks nothing more for Hard (the red button is the warning), so the dialog sends core's `confirmed`.
//!
//! Reset another branch: a 480 px sheet "Reset another branch" with the caption "Branch to reset", a select of the local branches except the
//! checked-out one ("Select a branch…" first), and the muted sentence about unreachable commits; "Reset" (always red) is disabled until a
//! branch is chosen and the overview is read (before that the current branch could still be offered). It sends `resetClean.resetBranch`
//! (`git branch -f`, which git refuses for a branch checked out anywhere).
//!
//! Not built: the card's "Choose…" button (the chooser dialog is P7-03), the spinner on the OK button (it is disabled while it runs).

use egui::text::{LayoutJob, TextFormat};
use egui::{Context, FontFamily, FontId, Pos2, Rect, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::form::{select_box, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::branch_dialogs::{draw_card, lookup_answer, Card, Lookup};
use crate::operation_dialog::{
    caption, error_box, radio, Ended, Run, BODY_GAP, CAPTION_GAP, CAPTION_LINE, CHOICE_ROW, RADIO_GAP_Y,
};
use crate::Intent;

/// `width={520}` and `width={480}`; the body is the width less the borders and the 20 px sides.
const WIDTH_CURRENT: f32 = 520.0;
const WIDTH_ANOTHER: f32 = 480.0;
/// `<p>`: 13 px on the page's 1.35 line height with 4 px above and below.
const PARAGRAPH_FONT: f32 = 13.0;
const PARAGRAPH_LINE: f32 = 17.55;
const PARAGRAPH_MARGIN: f32 = 4.0;
/// `<code>` shows the revision's first ten characters (`revision.slice(0, 10)`).
const SHORT: usize = 10;
/// The first row of the select's list: the empty choice.
const PLACEHOLDER: &str = "Select a branch…";

/// What `git reset` does with the changes (`RESET_MODES`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Soft,
    Mixed,
    Hard,
}

impl Mode {
    /// The three radios, in the original's order.
    pub const ALL: [Mode; 3] = [Mode::Soft, Mode::Mixed, Mode::Hard];

    /// The radio's label.
    pub fn label(self) -> &'static str {
        match self {
            Mode::Soft => "Soft (keep all local changes staged)",
            Mode::Mixed => "Mixed (keep local changes, unstaged)",
            Mode::Hard => "Hard (discard all local changes)",
        }
    }

    /// The word core and git know it by.
    pub fn word(self) -> &'static str {
        match self {
            Mode::Soft => "soft",
            Mode::Mixed => "mixed",
            Mode::Hard => "hard",
        }
    }

    /// The radio's node id.
    pub fn test_id(self) -> &'static str {
        match self {
            Mode::Soft => "reset-mode-soft",
            Mode::Mixed => "reset-mode-mixed",
            Mode::Hard => "reset-mode-hard",
        }
    }
}

/// The first ten characters of the revision (`revision.slice(0, 10)`), whole characters.
pub fn short(revision: &str) -> String {
    revision.chars().take(SHORT).collect()
}

/// Whether "Reset" can be pressed in the Reset current branch dialog: not while it runs, and for a revision core would not refuse (it
/// refuses an empty one and one that starts with a dash, which git would read as an option).
pub fn can_reset(revision: &str, busy: bool) -> bool {
    !busy && !revision.trim().is_empty() && !revision.starts_with('-')
}

/// The command (`desktopServices.reset(mode, { commit: props.revision })`). Core refuses a hard reset that is not `confirmed`; the person
/// chose Hard and pressed the red button, which is all the original asks.
pub fn reset_params(mode: Mode, revision: &str) -> Value {
    let mut params = json!({ "mode": mode.word(), "options": { "commit": revision } });
    if mode == Mode::Hard {
        params["confirmed"] = json!(true);
    }
    params
}

/// The branches the select offers (`lists.local` without `overview.currentBranch`), in the order the list has them.
pub fn candidates(local: &[String], current: Option<&str>) -> Vec<String> {
    local
        .iter()
        .filter(|name| Some(name.as_str()) != current)
        .cloned()
        .collect()
}

/// Whether "Reset" can be pressed in the Reset another branch dialog: a branch chosen, the overview read (`overview.isLoading` disables
/// it), and nothing running.
pub fn can_reset_another(branch: &str, overview_read: bool, busy: bool) -> bool {
    !branch.is_empty() && overview_read && !busy
}

/// The command (`createBranch(branch, props.revision, false, true)`: `git branch -f <branch> <revision>`).
pub fn another_params(branch: &str, revision: &str) -> Value {
    json!({ "branch": branch, "commit": revision })
}

// ---------------------------------------------------------------------------------------------------------------

/// The Reset current branch sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct ResetBranchState {
    revision: String,
    mode: Mode,
    lookup: Lookup,
    run: Run,
    error: Option<String>,
}

impl ResetBranchState {
    /// The fields as the original starts them: Mixed.
    pub fn new(revision: String) -> Self {
        Self {
            lookup: Lookup::new(&revision),
            revision,
            mode: Mode::Mixed,
            run: Run::default(),
            error: None,
        }
    }
}

/// Draws the Reset current branch sheet (if open) and sends what it was asked to do.
pub fn show_current(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<ResetBranchState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The operation it sent ended: success closes the sheet, git's refusal stays in the red box with the choice kept.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => return,
        Some(Ended::Failed(words)) => st.error = Some(words),
        None => {}
    }
    // 2. The card of the commit is asked 150 ms after the box last changed (the box never changes here, so once).
    st.lookup.step(ctx, session, &st.revision, out);
    let (card, _) = lookup_answer(view, session, &st.revision);
    let can = can_reset(&st.revision, st.run.is_busy());
    let buttons = footer(can);
    let spec = SheetSpec {
        test_id: "reset-branch-dialog",
        title: "Reset current branch",
        icon: "reset-current-branch-to-here",
        tint: Tint::Accent,
        width: WIDTH_CURRENT,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        // `okVariant={pick(mode === "hard", "danger", "primary")}`.
        danger_ok: st.mode == Mode::Hard,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw_current(ui, &mut st, &card));
    // 3. Cancel, Escape and the close control close it; Reset and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        st.error = None;
        out.push(Intent::Run {
            id: "resetClean.reset".to_owned(),
            params: reset_params(st.mode, &st.revision),
            repo: Some(session.0),
        });
        st.run.start(view, session);
    }
    *slot = Some(st);
}

/// Cancel and "Reset".
fn footer(enabled: bool) -> [FooterButton<'static>; 2] {
    [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Reset",
            test_id: "dialog-ok",
            primary: true,
            enabled,
        },
    ]
}

/// The Reset current branch sheet's body.
fn draw_current(ui: &mut Ui, st: &mut ResetBranchState, card: &Card) {
    let width = WIDTH_CURRENT - 42.0;
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    // 1. "Reset the current branch to <code>…</code>:".
    let mut y = sentence_with_code(
        ui,
        at(0.0),
        "Reset the current branch to ",
        &short(&st.revision),
        ":",
    );
    y += BODY_GAP;
    // 2. The three radios, 4 px apart (`.ui-radio-group` is a column with `gap: 4px`).
    for mode in Mode::ALL {
        let (pressed, _) = radio(ui, at(y), mode.label(), st.mode == mode, mode.test_id());
        if pressed {
            st.mode = mode;
        }
        y += CHOICE_ROW + RADIO_GAP_Y;
    }
    y -= RADIO_GAP_Y;
    // 3. The card, then git's words.
    y += BODY_GAP;
    y += draw_card(ui, at(y), width, card);
    let height = error_box(ui, at(y + BODY_GAP), width, st.error.as_deref());
    if height > 0.0 {
        y += BODY_GAP + height;
    }
    ui.allocate_space(Vec2::new(width, y));
}

// ---------------------------------------------------------------------------------------------------------------

/// The Reset another branch sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct ResetAnotherState {
    revision: String,
    /// The chosen branch; empty until one is (`useState("")`).
    branch: String,
    listing: bool,
    anchor: Option<Rect>,
    run: Run,
    error: Option<String>,
}

impl ResetAnotherState {
    /// The fields as the original starts them: no branch chosen.
    pub fn new(revision: String) -> Self {
        Self {
            revision,
            branch: String::new(),
            listing: false,
            anchor: None,
            run: Run::default(),
            error: None,
        }
    }
}

/// Draws the Reset another branch sheet (if open) and sends what it was asked to do.
pub fn show_another(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<ResetAnotherState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The operation it sent ended: success closes the sheet, git's refusal stays in the red box with the branch kept.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => return,
        Some(Ended::Failed(words)) => st.error = Some(words),
        None => {}
    }
    // 2. What the repository says: the local branches, and the checked-out one once the overview is read.
    let refs = view.session::<RefsState>(session);
    let overview = refs.and_then(RefsState::overview);
    let local: Vec<String> = refs
        .map(|r| r.branches().iter().map(|b| b.name.clone()).collect())
        .unwrap_or_default();
    let list = candidates(&local, overview.and_then(|o| o.current_branch.as_deref()));
    // 3. The list of the select is drawn first so that it takes Escape before the sheet does.
    show_list(ctx, &mut st, &list);
    let can =
        can_reset_another(&st.branch, overview.is_some(), st.run.is_busy()) && can_reset(&st.revision, false);
    let buttons = footer(can);
    let spec = SheetSpec {
        test_id: "reset-another-dialog",
        title: "Reset another branch",
        icon: "reset-current-branch-to-here",
        tint: Tint::Accent,
        width: WIDTH_ANOTHER,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        // `okVariant="danger"`.
        danger_ok: true,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw_another(ui, &mut st));
    // 4. Cancel, Escape and the close control close it; Reset and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        st.error = None;
        out.push(Intent::Run {
            id: "resetClean.resetBranch".to_owned(),
            params: another_params(&st.branch, &st.revision),
            repo: Some(session.0),
        });
        st.run.start(view, session);
    }
    *slot = Some(st);
}

/// The list of the select: the placeholder, then the branches, the chosen one checked.
fn show_list(ctx: &Context, st: &mut ResetAnotherState, list: &[String]) {
    if !st.listing {
        return;
    }
    let Some(anchor) = st.anchor else {
        return;
    };
    let row = |label: &str, value: &str| {
        Entry::Row(Row {
            id: value.to_owned(),
            test_id: "reset-another-option".to_owned(),
            label: label.to_owned(),
            lead: Lead::Check(st.branch == value),
            shortcut: None,
            enabled: true,
            tooltip: None,
        })
    };
    let mut rows = vec![row(PLACEHOLDER, "")];
    rows.extend(list.iter().map(|name| row(name, name)));
    let width = anchor.width().max(crate::commit_dialog::menu_width(ctx, &rows));
    let outcome = popover_menu::show_ordered(
        ctx,
        "reset-another-list",
        anchor,
        width,
        &rows,
        &mut [],
        false,
        egui::Order::Debug,
    );
    if let Some(chosen) = outcome.chosen {
        st.branch = chosen;
        st.listing = false;
    } else if outcome.close {
        st.listing = false;
    }
}

/// The Reset another branch sheet's body.
fn draw_another(ui: &mut Ui, st: &mut ResetAnotherState) {
    let width = WIDTH_ANOTHER - 42.0;
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    // 1. The caption and the select, as wide as the body (`.ui-form-row` stretches its field).
    caption(ui, at(0.0), width, "Branch to reset");
    let top = CAPTION_LINE + CAPTION_GAP;
    let rect = Rect::from_min_size(at(top), Vec2::new(width, FIELD_HEIGHT));
    st.anchor = Some(rect);
    let shown = if st.branch.is_empty() {
        PLACEHOLDER
    } else {
        st.branch.as_str()
    };
    if select_box(ui, rect, shown, true, "reset-another-branch").clicked() {
        st.listing = !st.listing;
    }
    let mut y = top + FIELD_HEIGHT + BODY_GAP;
    // 2. "The branch will point to …" in the secondary ink; it wraps at the body's width.
    let sentence = format!(
        "The branch will point to {}; commits only reachable from it may become unreachable.",
        short(&st.revision)
    );
    y += wrapped_muted(ui, at(y), width, &sentence);
    // 3. git's words.
    let height = error_box(ui, at(y + BODY_GAP), width, st.error.as_deref());
    if height > 0.0 {
        y += BODY_GAP + height;
    }
    ui.allocate_space(Vec2::new(width, y));
}

// ---------------------------------------------------------------------------------------------------------------

/// A `<p>` of three runs, the middle one in the mono font (`<code>`), at `top_left`; returns the height it takes with its margins.
fn sentence_with_code(ui: &mut Ui, top_left: Pos2, before: &str, code: &str, after: &str) -> f32 {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let centre = top_left.y + PARAGRAPH_MARGIN + PARAGRAPH_LINE / 2.0 + TEXT_NUDGE_Y;
    let mut x = top_left.x;
    for (text, family) in [
        (before, weight_family(400)),
        (code, FontFamily::Monospace),
        (after, weight_family(400)),
    ] {
        let rect = ui.painter().text(
            Pos2::new(x, centre),
            egui::Align2::LEFT_CENTER,
            text,
            FontId::new(PARAGRAPH_FONT, family),
            d.label,
        );
        x = rect.max.x;
    }
    PARAGRAPH_MARGIN + PARAGRAPH_LINE + PARAGRAPH_MARGIN
}

/// A muted `<p>` that wraps at `width` on the page's line height; returns the height it takes with its margins.
pub(crate) fn wrapped_muted(ui: &mut Ui, top_left: Pos2, width: f32, text: &str) -> f32 {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id: FontId::new(PARAGRAPH_FONT, weight_family(400)),
            color: d.label_2,
            line_height: Some(PARAGRAPH_LINE),
            ..TextFormat::default()
        },
    );
    job.wrap.max_width = width;
    let galley = ui.painter().layout_job(job);
    let lines = galley.rows.len().max(1) as f32;
    ui.painter().galley(
        Pos2::new(top_left.x, top_left.y + PARAGRAPH_MARGIN + TEXT_NUDGE_Y),
        galley,
        d.label_2,
    );
    PARAGRAPH_MARGIN + lines * PARAGRAPH_LINE + PARAGRAPH_MARGIN
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec (`RESET_MODES`): the three radios read exactly as the original's, Soft first.
    #[test]
    fn the_three_radios_read_as_the_original() {
        let labels: Vec<&str> = Mode::ALL.iter().map(|m| m.label()).collect();
        assert_eq!(
            labels,
            [
                "Soft (keep all local changes staged)",
                "Mixed (keep local changes, unstaged)",
                "Hard (discard all local changes)",
            ]
        );
    }

    /// Spec (`desktopServices.reset(mode, { commit })`): the mode and the revision it was opened at; only Hard carries core's `confirmed`.
    #[test]
    fn reset_sends_the_mode_and_the_revision() {
        assert_eq!(
            reset_params(Mode::Soft, "abc123"),
            json!({ "mode": "soft", "options": { "commit": "abc123" } })
        );
        assert_eq!(
            reset_params(Mode::Mixed, "topic"),
            json!({ "mode": "mixed", "options": { "commit": "topic" } })
        );
        assert_eq!(
            reset_params(Mode::Hard, "abc123"),
            json!({ "mode": "hard", "options": { "commit": "abc123" }, "confirmed": true })
        );
    }

    /// Spec (`revision.slice(0, 10)`): ten characters, never more, and whole characters.
    #[test]
    fn the_sentence_shows_ten_characters_of_the_revision() {
        assert_eq!(short("0123456789abcdef"), "0123456789");
        assert_eq!(short("topic"), "topic");
        assert_eq!(
            short("ééééééééééé"),
            "éééééééééé".chars().take(10).collect::<String>()
        );
    }

    /// Spec: Reset is pressable for any revision it was opened with while nothing runs; core's refusal of an empty or option-like one is
    /// met here because the shell ignores a refused command.
    #[test]
    fn reset_waits_while_it_runs_and_refuses_what_core_would() {
        assert!(can_reset("abc", false));
        assert!(!can_reset("abc", true), "while it runs");
        assert!(!can_reset("", false), "no revision");
        assert!(!can_reset("-x", false), "git would read it as an option");
    }

    /// Spec (`candidates = lists.local.filter(ref => ref.name !== current)`): the checked-out branch is not offered; on a detached HEAD all are.
    #[test]
    fn the_checked_out_branch_is_not_offered() {
        let local = vec!["main".to_owned(), "to-move".to_owned(), "topic".to_owned()];
        assert_eq!(candidates(&local, Some("main")), ["to-move", "topic"]);
        assert_eq!(candidates(&local, None), ["main", "to-move", "topic"]);
        assert!(candidates(&[], Some("main")).is_empty());
    }

    /// Spec (`okDisabled={anyOf(branch.length === 0, overview.isLoading)}`): a branch and the overview are both needed.
    #[test]
    fn reset_another_needs_a_branch_and_the_overview() {
        assert!(can_reset_another("to-move", true, false));
        assert!(!can_reset_another("", true, false), "no branch");
        assert!(!can_reset_another("to-move", false, false), "overview not read");
        assert!(!can_reset_another("to-move", true, true), "while it runs");
    }

    /// Spec (`createBranch(branch, props.revision, false, true)`): the branch moves to the revision.
    #[test]
    fn reset_another_moves_the_branch_to_the_revision() {
        assert_eq!(
            another_params("to-move", "abc123"),
            json!({ "branch": "to-move", "commit": "abc123" })
        );
    }
}
