//! The Delete branch dialog (spec: `dialogs/branch-dialogs.tsx` `DeleteBranchDialog`, `findUnmerged`, `dialogs/pickers.tsx`
//! `MultiBranchSelect`, `mac.css` `.multi-branch-select`, `skins/mac.css` `.badge`): a 460 px sheet, "Select branches" over a bordered
//! list of the local branches with a "merged" / "unmerged" badge each, Cancel / "Delete" (red). Pressing Delete refuses the current
//! branch, asks git which of the chosen branches HEAD does not reach, asks "Delete branch …?" when some are (unless the person turned
//! that question off) and then deletes with `--force`; git's refusal shows in the red box.
//!
//! The sheet's height is the original's `height={360}`.

use std::collections::BTreeSet;

use egui::{Align2, Context, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use gx_feature_refs::{MergeCheck, RefsState};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::choice;
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::confirm_dialog::{is_asked, Answer, Asking, ConfirmState, Confirmation, Suppression};
use crate::operation_dialog::{error_box, fixed_body, Ended, Run, BODY_GAP, CHOICE_ROW};
use crate::Intent;

/// `width={460}` and `height={360}`; the body is the width less the borders and the 20 px sides.
const WIDTH: f32 = 460.0;
const HEIGHT: f32 = 360.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `.multi-branch-select`: a 1 px border, 8 px corners, 4 px padding, at most 220 px high; each row `.multi-branch-row`: 1 px above and
/// below the 13 px label's line, 6 px at the sides, 5 px corners.
const LIST_PAD: f32 = 4.0;
const LIST_MAX: f32 = 220.0;
const ROW_HEIGHT: f32 = CHOICE_ROW + 2.0;
const ROW_PAD: f32 = 6.0;
/// `.badge`: 16 px high, 5 px at the sides, 10 px bold text, a pill.
const BADGE_HEIGHT: f32 = 16.0;
const BADGE_PAD: f32 = 5.0;
/// The question that follows the answer of the confirm sheet.
const TOKEN: &str = "delete-unmerged-branches";

/// The box under the question for a merged branch; an unmerged one loses commits, so it is always asked and has no box.
const MERGED_BOX: Suppression = Suppression {
    key: "confirm.suppressed.delete-merged-branch",
    label: "Don't ask again for merged branches",
};

/// What the question for one branch says (`confirmAndDeleteBranch`); `target` is the branch checked out.
pub fn direct_message(merged: bool, target: &str) -> String {
    if merged {
        return format!(
            "This branch is fully merged into {target}. Deleting it removes the local branch only; the remote is unaffected. This cannot be undone."
        );
    }
    format!(
        "This branch has commits that are not merged into {target}; deleting it makes them unreachable. The remote is unaffected. This cannot be undone."
    )
}

/// What the person sees when HEAD's branch is among those chosen (`Cannot delete the branch "x" which you are currently on.`).
pub fn current_branch_refusal(names: &[String], current: Option<&str>) -> Option<String> {
    let current = current?;
    names
        .iter()
        .any(|n| n == current)
        .then(|| format!("Cannot delete the branch \"{current}\" which you are currently on."))
}

/// The question and its text for the branches that would lose commits (`confirmUnmerged`).
pub fn unmerged_question(unmerged: &[String]) -> (String, String) {
    let question = match unmerged {
        [one] => format!("Delete branch \"{one}\"?"),
        many => format!("Delete {} branches?", many.len()),
    };
    let message = format!(
        "{}\n\nNot merged into HEAD: the commits only these branches reach become unreachable. This cannot be undone.",
        unmerged.join("\n")
    );
    (question, message)
}

/// The command that deletes the chosen branches (`deleteBranches(names, { force: true })`).
pub fn delete_params(names: &[String]) -> Value {
    json!({ "names": names, "force": true })
}

/// Whether Delete can be pressed: something chosen, the branches listed, nothing running.
pub fn can_delete(chosen: usize, listed: usize, busy: bool) -> bool {
    chosen > 0 && listed > 0 && !busy
}

/// Whether `check` answers the question that was asked for `names` after the one numbered `seen`.
pub fn answers(check: &MergeCheck, names: &[String], seen: u64) -> bool {
    check.seq > seen && check.names == names
}

/// Where the sheet is in its two steps.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    /// Opened on one branch: git is asked next, without a sheet.
    Opening,
    /// Git was asked which of `names` are unmerged; answers numbered up to `seen` are old.
    Checking {
        names: Vec<String>,
        seen: u64,
    },
    /// The question "Delete branch …?" is open.
    Confirming,
}

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct DeleteState {
    chosen: BTreeSet<String>,
    /// One branch picked from a menu: straight to the question. The sheet only shows when something went wrong.
    direct: bool,
    run: Run,
    error: Option<String>,
    phase: Phase,
    /// The names git was asked about for the badges, and the answer when it came.
    badges_asked: bool,
    unmerged_now: Option<BTreeSet<String>>,
}

