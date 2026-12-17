//! The classic (Windows/Linux) menu bar, in the original's order and wording (`FormBrowse.Designer.cs`): Start,
//! Dashboard, Repository, Commands, Navigate, View, Tools, Help, with `&` mnemonics and icons. Repository-only menus
//! are hidden while no repository is open (the Dashboard shows just Start / Tools / Help).
//! Ported: $SRC `features/app-menu/windows-spec.ts`.

use crate::context::{BranchesMode, InfoPosition};
use crate::spec::{sep, ColumnName, DynamicList, MenuSpec, MenuSpecItem as I, MenuSpecMenu as M, Pred};
use gx_hotkeys_model::HotkeyCommand as H;
use std::sync::OnceLock;

/// The classic menu bar (built once).
pub fn windows_menu_spec() -> &'static MenuSpec {
    static SPEC: OnceLock<MenuSpec> = OnceLock::new();
    SPEC.get_or_init(build)
}

fn build() -> MenuSpec {
    vec![
        // 1. Start: always visible.
        M::new(
            "start",
            "&Start",
            vec![
                I::new("init")
                    .label("&Create new repository…")
                    .icon("RepoCreate")
                    .cmd("repo.create"),
                I::new("open")
                    .label("&Open…")
                    .icon("RepoOpen")
                    .cmd("repo.open")
                    .hotkey(H::OpenRepository),
                I::new("favorites")
                    .label("&Favorite repositories")
                    .dynamic(DynamicList::Favorites),
                I::new("recent")
                    .label("&Recent repositories")
                    .icon("RecentRepositories")
                    .dynamic(DynamicList::Recent),
                sep("s1"),
                I::new("clone")
                    .label("C&lone repository…")
                    .icon("CloneRepoGit")
                    .cmd("repo.clone"),
                sep("s2"),
                I::new("exit").label("E&xit").cmd("app.quit").shortcut("Ctrl+Q"),
            ],
        ),
        // 2. Dashboard: only with a repository open (it is the way back to the dashboard).
        M::new(
            "dashboard",
            "&Dashboard",
            vec![I::new("refresh-dashboard")
                .label("&Refresh")
                .cmd("window.dashboard")],
        )
        .hidden(Pred::NoRepo),
        M::new(
            "repository",
            "&Repository",
            vec![
                I::new("refresh")
                    .label("&Refresh")
                    .icon("ReloadRevisions")
                    .cmd("repo.refresh")
                    .hotkey(H::Refresh),
                I::new("explorer")
                    .label("File E&xplorer")
                    .icon("BrowseFileExplorer")
                    .cmd("repo.reveal")
                    .hotkey(H::FileExplorer),
                sep("s1"),
                I::new("remotes")
                    .label("Remo&te repositories…")
                    .icon("Remotes")
                    .cmd("repo.remotes"),
                sep("s2"),
                I::new("submodules")
                    .label("Manage &submodules…")
                    .icon("SubmodulesManage")
                    .cmd("repo.submodules"),
                I::new("update-submodules")
                    .label("&Update all submodules")
                    .icon("SubmodulesUpdate")
                    .cmd("repo.submodulesUpdateAll"),
                I::new("sync-submodules")
                    .label("Synchronize all su&bmodules")
                    .icon("SubmodulesSync")
                    .cmd("repo.submodulesSyncAll"),
                sep("s3"),
                I::new("worktrees")
                    .label("Manage &worktrees…")
                    .icon("WorkTree")
                    .cmd("repo.worktrees"),
                sep("s4"),
                I::new("gitignore")
                    .label("Edit .git&ignore")
                    .icon("EditGitIgnore")
                    .cmd("repo.editFile")
                    .args(&[".gitignore"]),
                I::new("exclude")
                    .label("Edit .git/info/&exclude")
                    .cmd("repo.editFile")
                    .args(&["info/exclude"]),
                I::new("gitattributes")
                    .label("Edit .git&attributes")
                    .cmd("repo.editFile")
                    .args(&[".gitattributes"]),
                I::new("mailmap")
                    .label("Edit .&mailmap")
                    .cmd("repo.editFile")
                    .args(&[".mailmap"]),
                I::new("sparse").label("Sparse Wor&king Copy").cmd("repo.sparse"),
                sep("s5"),
                I::new("maintenance")
                    .label("&Git maintenance")
                    .icon("Maintenance")
                    .children(vec![
                        I::new("gc")
                            .label("Compress git database")
                            .icon("CompressGitDatabase")
                            .cmd("repo.gc"),
                        I::new("verify")
                            .label("Recover lost objects…")
                            .icon("RecoverLostObjects")
                            .cmd("repo.verify"),
                        I::new("index-lock")
                            .label("Delete index.lock")
                            .icon("DeleteIndexLock")
                            .cmd("repo.deleteIndexLock"),
                        I::new("edit-config")
                            .label("Edit local .git/config")
                            .icon("EditGitConfig")
                            .cmd("repo.editFile")
                            .args(&["config"]),
                    ]),
                I::new("repo-settings")
                    .label("Rep&ository settings…")
                    .cmd("repo.settings"),
                sep("s6"),
                I::new("close")
                    .label("&Close (go to Dashboard)")
                    .cmd("repo.close"),
            ],
        )
        .hidden(Pred::NoRepo),
        M::new(
            "commands",
            "&Commands",
            vec![
                I::new("commit")
                    .label("&Commit…")
                    .icon("RepoStateStaged")
                    .cmd("changes.commit")
                    .hotkey(H::Commit),
                I::new("undo-commit")
                    .label("&Undo last commit…")
                    .cmd("changes.undoLastCommit")
                    .enabled(Pred::CanOperate),
                I::new("pull")
                    .label("Pull&/Fetch…")
                    .icon("Pull")
                    .cmd("remote.pull")
                    .hotkey(H::Pull),
                I::new("push")
                    .label("&Push…")
                    .icon("Push")
                    .cmd("remote.push")
                    .hotkey(H::Push),
                sep("s1"),
                I::new("stash")
                    .label("Ma&nage stashes…")
                    .icon("stash")
                    .cmd("stash.manage"),
                I::new("reset")
                    .label("&Reset changes…")
                    .icon("ResetWorkingDirChanges")
                    .cmd("changes.reset"),
                I::new("cleanup")
                    .label("Clean &working directory…")
                    .icon("CleanupRepo")
                    .cmd("changes.clean"),
                I::new("add-files")
                    .label("A&dd files…")
                    .icon("FileStatusAdded")
                    .cmd("changes.addFiles"),
                sep("s2"),
                I::new("branch")
                    .label("Create &branch…")
                    .icon("BranchCreate")
                    .cmd("branch.create"),
                I::new("delete-branch")
                    .label("De&lete branch…")
                    .icon("BranchDelete")
                    .cmd("branch.delete"),
                I::new("checkout-branch")
                    .label("Chec&kout branch…")
                    .icon("BranchCheckout")
                    .cmd("branch.checkout")
                    .hotkey(H::CheckoutBranch),
                I::new("merge")
                    .label("&Merge branches…")
                    .icon("Merge")
                    .cmd("branch.merge"),
                I::new("rebase")
                    .label("R&ebase…")
                    .icon("Rebase")
                    .cmd("branch.rebase"),
                I::new("solve")
                    .label("&Solve merge conflicts…")
                    .icon("SolveMerge")
                    .cmd("changes.resolveConflicts"),
                sep("s3"),
                I::new("tag")
                    .label("Create &tag…")
                    .icon("TagCreate")
                    .cmd("tag.create"),
                I::new("delete-tag")
                    .label("&Delete tag…")
                    .icon("TagDelete")
                    .cmd("tag.delete"),
                sep("s4"),
                I::new("cherry-pick")
                    .label("Cherr&y pick…")
                    .icon("CherryPick")
                    .cmd("branch.cherryPick"),
                I::new("archive")
                    .label("Archi&ve revision…")
                    .icon("ArchiveRevision")
                    .cmd("branch.archive"),
                I::new("checkout-revision")
                    .label("Check&out revision…")
                    .icon("checkout")
                    .cmd("branch.checkoutRevision"),
                I::new("bisect")
                    .label("B&isect…")
                    .icon("Bisect")
                    .cmd("bisect.dialog"),
                I::new("reflog")
                    .label("Show reflo&g…")
                    .icon("Book")
                    .cmd("history.reflog"),
                sep("s5"),
                I::new("format-patch")
                    .label("&Format patch…")
                    .icon("PatchFormat")
                    .cmd("patch.format"),
                I::new("apply-patch")
                    .label("&Apply patch…")
                    .icon("PatchApply")
                    .cmd("patch.apply"),
                I::new("view-patch")
                    .label("View patc&h file…")
                    .icon("PatchView")
                    .cmd("patch.view"),
            ],
        )
        .hidden(Pred::NoRepo),
        M::new(
            "navigate",
            "&Navigate",
            vec![
                I::new("go-head")
                    .label("Go to current &revision")
                    .icon("GotoCurrentRevision")
                    .cmd("history.goHead")
                    .hotkey(H::GoToCurrentRevision),
                I::new("go-commit")
                    .label("&Go to commit…")
                    .icon("GotoCommit")
                    .cmd("history.goCommit")
                    .hotkey(H::GoToCommit),
                sep("s1"),
                I::new("go-parent")
                    .label("Go to &parent commit")
                    .icon("GoToParentCommit")
                    .cmd("history.goParent"),
                I::new("go-child")
                    .label("Go to &child commit")
                    .icon("GoToChildCommit")
                    .cmd("history.goChild"),
                // The classic strip checks only the count (no repository test), as `$SRC` does.
                I::new("go-merge-base")
                    .label("Go to merge &base")
                    .icon("GoToMergeBaseCommit")
                    .cmd("history.goMergeBase")
                    .enabled(Pred::SelectedCountIs(2)),
                sep("s2"),
                I::new("find")
                    .label("&Find in list…")
                    .cmd("list.find")
                    .hotkey(H::FindInList),
            ],
        )
        .hidden(Pred::NoRepo),
        M::new(
            "view",
            "&View",
            vec![
                I::new("all-branches")
                    .label("Show &all branches")
                    .cmd("view.branches")
                    .args(&["all"])
                    .checked(Pred::BranchesIs(BranchesMode::All)),
                I::new("current-branch")
                    .label("Show &current branch only")
                    .cmd("view.branches")
                    .args(&["current"])
                    .checked(Pred::BranchesIs(BranchesMode::Current)),
                I::new("filtered-branches")
                    .label("Show &filtered branches")
                    .cmd("view.branches")
                    .args(&["filtered"])
                    .checked(Pred::BranchesIs(BranchesMode::Filtered)),
                I::new("reflog")
                    .label("Show &reflog")
                    .cmd("view.toggleReflog")
                    .checked(Pred::ShowReflog),
                I::new("first-parent")
                    .label("Show only &first parent")
                    .cmd("view.toggleFirstParent")
                    .checked(Pred::FirstParentOnly),
                sep("s1"),
                I::new("col-graph")
                    .label("Show revision &graph")
                    .cmd("view.column")
                    .args(&["graph"])
                    .checked(Pred::ColumnShown(ColumnName::Graph)),
                I::new("col-author")
                    .label("Show author name column")
                    .cmd("view.column")
                    .args(&["author"])
                    .checked(Pred::ColumnShown(ColumnName::Author)),
                I::new("col-date")
                    .label("Show date column")
                    .cmd("view.column")
                    .args(&["date"])
                    .checked(Pred::ColumnShown(ColumnName::Date)),
                I::new("col-id")
                    .label("Show commit ID column")
                    .cmd("view.column")
                    .args(&["id"])
                    .checked(Pred::ColumnShown(ColumnName::Id)),
                sep("s2"),
                I::new("toggle-left")
                    .label("Show &left panel")
                    .icon("LayoutSidebarLeft")
                    .cmd("view.toggleLeftPanel")
                    .checked(Pred::ShowLeftPanel),
                I::new("toggle-split")
                    .label("Show &lower pane")
                    .icon("LayoutFooter")
                    .cmd("view.toggleLowerPane")
                    .checked(Pred::ShowLowerPane),
                I::new("info-position")
                    .label("Commit &info position")
                    .children(vec![
                        I::new("info-below")
                            .label("Below the list")
                            .cmd("view.infoPosition")
                            .args(&["below"])
                            .checked(Pred::InfoPositionIs(InfoPosition::Below)),
                        I::new("info-left")
                            .label("Left of the list")
                            .icon("LayoutSidebarTopLeft")
                            .cmd("view.infoPosition")
                            .args(&["left"])
                            .checked(Pred::InfoPositionIs(InfoPosition::Left)),
                        I::new("info-right")
                            .label("Right of the list")
                            .icon("LayoutSidebarTopRight")
                            .cmd("view.infoPosition")
                            .args(&["right"])
                            .checked(Pred::InfoPositionIs(InfoPosition::Right)),
                    ]),
                sep("s3"),
                I::new("output-log")
                    .label("Git &command log")
                    .icon("GitCommandLog")
                    .cmd("app.commandLog")
                    .hotkey(H::CommandLog),
            ],
        )
        .hidden(Pred::NoRepo),
        // Tools: visible on the Dashboard too, with its repository-only entries hidden item by item.
        M::new(
            "tools",
            "&Tools",
            vec![
                I::new("terminal")
                    .label("Git &bash")
                    .icon("Console")
                    .cmd("repo.openTerminal")
                    .hidden(Pred::NoRepo),
                sep("s1"),
                I::new("command-log")
                    .label("Git &command log")
                    .icon("GitCommandLog")
                    .cmd("app.commandLog")
                    .hotkey(H::CommandLog)
                    .hidden(Pred::NoRepo),
                sep("s2"),
                I::new("settings")
                    .label("&Settings…")
                    .icon("Settings")
                    .cmd("app.settings"),
            ],
        ),
        M::new(
            "help",
            "&Help",
            vec![
                I::new("changelog")
                    .label("&Changelog")
                    .icon("Changelog")
                    .cmd("app.changelog"),
                sep("s1"),
                I::new("updates")
                    .label("Check for &updates")
                    .icon("CheckForUpdates")
                    .cmd("app.checkUpdates"),
                I::new("about").label("&About").cmd("app.about"),
            ],
        ),
    ]
}
