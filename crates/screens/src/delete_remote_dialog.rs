//! The Delete remote branch dialog (spec: `dialogs/branch-dialogs.tsx` `DeleteRemoteBranchDialog`, `groupByRemote`,
//! `dialogs/pickers.tsx` `MultiBranchSelect` / `toLocalBranchName`, `styles.css` `p` / `.muted`): a 480 x 380 px sheet, "Select branches"
//! over a bordered list of the remote branches, "Delete branch(es) from remote repository" (ticked), "Delete local tracking branch (if
//! available)" (off while no chosen branch has a local one) and the names of those local branches under them. Delete (red) deletes the
//! chosen branches on their remotes, one command per remote, then the local tracking branches if that box is ticked; the first refusal
//! of git stops the chain and shows in the red box.
//!
//! The original sends the remote deletion with no question of its own: the sheet is the question, so the command is sent with
//! `confirmed` (core refuses an unconfirmed remote deletion).

use egui::{Context, FontId, Pos2, Rect, Ui, Vec2};
use gx_feature_refs::RefsState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::fonts::weight_family;
use gx_ui_kit::theme::design::Design;
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::choice_enabled;
use gx_ui_kit::widgets::native::TEXT_NUDGE_Y;
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::checkout_dialog::local_name;
use crate::delete_branch_dialog::{branch_list, select_branches_label, LIST_TOP, P_MARGIN};
use crate::operation_dialog::{error_box, fixed_body, Ended, Run, BODY_GAP, CHOICE_ROW};
use crate::Intent;

/// `width={480}` and `height={380}`; the body is the width less the borders and the 20 px sides.
const WIDTH: f32 = 480.0;
const HEIGHT: f32 = 380.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
/// The check box's square and the line it sits in.
const BOX: f32 = 15.0;

/// `groupByRemote`: `origin/feature` style names grouped by the remote that starts them (the first remote whose `<remote>/` does), in the
/// order the remotes first appear; a name no remote starts is left out.
pub fn remote_groups(names: &[String], remotes: &[String]) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for full in names {
        // 1. The first remote whose `<remote>/` starts the name owns it; a name of no remote is skipped.
        let Some(remote) = remotes.iter().find(|r| full.starts_with(&format!("{r}/"))) else {
            continue;
        };
        let branch = full[remote.len() + 1..].to_owned();
        // 2. A remote keeps the place it first appeared in.
        match groups.iter_mut().find(|(name, _)| name == remote) {
            Some((_, branches)) => branches.push(branch),
            None => groups.push((remote.clone(), vec![branch])),
        }
    }
    groups
}

/// The local branches that track the chosen ones: each chosen name without its remote (`toLocalBranchName`), when a local branch of
/// that name exists; in the order chosen.
pub fn tracking_candidates(chosen: &[String], remotes: &[String], local: &[String]) -> Vec<String> {
    chosen
        .iter()
        // 1. The name without its remote, as `toLocalBranchName` makes it.
        .map(|name| local_name(name, remotes))
        // 2. Only a branch that exists here can be deleted here.
        .filter(|candidate| local.contains(candidate))
        .collect()
}

/// Whether Delete can be pressed: something chosen, "from remote repository" ticked, the remotes and the refs known, nothing running.
pub fn can_delete(
    chosen: usize,
    delete_remote: bool,
    remotes_known: bool,
    refs_loaded: bool,
    busy: bool,
) -> bool {
    chosen > 0 && delete_remote && remotes_known && refs_loaded && !busy
}

/// The ticked names after a press on `name`: added at the end, or removed when it was ticked (the original's `Set`).
pub fn toggled(chosen: &[String], name: &str) -> Vec<String> {
    // 1. A ticked name is removed, any other is added after the ones already ticked.
    if chosen.iter().any(|n| n == name) {
        return chosen.iter().filter(|n| *n != name).cloned().collect();
    }
    let mut next = chosen.to_vec();
    next.push(name.to_owned());
    next
}