impl DeleteState {
    /// The branches ticked at the start (`initiallySelected`).
    pub fn new(initially: Vec<String>) -> Self {
        let direct = initially.len() == 1;
        Self {
            chosen: initially.into_iter().collect(),
            direct,
            run: Run::default(),
            error: None,
            phase: if direct { Phase::Opening } else { Phase::Idle },
            badges_asked: false,
            unmerged_now: None,
        }
    }
}

/// The local branches and the one checked out.
struct Facts {
    local: Vec<String>,
    current: Option<String>,
}

fn facts(view: &ReadView<'_>, session: SessionId) -> Facts {
    let refs = view.session::<RefsState>(session);
    let mut local: Vec<String> = refs
        .map(|r| r.branches().iter().map(|b| b.name.clone()).collect())
        .unwrap_or_default();
    local.sort();
    Facts {
        local,
        current: refs
            .and_then(RefsState::overview)
            .and_then(|o| o.current_branch.clone()),
    }
}

/// Draws the sheet (if open), takes the answers it waits for and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<DeleteState>,
    confirm: &mut ConfirmState,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    let facts = facts(view, session);
    // 1. The operation it sent ended: success closes the sheet, git's refusal stays in the red box with the ticks kept.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => return,
        Some(Ended::Failed(words)) => st.error = Some(words),
        None => {}
    }
    // 1b. One branch from a menu: no sheet, unless git could not answer or refused; then its words are in it.
    st.direct &= st.error.is_none();
    if st.direct {
        if st.phase == Phase::Opening {
            st.phase = Phase::Idle;
            begin(&mut st, view, session, &facts, out);
        } else {
            let check = view
                .session::<RefsState>(session)
                .and_then(RefsState::merge_check);
            let was_asking = st.phase == Phase::Confirming;
            step(&mut st, view, session, check, &facts, confirm, out);
            // A no: nothing was started and nothing stays open.
            if was_asking && st.phase == Phase::Idle && !st.run.is_busy() {
                return;
            }
        }
        *slot = Some(st);
        return;
    }
    // 2. The badges: git is asked once, for every listed branch, as soon as they are known.
    let check = view
        .session::<RefsState>(session)
        .and_then(RefsState::merge_check);
    if !st.badges_asked && !facts.local.is_empty() {
        st.badges_asked = true;
        out.push(ask_merged(session, &facts.local));
    }
    if let Some(check) = check.filter(|c| c.names == facts.local && c.error.is_none()) {
        st.unmerged_now = Some(check.unmerged.iter().cloned().collect());
    }
    // 3. The two steps of Delete.
    step(&mut st, view, session, check, &facts, confirm, out);
    let busy = st.run.is_busy() || st.phase != Phase::Idle;
    let can = can_delete(st.chosen.len(), facts.local.len(), busy);
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Delete",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: "delete-branch-dialog",
        title: "Delete branch",
        icon: "branch-create",
        tint: Tint::Danger,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: true,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st, &facts));
    // 4. Cancel, Escape and the close control close it (not while the question is open: it owns the keys); Delete and Enter start it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        begin(&mut st, view, session, &facts, out);
    }
    *slot = Some(st);
}

/// The question to git: which of `names` HEAD does not reach.
fn ask_merged(session: SessionId, names: &[String]) -> Intent {
    Intent::Run {
        id: "refs.checkMerged".to_owned(),
        params: json!({ "names": names }),
        repo: Some(session.0),
    }
}

