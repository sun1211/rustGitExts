//! The Checkout revision dialog (spec: `dialogs/revision-dialogs.tsx` `CheckoutRevisionDialog`, `renderDetachedHeadWarning`,
//! `dialogs/pickers.tsx` `CommitPicker` / `CommitSummary`, `mac.css` `.ui-banner-warning`): a 520 px sheet "Checkout revision" with
//! "Checkout this revision" (a box for a hash, a branch or a tag, and the card of the commit it names), a warning banner when the text
//! is not a local branch's own name ("This isn't a branch tip — checking it out leaves HEAD detached."), "Force (reset local
//! changes)", Cancel and "Checkout".
//!
//! Checkout puts HEAD on the commit the text names (resolved first, as `resolveRevision` does): with the box off a change in the working
//! tree that the checkout would overwrite stops it and git's words show in the red box; with it on the local changes are reset.
//!
//! The card's "Choose…" button opens the commit chooser (`choose_commit_dialog.rs`, P7-03b); its pick fills the box.

use egui::{Context, Pos2, Rect, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::widgets::form::{choice_enabled, text_box_hinted, CHOICE_SIZE, FIELD_HEIGHT};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::branch_dialogs::{draw_card_choosing, lookup_answer, Card, Lookup};
use crate::choose_commit_dialog::{self, Chooser};
use crate::operation_dialog::{
    caption, error_box, warning_banner, warning_banner_height, Ended, Run, BODY_GAP, CAPTION_GAP,
    CAPTION_LINE, CHOICE_ROW,
};
use crate::Intent;

/// `<OperationDialog width={520}>`; the body is the width less the borders and the 20 px sides.
const WIDTH: f32 = 520.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `renderDetachedHeadWarning`'s message.
const DETACHED: &str = "This isn't a branch tip \u{2014} checking it out leaves HEAD detached.";

/// Whether the warning shows (`renderDetachedHeadWarning`): something is typed and it is not a local branch's own name.
pub fn shows_detached_warning(revision: &str, local: &[String]) -> bool {
    let trimmed = revision.trim();
    !trimmed.is_empty() && !local.iter().any(|name| name == trimmed)
}

/// The command (`checkoutRevision(objectId, force ? "reset" : "dont-change")`).
pub fn checkout_params(object_id: &str, force: bool) -> Value {
    json!({
        "revision": object_id,
        "localChanges": if force { "reset" } else { "dont-change" },
    })
}

/// Whether Checkout can be pressed: something typed, no lookup under way, nothing being sent.
pub fn can_checkout(revision: &str, resolving: bool, busy: bool) -> bool {
    !revision.trim().is_empty() && !resolving && !busy
}

/// The sentence for a text that names no commit (`Select 1 revision to checkout.`).
pub const NO_REVISION: &str = "Select 1 revision to checkout.";

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct CheckoutRevisionState {
    revision: String,
    force: bool,
    run: Run,
    error: Option<String>,
    /// The first frames: the box asks for the keyboard until it has it.
    opening: bool,
    lookup: Lookup,
    /// The "Choose…" panel, while it is open.
    chooser: Option<Chooser>,
}

impl CheckoutRevisionState {
    /// The fields as the original starts them: `revision` in the box (empty when opened from nowhere), Force off.
    pub fn new(revision: String) -> Self {
        Self {
            lookup: Lookup::new(&revision),
            revision,
            force: false,
            run: Run::default(),
            error: None,
            opening: true,
            chooser: None,
        }
    }
}

/// Draws the sheet (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<CheckoutRevisionState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. What the checkout did: success closes the sheet, git's refusal stays in the red box with the fields kept.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => return,
        Some(Ended::Failed(words)) => st.error = Some(words),
        None => {}
    }
    // 2. The commit chooser, when it is open, is drawn first so that it takes Escape and Enter before the sheet does; a pick fills the box.
    if let Some(id) = choose_commit_dialog::show(ctx, view, session, &mut st.chooser, out) {
        st.revision = id;
    }
    //    The card of the typed text, and the local branches the warning compares it with.
    st.lookup.step(ctx, session, &st.revision, out);
    let (card, commit) = lookup_answer(view, session, &st.revision);
    let local: Vec<String> = view
        .session::<RefsState>(session)
        .map(|r| r.branches().iter().map(|b| b.name.clone()).collect())
        .unwrap_or_default();
    let warn = shows_detached_warning(&st.revision, &local);
    let resolving = matches!(card, Card::Empty("Resolving…"));
    let can = can_checkout(&st.revision, resolving, st.run.is_busy());
    let buttons = [
        FooterButton {
            label: "Cancel",
            test_id: "dialog-cancel",
            primary: false,
            enabled: true,
        },
        FooterButton {
            label: "Checkout",
            test_id: "dialog-ok",
            primary: true,
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: "checkout-revision-dialog",
        title: "Checkout revision",
        icon: "branch-checkout",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st, &card, warn));
    // The sheet's own keys and buttons wait while the chooser lies over it.
    // 3. Cancel, Escape and the close control close it; Checkout and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        send(view, session, &mut st, commit.as_deref(), out);
    }
    *slot = Some(st);
}

