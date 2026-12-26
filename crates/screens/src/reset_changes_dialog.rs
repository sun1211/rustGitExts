//! The Reset changes dialog (spec: `dialogs/revision-dialogs.tsx` `ResetChangesDialog`, `renderResetIntro`, `renderStatusLoad`, `runDiscard`,
//! `dialogs/basic-dialogs.tsx` `ConfirmSheetBody`, `dialogs/dialog-kit.tsx` `OperationDialog`): a titleless 480 px sheet that asks "Reset your
//! changes?" ("Every uncommitted change is thrown away. This cannot be undone."), reads the working tree's changes first ("Checking changes…"),
//! offers "Also delete new files and/or directories", and has Cancel (the default: Enter cancels) and a red "Reset".
//!
//! What it throws away: with no paths every change (`git reset --hard`); with paths the tracked files among them (`git checkout -- <files>`),
//! and, when the box is on, the new files and directories (`git clean`, only the non-ignored ones, with the paths). The box is the person's
//! choice only when both kinds are present: with only new files it is on and cannot be changed (there is nothing else to reset), with only
//! tracked files or none it is off and cannot be changed. The sheet is the confirmation, so core's `confirmed` is passed.
//!
//! Not built: the "Retry" button of the read error (reopening the dialog reads again), the spinner on the button (it is disabled while it
//! runs). Its entry points are the revision grid's menu of the work-tree row (here) and the Commands menu and the file lists' menus (not built).

use egui::{Context, Pos2, Vec2};
use gx_feature_status::StatusState;
use gx_git_model::{literal_pathspec, GitItemStatus};
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::widgets::a11y::{name, tag};
use gx_ui_kit::widgets::form::choice_enabled;
use gx_ui_kit::widgets::sheet::{show_sheet, FooterButton, SheetSpec, Tint};
use serde_json::{json, Value};

use crate::confirm_dialog::draw_question;
use crate::operation_dialog::{error_box, Ended, Run, BODY_GAP, CHOICE_ROW};
use crate::Intent;

/// `width={480}`; the body is that less the borders and the 20 px sides.
const WIDTH: f32 = 480.0;
const BODY_WIDTH: f32 = WIDTH - 42.0;
const QUESTION: &str = "Reset your changes?";
const MESSAGE: &str = "Every uncommitted change is thrown away. This cannot be undone.";
const DELETE_LABEL: &str = "Also delete new files and/or directories";

/// What the files in scope are (`hasNew`, `hasExisting`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    has_new: bool,
    has_existing: bool,
}

impl Plan {
    /// Whether the box is fixed: both kinds are needed for it to be the person's choice (`isDeleteDisabled`).
    pub fn delete_disabled(self) -> bool {
        !self.has_new || !self.has_existing
    }

    /// Whether the new files go whatever the box says: there is nothing else to reset (`isDeleteForced`).
    pub fn delete_forced(self) -> bool {
        self.has_new && !self.has_existing
    }

    /// What the box shows and what is done (`effectiveDelete`).
    pub fn effective_delete(self, delete_new: bool) -> bool {
        self.delete_forced() || (delete_new && self.has_new)
    }
}

/// The files the dialog acts on: all of them, or those named by `paths` (`paths.includes(file.name)`).
pub fn in_scope<'a>(files: &'a [GitItemStatus], paths: Option<&[String]>) -> Vec<&'a GitItemStatus> {
    files
        .iter()
        .filter(|file| paths.is_none_or(|paths| paths.contains(&file.name)))
        .collect()
}

/// A file git does not know yet (`isNew || !isTracked`).
fn is_untracked(file: &GitItemStatus) -> bool {
    file.is_new || !file.is_tracked
}

/// The kinds of file in scope.
pub fn plan(files: &[&GitItemStatus]) -> Plan {
    Plan {
        has_new: files.iter().any(|f| is_untracked(f)),
        // `isTracked && !isNew`.
        has_existing: files.iter().any(|f| f.is_tracked && !f.is_new),
    }
}

/// The tracked files whose changes are discarded (`isTracked && !isNew`).
pub fn tracked_names(files: &[&GitItemStatus]) -> Vec<String> {
    files
        .iter()
        .filter(|f| f.is_tracked && !f.is_new)
        .map(|f| f.name.clone())
        .collect()
}

/// The command that discards the changes (`runDiscard`): everything for no paths; for paths the tracked files among them, and nothing at
/// all (`None`: the original answers "succeeded" without running git) when none of them is tracked.
pub fn discard_command(paths: Option<&[String]>, tracked: &[String]) -> Option<(&'static str, Value)> {
    match paths {
        None => Some(("resetClean.reset", json!({ "mode": "hard", "confirmed": true }))),
        Some(_) if tracked.is_empty() => None,
        Some(_) => Some((
            "commit.discardChanges",
            json!({ "paths": tracked, "confirmed": true }),
        )),
    }
}

