//! The macOS menu bar ($SRC docs/plan/02-mac-native/menu-spec.md): GitExt, File, Edit, View, Repository, Changes, Branch,
//! Remote, History, Window, Help. System roles supply their own labels and shortcuts; repository-only items are
//! disabled (not hidden) while no repository is open. Ported: $SRC `features/app-menu/mac-spec.ts`.

use crate::context::{BranchesMode, InfoPosition};
use crate::spec::{
    sep, ColumnName, DynamicList, Label, MenuRole as R, MenuSpec, MenuSpecItem as I, MenuSpecMenu as M,
    MenuTopRole, Pred,
};
use gx_hotkeys_model::{HotkeyCommand as H, HotkeyScope as S};
use std::ops::Not;
use std::sync::OnceLock;

/// The macOS menu bar (built once).
pub fn mac_menu_spec() -> &'static MenuSpec {
    static SPEC: OnceLock<MenuSpec> = OnceLock::new();
    SPEC.get_or_init(build)
}

/// An item that only makes sense with a repository open (`...repo` in `$SRC`).
fn repo(item: I) -> I {
    item.enabled(Pred::HasRepo)
}

/// A system-role item (the OS supplies label and shortcut).
fn role(id: &'static str, role: R) -> I {
    I::new(id).role(role)
}

