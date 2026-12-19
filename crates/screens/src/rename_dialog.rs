//! The Rename branch dialog (spec: `dialogs/branch-dialogs.tsx` `RenameBranchDialog`): a 460 px sheet titled "Rename branch <name>",
//! one box "New name" that starts with the old name and has the keyboard, the name rule's sentence under it while the typed name cannot
//! be made valid, and Cancel / "Rename" (disabled while the name is empty, unchanged or invalid). git's refusal shows in the red box.

use egui::{Context, Pos2, Rect, Ui, Vec2};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::widgets::form::{text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::branch_dialogs::{name_error, normalised};
use crate::operation_dialog::{caption, error_box, Ended, Run, BODY_GAP, CAPTION_GAP, CAPTION_LINE};
use crate::Intent;

/// `width={460}`; the body is that less the borders and the 20 px sides.
const WIDTH: f32 = 460.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;

/// The command that renames the branch (`renameBranch(props.branch, normalizeBranchName(name))`).
pub fn rename_params(from: &str, name: &str) -> Value {
    json!({ "name": from, "newName": normalised(name) })
}

/// Whether Rename can be pressed: a name typed, not the old one, and one the name rule accepts.
pub fn can_rename(from: &str, name: &str) -> bool {
    // `name.trim().length === 0 || name === props.branch || error !== undefined` disables it.
    !name.trim().is_empty() && name != from && name_error(name).is_none()
}

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct RenameState {
    from: String,
    name: String,
    run: Run,
    error: Option<String>,
    opening: bool,
}

impl RenameState {
    /// The box starts with the old name (`useState(props.branch)`).
    pub fn new(from: String) -> Self {
        Self {
            name: from.clone(),
            from,
            run: Run::default(),
            error: None,
            opening: true,
        }
    }
}

/// Draws the sheet (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<RenameState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The operation it sent ended: success closes the sheet, git's refusal stays in the red box with the name kept.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => return,
        Some(Ended::Failed(words)) => st.error = Some(words),
        None => {}
    }
    let busy = st.run.is_busy();
    let can = can_rename(&st.from, &st.name) && !busy;
    let title = format!("Rename branch {}", st.from);
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Rename",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: "rename-branch-dialog",
        title: &title,
        icon: "file-status-renamed",
        tint: Tint::Branch,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st));
    // 2. Cancel, Escape and the close control close it; Rename and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        st.error = None;
        out.push(Intent::Run {
            id: "branches.renameBranch".to_owned(),
            params: rename_params(&st.from, &st.name),
            repo: Some(session.0),
        });
        st.run.start(view, session);
    }
    *slot = Some(st);
}

/// The caption, the box, the rule's sentence and git's words.
fn draw(ui: &mut Ui, st: &mut RenameState) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    caption(ui, at(0.0), BODY_WIDTH, "New name");
    let top = CAPTION_LINE + CAPTION_GAP;
    let rect = Rect::from_min_size(at(top), Vec2::new(BODY_WIDTH, FIELD_HEIGHT));
    let response = text_box_hinted(ui, rect, &mut st.name, true, Some("rename-branch-name"), "");
    // The box asks for the keyboard until it has it; the old name is selected so typing replaces it (a browser's `autoFocus` does not
    // select, so the text is left alone: the caret goes to the end).
    if st.opening {
        if response.has_focus() {
            st.opening = false;
        } else {
            response.request_focus();
        }
    }
    let mut y = top + FIELD_HEIGHT;
    // The rule's sentence (the original's `<ErrorBox message={error} />` child), then the operation's (`OperationDialog`).
    let live = name_error(&st.name);
    for message in [live.as_deref(), st.error.as_deref()] {
        let height = error_box(ui, at(y + BODY_GAP), BODY_WIDTH, message);
        if height > 0.0 {
            y += BODY_GAP + height;
        }
    }
    ui.allocate_space(Vec2::new(BODY_WIDTH, y));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_carries_the_old_name_and_the_clean_new_one() {
        assert_eq!(
            rename_params("feature/old", " feature/new name "),
            json!({ "name": "feature/old", "newName": "feature/new_name" })
        );
    }

    #[test]
    fn rename_waits_for_a_changed_valid_name() {
        assert!(can_rename("old", "new"));
        assert!(!can_rename("old", ""), "empty");
        assert!(!can_rename("old", "  "), "blank");
        assert!(!can_rename("old", "old"), "unchanged");
        assert!(!can_rename("old", "///"), "a name that cannot be made valid");
        assert!(!can_rename("old", "-x"), "a dash first (core would refuse it)");
        assert!(can_rename("old", "new name"), "a space is fixed, not refused");
    }
}