/// The commands Delete sends, in order: `remote.deleteBranches` for each remote, then the local tracking branches when asked.
pub fn commands(
    groups: &[(String, Vec<String>)],
    delete_local: bool,
    candidates: &[String],
) -> Vec<(&'static str, Value)> {
    // 1. One deletion per remote; the sheet is the question, so each is confirmed.
    let mut sends: Vec<(&'static str, Value)> = groups
        .iter()
        .map(|(remote, branches)| {
            (
                "remote.deleteBranches",
                json!({ "remote": remote, "branches": branches, "confirmed": true }),
            )
        })
        .collect();
    // 2. The local tracking branches last, forced (`deleteBranches(candidates, { force: true })`), only when asked and when there are some.
    if delete_local && !candidates.is_empty() {
        sends.push((
            "branches.deleteBranches",
            json!({ "names": candidates, "force": true }),
        ));
    }
    sends
}

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct DeleteRemoteState {
    chosen: Vec<String>,
    delete_remote: bool,
    delete_local: bool,
    run: Run,
    error: Option<String>,
    /// The commands still to send, the next first; each waits for the one before to end well.
    queue: Vec<Intent>,
}

impl DeleteRemoteState {
    /// The branches ticked at the start (`initiallySelected`); "from remote repository" starts ticked, the local one not.
    pub fn new(initially: Vec<String>) -> Self {
        Self {
            chosen: initially,
            delete_remote: true,
            delete_local: false,
            run: Run::default(),
            error: None,
            queue: Vec::new(),
        }
    }
}

/// What the repository tells the sheet.
struct Facts {
    remote_branches: Vec<String>,
    local: Vec<String>,
    remotes: Vec<String>,
    loaded: bool,
}

fn facts(view: &ReadView<'_>, session: SessionId) -> Facts {
    let refs = view.session::<RefsState>(session);
    let sorted = |list: Vec<&gx_git_model::GitRef>, skip_head: bool| {
        let mut names: Vec<String> = list
            .iter()
            .map(|r| r.name.clone())
            // `origin/HEAD` is a symbolic pointer, not something one deletes.
            .filter(|n| !(skip_head && n.ends_with("/HEAD")))
            .collect();
        names.sort();
        names
    };
    Facts {
        remote_branches: refs
            .map(|r| sorted(r.remote_branches(), true))
            .unwrap_or_default(),
        local: refs.map(|r| sorted(r.branches(), false)).unwrap_or_default(),
        remotes: refs
            .and_then(RefsState::overview)
            .map(|o| o.remotes.iter().map(|r| r.name.clone()).collect())
            .unwrap_or_default(),
        loaded: refs.is_some_and(|r| r.overview().is_some()),
    }
}

/// Draws the sheet (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<DeleteRemoteState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    let facts = facts(view, session);
    // 1. The command it sent ended: well, the next one goes (none left: the sheet closes); badly, git's words stay in the red box.
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => {
            if st.queue.is_empty() {
                return;
            }
            let next = st.queue.remove(0);
            st.run.start(view, session);
            out.push(next);
        }
        Some(Ended::Failed(words)) => {
            st.error = Some(words);
            st.queue.clear();
        }
        None => {}
    }
    let candidates = tracking_candidates(&st.chosen, &facts.remotes, &facts.local);
    let can = can_delete(
        st.chosen.len(),
        st.delete_remote,
        !facts.remotes.is_empty(),
        facts.loaded,
        st.run.is_busy(),
    );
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
        test_id: "delete-remote-branch-dialog",
        title: "Delete remote branch",
        icon: "branch-remote",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: false,
        danger_ok: true,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| draw(ui, &mut st, &facts, &candidates));
    // 2. Cancel, Escape and the close control close it; Delete and Enter send the commands.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close {
        return;
    }
    if (pressed == Some("dialog-ok") || outcome.enter) && can {
        let groups = remote_groups(&st.chosen, &facts.remotes);
        let mut sends: Vec<Intent> = commands(&groups, st.delete_local, &candidates)
            .into_iter()
            .map(|(id, params)| Intent::Run {
                id: id.to_owned(),
                params,
                repo: Some(session.0),
            })
            .collect();
        // Nothing to send (the chosen names belong to no remote): the original's chain returns "succeeded" and the sheet closes.
        if sends.is_empty() {
            return;
        }
        st.error = None;
        st.run.start(view, session);
        out.push(sends.remove(0));
        st.queue = sends;
    }
    *slot = Some(st);
}

/// "Select branches", the list, the two boxes, the names of the local branches and git's words.
fn draw(ui: &mut Ui, st: &mut DeleteRemoteState, facts: &Facts, candidates: &[String]) {
    fixed_body(ui, HEIGHT, BODY_WIDTH, "delete-remote-body", |ui| {
        draw_content(ui, st, facts, candidates)
    });
}

