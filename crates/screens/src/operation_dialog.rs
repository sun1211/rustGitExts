//! What the dialogs that run one git operation share (spec: `dialogs/dialog-kit.tsx` `useDialogOperation`, `OperationDialog`, `ErrorBox`;
//! `styles.css` `.dialog-error`; `mac.css` `.ui-form-label`): the dialog sends its command, keeps its fields while the operation runs,
//! closes when it succeeded and, when git refused, stays open with git's own words in a red box under the fields so the input can be
//! fixed and sent again.
//!
//! Not built: the spinner on the OK button while the operation runs (the button is disabled, as a button of `isBusy`), and the hand-over
//! to the conflict banner when a merge, rebase or cherry-pick stops on conflicts (those dialogs are P7).

use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};
use gx_feature_operations::{Finished, OperationsState, Outcome};
use gx_feature_status::StatusState;
use gx_git_model::models::repo_state::has_unresolved_conflicts;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;

use crate::confirm_dialog::lay_out;

/// `.ui-form-label` in a sheet: 11 px on the page's 1.35 line height (14.85 px; the original's own render of a form row puts the box under
/// its caption 18.85 px lower, reference dump `039` and the measured Clone sheet agree), 4 px above the field (`.ui-form-row { gap: 4px }`).
pub const CAPTION_FONT: f32 = 11.0;
pub const CAPTION_LINE: f32 = 14.85;
pub const CAPTION_GAP: f32 = 4.0;
/// `.ui-dialog-sheet .ui-dialog-body { gap: 12px }`.
pub const BODY_GAP: f32 = 12.0;
/// `.dialog-error`: 8 px above, 6 px and 8 px of padding, a 1 px border, 2 px corners, at most 160 px high.
const ERROR_MARGIN: f32 = 8.0;
const ERROR_PAD: Vec2 = Vec2::new(8.0, 6.0);
const ERROR_MAX_HEIGHT: f32 = 160.0;
const ERROR_FONT: f32 = 12.0;
const ERROR_LINE: f32 = 16.2;

/// `op-<n>` as `n`.
pub(crate) fn operation_number(id: &str) -> Option<u64> {
    id.strip_prefix("op-")?.parse().ok()
}

/// The number of the newest operation of the session, running or ended (0 when there is none).
pub(crate) fn newest_operation(view: &ReadView<'_>, session: SessionId) -> u64 {
    let Some(operations) = view.session::<OperationsState>(session) else {
        return 0;
    };
    let running = operations.running().iter().map(|r| r.id.as_str());
    let ended = operations.finished().iter().map(|f| f.id.as_str());
    running
        .chain(ended)
        .filter_map(operation_number)
        .max()
        .unwrap_or(0)
}

/// What a dialog says about an operation that did not succeed: git's stderr, else its stdout, trimmed (`getFailureText`), else a
/// sentence of its own for when git said nothing.
pub(crate) fn failure_text_or(finished: &Finished, nothing: &str) -> String {
    let said = if finished.stderr.trim().is_empty() {
        finished.stdout.trim()
    } else {
        finished.stderr.trim()
    };
    if said.is_empty() {
        nothing.to_owned()
    } else {
        said.to_owned()
    }
}

/// How the operation of a dialog ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Git was satisfied: the dialog closes.
    Succeeded,
    /// Git refused, or the operation was stopped: the dialog stays and shows these words.
    Failed(String),
}

/// The operation a dialog started and is waiting for. The first operation newer than the ones that existed when the command was sent
/// is the dialog's own: the dialog is modal and sends one command at a time.
#[derive(Clone, Debug, Default)]
pub struct Run {
    after: Option<u64>,
}

impl Run {
    /// Whether the operation is still going (the OK button waits).
    pub fn is_busy(&self) -> bool {
        self.after.is_some()
    }

    /// The command was sent: remember which operations already existed.
    pub fn start(&mut self, view: &ReadView<'_>, session: SessionId) {
        self.after = Some(newest_operation(view, session));
    }

