//! The Checkout branch dialog (spec: `dialogs/branch-dialogs.tsx` `CheckoutBranchDialog`, `dialogs/pickers.tsx` `BranchSelector` /
//! `toLocalBranchName`, `skins/mac.css` `.ui-groupbox`, `.ui-radio`, `.branch-selector`): a 620 px sheet with the choice of local or remote
//! branches, a box with the branch name, for a remote branch the three ways to check it out, and (only when the working tree has changes)
//! what to do with them. "Checkout" sends one of the two commands the original sends (`checkoutBranch` or `checkoutRevision`).
//!
//! Not built: the browser's native `<datalist>` drop-down of the name box is a kit popover of at most eight matching names; the
//! "Checking local changes…" block is a line of text, not the skeleton; a custom name that is empty or a branch that starts with a dash
//! leaves the button disabled (core refuses both without starting git, and the original's reply is git's words, which do not exist then).

use egui::{Align2, Context, FontId, Pos2, Rect, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_feature_status::StatusState;
use gx_git_model::compute_local_ref_name;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::tag;
use gx_ui_kit::widgets::form::{text_box_hinted, FIELD_HEIGHT};
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::popover_menu::{self, Entry, Lead, Row};
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::operation_dialog::{
    error_box, group_head, radio, Ended, Run, BODY_GAP, CHOICE_ROW, GROUP_HEAD, GROUP_MARGIN_BOTTOM,
    RADIO_GAP_X, RADIO_GAP_Y,
};
use crate::Intent;

/// Which list the name box draws from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Local,
    Remote,
}

/// How a remote branch is checked out (`RemoteStrategy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// A local branch of the same name, reset to the remote one if it exists.
    Reset,
    /// A new local branch of the typed name.
    Custom,
    /// The commit itself, in a detached HEAD.
    Detached,
}

/// What to do with the changes in the working tree (`LocalChangesAction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changes {
    DontChange,
    Merge,
    Stash,
    Reset,
}

impl Changes {
    /// The value core reads (`dont-change`, `merge`, `stash`, `reset`).
    pub fn word(self) -> &'static str {
        match self {
            Changes::DontChange => "dont-change",
            Changes::Merge => "merge",
            Changes::Stash => "stash",
            Changes::Reset => "reset",
        }
    }
}

/// `toLocalBranchName`: `origin/feature/x` is `feature/x` when `origin` is a remote; any other name stays as it is.
pub fn local_name(branch: &str, remotes: &[String]) -> String {
    // 1. The first remote whose `<remote>/` starts the name decides; none: the name is local already.
    remotes
        .iter()
        .find(|remote| branch.starts_with(&format!("{remote}/")))
        .map_or_else(
            || branch.to_owned(),
            |remote| compute_local_ref_name(true, remote, branch),
        )
}

/// What the typed choices send: the command and its parameters (`runCheckout`).
pub fn checkout_command(
    source: Source,
    branch: &str,
    strategy: Strategy,
    custom_name: &str,
    changes: Changes,
    remotes: &[String],
) -> (&'static str, Value) {
    // 1. A local branch: a plain checkout that only says what to do with the changes.
    if source == Source::Local {
        return (
            "branches.checkoutBranch",
            json!({ "name": branch, "options": { "localChanges": changes.word() } }),
        );
    }
    // 2. A remote branch in a detached HEAD: the revision is checked out as it is.
    if strategy == Strategy::Detached {
        return (
            "branches.checkoutRevision",
            json!({ "revision": branch, "localChanges": changes.word() }),
        );
    }
    // 3. Otherwise a local branch tracks it: the typed name, or the remote's own name reset to it.
    let new_name = if strategy == Strategy::Custom {
        custom_name.to_owned()
    } else {
        local_name(branch, remotes)
    };
    (
        "branches.checkoutBranch",
        json!({ "name": branch, "options": {
            "remote": true,
            "localChanges": changes.word(),
            "newBranchName": new_name,
            "resetIfExists": strategy == Strategy::Reset,
        } }),
    )
}

