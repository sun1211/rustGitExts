//! The Compare to branch sheet (spec: `dialogs/revision-dialogs.tsx` `CompareToBranchDialog`, `dialogs/pickers.tsx` `BranchSelector`):
//! a 460 px sheet "Compare to branch" (no icon) holding the branch selector, the same one Merge uses: "Local branches" / "Remote
//! branches" and a "Select branch" box with the matching names in a list. "Compare" is off while the box is blank; it (and Enter) closes
//! the sheet and hands the trimmed branch on, and the window opens the Compare dialog for the commit (BASE) and that branch.
//!
//! Entry: the grid menu's Compare ▸ "Compare to branch…" (P7-03d; the original's other entries are menus without a host here).

use egui::{Context, Pos2, Ui, Vec2};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};

use crate::checkout_dialog::{Selector, Source};
use crate::merge_dialog::facts;

/// `width={460}`; the body is the sheet less its padding.
const WIDTH: f32 = 460.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;

/// Compare is on once something other than blanks is typed (`branch.trim().length === 0` disables it).
pub fn can_compare(branch: &str) -> bool {
    !branch.trim().is_empty()
}

/// The branch handed on: what was typed, without the blanks around it (`props.onCompare(branch.trim())`).
pub fn chosen(branch: &str) -> String {
    branch.trim().to_owned()
}

/// The sheet's fields: the commit it was opened for and the selector.
#[derive(Clone, Debug)]
pub struct CompareBranchState {
    commit: String,
    selector: Selector,
}

impl CompareBranchState {
    /// The sheet for `commit`: local branches, nothing typed (`useState("local")`, `useState("")`).
    pub fn new(commit: String) -> Self {
        Self {
            commit,
            selector: Selector::new(Source::Local, String::new()),
        }
    }
}

/// Draws the sheet (if open). Returns the commit and the branch to compare when Compare was pressed; the sheet is closed then.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<CompareBranchState>,
) -> Option<(String, String)> {
    let mut st = slot.take()?;
    // 1. The names under the box, drawn first so that the list takes Escape before the sheet does.
    let facts = facts(view, session);
    st.selector.show_suggestions(ctx, &facts.local, &facts.remote);
    // 2. The sheet.
    let can = can_compare(&st.selector.branch);
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Compare",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: "compare-branch-dialog",
        title: "Compare to branch",
        // The original passes no icon: the title bar keeps the blank slot, so the title starts where the others do.
        icon: "",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st));
    // 3. Cancel, Escape and the close control close it; Compare and Enter hand the branch on while it holds something.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return None;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        return Some((st.commit, chosen(&st.selector.branch)));
    }
    *slot = Some(st);
    None
}

/// The body: the selector, which takes its own height.
fn draw(ui: &mut Ui, st: &mut CompareBranchState) {
    let origin: Pos2 = ui.cursor().min;
    st.selector.draw(
        ui,
        origin,
        BODY_WIDTH,
        ["compare-source-local", "compare-source-remote"],
    );
    ui.allocate_space(Vec2::new(BODY_WIDTH, Selector::HEIGHT));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `okDisabled={branch.trim().length === 0}`: blanks alone leave Compare off.
    #[test]
    fn compare_is_off_while_the_box_is_blank() {
        assert!(!can_compare(""));
        assert!(!can_compare("   \t"));
        assert!(can_compare("main"));
        assert!(can_compare("  main "));
    }

    /// `props.onCompare(branch.trim())`: the blanks around the name are not handed on, the ones inside it are.
    #[test]
    fn the_branch_is_handed_on_trimmed() {
        assert_eq!(chosen("  feature/a b \n"), "feature/a b");
    }
}
