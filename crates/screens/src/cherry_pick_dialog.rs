//! The Cherry pick and Revert commit dialogs (spec: `dialogs/rebase-dialogs.tsx` `CherryPickDialog`, `RevertDialog`, `ParentsList`,
//! `useParents`, `dialogs/pickers.tsx` `CommitPicker` / `CommitSummary`, `dialogs/dialog-kit.tsx` `OperationDialog`, `mac.css`
//! `.commit-picker` / `.commit-summary-card`, `skins/mac.css` `.ui-list-item`): two 640 px sheets. Cherry pick: "Cherry pick this commit:", a
//! box for the revision (`Commit hash, branch or tag`) under which the card of that commit shows, "Automatically create a commit" (on)
//! and "Add commit reference to commit message" (off). Revert: "Revert this commit:", the card of the commit it was opened at, and
//! "Automatically create a commit" (on). For a merge commit both add "This commit is a merge, select parent:" and a list of its parents
//! (`1. <subject> — <author>, <date>`, the first selected), and send that parent as the mainline.
//!
//! Like the original, the sheet closes as soon as the button is pressed and the operation runs on its own; nothing shows while it runs or
//! when it ended well, and a failure opens the process window with git's output (`ui.operations.run` without `showOutput`).
//!
//! The Cherry pick card's "Choose…" button opens the commit chooser (`choose_commit_dialog.rs`, P7-03b); Revert has none, as in the
//! original.
//!
//! Not built: the toast after a stopped operation (no toasts yet).