/// Whether the Checkout button can be pressed: a name typed, the status read, and nothing core would refuse without starting git.
pub fn can_checkout(
    source: Source,
    branch: &str,
    strategy: Strategy,
    custom_name: &str,
    status_loading: bool,
) -> bool {
    // 1. The status must be known (a dirty tree has to offer its choice first) and a name typed that git cannot read as an option.
    if status_loading || branch.trim().is_empty() || branch.starts_with('-') {
        return false;
    }
    // 2. A remote branch checked out under a typed name needs one that is not empty and not an option.
    let needs_name = source == Source::Remote && strategy == Strategy::Custom;
    !needs_name || (!custom_name.trim().is_empty() && !custom_name.starts_with('-'))
}

/// The sheet's width (`width={620}`) and the body inside its borders and 20 px sides.
const WIDTH: f32 = 620.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// `.branch-selector { gap: 8px }` and `.branch-selector-row { gap: 8px }`.
const SELECTOR_GAP: f32 = 8.0;
/// The name box lists at most this many matching names under it.
const SUGGESTIONS: usize = 8;
/// The popover's own width of a row's text beyond the box; the list is as wide as the box.
/// The 12 px the dialog's body puts between two blocks.
const SELECTOR_GAP_BLOCKS: f32 = BODY_GAP;
const SUGGEST_ID: &str = "branch-selector-options";

/// What the Checkout dialog was opened for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    pub branch: String,
    pub source: Source,
}

/// The original's `BranchSelector` (`dialogs/pickers.tsx`): the choice of local or remote branches and the box with the name, with the
/// matching names listed under it. The Checkout and the Merge dialog both hold one.
#[derive(Clone, Debug)]
pub struct Selector {
    pub source: Source,
    pub branch: String,
    /// The name box asks for the keyboard until it has it (the original's first field).
    opening: bool,
    /// The list of matching names under the name box is showing.
    suggesting: bool,
    /// Where the name box was drawn last frame (the list opens under it).
    name_box: Option<Rect>,
}

impl Selector {
    /// A selector on `source` holding `branch`, the name box asking for the keyboard.
    pub fn new(source: Source, branch: String) -> Self {
        Self {
            source,
            branch,
            opening: true,
            suggesting: false,
            name_box: None,
        }
    }

    /// Hides the list of names (a command was sent).
    pub fn close_list(&mut self) {
        self.suggesting = false;
    }

    /// The height of the selector: the two radios, the gap and the row of the label and the box.
    pub const HEIGHT: f32 = CHOICE_ROW + SELECTOR_GAP + FIELD_HEIGHT;

    /// Draws the radios (node ids `ids`: local, remote) and the name box with the top left corner at `origin`, `width` wide; takes
    /// [`Selector::HEIGHT`].
    pub fn draw(&mut self, ui: &mut Ui, origin: Pos2, width: f32, ids: [&str; 2]) {
        let d = Design::of(ui.ctx().style().visuals.dark_mode);
        // 1. "Local branches" / "Remote branches" in a row, 14 px apart.
        let mut x = 0.0;
        for (label, source, id) in [
            ("Local branches", Source::Local, ids[0]),
            ("Remote branches", Source::Remote, ids[1]),
        ] {
            let (pressed, taken) = radio(
                ui,
                Pos2::new(origin.x + x, origin.y),
                label,
                self.source == source,
                id,
            );
            if pressed && self.source != source {
                self.source = source;
                self.suggesting = false;
            }
            x += taken + RADIO_GAP_X;
        }
        // 2. "Select branch" and the box, 8 px apart, the box taking the rest of the row.
        let row_top = CHOICE_ROW + SELECTOR_GAP;
        let label_width = ui
            .painter()
            .layout_no_wrap(
                "Select branch".to_owned(),
                FontId::new(13.0, weight_family(400)),
                d.label,
            )
            .size()
            .x;
        ui.painter().text(
            Pos2::new(origin.x, origin.y + row_top + FIELD_HEIGHT / 2.0 + TEXT_NUDGE_Y),
            Align2::LEFT_CENTER,
            "Select branch",
            FontId::new(13.0, weight_family(400)),
            d.label,
        );
        let box_rect = Rect::from_min_size(
            Pos2::new(origin.x + label_width + SELECTOR_GAP, origin.y + row_top),
            Vec2::new(width - label_width - SELECTOR_GAP, FIELD_HEIGHT),
        );
        let before = self.branch.clone();
        let response = text_box_hinted(
            ui,
            box_rect,
            &mut self.branch,
            true,
            Some("branch-selector-input"),
            "",
        );
        self.name_box = Some(box_rect);
        if self.opening {
            if response.has_focus() {
                self.opening = false;
            } else {
                response.request_focus();
            }
        }
        // The list opens when the box is pressed or its text changes, and goes with the keyboard.
        if response.clicked() || self.branch != before {
            self.suggesting = true;
        }
    }