    /// Looks for the end of the operation. When git printed nothing the words are its exit code (`getFailureText`).
    pub fn settle(&mut self, view: &ReadView<'_>, session: SessionId) -> Option<Ended> {
        let ended = self.settle_finished(view, session)?;
        Some(if ended.outcome == Outcome::Succeeded {
            Ended::Succeeded
        } else {
            Ended::Failed(failure_text_or(
                &ended,
                &format!("git exited with code {}", ended.exit_code),
            ))
        })
    }

    /// [`Run::settle`] for a dialog that shows what git printed.
    pub fn settle_finished(&mut self, view: &ReadView<'_>, session: SessionId) -> Option<Finished> {
        let after = self.after?;
        let ended = view.session::<OperationsState>(session).and_then(|operations| {
            operations
                .finished()
                .iter()
                .find(|f| operation_number(&f.id).is_some_and(|n| n > after))
                .cloned()
        })?;
        self.after = None;
        Some(ended)
    }
}

/// What an operation dialog does with an operation that did not succeed (`useDialogOperation.run`). A merge, rebase or cherry pick that
/// stops on conflicts exits non-zero but is not a failed dialog: the repository is now in the middle of the operation, so the dialog
/// closes and the banner takes over. Any other refusal stays in the dialog's red box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handover {
    /// The repository has not been read since the failure.
    Wait,
    /// Unresolved conflicts: close the dialog.
    HandOver,
    /// Git refused for another reason: show its words.
    ShowError,
}

/// How long a dialog waits for the repository to be read again before it shows git's words (the state is then unknown).
pub const HANDOVER_WAIT: f64 = 3.0;

/// The decision, from what the read taken after the failure found (`Some(true)`: unresolved conflicts, `Some(false)`: none, `None`: no such
/// read has arrived) and how long the dialog has waited.
pub fn handover_step(conflicts_after: Option<bool>, waited: f64) -> Handover {
    match conflicts_after {
        // 1. A read after the failure: conflicts hand over, anything else shows git's words.
        Some(true) => Handover::HandOver,
        Some(false) => Handover::ShowError,
        // 2. No such read yet: wait for it, but not for ever.
        None if waited >= HANDOVER_WAIT => Handover::ShowError,
        None => Handover::Wait,
    }
}

/// A dialog whose operation failed and that waits to learn whether git stopped on conflicts (`isOperationInProgress`): the repository's
/// state is read again (the original asks git at that moment), and only a read taken after the failure counts.
#[derive(Clone, Debug)]
pub struct Handing {
    /// Git's words, shown when the dialog stays.
    pub words: String,
    /// When the newest read before the failure started: a read stamped later is a new one.
    baseline: Option<i64>,
    /// The window clock when the failure was seen.
    since: f64,
}

impl Handing {
    /// The operation failed with `words`: asks for a fresh read of the repository (forced: the minimum interval between reads must not
    /// answer with the snapshot from before the failure).
    pub fn begin(
        view: &ReadView<'_>,
        session: SessionId,
        words: String,
        now: f64,
        out: &mut Vec<crate::Intent>,
    ) -> Self {
        let baseline = view
            .session::<StatusState>(session)
            .and_then(|s| s.snapshot())
            .map(|s| s.refreshed_at);
        out.push(crate::Intent::Run {
            id: "status.refresh".to_owned(),
            params: serde_json::json!({ "force": true }),
            repo: Some(session.0),
        });
        Self {
            words,
            baseline,
            since: now,
        }
    }

    /// What to do now.
    pub fn step(&self, view: &ReadView<'_>, session: SessionId, now: f64) -> Handover {
        let status = view.session::<StatusState>(session);
        // A read counts when it started after the one the failure found (every read is stamped with the time it was asked for).
        let fresh = status.filter(|s| {
            s.snapshot()
                .is_some_and(|snap| self.baseline.is_none_or(|b| snap.refreshed_at > b))
        });
        let conflicts = fresh.map(|s| s.repo_state().is_some_and(has_unresolved_conflicts));
        handover_step(conflicts, now - self.since)
    }
}