fn build() -> MenuSpec {
    vec![
        M::new(
            "app",
            "GitExt",
            vec![
                I::new("about").label("About GitExt").cmd("app.about"),
                I::new("updates")
                    .label("Check for Updates…")
                    .cmd("app.checkUpdates")
                    .hidden(Pred::CanCheckForUpdates.not()),
                sep("s1"),
                I::new("settings")
                    .label("Settings…")
                    .cmd("app.settings")
                    .hotkey(H::OpenSettings),
                sep("s2"),
                role("services", R::Services),
                sep("s3"),
                role("hide", R::Hide),
                role("hide-others", R::HideOthers),
                role("unhide", R::Unhide),
                sep("s4"),
                I::new("quit").label("Quit GitExt").role(R::Quit),
            ],
        ),
        M::new(
            "file",
            "File",
            vec![
                I::new("new")
                    .label("New Repository…")
                    .cmd("repo.create")
                    .hotkey(H::NewRepository),
                I::new("open")
                    .label("Open Repository…")
                    .cmd("repo.open")
                    .hotkey(H::OpenRepository),
                I::new("recent").label("Open Recent").dynamic(DynamicList::Recent),
                I::new("favorites")
                    .label("Favorite Repositories")
                    .dynamic(DynamicList::Favorites),
                I::new("clone")
                    .label("Clone Repository…")
                    .cmd("repo.clone")
                    .hotkey(H::CloneRepository),
                sep("s1"),
                I::new("close")
                    .label("Close Repository")
                    .cmd("repo.close")
                    .hotkey(H::CloseRepository),
            ],
        ),
        M::new(
            "edit",
            "Edit",
            vec![
                role("undo", R::Undo),
                role("redo", R::Redo),
                sep("s1"),
                role("cut", R::Cut),
                role("copy", R::Copy),
                role("paste", R::Paste),
                role("paste-match", R::PasteAndMatchStyle),
                role("delete", R::Delete),
                role("select-all", R::SelectAll),
                sep("s2"),
                repo(
                    I::new("find")
                        .label("Find in List…")
                        .cmd("list.find")
                        .hotkey(H::FindInList),
                ),
                repo(
                    I::new("filter")
                        .label("Filter Commits…")
                        .cmd("list.focusFilter")
                        .hotkey(H::FilterCommits),
                ),
                I::new("copy-commit").label("Copy").children(vec![
                    I::new("copy-hash")
                        .label("Commit Hash")
                        .cmd("commit.copy")
                        .args(&["hash"])
                        .enabled(Pred::Selected(1)),
                    I::new("copy-short")
                        .label("Short Hash")
                        .cmd("commit.copy")
                        .args(&["short"])
                        .enabled(Pred::Selected(1)),
                    I::new("copy-subject")
                        .label("Message (First Line)")
                        .cmd("commit.copy")
                        .args(&["subject"])
                        .enabled(Pred::Selected(1)),
                    I::new("copy-message")
                        .label("Message (Full)")
                        .cmd("commit.copy")
                        .args(&["message"])
                        .enabled(Pred::Selected(1)),
                    I::new("copy-author")
                        .label("Author")
                        .cmd("commit.copy")
                        .args(&["author"])
                        .enabled(Pred::Selected(1)),
                    I::new("copy-date")
                        .label("Date")
                        .cmd("commit.copy")
                        .args(&["date"])
                        .enabled(Pred::Selected(1)),
                ]),
            ],
        ),
        M::new(
            "view",
            "View",
            vec![
                repo(
                    I::new("all-branches")
                        .label("Show All Branches")
                        .cmd("view.branches")
                        .args(&["all"])
                        .checked(Pred::BranchesIs(BranchesMode::All))
                        .radio(),
                ),
                repo(
                    I::new("current-branch")
                        .label("Show Current Branch Only")
                        .cmd("view.branches")
                        .args(&["current"])
                        .checked(Pred::BranchesIs(BranchesMode::Current))
                        .radio(),
                ),
                repo(
                    I::new("filtered-branches")
                        .label("Show Filtered Branches")
                        .cmd("view.branches")
                        .args(&["filtered"])
                        .checked(Pred::BranchesIs(BranchesMode::Filtered))
                        .radio(),
                ),
                repo(
                    I::new("reflog")
                        .label("Show Reflog")
                        .cmd("view.toggleReflog")
                        .checked(Pred::ShowReflog),
                ),
                repo(
                    I::new("first-parent")
                        .label("Show Only First Parent")
                        .cmd("view.toggleFirstParent")
                        .checked(Pred::FirstParentOnly),
                ),
                sep("s1"),
                I::new("columns").label("Columns").children(vec![
                    repo(
                        I::new("col-graph")
                            .label("Graph")
                            .cmd("view.column")
                            .args(&["graph"])
                            .checked(Pred::ColumnShown(ColumnName::Graph)),
                    ),
                    repo(
                        I::new("col-author")
                            .label("Author")
                            .cmd("view.column")
                            .args(&["author"])
                            .checked(Pred::ColumnShown(ColumnName::Author)),
                    ),
                    repo(
                        I::new("col-date")
                            .label("Date")
                            .cmd("view.column")
                            .args(&["date"])
                            .checked(Pred::ColumnShown(ColumnName::Date)),
                    ),
                    repo(
                        I::new("col-id")
                            .label("Commit ID")
                            .cmd("view.column")
                            .args(&["id"])
                            .checked(Pred::ColumnShown(ColumnName::Id)),
                    ),
                ]),
                sep("s2"),
                repo(
                    I::new("toggle-left")
                        .computed_label(Label::ToggleSidebar)
                        .cmd("view.toggleLeftPanel")
                        .hotkey(H::ToggleSidebar),
                ),
                repo(
                    I::new("toggle-lower")
                        .computed_label(Label::ToggleDetails)
                        .cmd("view.toggleLowerPane")
                        .hotkey(H::ToggleDetails),
                ),
                I::new("info-position").label("Details Position").children(vec![
                    repo(
                        I::new("info-below")
                            .label("Below the List")
                            .cmd("view.infoPosition")
                            .args(&["below"])
                            .checked(Pred::InfoPositionIs(InfoPosition::Below))
                            .radio(),
                    ),
                    repo(
                        I::new("info-left")
                            .label("Left of the List")
                            .cmd("view.infoPosition")
                            .args(&["left"])
                            .checked(Pred::InfoPositionIs(InfoPosition::Left))
                            .radio(),
                    ),
                    repo(
                        I::new("info-right")
                            .label("Right of the List")
                            .cmd("view.infoPosition")
                            .args(&["right"])
                            .checked(Pred::InfoPositionIs(InfoPosition::Right))
                            .radio(),
                    ),
                ]),
                sep("s3"),
                role("reset-zoom", R::ResetZoom),
                role("zoom-in", R::ZoomIn),
                role("zoom-out", R::ZoomOut),
                sep("s4"),
                role("fullscreen", R::ToggleFullScreen),
                // Development builds only (finding F3): a packaged app must not ship Reload / DevTools.
                sep("dev-sep").hidden(Pred::IsDev.not()),
                role("reload", R::Reload).hidden(Pred::IsDev.not()),
                role("devtools", R::ToggleDevTools).hidden(Pred::IsDev.not()),
            ],
        ),
        M::new(
            "repository",
            "Repository",
            vec![
                repo(
                    I::new("refresh")
                        .label("Refresh")
                        .cmd("repo.refresh")
                        .hotkey(H::Refresh),
                ),
                sep("s1"),
                repo(
                    I::new("remotes")
                        .label("Remote Repositories…")
                        .cmd("repo.remotes"),
                ),
                I::new("submodules").label("Submodules").children(vec![
                    repo(I::new("sub-manage").label("Manage…").cmd("repo.submodules")),
                    repo(
                        I::new("sub-update")
                            .label("Update All")
                            .cmd("repo.submodulesUpdateAll"),
                    ),
                    repo(
                        I::new("sub-sync")
                            .label("Synchronize All")
                            .cmd("repo.submodulesSyncAll"),
                    ),
                ]),
                repo(I::new("worktrees").label("Worktrees…").cmd("repo.worktrees")),
                repo(I::new("sparse").label("Sparse Checkout…").cmd("repo.sparse")),
                sep("s2"),
                I::new("edit-files").label("Edit").children(vec![
                    repo(
                        I::new("gitignore")
                            .label(".gitignore")
                            .cmd("repo.editFile")
                            .args(&[".gitignore"]),
                    ),
                    repo(
                        I::new("exclude")
                            .label(".git/info/exclude")
                            .cmd("repo.editFile")
                            .args(&["info/exclude"]),
                    ),
                    repo(
                        I::new("gitattributes")
                            .label(".gitattributes")
                            .cmd("repo.editFile")
                            .args(&[".gitattributes"]),
                    ),
                    repo(
                        I::new("mailmap")
                            .label(".mailmap")
                            .cmd("repo.editFile")
                            .args(&[".mailmap"]),
                    ),
                    repo(
                        I::new("config")
                            .label(".git/config")
                            .cmd("repo.editFile")
                            .args(&["config"]),
                    ),
                ]),
                I::new("maintenance").label("Maintenance").children(vec![
                    repo(I::new("gc").label("Compress Database").cmd("repo.gc")),
                    repo(I::new("verify").label("Recover Lost Objects…").cmd("repo.verify")),
                    repo(
                        I::new("index-lock")
                            .label("Delete index.lock")
                            .cmd("repo.deleteIndexLock"),
                    ),
                ]),
                sep("s3"),
                repo(
                    I::new("reveal")
                        .label("Show in Finder")
                        .cmd("repo.reveal")
                        .hotkey(H::FileExplorer),
                ),
                repo(
                    I::new("terminal")
                        .label("Open in Terminal")
                        .cmd("repo.openTerminal")
                        .hotkey(H::OpenTerminal),
                ),
                repo(
                    I::new("command-log")
                        .label("Show Command Log")
                        .cmd("app.commandLog")
                        .hotkey(H::CommandLog),
                ),
                sep("s4"),
                repo(
                    I::new("repo-settings")
                        .label("Repository Settings…")
                        .cmd("repo.settings"),
                ),
            ],
        ),
        M::new(
            "changes",
            "Changes",
            vec![
                repo(
                    I::new("commit")
                        .label("Commit…")
                        .cmd("changes.commit")
                        .hotkey(H::Commit),
                ),
                I::new("undo-commit")
                    .label("Undo Last Commit…")
                    .cmd("changes.undoLastCommit")
                    .enabled(Pred::RepoAndCanOperate),
                sep("s1"),
                I::new("stash").label("Stash").children(vec![
                    repo(
                        I::new("stash-save")
                            .label("Stash Changes")
                            .cmd("stash.save")
                            .hotkey(H::Stash),
                    ),
                    repo(
                        I::new("stash-staged")
                            .label("Stash Staged Changes")
                            .cmd("stash.saveStaged"),
                    ),
                    repo(I::new("stash-pop").label("Pop Stash").cmd("stash.pop")),
                    repo(I::new("stash-apply").label("Apply Stash…").cmd("stash.apply")),
                    repo(
                        I::new("stash-manage")
                            .label("Manage Stashes…")
                            .cmd("stash.manage"),
                    ),
                ]),
                repo(I::new("reset").label("Reset Changes…").cmd("changes.reset")),
                repo(
                    I::new("clean")
                        .label("Clean Working Directory…")
                        .cmd("changes.clean"),
                ),
                repo(I::new("add-files").label("Add Files…").cmd("changes.addFiles")),
                sep("s2"),
                I::new("patches").label("Patches").children(vec![
                    repo(I::new("patch-format").label("Format Patch…").cmd("patch.format")),
                    repo(I::new("patch-apply").label("Apply Patch…").cmd("patch.apply")),
                    repo(I::new("patch-view").label("View Patch File…").cmd("patch.view")),
                ]),
                I::new("resolve")
                    .label("Resolve Conflicts…")
                    .cmd("changes.resolveConflicts")
                    .enabled(Pred::HasConflicts),
            ],
        ),
        M::new(
            "branch",
            "Branch",
            vec![
                repo(
                    I::new("new-branch")
                        .label("New Branch…")
                        .cmd("branch.create")
                        .hotkey(H::NewBranch),
                ),
                repo(
                    I::new("checkout")
                        .label("Checkout Branch…")
                        .cmd("branch.checkout")
                        .hotkey(H::CheckoutBranch),
                ),
                repo(
                    I::new("delete-branch")
                        .label("Delete Branch…")
                        .cmd("branch.delete"),
                ),
                sep("s1"),
                I::new("merge")
                    .label("Merge into Current Branch…")
                    .cmd("branch.merge")
                    .hotkey(H::MergeBranch)
                    .enabled(Pred::NotDetached),
                repo(I::new("rebase").label("Rebase…").cmd("branch.rebase")),
                repo(
                    I::new("cherry-pick")
                        .label("Cherry Pick…")
                        .cmd("branch.cherryPick")
                        .hotkey(H::CherryPick)
                        .scope(S::RevisionGrid),
                ),
                I::new("revert")
                    .label("Revert Commit…")
                    .cmd("branch.revert")
                    .hotkey(H::RevertCommit)
                    .scope(S::RevisionGrid)
                    .enabled(Pred::Selected(1)),
                sep("s2"),
                repo(I::new("new-tag").label("New Tag…").cmd("tag.create")),
                repo(I::new("delete-tag").label("Delete Tag…").cmd("tag.delete")),
                sep("s3"),
                repo(
                    I::new("checkout-revision")
                        .label("Checkout Revision…")
                        .cmd("branch.checkoutRevision")
                        .hotkey(H::CheckoutRevision)
                        .scope(S::RevisionGrid),
                ),
                repo(I::new("archive").label("Archive Revision…").cmd("branch.archive")),
                sep("s4"),
                I::new("in-progress").label("In Progress").children(vec![
                    I::new("op-resolve")
                        .label("Resolve Conflicts…")
                        .cmd("op.resolve")
                        .enabled(Pred::All(vec![Pred::InOperation, Pred::HasConflicts])),
                    I::new("op-continue")
                        .computed_label(Label::ContinueOperation)
                        .cmd("op.continue")
                        .enabled(Pred::CanContinue),
                    I::new("op-skip")
                        .computed_label(Label::SkipOperation)
                        .cmd("op.skip")
                        .enabled(Pred::CanSkip),
                    I::new("op-abort")
                        .computed_label(Label::AbortOperation)
                        .cmd("op.abort")
                        .enabled(Pred::InOperation),
                ]),
            ],
        ),
        M::new(
            "remote",
            "Remote",
            vec![
                repo(
                    I::new("fetch")
                        .label("Fetch")
                        .cmd("remote.fetch")
                        .hotkey(H::Fetch),
                ),
                repo(I::new("fetch-all").label("Fetch All").cmd("remote.fetchAll")),
                repo(
                    I::new("fetch-prune")
                        .label("Fetch and Prune All")
                        .cmd("remote.fetchPruneAll"),
                ),
                sep("s1"),
                repo(I::new("pull").label("Pull…").cmd("remote.pull").hotkey(H::Pull)),
                repo(I::new("pull-merge").label("Pull (Merge)").cmd("remote.pullMerge")),
                repo(
                    I::new("pull-rebase")
                        .label("Pull (Rebase)")
                        .cmd("remote.pullRebase"),
                ),
                repo(I::new("push").label("Push…").cmd("remote.push").hotkey(H::Push)),
                sep("s2"),
                repo(
                    I::new("manage-remotes")
                        .label("Manage Remotes…")
                        .cmd("repo.remotes"),
                ),
            ],
        ),
        M::new(
            "history",
            "History",
            vec![
                repo(
                    I::new("go-head")
                        .label("Go to Current Revision")
                        .cmd("history.goHead")
                        .hotkey(H::GoToCurrentRevision),
                ),
                repo(
                    I::new("go-commit")
                        .label("Go to Commit…")
                        .cmd("history.goCommit")
                        .hotkey(H::GoToCommit),
                ),
                I::new("go-parent")
                    .label("Go to Parent")
                    .cmd("history.goParent")
                    .hotkey(H::GoToParent)
                    .enabled(Pred::Selected(1)),
                I::new("go-child")
                    .label("Go to Child")
                    .cmd("history.goChild")
                    .hotkey(H::GoToChild)
                    .enabled(Pred::Selected(1)),
                I::new("go-merge-base")
                    .label("Go to Merge Base")
                    .cmd("history.goMergeBase")
                    .enabled(Pred::Selected(2)),
                sep("s1"),
                I::new("compare-selected")
                    .label("Compare Selected Commits")
                    .cmd("history.compareSelected")
                    .enabled(Pred::Selected(2)),
                I::new("compare-current")
                    .label("Compare with Current Branch")
                    .cmd("history.compareCurrent")
                    .enabled(Pred::Selected(1)),
                I::new("compare-worktree")
                    .label("Compare with Working Directory")
                    .cmd("history.compareWorkingDir")
                    .enabled(Pred::Selected(1)),
                I::new("compare-branch")
                    .label("Compare to Branch…")
                    .cmd("history.compareBranch")
                    .enabled(Pred::Selected(1)),
                sep("s2"),
                I::new("file-history")
                    .label("File History…")
                    .cmd("history.fileHistory")
                    .enabled(Pred::HasFileSelected),
                I::new("blame")
                    .label("Blame…")
                    .cmd("history.blame")
                    .enabled(Pred::HasFileSelected),
                repo(I::new("grep").label("Find in Commit Files…").cmd("history.grep")),
                sep("s3"),
                repo(I::new("reflog").label("Show Reflog…").cmd("history.reflog")),
                I::new("bisect").label("Bisect").children(vec![
                    repo(I::new("bisect-dialog").label("Bisect…").cmd("bisect.dialog")),
                    sep("bisect-s1"),
                    I::new("bisect-start")
                        .label("Start")
                        .cmd("bisect.start")
                        .enabled(Pred::CanStartBisect),
                    I::new("bisect-good")
                        .label("Mark Good")
                        .cmd("bisect.good")
                        .enabled(Pred::IsBisecting),
                    I::new("bisect-bad")
                        .label("Mark Bad")
                        .cmd("bisect.bad")
                        .enabled(Pred::IsBisecting),
                    I::new("bisect-skip")
                        .label("Skip")
                        .cmd("bisect.skip")
                        .enabled(Pred::IsBisecting),
                    I::new("bisect-stop")
                        .label("Stop")
                        .cmd("bisect.stop")
                        .enabled(Pred::IsBisecting),
                ]),
                sep("s4"),
                repo(
                    I::new("filter-dialog")
                        .label("Advanced Filter…")
                        .cmd("history.filterDialog"),
                ),
                repo(
                    I::new("reset-filters")
                        .label("Reset Filters")
                        .cmd("history.resetFilters"),
                ),
            ],
        ),
        M::new(
            "window",
            "Window",
            vec![
                role("minimize", R::Minimize),
                role("zoom", R::Zoom),
                sep("s1"),
                I::new("dashboard")
                    .label("Show Dashboard")
                    .cmd("window.dashboard")
                    .hotkey(H::ShowDashboard),
                sep("s2"),
                role("front", R::Front),
            ],
        )
        .role(MenuTopRole::Window),
        M::new(
            "help",
            "Help",
            vec![
                I::new("shortcuts")
                    .label("Keyboard Shortcuts…")
                    .cmd("app.shortcuts"),
                sep("s1"),
                I::new("changelog").label("Changelog").cmd("app.changelog"),
            ],
        )
        .role(MenuTopRole::Help),
    ]
}