/// The body's content; returns the height it used.
fn draw_content(ui: &mut Ui, st: &mut DeleteRemoteState, facts: &Facts, candidates: &[String]) -> f32 {
    let d = Design::of(ui.ctx().style().visuals.dark_mode);
    let origin = ui.cursor().min;
    select_branches_label(ui, origin);
    let (list_height, toggled_name) = branch_list(
        ui,
        origin,
        &facts.remote_branches,
        &|name| st.chosen.iter().any(|n| n == name),
        None,
    );
    // The footer's Delete button and the second box were drawn before this tick: one more frame shows them as they are now.
    if let Some(branch) = toggled_name {
        ui.ctx().request_repaint();
        st.chosen = toggled(&st.chosen, &branch);
    }
    // 1. The two boxes, each in its own line 12 px under the one above (`.ui-dialog-body > .ui-checkbox { margin: 0 }`).
    let mut y = LIST_TOP + list_height + BODY_GAP;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y + (CHOICE_ROW - BOX) / 2.0);
    let from_remote = choice_enabled(
        ui,
        at(y),
        "Delete branch(es) from remote repository",
        st.delete_remote,
        "delete-remote-from-remote",
        true,
    );
    if from_remote.clicked() {
        ui.ctx().request_repaint();
        st.delete_remote = !st.delete_remote;
    }
    y += CHOICE_ROW + BODY_GAP;
    let local_box = choice_enabled(
        ui,
        at(y),
        "Delete local tracking branch (if available)",
        st.delete_local,
        "delete-remote-local",
        !candidates.is_empty(),
    );
    if local_box.clicked() {
        st.delete_local = !st.delete_local;
    }
    y += CHOICE_ROW + BODY_GAP;
    // 2. `<p className="muted">`: the local branches that would go, 4 px margins, wrapped at the body's width.
    y += P_MARGIN;
    let text = candidates.join(", ");
    let mut text_height = 0.0;
    if !text.is_empty() {
        let galley = ui.painter().layout(
            text.clone(),
            FontId::new(13.0, weight_family(400)),
            d.label_2,
            BODY_WIDTH,
        );
        text_height = galley.size().y.max(CHOICE_ROW);
        let top = Pos2::new(origin.x, origin.y + y);
        ui.painter().galley(
            Pos2::new(
                top.x,
                top.y + TEXT_NUDGE_Y + (CHOICE_ROW - galley.size().y.min(CHOICE_ROW)) / 2.0,
            ),
            galley,
            d.label_2,
        );
        let node = ui.interact(
            Rect::from_min_size(top, Vec2::new(BODY_WIDTH, text_height)),
            ui.id().with("delete-remote-tracking"),
            egui::Sense::hover(),
        );
        tag(ui.ctx(), &node, Some("delete-remote-tracking"));
        name(ui.ctx(), &node, &text);
    }
    y += text_height + P_MARGIN;
    // 3. git's words under it.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn names(of: &[&str]) -> Vec<String> {
        of.iter().map(|s| (*s).to_owned()).collect()
    }

    /// `groupByRemote`: by the remote that starts the name, remotes in the order they first appear, a name of no remote skipped.
    #[test]
    fn the_names_are_grouped_by_their_remote() {
        let groups = remote_groups(
            &names(&["upstream/b", "origin/a", "origin/c/d", "other/x", "loose"]),
            &names(&["origin", "upstream"]),
        );
        assert_eq!(
            groups,
            vec![
                ("upstream".to_owned(), names(&["b"])),
                ("origin".to_owned(), names(&["a", "c/d"])),
            ]
        );
    }

    /// A remote called `origin2` is not `origin`: only `<remote>/` starts a name.
    #[test]
    fn a_remote_whose_name_starts_another_is_told_apart() {
        let groups = remote_groups(&names(&["origin2/x"]), &names(&["origin", "origin2"]));
        assert_eq!(groups, vec![("origin2".to_owned(), names(&["x"]))]);
    }

    /// `trackingCandidates`: the chosen names without their remote, kept when a local branch has that name; the order chosen.
    #[test]
    fn the_local_tracking_branches_are_those_that_exist() {
        let found = tracking_candidates(
            &names(&["origin/main", "origin/gone", "upstream/z", "origin/a/b"]),
            &names(&["origin", "upstream"]),
            &names(&["a/b", "main", "z"]),
        );
        assert_eq!(found, names(&["main", "z", "a/b"]));
        assert!(tracking_candidates(&[], &names(&["origin"]), &names(&["main"])).is_empty());
    }

    /// `okDisabled={selected.size === 0 || !deleteRemote || remotes.length === 0 || refs.data === undefined}`, and nothing while it runs.
    #[test]
    fn delete_waits_for_a_choice_the_remote_box_the_remotes_and_the_refs() {
        assert!(can_delete(1, true, true, true, false));
        assert!(!can_delete(0, true, true, true, false), "nothing chosen");
        assert!(!can_delete(1, false, true, true, false), "the remote box is off");
        assert!(
            !can_delete(1, true, false, true, false),
            "the remotes are not known"
        );
        assert!(
            !can_delete(1, true, true, false, false),
            "the refs are not loaded"
        );
        assert!(!can_delete(1, true, true, true, true), "a command is running");
    }

    #[test]
    fn a_press_adds_at_the_end_or_removes() {
        assert_eq!(toggled(&names(&["a"]), "b"), names(&["a", "b"]));
        assert_eq!(toggled(&names(&["a", "b", "c"]), "b"), names(&["a", "c"]));
    }

    /// One command per remote with `confirmed`; the local branches go last, forced, only when asked and when there are some.
    #[test]
    fn the_commands_delete_on_each_remote_then_the_local_branches() {
        let groups = vec![
            ("origin".to_owned(), names(&["a", "b"])),
            ("upstream".to_owned(), names(&["c"])),
        ];
        let all = commands(&groups, true, &names(&["a"]));
        assert_eq!(
            all,
            vec![
                (
                    "remote.deleteBranches",
                    json!({ "remote": "origin", "branches": ["a", "b"], "confirmed": true })
                ),
                (
                    "remote.deleteBranches",
                    json!({ "remote": "upstream", "branches": ["c"], "confirmed": true })
                ),
                (
                    "branches.deleteBranches",
                    json!({ "names": ["a"], "force": true })
                ),
            ]
        );
        assert_eq!(
            commands(&groups, false, &names(&["a"])).len(),
            2,
            "the local box is off"
        );
        assert_eq!(commands(&groups, true, &[]).len(), 2, "no local branch to delete");
    }
}