/// Delete was pressed: the current branch is refused first, then git is asked which of the chosen ones are unmerged.
fn begin(
    st: &mut DeleteState,
    view: &ReadView<'_>,
    session: SessionId,
    facts: &Facts,
    out: &mut Vec<Intent>,
) {
    st.error = None;
    let names: Vec<String> = st.chosen.iter().cloned().collect();
    if let Some(sentence) = current_branch_refusal(&names, facts.current.as_deref()) {
        st.error = Some(sentence);
        return;
    }
    let seen = view
        .session::<RefsState>(session)
        .and_then(RefsState::merge_check)
        .map_or(0, |c| c.seq);
    out.push(ask_merged(session, &names));
    st.phase = Phase::Checking { names, seen };
}

/// Moves the two steps on: the answer of git, then the answer of the question.
fn step(
    st: &mut DeleteState,
    view: &ReadView<'_>,
    session: SessionId,
    check: Option<&MergeCheck>,
    facts: &Facts,
    confirm: &mut ConfirmState,
    out: &mut Vec<Intent>,
) {
    match st.phase.clone() {
        Phase::Idle | Phase::Opening => {}
        Phase::Checking { names, seen } => {
            let Some(check) = check.filter(|c| answers(c, &names, seen)) else {
                return;
            };
            // 1. Git could not tell: nothing is deleted and the sheet says why.
            if let Some(error) = &check.error {
                st.error = Some(format!("Couldn't check whether the branches are merged: {error}"));
                st.phase = Phase::Idle;
                return;
            }
            let delete = Intent::Run {
                id: "branches.deleteBranches".to_owned(),
                params: delete_params(&names),
                repo: Some(session.0),
            };
            st.run.start(view, session);
            // 1b. One branch from a menu: always the question, except for a merged one the person asked not to be asked about.
            if let (true, [branch]) = (st.direct, names.as_slice()) {
                let merged = check.unmerged.is_empty();
                if merged && MERGED_BOX.is_set(view) {
                    out.push(delete);
                    st.phase = Phase::Idle;
                    return;
                }
                let question = Confirmation {
                    question: format!("Delete branch \"{branch}\"?"),
                    message: direct_message(merged, facts.current.as_deref().unwrap_or("HEAD")),
                    ok_label: "Delete Branch".to_owned(),
                    cancel_label: "Cancel".to_owned(),
                    danger: true,
                    asking: Asking::Always,
                    on_ok: vec![delete],
                    token: Some(TOKEN),
                };
                if merged {
                    confirm.ask_with_box(question, MERGED_BOX);
                } else {
                    confirm.ask(question);
                }
                st.phase = Phase::Confirming;
                return;
            }
            // 2. Nothing unmerged, or the person turned the question off: delete now.
            if check.unmerged.is_empty() || !is_asked(view, Asking::DeleteUnmergedBranch) {
                out.push(delete);
                st.phase = Phase::Idle;
                return;
            }
            // 3. Otherwise ask first; the answer decides (the delete runs from the question's OK).
            let (question, message) = unmerged_question(&check.unmerged);
            confirm.ask(Confirmation {
                question,
                message,
                ok_label: "Delete Branch".to_owned(),
                cancel_label: "Cancel".to_owned(),
                danger: true,
                asking: Asking::Always,
                on_ok: vec![delete],
                token: Some(TOKEN),
            });
            st.phase = Phase::Confirming;
        }
        Phase::Confirming => match confirm.take_answer(TOKEN) {
            Some(Answer::Yes) => st.phase = Phase::Idle,
            Some(Answer::No) => {
                st.run = Run::default();
                st.phase = Phase::Idle;
            }
            None => {}
        },
    }
}

/// `p { margin: 4px 0 }`: a paragraph in the sheet's body keeps 4 px above and below (flex items' margins do not collapse).
pub(crate) const P_MARGIN: f32 = 4.0;

/// Where the list starts below the body's top: the "Select branches" paragraph (its margins and 13 px line) and the body's 12 px gap.
pub(crate) const LIST_TOP: f32 = P_MARGIN + CHOICE_ROW + P_MARGIN + BODY_GAP;