/// A field's caption (`.ui-form-label`): 11 px, secondary colour, its top at `top_left`. Returns the rectangle it took.
pub fn caption(ui: &mut Ui, top_left: Pos2, width: f32, text: &str) -> Rect {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let area = Rect::from_min_size(top_left, Vec2::new(width, CAPTION_LINE));
    ui.painter().text(
        Pos2::new(area.min.x, area.center().y + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        text,
        FontId::new(CAPTION_FONT, weight_family(400)),
        d.label_2,
    );
    area
}

/// A radio or checkbox row on the mac skin: 13 px text on the page's 1.35 line height, the 15 px box centred in it.
pub const CHOICE_ROW: f32 = 17.55;
/// `.ui-radio-group { gap: 4px 14px }`.
pub const RADIO_GAP_Y: f32 = 4.0;
pub const RADIO_GAP_X: f32 = 14.0;
/// `.ui-groupbox` on the mac skin: 10 px above, a 1 px rule, 8 px, the 13 px legend on its line, 6 px, then the content.
const GROUP_MARGIN_TOP: f32 = 10.0;
const GROUP_PAD_TOP: f32 = 8.0;
const GROUP_LEGEND_GAP: f32 = 6.0;
/// What a group box takes above its content (and below the gap the dialog's body puts between blocks).
pub const GROUP_HEAD: f32 = GROUP_MARGIN_TOP + 1.0 + GROUP_PAD_TOP + CHOICE_ROW + GROUP_LEGEND_GAP;
/// `.ui-groupbox { margin: 10px 0 4px }`: the 4 px under it.
pub const GROUP_MARGIN_BOTTOM: f32 = 4.0;

/// Draws a group box's rule and legend with its top at `top_left`; the content starts [`GROUP_HEAD`] lower. The legend is a node
/// (`test_id`) so a test can tell the group is there.
pub fn group_head(ui: &mut Ui, top_left: Pos2, width: f32, title: &str, test_id: &str) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let rule_y = top_left.y + GROUP_MARGIN_TOP;
    ui.painter().line_segment(
        [
            Pos2::new(top_left.x, rule_y + 0.5),
            Pos2::new(top_left.x + width, rule_y + 0.5),
        ],
        Stroke::new(1.0_f32, d.separator),
    );
    let legend = Rect::from_min_size(
        Pos2::new(top_left.x, rule_y + 1.0 + GROUP_PAD_TOP),
        Vec2::new(width, CHOICE_ROW),
    );
    ui.painter().text(
        Pos2::new(legend.min.x, legend.center().y + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        title,
        FontId::new(13.0, weight_family(600)),
        d.label,
    );
    let node = ui.interact(legend, ui.id().with(("group", test_id)), egui::Sense::hover());
    tag(ui.ctx(), &node, Some(test_id));
    name(ui.ctx(), &node, title);
}

/// A radio at `top_left` in a row of [`CHOICE_ROW`]; returns the press and the width it took.
pub fn radio(ui: &mut Ui, top_left: Pos2, label: &str, checked: bool, test_id: &str) -> (bool, f32) {
    let response = gx_ui_kit::widgets::form::choice(
        ui,
        Pos2::new(
            top_left.x,
            top_left.y + (CHOICE_ROW - gx_ui_kit::widgets::form::CHOICE_SIZE) / 2.0,
        ),
        label,
        checked,
        true,
        test_id,
    );
    // The sheet's footer was drawn before this press: one more frame shows what the choice changed there.
    if response.clicked() {
        ui.ctx().request_repaint();
    }
    (response.clicked(), response.rect.width())
}

/// The red box under the fields (`ErrorBox`): git's words, kept as they are, on the danger tint. Returns its height with its margin,
/// 0 when there is nothing to say. It is a node so a test and a screen reader can read the message.
pub fn error_box(ui: &mut Ui, top_left: Pos2, width: f32, message: Option<&str>) -> f32 {
    let Some(message) = message else {
        return 0.0;
    };
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let (galley, height) = error_layout(ui, width, message);
    let rect = Rect::from_min_size(
        Pos2::new(top_left.x, top_left.y + ERROR_MARGIN),
        Vec2::new(width, height),
    );
    let fill = tint_of(d.danger, 0.10);
    ui.painter().rect_filled(rect, CornerRadius::same(2), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, tint_of(d.danger, 0.30)),
        StrokeKind::Inside,
    );
    // The text is clipped to the box (the original scrolls beyond 160 px; here the first lines show).
    let clipped = ui.painter().with_clip_rect(rect.shrink(1.0));
    clipped.galley(
        rect.min + Vec2::new(ERROR_PAD.x + 1.0, ERROR_PAD.y + 1.0),
        galley,
        d.danger,
    );
    let node = ui.interact(rect, ui.id().with("dialog-error"), egui::Sense::hover());
    tag(ui.ctx(), &node, Some("dialog-error"));
    name(ui.ctx(), &node, message);
    ERROR_MARGIN + height
}