    /// The matching names as a list under the name box (the browser's `<datalist>`): a press on one fills the box.
    pub fn show_suggestions(&mut self, ctx: &Context, local: &[String], remote: &[String]) {
        let (Some(anchor), true) = (self.name_box, self.suggesting) else {
            return;
        };
        let names = if self.source == Source::Local {
            local
        } else {
            remote
        };
        let rows: Vec<Entry> = matching(names, &self.branch)
            .into_iter()
            .map(|name| {
                Entry::Row(Row {
                    id: name.clone(),
                    test_id: "branch-selector-option".to_owned(),
                    label: name,
                    lead: Lead::Check(false),
                    shortcut: None,
                    enabled: true,
                    tooltip: None,
                })
            })
            .collect();
        if rows.is_empty() {
            self.suggesting = false;
            return;
        }
        let outcome = popover_menu::show_ordered(
            ctx,
            SUGGEST_ID,
            anchor,
            anchor.width(),
            &rows,
            &mut [],
            false,
            egui::Order::Debug,
        );
        if let Some(chosen) = outcome.chosen {
            self.branch = chosen;
            self.suggesting = false;
        } else if outcome.close {
            self.suggesting = false;
        }
    }
}

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct CheckoutState {
    selector: Selector,
    strategy: Strategy,
    custom: String,
    changes: Changes,
    run: Run,
    error: Option<String>,
}

impl CheckoutState {
    /// The fields as the original starts them: local branches, "Reset local branch…", "Don't change".
    pub fn new(opening: Opening) -> Self {
        Self {
            selector: Selector::new(opening.source, opening.branch),
            strategy: Strategy::Reset,
            custom: String::new(),
            changes: Changes::DontChange,
            run: Run::default(),
            error: None,
        }
    }
}

/// What the repository tells the sheet.
struct Facts {
    local: Vec<String>,
    remote: Vec<String>,
    remotes: Vec<String>,
    /// `None` while the status has not been read.
    dirty: Option<bool>,
}

fn facts(view: &ReadView<'_>, session: SessionId) -> Facts {
    let refs = view.session::<RefsState>(session);
    let names = |list: Vec<&gx_git_model::GitRef>| {
        let mut names: Vec<String> = list.iter().map(|r| r.name.clone()).collect();
        names.sort();
        names
    };
    Facts {
        local: refs.map(|r| names(r.branches())).unwrap_or_default(),
        // `origin/HEAD` is a symbolic pointer, not something one checks out (`useRefLists`).
        remote: refs
            .map(|r| {
                names(
                    r.remote_branches()
                        .into_iter()
                        .filter(|b| !b.name.ends_with("/HEAD"))
                        .collect(),
                )
            })
            .unwrap_or_default(),
        remotes: refs
            .and_then(RefsState::overview)
            .map(|o| o.remotes.iter().map(|r| r.name.clone()).collect())
            .unwrap_or_default(),
        dirty: view
            .session::<StatusState>(session)
            .and_then(StatusState::snapshot)
            .map(|snapshot| !snapshot.files.is_empty()),
    }
}

/// The names the box offers for what was typed: those that contain it (case ignored), none when it is exactly one of them.
pub fn matching(names: &[String], typed: &str) -> Vec<String> {
    let needle = typed.trim().to_lowercase();
    if names.iter().any(|n| n == typed) {
        return Vec::new();
    }
    names
        .iter()
        .filter(|n| needle.is_empty() || n.to_lowercase().contains(&needle))
        .take(SUGGESTIONS)
        .cloned()
        .collect()
}

/// Draws the sheet (if open) and sends what it was asked to do. Returns false once it closed.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<CheckoutState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    // 1. The operation it sent ended: success closes the sheet, git's refusal stays in the red box with the fields kept.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => return,
        Some(Ended::Failed(words)) => st.error = Some(words),
        None => {}
    }
    let facts = facts(view, session);
    // 2. The list under the name box, drawn first so that it takes Escape before the sheet does.
    st.selector.show_suggestions(ctx, &facts.local, &facts.remote);
    // 3. The sheet.
    let status_loading = facts.dirty.is_none();
    let busy = st.run.is_busy();
    let can = can_checkout(
        st.selector.source,
        &st.selector.branch,
        st.strategy,
        &st.custom,
        status_loading,
    ) && !busy;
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
        test_id: "checkout-branch-dialog",
        title: "Checkout branch",
        icon: "branch-checkout",
        tint: Tint::Branch,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: false,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st, &facts));
    // 4. Cancel, Escape and the close control close it; Checkout and Enter send it.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        send(view, session, &mut st, &facts, out);
    }
    *slot = Some(st);
}