/// The command that deletes the new files (`desktopServices.clean(paths)`: the non-ignored ones, directories too, only under `paths`).
pub fn clean_command(paths: Option<&[String]>) -> (&'static str, Value) {
    let mut params = json!({ "mode": "only-non-ignored", "directories": true, "confirmed": true });
    if let Some(paths) = paths {
        // Why: picked file names; `git clean` would read `new[1].txt` as a pattern and also delete `new1.txt`.
        params["paths"] = json!(paths
            .iter()
            .map(|path| literal_pathspec(path))
            .collect::<Vec<_>>());
    }
    ("resetClean.clean", params)
}

/// Where the dialog is in what it was asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// Nothing sent.
    Idle,
    /// The discard is running.
    Discarding,
    /// The clean is running.
    Cleaning,
}

/// What the dialog knows of the working tree.
#[derive(Clone, Debug)]
enum Read {
    /// Not asked yet.
    Unasked,
    /// A forced read was asked; a snapshot taken after `baseline` (the start of the newest read before) is the answer.
    Waiting { baseline: Option<i64> },
    /// The changes the dialog acts on, as of the read it waited for.
    Done(Vec<GitItemStatus>),
}

/// The sheet's fields and what is going on.
#[derive(Clone, Debug)]
pub struct ResetChangesState {
    /// The files to reset; `None` is every change in the working tree.
    paths: Option<Vec<String>>,
    delete_new: bool,
    read: Read,
    stage: Stage,
    run: Run,
    error: Option<String>,
}

impl ResetChangesState {
    /// The box starts off (`useState(false)`).
    pub fn new(paths: Option<Vec<String>>) -> Self {
        Self {
            paths,
            delete_new: false,
            read: Read::Unasked,
            stage: Stage::Idle,
            run: Run::default(),
            error: None,
        }
    }
}

/// Draws the sheet (if open) and sends what it was asked to do.
pub fn show(
    ctx: &Context,
    view: &ReadView<'_>,
    session: SessionId,
    slot: &mut Option<ResetChangesState>,
    out: &mut Vec<Intent>,
) {
    let Some(mut st) = slot.take() else {
        return;
    };
    let status = view.session::<StatusState>(session);
    // 1. The first frame asks for a forced read of the working tree (`getStatus` is `refresh(true)`); the answer is the first snapshot that
    //    started after the one there was.
    if matches!(st.read, Read::Unasked) {
        let baseline = status.and_then(|s| s.snapshot()).map(|s| s.refreshed_at);
        out.push(Intent::Run {
            id: "status.refresh".to_owned(),
            params: json!({ "force": true }),
            repo: Some(session.0),
        });
        st.read = Read::Waiting { baseline };
    }
    if let Read::Waiting { baseline } = st.read {
        let fresh = status
            .and_then(|s| s.snapshot())
            .filter(|snap| baseline.is_none_or(|b| snap.refreshed_at > b));
        if let Some(snapshot) = fresh {
            st.read = Read::Done(snapshot.files.clone());
        }
    }
    // 2. What the operation it sent did: the discard's success goes on to the clean when the box asks for it, the end of the last step closes
    //    the sheet, git's refusal stays in the red box.
    let (plan, files) = match &st.read {
        Read::Done(files) => {
            let scoped = in_scope(files, st.paths.as_deref());
            (Some(plan(&scoped)), Some(files.clone()))
        }
        _ => (None, None),
    };
    match st.run.settle(view, session) {
        Some(Ended::Succeeded) => {
            let delete = plan.is_some_and(|p| p.effective_delete(st.delete_new));
            if st.stage == Stage::Discarding && delete {
                send_clean(&mut st, view, session, out);
            } else {
                return;
            }
        }
        Some(Ended::Failed(words)) => {
            st.error = Some(words);
            st.stage = Stage::Idle;
        }
        None => {}
    }
    let loaded = plan.is_some();
    let busy = st.run.is_busy();
    let can = loaded && !busy;
    let waiting = !loaded;
    let read_error = status
        .and_then(StatusState::last_error)
        .filter(|_| waiting)
        .map(|e| format!("Couldn't read the changes: {e}"));
    // 3. The sheet: Cancel and a red Reset (the question is the confirmation, so Enter cancels).
    let buttons = [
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
            enabled: can,
        },
    ];
    let spec = SheetSpec {
        test_id: "reset-changes-dialog",
        title: "",
        icon: "",
        tint: Tint::Accent,
        width: WIDTH,
        leading: None,
        buttons: &buttons,
        footer_label_dy: 0.0,
        titleless: true,
        danger_ok: true,
        above_dialogs: false,
    };
    let outcome = show_sheet(ctx, &spec, |ui| {
        draw(ui, &mut st, plan, waiting, read_error.as_deref())
    });
    // 4. Cancel, Escape, the close control and Enter (Cancel is the focused button) close it; Reset sends the discard.
    let pressed = outcome.pressed.as_deref();
    if pressed == Some("dialog-cancel") || outcome.escape || outcome.close || outcome.enter {
        return;
    }
    if pressed == Some("dialog-ok") && can {
        if let Some(files) = files {
            // Nothing to discard and nothing to delete: the original's operation "succeeds" at once and the sheet closes.
            if send_first(&mut st, &files, view, session, out) == Sent::NothingToDo {
                return;
            }
        }
    }
    *slot = Some(st);
}

