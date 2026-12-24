//! App commands by id (`app-commands.tsx`): what the menu bar runs. A command with no entry here is shown greyed out, never clickable
//! with nothing behind it.

use gx_hotkeys_model::HotkeyCommand;
use gx_kernel::{ReadView, SessionId};
use gx_menu_model::hotkey_to_app_command;

use crate::branch_dialogs::Request;
use crate::browse::BrowseState;
use crate::popovers::{Action, FilterChoice};
use crate::Intent;

/// What a command does in the browse window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    /// The same as its keyboard shortcut.
    Key(HotkeyCommand),
    DeleteBranch,
    Rebase,
    CreateTag,
    DeleteTag,
    ResetChanges,
    Stashes,
    Grep,
    Archive,
    CompareSelected,
    CompareWithCurrent,
    CompareToBranch,
    Submodules,
    UpdateSubmodules,
    SyncSubmodules,
    Worktrees,
    Remotes,
    Popover(Action),
    Filter(FilterChoice),
    Bisect(&'static str),
    /// A row of the toolbar's Fetch drop-down.
    Remote(crate::pull_menu::Choice),
    StashStaged,
    UndoLastCommit,
    GoToMergeBase,
    /// "File History…" (false) and "Blame…" (true) of the file selected in the Diff tab.
    OfFile {
        blame: bool,
    },
    Shortcuts,
    /// Shows or hides a column of the grid.
    Column(&'static str),
    /// Where the commit's details are.
    InfoPosition(&'static str),
    /// A button of the banner over the history (continue, skip, abort, resolve).
    Banner(crate::repo_banner::Kind),
    CopyCommit(&'static str),
    FormatPatch,
    ApplyPatch,
    ViewPatch,
    Verify,
    Cleanup,
    Sparse,
    BisectDialog,
    Reflog,
    AddFiles,
    EditRepoFile(crate::repo_tools_dialogs::RepoFile),
    CompressDatabase,
    DeleteIndexLock,
}

/// The keys whose command runs in this window.
const KEYS: [HotkeyCommand; 26] = {
    use HotkeyCommand as C;
    [
        C::Refresh,
        C::Fetch,
        C::Pull,
        C::Push,
        C::Stash,
        C::PopStash,
        C::Commit,
        C::OpenSettings,
        C::CheckoutBranch,
        C::GoToCommit,
        C::GoToCurrentRevision,
        C::CommandLog,
        C::FileExplorer,
        C::OpenTerminal,
        C::OpenRepository,
        C::CloseRepository,
        C::ShowDashboard,
        C::FilterCommits,
        C::ToggleSidebar,
        C::ToggleDetails,
        C::NewBranch,
        C::MergeBranch,
        C::GoToParent,
        C::GoToChild,
        C::CherryPick,
        C::RevertCommit,
    ]
};

/// What the command `id` (with its first argument) does here, or `None` when the window has nothing to run for it.
pub fn action_of(id: &str, arg: Option<&str>) -> Option<Do> {
    use crate::browse_filter::Branches;
    use crate::pull_menu::Choice;
    use crate::repo_banner::Kind;
    let other = match id {
        "branch.checkoutRevision" => Some(Do::Key(HotkeyCommand::CheckoutRevision)),
        "repo.settings" => Some(Do::Key(HotkeyCommand::OpenSettings)),
        "branch.delete" => Some(Do::DeleteBranch),
        "branch.rebase" => Some(Do::Rebase),
        "tag.create" => Some(Do::CreateTag),
        "tag.delete" => Some(Do::DeleteTag),
        "changes.reset" => Some(Do::ResetChanges),
        // "Apply Stash…" lets the person choose the stash in the same dialog.
        "stash.manage" | "stash.apply" => Some(Do::Stashes),
        "stash.saveStaged" => Some(Do::StashStaged),
        "changes.undoLastCommit" => Some(Do::UndoLastCommit),
        "remote.fetchAll" => Some(Do::Remote(Choice::FetchAll)),
        "remote.fetchPruneAll" => Some(Do::Remote(Choice::FetchPruneAll)),
        "remote.pullMerge" => Some(Do::Remote(Choice::Merge)),
        "remote.pullRebase" => Some(Do::Remote(Choice::Rebase)),
        "history.goMergeBase" => Some(Do::GoToMergeBase),
        "history.fileHistory" => Some(Do::OfFile { blame: false }),
        "history.blame" => Some(Do::OfFile { blame: true }),
        "bisect.start" => Some(Do::Bisect("start")),
        "app.shortcuts" => Some(Do::Shortcuts),
        "history.grep" => Some(Do::Grep),
        "branch.archive" => Some(Do::Archive),
        "patch.format" => Some(Do::FormatPatch),
        "patch.apply" => Some(Do::ApplyPatch),
        "patch.view" => Some(Do::ViewPatch),
        "repo.verify" => Some(Do::Verify),
        "changes.clean" => Some(Do::Cleanup),
        "repo.sparse" => Some(Do::Sparse),
        "bisect.dialog" => Some(Do::BisectDialog),
        "history.reflog" => Some(Do::Reflog),
        "changes.addFiles" => Some(Do::AddFiles),
        "repo.editFile" => arg
            .and_then(crate::repo_tools_dialogs::RepoFile::of)
            .map(Do::EditRepoFile),
        "repo.gc" => Some(Do::CompressDatabase),
        "repo.deleteIndexLock" => Some(Do::DeleteIndexLock),
        "history.compareSelected" => Some(Do::CompareSelected),
        // The grid menu runs one and the same compare for both.
        "history.compareCurrent" | "history.compareWorkingDir" => Some(Do::CompareWithCurrent),
        "history.compareBranch" => Some(Do::CompareToBranch),
        "repo.submodules" => Some(Do::Submodules),
        "repo.submodulesUpdateAll" => Some(Do::UpdateSubmodules),
        "repo.submodulesSyncAll" => Some(Do::SyncSubmodules),
        "repo.worktrees" => Some(Do::Worktrees),
        "repo.remotes" => Some(Do::Remotes),
        "view.branches" => match arg {
            Some("all") => Some(Do::Popover(Action::Scope(Branches::All))),
            Some("current") => Some(Do::Popover(Action::Scope(Branches::Current))),
            Some("filtered") => Some(Do::Popover(Action::Scope(Branches::Filtered))),
            _ => None,
        },
        "view.column" => ["graph", "author", "date", "id"]
            .into_iter()
            .find(|name| Some(*name) == arg)
            .map(Do::Column),
        "view.infoPosition" => ["below", "left", "right"]
            .into_iter()
            .find(|name| Some(*name) == arg)
            .map(Do::InfoPosition),
        "view.toggleReflog" => Some(Do::Popover(Action::ToggleReflog)),
        "view.toggleFirstParent" => Some(Do::Popover(Action::ToggleFirstParent)),
        "history.filterDialog" => Some(Do::Filter(FilterChoice::Advanced)),
        "history.resetFilters" => Some(Do::Filter(FilterChoice::ResetAll)),
        "bisect.good" => Some(Do::Bisect("good")),
        "bisect.bad" => Some(Do::Bisect("bad")),
        "bisect.skip" => Some(Do::Bisect("skip")),
        "bisect.stop" => Some(Do::Bisect("stop")),
        "op.continue" => Some(Do::Banner(Kind::Continue)),
        "op.skip" => Some(Do::Banner(Kind::Skip)),
        "op.abort" => Some(Do::Banner(Kind::Abort)),
        "op.resolve" | "changes.resolveConflicts" => Some(Do::Banner(Kind::Resolve)),
        "commit.copy" => ["hash", "short", "subject", "message", "author", "date"]
            .into_iter()
            .find(|what| Some(*what) == arg)
            .map(Do::CopyCommit),
        _ => None,
    };
    other.or_else(|| {
        KEYS.into_iter()
            .find(|key| hotkey_to_app_command(*key) == Some(id))
            .map(Do::Key)
    })
}

/// Runs `id` in the browse window; false when there is nothing to run.
pub fn run(
    id: &str,
    arg: Option<&str>,
    state: &mut BrowseState,
    view: &ReadView<'_>,
    session: SessionId,
    ctx: &egui::Context,
    out: &mut Vec<Intent>,
) -> bool {
    let Some(what) = action_of(id, arg) else {
        return false;
    };
    let commit = crate::revision_grid::primary_commit(&state.grid);
    let or_head = || commit.clone().unwrap_or_else(|| "HEAD".to_owned());
    let dialogs = &mut state.toolbar.branch_dialogs;
    match what {
        Do::Key(key) => {
            return crate::hotkey_dispatch::run(key, state, view, session, out);
        }
        Do::DeleteBranch => dialogs.open(Request::Delete { selected: Vec::new() }),
        Do::Rebase => dialogs.open(Request::Rebase { onto: String::new() }),
        Do::CreateTag => dialogs.open(Request::CreateTag { revision: or_head() }),
        Do::DeleteTag => dialogs.open(Request::DeleteTag { tag: String::new() }),
        Do::ResetChanges => dialogs.open(Request::ResetChanges { paths: None }),
        Do::Stashes => dialogs.open(Request::Stash),
        Do::Grep => dialogs.open(Request::Grep { revision: or_head() }),
        Do::Archive => dialogs.open(Request::Archive {
            revision: commit.unwrap_or_default(),
        }),
        Do::CompareSelected => {
            let ids: Vec<String> = state.grid.selected.iter().cloned().collect();
            let [first, second] = ids.as_slice() else {
                return false;
            };
            dialogs.open(Request::Compare {
                first: first.clone(),
                second: second.clone(),
            });
        }
        Do::CompareWithCurrent => dialogs.open(Request::Compare {
            first: or_head(),
            second: "HEAD".to_owned(),
        }),
        Do::CompareToBranch => dialogs.open(Request::CompareToBranch { commit: or_head() }),
        Do::FormatPatch => dialogs.open(Request::FormatPatch),
        Do::ApplyPatch => dialogs.open(Request::ApplyPatch),
        Do::ViewPatch => dialogs.open(Request::ViewPatch),
        Do::Verify => dialogs.open(Request::Verify),
        Do::Cleanup => dialogs.open(Request::Cleanup),
        Do::Sparse => dialogs.open(Request::Sparse),
        Do::BisectDialog => dialogs.open(Request::Bisect),
        Do::Reflog => dialogs.open(Request::Reflog),
        Do::AddFiles => dialogs.open(Request::AddFiles),
        Do::EditRepoFile(file) => dialogs.open(Request::EditRepoFile(file)),
        Do::CompressDatabase => state.left.asks.push(crate::left_panel::LeftAsk::Tool {
            title: "Compress git database",
            params: serde_json::json!({ "action": "gc", "aggressive": false }),
        }),
        // No question first, as in the original; a notice says what happened.
        Do::DeleteIndexLock => {
            state.toolbar.index_lock = Some(crate::repo_tools_dialogs::ask_delete_index_lock(
                view, session, out,
            ));
        }
        Do::Submodules => dialogs.open(Request::Submodules),
        Do::Worktrees => dialogs.open(Request::Worktrees),
        Do::UpdateSubmodules => state.left.asks.push(crate::left_panel::LeftAsk::Tool {
            title: "Update submodules",
            params: crate::submodules_dialog::update_params(&[], false),
        }),
        Do::SyncSubmodules => state.left.asks.push(crate::left_panel::LeftAsk::Tool {
            title: "Synchronize submodules",
            params: crate::submodules_dialog::sync_params(None),
        }),
        Do::Banner(kind) => state.toolbar.banner.menu_press = Some(kind),
        Do::CopyCommit(what) => {
            return crate::revision_grid::copy_from_menu(&mut state.grid, ctx, session, what, out);
        }
        Do::Remotes => crate::remotes_dialog::open(&mut state.toolbar.remotes, session, out),
        // As when the toolbar's own popover chose the row.
        Do::Popover(action) => apply_row(&action, state, view, session, out),
        Do::Filter(choice) => {
            apply_row(&Action::Filter(choice), state, view, session, out);
            state.toolbar.popover.filter = Some(choice);
        }
        // The toolbar carries the row out, as when its own menu chose it.
        Do::Remote(choice) => state.toolbar.popover.pull = Some(choice),
        Do::StashStaged => out.push(crate::left_panel::stash_staged_intent(session)),
        Do::UndoLastCommit => state.toolbar.confirm.ask(undo_question(session)),
        Do::GoToMergeBase => {
            let ids: Vec<String> = state.grid.selected.iter().cloned().collect();
            let [first, second] = ids.as_slice() else {
                return false;
            };
            out.push(Intent::Run {
                id: "revisions.mergeBase".to_owned(),
                params: serde_json::json!({ "first": first, "second": second }),
                repo: Some(session.0),
            });
            state.grid.merge_base_of = Some((first.clone(), second.clone()));
        }
        Do::OfFile { blame } => {
            use crate::diff_file_menu::Pick;
            let Some(path) = state.lower.selected_file() else {
                return false;
            };
            let pick = if blame { Pick::Blame } else { Pick::History };
            state.lower.diff.asked = Some((pick, path.to_owned(), commit));
        }
        Do::Column(name) => out.push(state.layout.shown.toggle_column(name)),
        Do::InfoPosition(name) => out.push(crate::browse_layout::remember(
            crate::browse_layout::POSITION_KEY,
            serde_json::json!(name),
        )),
        Do::Shortcuts => {
            let path = gx_feature_workspace::current_path(view);
            crate::settings_dialog::open_shortcuts(&mut state.toolbar.settings, view, path.as_deref(), out);
        }
        Do::Bisect(action) => state.left.asks.push(crate::left_panel::LeftAsk::Bisect {
            action,
            revision: None,
        }),
    }
    true
}

/// "Undo Last Commit…" (`undoLastCommit`): always asked; a yes is a soft reset, so the commit's changes stay.
fn undo_question(session: SessionId) -> crate::confirm_dialog::Confirmation {
    crate::confirm_dialog::Confirmation {
        question: "Undo the last commit?".to_owned(),
        message: "Its changes stay in your working directory (a soft reset).".to_owned(),
        ok_label: "Undo commit".to_owned(),
        cancel_label: "Cancel".to_owned(),
        danger: false,
        asking: crate::confirm_dialog::Asking::Always,
        on_ok: vec![Intent::Run {
            id: "resetClean.reset".to_owned(),
            params: serde_json::json!({ "mode": "soft", "options": { "commit": "HEAD~1" } }),
            repo: Some(session.0),
        }],
        token: None,
    }
}

fn apply_row(
    action: &Action,
    state: &mut BrowseState,
    view: &ReadView<'_>,
    session: SessionId,
    out: &mut Vec<Intent>,
) {
    let branch = view
        .session::<gx_feature_status::StatusState>(session)
        .and_then(|status| status.branch().map(str::to_owned));
    let applied = crate::popovers::apply(action, session.0, branch.as_deref(), &mut state.toolbar.filter);
    out.extend(applied.intents);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkey_dispatch::Target;

    // Spec: a menu item with a shortcut does what the shortcut does, and one with nothing behind it has no action.
    #[test]
    fn a_menu_command_has_the_action_of_its_shortcut() {
        for key in KEYS {
            let id = hotkey_to_app_command(key).unwrap();
            assert!(action_of(id, None).is_some(), "{id}");
            assert!(
                !matches!(crate::hotkey_dispatch::target(key), Target::Absent(_)),
                "{id}"
            );
        }
        assert_eq!(
            action_of("repo.refresh", None),
            Some(Do::Key(HotkeyCommand::Refresh))
        );
        for id in ["app.about", "nothing"] {
            assert_eq!(action_of(id, None), None, "{id}");
        }
        assert_eq!(action_of("view.branches", Some("nope")), None);
    }
}