/// Sends the command of the chosen way.
fn send(
    view: &ReadView<'_>,
    session: SessionId,
    st: &mut CheckoutState,
    facts: &Facts,
    out: &mut Vec<Intent>,
) {
    st.error = None;
    st.selector.close_list();
    let (id, params) = checkout_command(
        st.selector.source,
        &st.selector.branch,
        st.strategy,
        &st.custom,
        // The choice only counts while the tree has changes (the group is not shown otherwise).
        if facts.dirty == Some(true) {
            st.changes
        } else {
            Changes::DontChange
        },
        &facts.remotes,
    );
    out.push(Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    });
    st.run.start(view, session);
}

/// The fields: the selector, the remote way and the local-changes choice.
fn draw(ui: &mut Ui, st: &mut CheckoutState, facts: &Facts) {
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    // 1. The choice of local or remote branches and the name box.
    st.selector.draw(
        ui,
        origin,
        BODY_WIDTH,
        ["checkout-source-local", "checkout-source-remote"],
    );
    let mut y = Selector::HEIGHT;
    // 3. A remote branch: the three ways, and the name of the new branch for the second.
    if st.selector.source == Source::Remote {
        y += SELECTOR_GAP_BLOCKS;
        group_head(ui, at(y), BODY_WIDTH, "Remote branch", "checkout-remote-group");
        y += GROUP_HEAD;
        let reset = format!(
            "Reset local branch with the name: {}",
            local_name(&st.selector.branch, &facts.remotes)
        );
        for (label, strategy, id) in [
            (reset.as_str(), Strategy::Reset, "checkout-strategy-reset"),
            (
                "Create local branch with custom name:",
                Strategy::Custom,
                "checkout-strategy-custom",
            ),
            (
                "Checkout the commit (in detached head)",
                Strategy::Detached,
                "checkout-strategy-detached",
            ),
        ] {
            let (pressed, _) = radio(ui, at(y), label, st.strategy == strategy, id);
            if pressed {
                st.strategy = strategy;
            }
            y += CHOICE_ROW + RADIO_GAP_Y;
        }
        y -= RADIO_GAP_Y;
        let custom = Rect::from_min_size(at(y), Vec2::new(BODY_WIDTH, FIELD_HEIGHT));
        text_box_hinted(
            ui,
            custom,
            &mut st.custom,
            st.strategy == Strategy::Custom,
            Some("checkout-custom-name"),
            "",
        );
        y += FIELD_HEIGHT + GROUP_MARGIN_BOTTOM;
    }
    // 4. What to do with the changes: only when there are any; "Checking local changes…" while that is being read.
    match facts.dirty {
        None => {
            y += SELECTOR_GAP_BLOCKS;
            let loading = Rect::from_min_size(at(y), Vec2::new(BODY_WIDTH, CHOICE_ROW));
            ui.painter().text(
                Pos2::new(loading.min.x, loading.center().y + TEXT_NUDGE_Y),
                Align2::LEFT_CENTER,
                "Checking local changes…",
                FontId::new(13.0, weight_family(400)),
                d.label_2,
            );
            let node = ui.interact(
                loading,
                ui.id().with("checkout-status-loading"),
                egui::Sense::hover(),
            );
            tag(ui.ctx(), &node, Some("checkout-status-loading"));
            y += CHOICE_ROW;
        }
        Some(true) => {
            y += SELECTOR_GAP_BLOCKS;
            group_head(ui, at(y), BODY_WIDTH, "Local changes", "checkout-changes-group");
            y += GROUP_HEAD;
            let mut x = 0.0;
            for (label, changes, id) in [
                (
                    "Don't change",
                    Changes::DontChange,
                    "checkout-changes-dont-change",
                ),
                ("Merge", Changes::Merge, "checkout-changes-merge"),
                ("Stash", Changes::Stash, "checkout-changes-stash"),
                ("Reset", Changes::Reset, "checkout-changes-reset"),
            ] {
                let (pressed, width) = radio(
                    ui,
                    Pos2::new(origin.x + x, origin.y + y),
                    label,
                    st.changes == changes,
                    id,
                );
                if pressed {
                    st.changes = changes;
                }
                x += width + RADIO_GAP_X;
            }
            y += CHOICE_ROW + GROUP_MARGIN_BOTTOM;
        }
        Some(false) => {}
    }
    // 5. git's words.
    let error_top = y + BODY_GAP;
    let error_height = error_box(ui, at(error_top), BODY_WIDTH, st.error.as_deref());
    let total = if error_height > 0.0 {
        error_top + error_height
    } else {
        y
    };
    ui.allocate_space(Vec2::new(BODY_WIDTH, total));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin() -> Vec<String> {
        vec!["origin".to_owned(), "up".to_owned()]
    }

    #[test]
    fn a_remote_branch_loses_its_remote_prefix() {
        assert_eq!(local_name("origin/feature/x", &origin()), "feature/x");
        assert_eq!(local_name("up/main", &origin()), "main");
        assert_eq!(
            local_name("originx/main", &origin()),
            "originx/main",
            "only `<remote>/` counts"
        );
        assert_eq!(local_name("main", &origin()), "main");
        assert_eq!(
            local_name("origin/main", &[]),
            "origin/main",
            "without remotes nothing is stripped"
        );
    }

    #[test]
    fn the_local_choice_sends_checkout_branch_with_only_the_local_changes_action() {
        let (id, params) = checkout_command(
            Source::Local,
            "feature/login",
            Strategy::Reset,
            "ignored",
            Changes::Stash,
            &origin(),
        );
        assert_eq!(id, "branches.checkoutBranch");
        assert_eq!(
            params,
            json!({ "name": "feature/login", "options": { "localChanges": "stash" } })
        );
    }

    #[test]
    fn a_remote_branch_resets_or_creates_a_local_one_or_is_checked_out_detached() {
        let reset = checkout_command(
            Source::Remote,
            "origin/feature/x",
            Strategy::Reset,
            "",
            Changes::Merge,
            &origin(),
        );
        assert_eq!(
            reset,
            (
                "branches.checkoutBranch",
                json!({ "name": "origin/feature/x", "options": {
                    "remote": true, "localChanges": "merge", "newBranchName": "feature/x", "resetIfExists": true } })
            )
        );
        let custom = checkout_command(
            Source::Remote,
            "origin/feature/x",
            Strategy::Custom,
            "mine",
            Changes::DontChange,
            &origin(),
        );
        assert_eq!(
            custom,
            (
                "branches.checkoutBranch",
                json!({ "name": "origin/feature/x", "options": {
                    "remote": true, "localChanges": "dont-change", "newBranchName": "mine", "resetIfExists": false } })
            )
        );
        let detached = checkout_command(
            Source::Remote,
            "origin/main",
            Strategy::Detached,
            "",
            Changes::Reset,
            &origin(),
        );
        assert_eq!(
            detached,
            (
                "branches.checkoutRevision",
                json!({ "revision": "origin/main", "localChanges": "reset" })
            )
        );
    }

    #[test]
    fn the_button_waits_for_a_name_the_status_and_what_core_would_refuse() {
        let ok = |source, branch, strategy, custom, loading| {
            can_checkout(source, branch, strategy, custom, loading)
        };
        assert!(ok(Source::Local, "main", Strategy::Reset, "", false));
        assert!(!ok(Source::Local, "  ", Strategy::Reset, "", false), "no name");
        assert!(
            !ok(Source::Local, "main", Strategy::Reset, "", true),
            "the status is still being read"
        );
        assert!(
            !ok(Source::Local, "-f", Strategy::Reset, "", false),
            "git would read an option"
        );
        assert!(
            !ok(Source::Remote, "origin/x", Strategy::Custom, " ", false),
            "a custom name is needed"
        );
        assert!(ok(Source::Remote, "origin/x", Strategy::Custom, "mine", false));
        assert!(
            ok(Source::Local, "main", Strategy::Custom, "", false),
            "the strategy only counts for a remote branch"
        );
        assert!(
            !ok(Source::Remote, "origin/x", Strategy::Custom, "-b", false),
            "a dash-first custom name"
        );
    }
}