/// What pressing Reset led to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    /// A command is running.
    Running,
    /// There was nothing to run.
    NothingToDo,
}

/// Sends the discard, or goes straight on when there is nothing to discard.
fn send_first(
    st: &mut ResetChangesState,
    files: &[GitItemStatus],
    view: &ReadView<'_>,
    session: SessionId,
    out: &mut Vec<Intent>,
) -> Sent {
    st.error = None;
    let scoped = in_scope(files, st.paths.as_deref());
    let tracked = tracked_names(&scoped);
    let wants_clean = plan(&scoped).effective_delete(st.delete_new);
    match discard_command(st.paths.as_deref(), &tracked) {
        Some((id, params)) => {
            st.stage = Stage::Discarding;
            out.push(Intent::Run {
                id: id.to_owned(),
                params,
                repo: Some(session.0),
            });
            st.run.start(view, session);
            Sent::Running
        }
        // No tracked file among the paths: the original counts the discard as succeeded and goes on to the clean.
        None if wants_clean => {
            send_clean(st, view, session, out);
            Sent::Running
        }
        None => Sent::NothingToDo,
    }
}

/// Sends the clean of the new files.
fn send_clean(st: &mut ResetChangesState, view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) {
    let (id, params) = clean_command(st.paths.as_deref());
    st.stage = Stage::Cleaning;
    out.push(Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    });
    st.run.start(view, session);
}