/// "Select branches" over the list, then git's words.
fn draw(ui: &mut Ui, st: &mut DeleteState, facts: &Facts) {
    fixed_body(ui, HEIGHT, BODY_WIDTH, "delete-branch-body", |ui| {
        draw_content(ui, st, facts)
    });
}

/// The body's content; returns the height it used.
fn draw_content(ui: &mut Ui, st: &mut DeleteState, facts: &Facts) -> f32 {
    let origin = ui.cursor().min;
    select_branches_label(ui, origin);
    let (list_height, toggled) = branch_list(
        ui,
        origin,
        &facts.local,
        &|name| st.chosen.contains(name),
        st.unmerged_now.as_ref(),
    );
    // The footer's Delete button was drawn before this tick: one more frame shows it enabled (or not).
    if let Some(branch) = toggled {
        ui.ctx().request_repaint();
        if !st.chosen.remove(&branch) {
            st.chosen.insert(branch);
        }
    }
    let mut y = LIST_TOP + list_height;
    let height = error_box(
        ui,
        Pos2::new(origin.x, origin.y + y + BODY_GAP),
        BODY_WIDTH,
        st.error.as_deref(),
    );
    if height > 0.0 {
        y += BODY_GAP + height;
    }
    y
}

/// The paragraph "Select branches" at the top of the body (13 px on the page's line height, 4 px margin above).
pub(crate) fn select_branches_label(ui: &mut Ui, origin: Pos2) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    ui.painter().text(
        Pos2::new(origin.x, origin.y + P_MARGIN + CHOICE_ROW / 2.0 + TEXT_NUDGE_Y),
        Align2::LEFT_CENTER,
        "Select branches",
        FontId::new(13.0, weight_family(400)),
        d.label,
    );
}

/// The bordered list of branches (`.multi-branch-select`) [`LIST_TOP`] below `origin`, `width` wide, with a check box each and, when
/// `unmerged` is given, a merged / unmerged badge. Returns the list's height and the branch whose box was pressed this frame.
pub(crate) fn branch_list(
    ui: &mut Ui,
    origin: Pos2,
    names: &[String],
    ticked: &dyn Fn(&str) -> bool,
    unmerged: Option<&BTreeSet<String>>,
) -> (f32, Option<String>) {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let content = names.len() as f32 * ROW_HEIGHT;
    let list_height = (content + 2.0 * LIST_PAD + 2.0).min(LIST_MAX);
    let frame = Rect::from_min_size(
        Pos2::new(origin.x, origin.y + LIST_TOP),
        Vec2::new(BODY_WIDTH, list_height),
    );
    ui.painter().rect_stroke(
        frame,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, d.separator),
        StrokeKind::Inside,
    );
    let node = ui.interact(frame, ui.id().with("multi-branch-select"), Sense::hover());
    tag(ui.ctx(), &node, Some("multi-branch-select"));
    let inner = frame.shrink(1.0 + LIST_PAD);
    let mut scope = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("multi-branch-list")
            .max_rect(inner),
    );
    scope.set_clip_rect(inner.intersect(ui.clip_rect()));
    let mut toggled = None;
    egui::ScrollArea::vertical()
        .id_salt("multi-branch-scroll")
        .auto_shrink([false, false])
        .show(&mut scope, |ui| {
            let top = ui.cursor().min;
            ui.allocate_space(Vec2::new(inner.width(), content));
            for (n, branch) in names.iter().enumerate() {
                let row = Rect::from_min_size(
                    Pos2::new(top.x, top.y + n as f32 * ROW_HEIGHT),
                    Vec2::new(inner.width(), ROW_HEIGHT),
                );
                let badge = unmerged.map(|set| set.contains(branch));
                if draw_row(ui, &d, row, branch, ticked(branch), badge) {
                    toggled = Some(branch.clone());
                }
            }
        });
    (list_height, toggled)
}