use egui::{Context, CornerRadius, FontId, Pos2, Rect, Sense, Ui, Vec2};
use gx_feature_revisions::{ParentSummary, RevisionsState};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::{choice_enabled, text_box_hinted, CHOICE_SIZE, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::branch_dialogs::{draw_card, draw_card_choosing, lookup_answer, Card, Lookup};
use crate::choose_commit_dialog::{self, Chooser};
use crate::lower_model::{format_full_date, local_offset_seconds};
use crate::operation_dialog::{BODY_GAP, CHOICE_ROW};
use crate::process_sheet::{self, SheetState};
use crate::Intent;

/// `<OperationDialog width={640}>`; the body is the width less the borders and the 20 px sides.
const WIDTH: f32 = 640.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// A `<p>` (13 px on the page's 1.35 line height, `margin: 4px 0`).
const PARAGRAPH_FONT: f32 = 13.0;
const PARAGRAPH_LINE: f32 = 17.55;
const PARAGRAPH_MARGIN: f32 = 4.0;
const PARAGRAPH: f32 = PARAGRAPH_MARGIN + PARAGRAPH_LINE + PARAGRAPH_MARGIN;
/// `.ui-list-item`: 30 px high, 10 px side padding, 6 px corners, 12.5 px text.
const ITEM_HEIGHT: f32 = 30.0;
const ITEM_PAD: f32 = 10.0;
const ITEM_RADIUS: u8 = 6;
const ITEM_FONT: f32 = 12.5;

/// Whether Cherry pick can be pressed: a revision typed and its card not being looked up (`okDisabled={anyOf(revision.trim().length === 0,
/// isPending)}`).
pub fn can_pick(revision: &str, resolving: bool) -> bool {
    !revision.trim().is_empty() && !resolving
}

/// Whether Revert can be pressed: not while the commit is being looked up (`okDisabled={isPending}`).
pub fn can_revert(resolving: bool) -> bool {
    !resolving
}

/// The parent that is sent as the mainline: only a merge (two or more parents) has one, and then the selected number.
pub fn mainline(parents: &[ParentSummary], selected: usize) -> Option<usize> {
    // 1. Only a merge has a mainline to choose (the original lists the parents of a commit with two or more of them).
    if parents.len() > 1 {
        Some(selected)
    } else {
        None
    }
}

/// The parameters of `history.cherryPick` (`cherryPick(revision.trim(), { commit, addReference, mainlineParent? })`).
pub fn pick_params(revision: &str, auto_commit: bool, add_reference: bool, mainline: Option<usize>) -> Value {
    // 1. The two boxes always go; the revision is trimmed.
    let mut options = json!({ "commit": auto_commit, "addReference": add_reference });
    // 2. The mainline only for a merge.
    if let Some(parent) = mainline {
        options["mainlineParent"] = json!(parent);
    }
    json!({ "objectId": revision.trim(), "options": options })
}

/// The parameters of `history.revert` (`revertCommit(revision, { autoCommit, mainlineParent? })`; the revision is sent as it was opened).
pub fn revert_params(revision: &str, auto_commit: bool, mainline: Option<usize>) -> Value {
    // 1. The box always goes, the mainline only for a merge; the revision is the one the sheet was opened at.
    let mut options = json!({ "autoCommit": auto_commit });
    if let Some(parent) = mainline {
        options["mainlineParent"] = json!(parent);
    }
    json!({ "objectId": revision, "options": options })
}

/// A parent's row: `<number>. <subject>` and, muted after it, `— <author>, <date>` (`formatFullDate`, in the zone `offset` seconds east).
pub fn parent_text(parent: &ParentSummary, offset: i32) -> (String, String) {
    // 1. The number and subject; then the muted part (an unset time has no date, so the line ends after the comma and a space).
    let date = format_full_date(parent.author_unix_time, offset);
    (
        format!("{}. {}", parent.number, parent.subject),
        format!("— {}, {date}", parent.author),
    )
}

/// The merge parents of the commit the lookup of `text` answered (empty for any other commit, and while nothing has answered).
fn parents_of(view: &ReadView<'_>, session: SessionId, text: &str) -> Vec<ParentSummary> {
    view.session::<RevisionsState>(session)
        .and_then(RevisionsState::resolved)
        .filter(|answer| answer.expression == text)
        .and_then(|answer| answer.summary.as_ref())
        .map(|summary| summary.parents.clone())
        .unwrap_or_default()
}

/// The Cherry pick sheet's fields.
#[derive(Clone, Debug)]
pub struct PickState {
    revision: String,
    auto_commit: bool,
    add_reference: bool,
    /// The selected parent of a merge (`useState(1)`).
    parent: usize,
    lookup: Lookup,
    /// The revision box asks for the keyboard until it has it.
    opening: bool,
    /// The "Choose…" panel, while it is open.
    chooser: Option<Chooser>,
}

impl PickState {
    /// The fields as the original starts them: the revision it was opened at, a commit made automatically, no reference line.
    pub fn new(revision: String) -> Self {
        Self {
            lookup: Lookup::new(&revision),
            revision,
            auto_commit: true,
            add_reference: false,
            parent: 1,
            opening: true,
            chooser: None,
        }
    }
}

/// The Revert sheet's fields.
#[derive(Clone, Debug)]
pub struct RevertState {
    revision: String,
    auto_commit: bool,
    parent: usize,
    lookup: Lookup,
}

impl RevertState {
    /// The fields as the original starts them: a commit made automatically, the first parent.
    pub fn new(revision: String) -> Self {
        Self {
            lookup: Lookup::new(&revision),
            revision,
            auto_commit: true,
            parent: 1,
        }
    }
}

/// Draws the Cherry pick sheet (if open) and sends what it was asked to do.
pub fn show_pick(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<PickState>,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The commit chooser, when it is open, is drawn first so that it takes Escape and Enter before the sheet does; a pick fills the box
    //    and starts over with the first parent.
    if let Some(id) = choose_commit_dialog::show(ctx, view, session, &mut st.chooser, out) {
        st.revision = id;
        st.parent = 1;
    }
    //    The card of the revision is asked 150 ms after the last keystroke; a merge brings its parents with it.
    st.lookup.step(ctx, session, &st.revision, out);
    let (card, _) = lookup_answer(view, session, &st.revision);
    let parents = parents_of(view, session, &st.revision);
    let resolving = matches!(card, Card::Empty("Resolving…"));
    let can = can_pick(&st.revision, resolving);
    // 2. The sheet.
    let buttons = footer("Cherry pick", can);
    let spec = SheetSpec {
        test_id: "cherry-pick-dialog",
        title: "Cherry pick",
        icon: "cherry-pick",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw_pick(ui, &mut st, &card, &parents));
    // 3. Cancel, Escape and the close control close it; Cherry pick and Enter close it too and send the command, which runs on its own.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        let params = pick_params(
            &st.revision,
            st.auto_commit,
            st.add_reference,
            mainline(&parents, st.parent),
        );
        process_sheet::begin_quiet(sheet, view, session, "Cherry pick");
        out.push(Intent::Run {
            id: "history.cherryPick".to_owned(),
            params,
            repo: Some(session.0),
        });
        return;
    }
    *slot = Some(st);
}