/// `.ui-banner`: 12.5 px text, 10 px above and below, 12 px at the sides, a 1 px border, radius 8.
const BANNER_FONT: f32 = 12.5;
const BANNER_LINE: f32 = 16.875;
const BANNER_PAD: Vec2 = Vec2::new(12.0, 10.0);
const BANNER_RADIUS: u8 = 8;

/// The words of a banner laid out in a box `width` wide.
fn banner_galley(ui: &Ui, width: f32, message: &str) -> std::sync::Arc<egui::Galley> {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    lay_out(
        ui,
        message,
        FontId::new(BANNER_FONT, weight_family(400)),
        d.warning,
        0.0,
        BANNER_LINE,
        width - 2.0 - 2.0 * BANNER_PAD.x,
    )
}

/// How high a warning banner of `width` is for `message`.
pub fn warning_banner_height(ui: &Ui, width: f32, message: &str) -> f32 {
    banner_galley(ui, width, message).size().y + 2.0 * BANNER_PAD.y + 2.0
}

/// `<Banner tone="warning">` (no icon): the warning ink on its tint and border, radius 8, at `top_left`, `width` wide. It is a node
/// named `test_id` so a test and a screen reader can read the message. Returns its height (no margin).
pub fn warning_banner(ui: &mut Ui, top_left: Pos2, width: f32, message: &str, test_id: &str) -> f32 {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let galley = banner_galley(ui, width, message);
    let height = galley.size().y + 2.0 * BANNER_PAD.y + 2.0;
    let rect = Rect::from_min_size(top_left, Vec2::new(width, height));
    let radius = CornerRadius::same(BANNER_RADIUS);
    ui.painter().rect_filled(rect, radius, tint_of(d.warning, 0.14));
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, tint_of(d.warning, 0.30)),
        StrokeKind::Inside,
    );
    ui.painter().galley(
        Pos2::new(rect.min.x + 1.0 + BANNER_PAD.x, rect.min.y + 1.0 + BANNER_PAD.y),
        galley,
        d.warning,
    );
    let node = ui.interact(rect, ui.id().with(test_id), egui::Sense::hover());
    tag(ui.ctx(), &node, Some(test_id));
    name(ui.ctx(), &node, message);
    height
}

/// How the words lay out in the box and how high the box is (its margin not counted).
fn error_layout(ui: &Ui, width: f32, message: &str) -> (std::sync::Arc<egui::Galley>, f32) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let galley = lay_out(
        ui,
        message,
        FontId::new(ERROR_FONT, weight_family(400)),
        d.danger,
        0.0,
        ERROR_LINE,
        width - 2.0 * ERROR_PAD.x - 2.0,
    );
    let height = (galley.size().y + 2.0 * ERROR_PAD.y + 2.0).min(ERROR_MAX_HEIGHT);
    (galley, height)
}