/// The sheet's body: the question, the read's state, the box and git's words.
fn draw(
    ui: &mut egui::Ui,
    st: &mut ResetChangesState,
    plan: Option<Plan>,
    waiting: bool,
    read_error: Option<&str>,
) {
    // 1. The question and what will happen, with the red badge (`ConfirmSheetBody danger`).
    draw_question(
        ui,
        BODY_WIDTH,
        QUESTION,
        MESSAGE,
        true,
        ("reset-question", "reset-message"),
    );
    ui.add_space(BODY_GAP);
    let origin = ui.cursor().min;
    let at = |y: f32| Pos2::new(origin.x, origin.y + y);
    let mut y = 0.0;
    // 2. While the read is on its way: "Checking changes…", or why it failed.
    if waiting && read_error.is_none() {
        let rect = egui::Rect::from_min_size(at(y), Vec2::new(BODY_WIDTH, CHOICE_ROW));
        let response = ui.interact(rect, ui.id().with("reset-changes-loading"), egui::Sense::hover());
        tag(ui.ctx(), &response, Some("reset-changes-loading"));
        name(ui.ctx(), &response, "Checking changes…");
        let d = gx_ui_kit::theme::design::Design::of(ui.ctx().style().visuals.dark_mode);
        ui.painter().text(
            Pos2::new(
                rect.min.x,
                rect.center().y + gx_ui_kit::widgets::native::TEXT_NUDGE_Y,
            ),
            egui::Align2::LEFT_CENTER,
            "Checking changes…",
            egui::FontId::new(13.0, gx_ui_kit::fonts::weight_family(400)),
            d.label_2,
        );
        y += CHOICE_ROW + BODY_GAP;
    }
    let height = error_box(ui, at(y), BODY_WIDTH, read_error);
    if height > 0.0 {
        y += height + BODY_GAP;
    }
    // 3. The box: on and fixed when only new files exist, off and fixed when there is nothing to choose between.
    let shown = plan.is_some_and(|p| p.effective_delete(st.delete_new));
    let enabled = plan.is_some_and(|p| !p.delete_disabled());
    let response = choice_enabled(ui, at(y), DELETE_LABEL, shown, "reset-delete-new", enabled);
    if response.clicked() && enabled {
        st.delete_new = !st.delete_new;
    }
    y += CHOICE_ROW;
    // 4. git's words.
    let height = error_box(ui, at(y + BODY_GAP), BODY_WIDTH, st.error.as_deref());
    if height > 0.0 {
        y += BODY_GAP + height;
    }
    ui.allocate_space(Vec2::new(BODY_WIDTH, y));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, tracked: bool, new: bool) -> GitItemStatus {
        GitItemStatus {
            name: name.to_owned(),
            is_tracked: tracked,
            is_new: new,
            ..GitItemStatus::default()
        }
    }

    fn plan_of(files: &[GitItemStatus]) -> Plan {
        plan(&in_scope(files, None))
    }

    /// Bug: the names went to `git clean` as patterns, so deleting `new[1].txt` also deleted `new1.txt`.
    #[test]
    fn a_name_with_pattern_characters_is_cleaned_literally() {
        let picked = vec!["new[1].txt".to_owned(), "plain.txt".to_owned()];
        let (_, params) = clean_command(Some(&picked));
        assert_eq!(params["paths"], json!([":(literal)new[1].txt", "plain.txt"]));
    }

    /// Spec (`isDeleteForced`, `isDeleteDisabled`, `effectiveDelete`): the box is the person's choice only with both kinds of file; with only
    /// new files it is on and fixed; with only tracked files, or none, it is off and fixed (a click or a stale `deleteNew` cannot turn it on).
    #[test]
    fn the_delete_box_is_a_choice_only_when_both_kinds_exist() {
        let mixed = plan_of(&[file("a", true, false), file("b", false, true)]);
        assert!(!mixed.delete_disabled());
        assert!(!mixed.effective_delete(false));
        assert!(mixed.effective_delete(true));
        let only_new = plan_of(&[file("b", false, true)]);
        assert!(only_new.delete_disabled() && only_new.delete_forced());
        assert!(only_new.effective_delete(false), "forced on");
        let only_tracked = plan_of(&[file("a", true, false)]);
        assert!(only_tracked.delete_disabled() && !only_tracked.delete_forced());
        assert!(!only_tracked.effective_delete(true), "nothing new to delete");
        let none = plan_of(&[]);
        assert!(none.delete_disabled());
        assert!(!none.effective_delete(true));
    }

    /// Spec (`file.isNew || !file.isTracked`): a file git does not track counts as new even when the new flag is off.
    #[test]
    fn an_untracked_file_counts_as_new() {
        let p = plan_of(&[file("a", true, false), file("u", false, false)]);
        assert!(!p.delete_disabled());
    }

    /// Spec (`props.paths.includes(file.name)`): only the named files are looked at, and the plan follows them.
    #[test]
    fn paths_narrow_the_files_the_plan_looks_at() {
        let files = [file("a", true, false), file("b", false, true)];
        let only_a = vec!["a".to_owned()];
        let scoped = in_scope(&files, Some(&only_a));
        assert_eq!(scoped.len(), 1);
        assert!(plan(&scoped).delete_disabled(), "only a tracked file in scope");
        let none = vec!["zzz".to_owned()];
        assert!(in_scope(&files, Some(&none)).is_empty());
        assert_eq!(in_scope(&files, None).len(), 2);
    }

    /// Spec (`runDiscard`): no paths resets everything (core's confirmed hard reset); paths discard the tracked files among them; no tracked
    /// file among them runs nothing.
    #[test]
    fn the_discard_is_the_hard_reset_or_a_checkout_of_the_tracked_files() {
        assert_eq!(
            discard_command(None, &[]),
            Some(("resetClean.reset", json!({ "mode": "hard", "confirmed": true })))
        );
        let paths = vec!["a".to_owned(), "b".to_owned()];
        let tracked = vec!["a".to_owned()];
        assert_eq!(
            discard_command(Some(&paths), &tracked),
            Some((
                "commit.discardChanges",
                json!({ "paths": ["a"], "confirmed": true })
            ))
        );
        assert_eq!(discard_command(Some(&paths), &[]), None);
    }

    /// Spec (`desktopServices.clean(paths)`): the non-ignored files and directories, under the paths when there are some.
    #[test]
    fn the_clean_takes_new_files_and_directories_under_the_paths() {
        assert_eq!(
            clean_command(None),
            (
                "resetClean.clean",
                json!({ "mode": "only-non-ignored", "directories": true, "confirmed": true })
            )
        );
        let paths = vec!["new.txt".to_owned()];
        assert_eq!(
            clean_command(Some(&paths)).1,
            json!({ "mode": "only-non-ignored", "directories": true, "confirmed": true, "paths": ["new.txt"] })
        );
    }

    /// Spec (`tracked = files.filter(isTracked && !isNew)`): the checkout names only the tracked, not-new files in scope.
    #[test]
    fn only_tracked_files_are_checked_out() {
        let files = [
            file("a", true, false),
            file("b", false, true),
            file("c", true, true),
        ];
        let all = in_scope(&files, None);
        assert_eq!(tracked_names(&all), ["a"]);
    }
}