/// Draws the Revert sheet (if open) and sends what it was asked to do.
pub fn show_revert(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<RevertState>,
    sheet: &mut SheetState,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The card of the commit, and its parents when it is a merge.
    st.lookup.step(ctx, session, &st.revision, out);
    let (card, _) = lookup_answer(view, session, &st.revision);
    let parents = parents_of(view, session, &st.revision);
    let resolving = matches!(card, Card::Empty("Resolving…"));
    let can = can_revert(resolving);
    // 2. The sheet.
    let buttons = footer("Revert this commit", can);
    let spec = SheetSpec {
        test_id: "revert-dialog",
        title: "Revert commit",
        icon: "revert-commit",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw_revert(ui, &mut st, &card, &parents));
    // 3. As for Cherry pick: the sheet closes and the operation runs on its own.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        let params = revert_params(&st.revision, st.auto_commit, mainline(&parents, st.parent));
        process_sheet::begin_quiet(sheet, view, session, "Revert commit");
        out.push(Intent::Run {
            id: "history.revert".to_owned(),
            params,
            repo: Some(session.0),
        });
        return;
    }
    *slot = Some(st);
}

/// The footer: Cancel and the OK button with `ok` as its label.
fn footer(ok: &str, enabled: bool) -> [FooterButton<'_>; 2] {
    [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: ok,
            test_id: "dialog-ok",
            primary: true,
            enabled,
        },
    ]
}

/// A paragraph at `top_left` (`<p>`: 13 px, 4 px margins above and below); returns the space it takes.
pub(crate) fn paragraph(ui: &mut Ui, top_left: Pos2, text: &str) -> f32 {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    ui.painter().text(
        Pos2::new(
            top_left.x,
            top_left.y + PARAGRAPH_MARGIN + PARAGRAPH_LINE / 2.0 + TEXT_NUDGE_Y,
        ),
        egui::Align2::LEFT_CENTER,
        text,
        FontId::new(PARAGRAPH_FONT, weight_family(400)),
        d.label,
    );
    PARAGRAPH
}

/// A check box row at `top_left`; returns whether it was pressed.
fn check_row(ui: &mut Ui, top_left: Pos2, label: &str, checked: bool, test_id: &str) -> bool {
    choice_enabled(
        ui,
        Pos2::new(top_left.x, top_left.y + (CHOICE_ROW - CHOICE_SIZE) / 2.0),
        label,
        checked,
        test_id,
        true,
    )
    .clicked()
}