/// Sends the checkout, or says in the red box why it cannot go (`submit`).
fn send(
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut CheckoutRevisionState,
    commit: Option<&str>,
    out: &mut Vec<Intent>,
) {
    st.error = None;
    // A text that names no commit: the original's `resolveRevision` answers nothing and the sheet says so.
    let Some(object_id) = commit else {
        st.error = Some(NO_REVISION.to_owned());
        return;
    };
    out.push(Intent::Run {
        id: "branches.checkoutRevision".to_owned(),
        params: checkout_params(object_id, st.force),
        repo: Some(session.0),
    });
    st.run.start(view, session);
}

/// The caption, the box, the card, the warning, "Force" and the red box.
fn draw(ui: &mut Ui, st: &mut CheckoutRevisionState, card: &Card, warn: bool) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    // 1. "Checkout this revision" and its box, which asks for the keyboard until it has it.
    caption(ui, at(0.0), BODY_WIDTH, "Checkout this revision");
    let box_y = CAPTION_LINE + CAPTION_GAP;
    let edit = text_box_hinted(
        ui,
        Rect::from_min_size(at(box_y), Vec2::new(BODY_WIDTH, FIELD_HEIGHT)),
        &mut st.revision,
        true,
        Some("checkout-revision"),
        "Commit hash, branch or tag",
    );
    if st.opening {
        if edit.has_focus() {
            st.opening = false;
        } else {
            edit.request_focus();
        }
    }
    // 2. The card of the commit the text names.
    let card_top = box_y + FIELD_HEIGHT + BODY_GAP;
    let (card_height, choose) = draw_card_choosing(ui, at(card_top), BODY_WIDTH, card, true);
    if choose {
        st.chooser = Some(Chooser::new());
    }
    let mut y = card_top + card_height;
    // 3. The warning that the checkout leaves HEAD detached.
    if warn {
        y += BODY_GAP;
        let height = warning_banner_height(ui, BODY_WIDTH, DETACHED);
        warning_banner(ui, at(y), BODY_WIDTH, DETACHED, "checkout-detached-warning");
        y += height;
    }
    // 4. "Force (reset local changes)".
    y += BODY_GAP;
    let force = choice_enabled(
        ui,
        at(y + (CHOICE_ROW - CHOICE_SIZE) / 2.0),
        "Force (reset local changes)",
        st.force,
        "checkout-force",
        true,
    );
    if force.clicked() {
        st.force = !st.force;
    }
    y += CHOICE_ROW;
    // 5. git's words, 12 px under the last row.
    let height = error_box(ui, at(y + BODY_GAP), BODY_WIDTH, st.error.as_deref());
    if height > 0.0 {
        y += BODY_GAP + height;
    }
    ui.allocate_space(Vec2::new(BODY_WIDTH, y));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locals(of: &[&str]) -> Vec<String> {
        of.iter().map(|s| (*s).to_owned()).collect()
    }

    /// Spec (`renderDetachedHeadWarning`): nothing typed shows nothing; a local branch's own name (trimmed) shows nothing; anything else
    /// (a hash, a tag, a remote branch, `HEAD~1`, a branch name with another case) leaves HEAD detached and warns.
    #[test]
    fn the_warning_shows_for_everything_but_a_local_branchs_own_name() {
        let local = locals(&["main", "feature/login"]);
        assert!(!shows_detached_warning("", &local));
        assert!(!shows_detached_warning("   ", &local));
        assert!(!shows_detached_warning("main", &local));
        assert!(!shows_detached_warning("  feature/login  ", &local));
        assert!(shows_detached_warning("origin/main", &local));
        assert!(shows_detached_warning("v1.0.0", &local));
        assert!(shows_detached_warning("HEAD~1", &local));
        assert!(shows_detached_warning("Main", &local));
        assert!(shows_detached_warning("a1b2c3d", &[]));
    }

    /// Spec (`checkoutRevision(objectId, force ? "reset" : "dont-change")`): the resolved id, and Force chooses what happens to local changes.
    #[test]
    fn force_chooses_what_happens_to_local_changes() {
        assert_eq!(
            checkout_params("abc", false),
            json!({ "revision": "abc", "localChanges": "dont-change" })
        );
        assert_eq!(
            checkout_params("abc", true),
            json!({ "revision": "abc", "localChanges": "reset" })
        );
    }

    /// Spec (`okDisabled={revision.trim().length === 0 || isResolving}` and the busy guard): nothing typed, a lookup under way and a running
    /// checkout each keep the button off.
    #[test]
    fn checkout_waits_for_a_revision_and_for_the_lookup() {
        assert!(can_checkout("main", false, false));
        assert!(!can_checkout("  ", false, false));
        assert!(!can_checkout("main", true, false));
        assert!(!can_checkout("main", false, true));
    }
}