/// One branch: a check box and its label, the badge at the right edge (`Some(true)` unmerged), the hover tint behind. True when the box
/// was pressed.
fn draw_row(ui: &mut Ui, d: &Design, row: Rect, branch: &str, ticked: bool, badge: Option<bool>) -> bool {
    let hover = ui.interact(row, ui.id().with(("multi-branch-row", branch)), Sense::hover());
    if hover.hovered() {
        ui.painter()
            .rect_filled(row, CornerRadius::same(5), d.control_hover);
    }
    let pressed = choice(
        ui,
        Pos2::new(row.min.x + ROW_PAD, row.min.y + (ROW_HEIGHT - 15.0) / 2.0),
        branch,
        ticked,
        false,
        &format!("multi-branch-choice:{branch}"),
    )
    .clicked();
    // The badge: only once git has said which branches HEAD does not reach.
    let Some(unmerged) = badge else {
        return pressed;
    };
    let (text, colour) = if unmerged {
        ("unmerged", d.danger)
    } else {
        ("merged", d.success)
    };
    let font = FontId::new(10.0, weight_family(700));
    let width = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), colour)
        .size()
        .x
        + 2.0 * BADGE_PAD;
    let pill = Rect::from_min_size(
        Pos2::new(row.max.x - ROW_PAD - width, row.center().y - BADGE_HEIGHT / 2.0),
        Vec2::new(width, BADGE_HEIGHT),
    );
    ui.painter().rect_filled(
        pill,
        CornerRadius::same(8),
        egui::Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), 31),
    );
    ui.painter().text(
        Pos2::new(pill.center().x, pill.center().y + TEXT_NUDGE_Y),
        Align2::CENTER_CENTER,
        text,
        font,
        colour,
    );
    let node = ui.interact(pill, ui.id().with(("multi-branch-badge", branch)), Sense::hover());
    tag(ui.ctx(), &node, Some("multi-branch-badge"));
    name(ui.ctx(), &node, &format!("{branch}: {text}"));
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(of: &[&str]) -> Vec<String> {
        of.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_current_branch_is_refused_with_the_originals_sentence() {
        assert_eq!(
            current_branch_refusal(&names(&["a", "main"]), Some("main")).as_deref(),
            Some("Cannot delete the branch \"main\" which you are currently on.")
        );
        assert_eq!(current_branch_refusal(&names(&["a"]), Some("main")), None);
        assert_eq!(
            current_branch_refusal(&names(&["a"]), None),
            None,
            "a detached HEAD has no current branch"
        );
    }

    /// `pick(n === 1, 'Delete branch "x"?', 'Delete n branches?')` and the message with the names, one a line.
    #[test]
    fn the_question_names_one_branch_or_counts_several() {
        let (one, message) = unmerged_question(&names(&["topic"]));
        assert_eq!(one, "Delete branch \"topic\"?");
        assert_eq!(
            message,
            "topic\n\nNot merged into HEAD: the commits only these branches reach become unreachable. This cannot be undone."
        );
        let (two, message) = unmerged_question(&names(&["a", "b"]));
        assert_eq!(two, "Delete 2 branches?");
        assert!(message.starts_with("a\nb\n\nNot merged into HEAD"));
    }

    #[test]
    fn the_command_forces_because_the_person_was_asked() {
        assert_eq!(
            delete_params(&names(&["a", "b"])),
            json!({ "names": ["a", "b"], "force": true })
        );
    }

    #[test]
    fn delete_waits_for_a_choice_the_list_and_an_idle_sheet() {
        assert!(can_delete(1, 3, false));
        assert!(!can_delete(0, 3, false), "nothing chosen");
        assert!(!can_delete(1, 0, false), "the branches are not listed yet");
        assert!(!can_delete(1, 3, true), "a check or a delete is running");
    }

    /// `p { margin: 4px 0 }` in a flex column: the list starts 4 + 17.55 + 4 px (the paragraph) and the body's 12 px gap below the top.
    #[test]
    fn the_list_starts_under_the_paragraph_with_its_margins_and_the_gap() {
        assert!((LIST_TOP - 37.55).abs() < 0.001, "{LIST_TOP}");
    }

    #[test]
    fn only_a_newer_answer_for_the_same_names_counts() {
        let check = |seq, of: &[&str]| MergeCheck {
            seq,
            names: names(of),
            unmerged: Vec::new(),
            error: None,
        };
        assert!(answers(&check(5, &["a"]), &names(&["a"]), 4));
        assert!(!answers(&check(4, &["a"]), &names(&["a"]), 4), "the old answer");
        assert!(
            !answers(&check(5, &["b"]), &names(&["a"]), 4),
            "an answer for other branches"
        );
    }
}