/// The parents of a merge: the paragraph, then a row per parent (selected one in the selection tint, the one under the pointer in the
/// hover fill; Up and Down move the selection while the list has the keyboard). Returns the height it took, 12 px gap before it included
/// by the caller.
fn draw_parents(ui: &mut Ui, top_left: Pos2, parents: &[ParentSummary], selected: &mut usize) -> f32 {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let heading = paragraph(ui, top_left, "This commit is a merge, select parent:");
    let list = Rect::from_min_size(
        Pos2::new(top_left.x, top_left.y + heading + BODY_GAP),
        Vec2::new(BODY_WIDTH, ITEM_HEIGHT * parents.len() as f32),
    );
    ui.painter().rect_filled(list, 0.0, d.content);
    let frame = ui.interact(list, ui.id().with("parents-list"), Sense::click());
    tag(ui.ctx(), &frame, Some("parents-list"));
    if frame.clicked() {
        frame.request_focus();
    }
    // The arrow keys of the list box, while it has the keyboard (the selection stays within the rows).
    if frame.has_focus() {
        let down = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown));
        let up = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp));
        if down && *selected < parents.len() {
            *selected += 1;
        }
        if up && *selected > 1 {
            *selected -= 1;
        }
    }
    for (index, parent) in parents.iter().enumerate() {
        let rect = Rect::from_min_size(
            Pos2::new(list.min.x, list.min.y + ITEM_HEIGHT * index as f32),
            Vec2::new(list.width(), ITEM_HEIGHT),
        );
        let response = ui.interact(rect, ui.id().with(("parent", parent.number)), Sense::CLICK);
        gx_ui_kit::widgets::a11y::role(ui.ctx(), &response, egui::accesskit::Role::ListBoxOption);
        let fill = if *selected == parent.number {
            Some(d.selection_tint)
        } else if response.hovered() {
            Some(d.control_hover)
        } else {
            None
        };
        if let Some(fill) = fill {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(ITEM_RADIUS), fill);
        }
        let (main, muted) = parent_text(parent, local_offset_seconds(parent.author_unix_time));
        let centre = rect.center().y + TEXT_NUDGE_Y;
        let font = FontId::new(ITEM_FONT, weight_family(400));
        // The muted part follows the subject after a space, in the secondary ink.
        let galley = ui
            .painter()
            .layout_no_wrap(format!("{main} "), font.clone(), d.label);
        let after = rect.min.x + ITEM_PAD + galley.size().x;
        ui.painter().text(
            Pos2::new(rect.min.x + ITEM_PAD, centre),
            egui::Align2::LEFT_CENTER,
            format!("{main} "),
            font.clone(),
            d.label,
        );
        ui.painter().text(
            Pos2::new(after, centre),
            egui::Align2::LEFT_CENTER,
            &muted,
            font,
            d.label_2,
        );
        tag(
            ui.ctx(),
            &response,
            Some(&format!("parents-list-item-{}", parent.number)),
        );
        name(ui.ctx(), &response, &format!("{main} {muted}"));
        if response.clicked() {
            *selected = parent.number;
            frame.request_focus();
        }
    }
    heading + BODY_GAP + list.height()
}

/// The Cherry pick sheet's body.
fn draw_pick(ui: &mut Ui, st: &mut PickState, card: &Card, parents: &[ParentSummary]) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    // 1. "Cherry pick this commit:", the revision box (it has the keyboard) and the card of that commit.
    let mut y = paragraph(ui, at(0.0), "Cherry pick this commit:") + BODY_GAP;
    let revision_box = text_box_hinted(
        ui,
        Rect::from_min_size(at(y), Vec2::new(BODY_WIDTH, FIELD_HEIGHT)),
        &mut st.revision,
        true,
        Some("cherry-pick-revision"),
        "Commit hash, branch or tag",
    );
    if st.opening {
        if revision_box.has_focus() {
            st.opening = false;
        } else {
            revision_box.request_focus();
        }
    }
    y += FIELD_HEIGHT + BODY_GAP;
    let (card_height, choose) = draw_card_choosing(ui, at(y), BODY_WIDTH, card, true);
    if choose {
        st.chooser = Some(Chooser::new());
    }
    y += card_height + BODY_GAP;
    // 2. A merge lists its parents.
    if parents.len() > 1 {
        y += draw_parents(ui, at(y), parents, &mut st.parent) + BODY_GAP;
    }
    // 3. The two boxes.
    if check_row(
        ui,
        at(y),
        "Automatically create a commit",
        st.auto_commit,
        "cherry-pick-auto-commit",
    ) {
        st.auto_commit = !st.auto_commit;
    }
    y += CHOICE_ROW + BODY_GAP;
    if check_row(
        ui,
        at(y),
        "Add commit reference to commit message",
        st.add_reference,
        "cherry-pick-reference",
    ) {
        st.add_reference = !st.add_reference;
    }
    ui.allocate_space(Vec2::new(BODY_WIDTH, y + CHOICE_ROW));
}

