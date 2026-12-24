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
const KEYS: [HotkeyCommand; 24] = {
    use HotkeyCommand as C;
    [
        C::Refresh,
        C::Fetch,
        C::Pull,
        C::Push,
        C::Stash,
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
    use crate::repo_banner::Kind;
    let other = match id {
        "branch.checkoutRevision" => Some(Do::Key(HotkeyCommand::CheckoutRevision)),
        "repo.settings" => Some(Do::Key(HotkeyCommand::OpenSettings)),
        "branch.delete" => Some(Do::DeleteBranch),
        "branch.rebase" => Some(Do::Rebase),
        "tag.create" => Some(Do::CreateTag),
        "tag.delete" => Some(Do::DeleteTag),
        "changes.reset" => Some(Do::ResetChanges),
        "stash.manage" => Some(Do::Stashes),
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
        Do::Bisect(action) => state.left.asks.push(crate::left_panel::LeftAsk::Bisect {
            action,
            revision: None,
        }),
    }
    true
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