/// What [`error_box`] takes (its margin included) for `message`, 0 when there is none: a dialog that must keep its own size reserves it.
pub fn error_height(ui: &Ui, width: f32, message: Option<&str>) -> f32 {
    message.map_or(0.0, |m| ERROR_MARGIN + error_layout(ui, width, m).1)
}

/// The body of a sheet that has a fixed height (`<Dialog height={n}>`; `.ui-dialog-body { flex: 1; min-height: 0; overflow: auto }`): the
/// body fills what the title bar and the footer leave of `height` and scrolls when `content` (which draws from the cursor with absolute
/// offsets and returns the height it used) is taller.
pub fn fixed_body(ui: &mut Ui, height: f32, width: f32, salt: &str, content: impl FnOnce(&mut Ui) -> f32) {
    let room = height - gx_ui_kit::widgets::sheet::sheet_height(0.0);
    egui::ScrollArea::vertical()
        .id_salt(salt)
        .max_height(room)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let used = content(ui);
            ui.allocate_space(Vec2::new(width, used.max(room)));
        });
}

/// `colour` over the window at `alpha`: the tint behind a message (`--gitext-danger-subtle` is the danger colour at a low strength).
fn tint_of(colour: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), (alpha * 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ended(outcome: Outcome, stdout: &str, stderr: &str) -> Finished {
        Finished {
            id: "op-4".to_owned(),
            label: "Create branch x".to_owned(),
            outcome,
            exit_code: 128,
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
        }
    }

    /// `getFailureText`: git's stderr, else its stdout, trimmed; when it said nothing the dialog's own sentence.
    #[test]
    fn the_failure_text_is_gits_stderr_then_stdout_then_a_sentence() {
        let both = ended(
            Outcome::Failed,
            "out\n",
            "fatal: a branch named 'x' already exists\n",
        );
        assert_eq!(
            failure_text_or(&both, "nothing"),
            "fatal: a branch named 'x' already exists"
        );
        assert_eq!(
            failure_text_or(&ended(Outcome::Failed, " only out \n", "  "), "nothing"),
            "only out"
        );
        assert_eq!(
            failure_text_or(&ended(Outcome::Failed, "", ""), "nothing"),
            "nothing"
        );
    }

    #[test]
    fn operation_numbers_are_read_from_their_ids() {
        assert_eq!(operation_number("op-12"), Some(12));
        assert_eq!(operation_number("op-x"), None);
        assert_eq!(operation_number("12"), None);
    }

    /// A dialog is busy from the moment its command was sent until its operation ended.
    #[test]
    fn a_run_is_busy_only_after_it_started() {
        let mut run = Run::default();
        assert!(!run.is_busy());
        run.after = Some(3);
        assert!(run.is_busy());
    }

    /// Spec (`useDialogOperation`: `if (await isOperationInProgress()) { notify; close() }` else `setError(getFailureText(result))`): a read
    /// taken after the failure decides; conflicts hand over, anything else shows git's words.
    #[test]
    fn unresolved_conflicts_hand_over_and_any_other_refusal_stays_in_the_box() {
        assert_eq!(handover_step(Some(true), 0.0), Handover::HandOver);
        assert_eq!(handover_step(Some(false), 0.0), Handover::ShowError);
    }

    /// Until the repository was read again the dialog waits: the state before the failure says nothing about it.
    #[test]
    fn the_dialog_waits_for_a_read_taken_after_the_failure() {
        assert_eq!(handover_step(None, 0.0), Handover::Wait);
        assert_eq!(handover_step(None, HANDOVER_WAIT - 0.1), Handover::Wait);
    }

    /// When no read comes (the repository could not be read), git's words are shown rather than a dialog that waits for ever.
    #[test]
    fn a_read_that_never_comes_ends_in_git_words() {
        assert_eq!(handover_step(None, HANDOVER_WAIT), Handover::ShowError);
    }
}