/// The Revert sheet's body.
fn draw_revert(ui: &mut Ui, st: &mut RevertState, card: &Card, parents: &[ParentSummary]) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    // 1. "Revert this commit:" and the card of the commit.
    let mut y = paragraph(ui, at(0.0), "Revert this commit:") + BODY_GAP;
    y += draw_card(ui, at(y), BODY_WIDTH, card) + BODY_GAP;
    // 2. A merge lists its parents.
    if parents.len() > 1 {
        y += draw_parents(ui, at(y), parents, &mut st.parent) + BODY_GAP;
    }
    // 3. The box.
    if check_row(
        ui,
        at(y),
        "Automatically create a commit",
        st.auto_commit,
        "revert-auto-commit",
    ) {
        st.auto_commit = !st.auto_commit;
    }
    ui.allocate_space(Vec2::new(BODY_WIDTH, y + CHOICE_ROW));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parent(number: usize, subject: &str, author: &str, time: i64) -> ParentSummary {
        ParentSummary {
            number,
            subject: subject.to_owned(),
            author: author.to_owned(),
            author_unix_time: time,
        }
    }

    /// Spec: Cherry pick's OK is disabled for a blank revision and while the commit is being resolved; Revert's only while resolving.
    #[test]
    fn the_buttons_wait_for_a_revision_and_for_the_lookup() {
        assert!(!can_pick("", false));
        assert!(!can_pick("   ", false));
        assert!(can_pick("topic", false));
        assert!(!can_pick("topic", true));
        assert!(can_revert(false));
        assert!(!can_revert(true));
    }

    /// Spec (`useParents`, `isMerge = parents.length > 1`): a commit that is not a merge sends no mainline, a merge sends the parent that
    /// is selected.
    #[test]
    fn only_a_merge_sends_a_mainline() {
        let two = [parent(1, "a", "x", 0), parent(2, "b", "y", 0)];
        assert_eq!(mainline(&[], 1), None);
        assert_eq!(mainline(&two[..1], 1), None);
        assert_eq!(mainline(&two, 1), Some(1));
        assert_eq!(mainline(&two, 2), Some(2));
    }

    /// Spec (`submit`): the revision is trimmed; `commit` is "Automatically create a commit", `addReference` the other box; the
    /// mainline only for a merge.
    #[test]
    fn cherry_pick_sends_the_options_the_boxes_hold() {
        assert_eq!(
            pick_params("  topic ", true, false, None),
            json!({ "objectId": "topic", "options": { "commit": true, "addReference": false } })
        );
        assert_eq!(
            pick_params("abc", false, true, Some(2)),
            json!({ "objectId": "abc", "options": { "commit": false, "addReference": true, "mainlineParent": 2 } })
        );
    }

    /// Spec (`submit`): Revert sends the revision it was opened at, `autoCommit`, and the mainline for a merge.
    #[test]
    fn revert_sends_the_options_the_box_holds() {
        assert_eq!(
            revert_params("abc123", true, None),
            json!({ "objectId": "abc123", "options": { "autoCommit": true } })
        );
        assert_eq!(
            revert_params("abc123", false, Some(1)),
            json!({ "objectId": "abc123", "options": { "autoCommit": false, "mainlineParent": 1 } })
        );
    }

    /// Spec (`ParentsList`): `{number}. {subject}` then a muted `— {author}, {formatFullDate(authorUnixTime)}`; an unset time shows no
    /// date (`formatFullDate(0)` is empty).
    #[test]
    fn a_parent_row_reads_number_subject_author_and_date() {
        // 2025-03-01 10:00:00 UTC, shown in UTC.
        let row = parent_text(&parent(1, "Fix login", "Demo Dev", 1_740_823_200), 0);
        assert_eq!(row.0, "1. Fix login");
        assert_eq!(row.1, "— Demo Dev, 3/1/2025, 10:00:00 AM");
        let unset = parent_text(&parent(2, "Side", "Demo Dev", 0), 0);
        assert_eq!(unset, ("2. Side".to_owned(), "— Demo Dev, ".to_owned()));
    }
}
