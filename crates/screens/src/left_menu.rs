//! The left panel's context menus (spec: `browse/left-panel/repo-objects-tree.tsx` `buildNodeMenu`, `buildRootMenu`): a right click on a
//! node opens a menu for its kind. A local branch offers Checkout (not for the current one), Create branch…, Rename…, Delete… (not for
//! the current one), Merge into current branch…, Rebase current branch on… and Reset current branch to here… (none for the current one), Push…, Filter for selected
//! and Copy to clipboard; a remote branch
//! Fetch & checkout…, Merge into current branch…, Delete remote branch…, Filter and Copy; the
//! "Branches" header Create branch… and Delete branches…; a stash Apply stash, Pop stash and Drop stash… (which asks); the "Stashes"
//! header Stash changes, Stash staged changes and Manage stashes… (the Stash dialog); a tag Create branch…, Delete tag… and Copy to
//! clipboard.
//!
//! The "Submodules" header offers Manage submodules…, Update all and Synchronize all; a submodule Open this repository, Update,
//! Synchronize and Manage submodules…; the "Worktrees" header Manage worktrees…; a worktree Open this worktree, Show in folder, Copy path
//! and Manage worktrees….
//!
//! Left out because what they open is not built yet (they are listed in `parity/STATUS.md`): the menus of remotes.

use gx_ui_kit::widgets::popover_menu::{Entry, Lead, Row};

/// What a row of a menu does, with the node it was opened on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// `branches.checkoutBranch` of the local branch.
    Checkout(String),
    /// The Merge branches sheet with this branch typed.
    Merge(String),
    /// The Rebase panel with this branch typed.
    Rebase(String),
    /// The Reset current branch sheet with this branch as the target.
    Reset(String),
    /// The Create branch sheet starting at this ref (empty: HEAD).
    CreateBranch(String),
    Rename(String),
    /// The Delete branch sheet with these ticked (none for the header's row).
    Delete(Vec<String>),
    Push,
    /// "Filtered branches" with this ref in the grid's filter.
    Filter(String),
    Copy(String),
    /// The Checkout sheet on the remote branches with this one typed.
    FetchCheckout(String),
    /// The Delete remote branch sheet with this one ticked.
    DeleteRemote(String),
    /// `stash.apply` / `stash.pop` of the stash; Drop asks first.
    StashApply(String),
    StashPop(String),
    StashDrop(String),
    /// "Stash changes" (untracked files too) and "Stash staged changes".
    StashChanges,
    StashStaged,
    /// "Manage stashes…": the Stash dialog.
    StashManage,
    /// The Delete tag sheet with this tag typed.
    DeleteTag(String),
    /// The Checkout revision sheet with this tag typed ("Checkout (detached HEAD)…").
    CheckoutRevision(String),
    /// The Submodules dialog ("Manage submodules…").
    SubmodulesManage,
    /// Open the submodule at this path (relative to the repository) as a repository.
    SubmoduleOpen(String),
    /// `updateSubmodules(paths)`; no paths updates every submodule.
    SubmoduleUpdate(Vec<String>),
    /// `syncSubmodules()`: every submodule, whichever row asked.
    SubmoduleSync,
    /// The Worktrees dialog.
    WorktreesManage,
    /// Open the worktree at this path as a repository.
    WorktreeOpen(String),
    /// Reveal the worktree's folder in the system's file manager.
    WorktreeShow(String),
}

/// Where the submodule `path` is on disk (`joinPath(repoPath, path)`).
pub fn submodule_folder(working_dir: &str, path: &str) -> String {
    format!("{}/{path}", working_dir.trim_end_matches('/'))
}

/// The rows of the menu of node `id` (`branch:main`, `remote-branch:origin/main`, `stash:stash@{0}`, `root:branches`), in the original's order;
/// `current` is the checked-out branch.
pub fn entries(id: &str, current: Option<&str>) -> Vec<Entry> {
    let name = id.split_once(':').map_or("", |(_, name)| name);
    let mut rows: Vec<Entry> = Vec::new();
    // Starts a new group: a rule, unless the menu has no row yet (the rows above were hidden).
    let rule = |rows: &mut Vec<Entry>| {
        if !rows.is_empty() {
            rows.push(Entry::Rule);
        }
    };
    if id.starts_with("branch:") {
        let is_current = Some(name) == current;
        if !is_current {
            rows.push(row("checkout", "Checkout", Lead::Icon("branch-checkout")));
            rows.push(row(
                "merge",
                "Merge into current branch…",
                Lead::Icon("pull-merge"),
            ));
            rows.push(row(
                "rebase",
                "Rebase current branch on…",
                Lead::Icon("pull-rebase"),
            ));
            rows.push(row(
                "reset",
                "Reset current branch to here…",
                Lead::Icon("reset-current-branch-to-here"),
            ));
        }
        rule(&mut rows);
        rows.push(row("create", "Create branch…", Lead::Icon("branch-create")));
        rows.push(row("rename", "Rename…", Lead::Icon("file-status-renamed")));
        if !is_current {
            // The original's "BranchDelete" glyph is not in the icon set: the slot stays empty.
            rows.push(row("delete", "Delete…", Lead::Check(false)));
        }
        rule(&mut rows);
        rows.push(row("push", "Push…", Lead::Icon("push")));
        rows.push(row("filter", "Filter for selected", Lead::Icon("filter")));
        rows.push(row("copy", "Copy to clipboard", Lead::Icon("copy")));
    } else if id.starts_with("remote-branch:") {
        rows.push(row(
            "fetch-checkout",
            "Fetch & checkout…",
            Lead::Icon("branch-checkout"),
        ));
        rows.push(row(
            "merge",
            "Merge into current branch…",
            Lead::Icon("pull-merge"),
        ));
        // The original's "BranchDelete" glyph is not in the icon set: the slot stays empty.
        rows.push(row("delete", "Delete remote branch…", Lead::Check(false)));
        rule(&mut rows);
        rows.push(row("filter", "Filter for selected", Lead::Icon("filter")));
        rows.push(row("copy", "Copy to clipboard", Lead::Icon("copy")));
    } else if id == "root:branches" {
        rows.push(row("create", "Create branch…", Lead::Icon("branch-create")));
        rows.push(row("delete", "Delete branches…", Lead::Check(false)));
    } else if id.starts_with("tag:") {
        rows.push(row(
            "checkout",
            "Checkout (detached HEAD)…",
            Lead::Icon("branch-checkout"),
        ));
        rows.push(row("create", "Create branch…", Lead::Icon("branch-create")));
        // The original's "TagDelete" glyph is not in the icon set: the slot stays empty.
        rows.push(row("delete", "Delete tag…", Lead::Check(false)));
        rule(&mut rows);
        rows.push(row("copy", "Copy to clipboard", Lead::Icon("copy")));
    } else if id.starts_with("stash:") {
        rows.push(row("apply", "Apply stash", Lead::Check(false)));
        rows.push(row("pop", "Pop stash", Lead::Check(false)));
        // The original's "BranchDelete" glyph is not in the icon set: the slot stays empty.
        rows.push(row("drop", "Drop stash…", Lead::Check(false)));
    } else if id == "root:stashes" {
        rows.push(row("stash", "Stash changes", Lead::Icon("stash")));
        rows.push(row("stash-staged", "Stash staged changes", Lead::Check(false)));
        rows.push(row("manage", "Manage stashes…", Lead::Check(false)));
    } else if id == "root:submodules" {
        rows.push(row("manage", "Manage submodules…", Lead::Icon("folder-git-2")));
        rows.push(row("update-all", "Update all submodules", Lead::Icon("download")));
        rows.push(row(
            "sync-all",
            "Synchronize all submodules",
            Lead::Icon("refresh-cw"),
        ));
    } else if id.starts_with("submodule:") {
        rows.push(row("open", "Open this repository", Lead::Check(false)));
        rows.push(row("update", "Update", Lead::Icon("download")));
        rows.push(row("sync", "Synchronize", Lead::Icon("refresh-cw")));
        rows.push(row("manage", "Manage submodules…", Lead::Icon("folder-git-2")));
    } else if id == "root:worktrees" {
        rows.push(row("manage", "Manage worktrees…", Lead::Check(false)));
    } else if id.starts_with("worktree:") {
        rows.push(row("open", "Open this worktree", Lead::Check(false)));
        rows.push(row("folder", "Show in folder", Lead::Check(false)));
        rows.push(row("copy", "Copy path", Lead::Check(false)));
        rows.push(row("manage", "Manage worktrees…", Lead::Check(false)));
    }
    rows
}

/// The pick a row of node `node`'s menu makes.
pub fn pick(node: &str, row: &str) -> Option<Pick> {
    let on_branch = node.starts_with("branch:");
    let on_header = node == "root:branches";
    let on_stash = node.starts_with("stash:");
    let on_tag = node.starts_with("tag:");
    let on_stashes = node == "root:stashes";
    let on_submodules = node == "root:submodules";
    let on_submodule = node.starts_with("submodule:");
    let on_worktree = node.starts_with("worktree:");
    let on_worktrees = node == "root:worktrees";
    // A header names no ref ("branches" is its title, not a branch).
    let name = if on_header {
        String::new()
    } else {
        node.split_once(':').map_or("", |(_, name)| name).to_owned()
    };
    match row {
        "checkout" if on_branch => Some(Pick::Checkout(name)),
        "checkout" if on_tag => Some(Pick::CheckoutRevision(name)),
        "merge" if on_branch || node.starts_with("remote-branch:") => Some(Pick::Merge(name)),
        "rebase" if on_branch => Some(Pick::Rebase(name)),
        "reset" if on_branch => Some(Pick::Reset(name)),
        "create" if on_branch || on_header || on_tag => Some(Pick::CreateBranch(name)),
        "rename" if on_branch => Some(Pick::Rename(name)),
        "delete" if on_branch => Some(Pick::Delete(vec![name])),
        "delete" if on_header => Some(Pick::Delete(Vec::new())),
        "delete" if node.starts_with("remote-branch:") => Some(Pick::DeleteRemote(name)),
        "delete" if on_tag => Some(Pick::DeleteTag(name)),
        "push" if on_branch => Some(Pick::Push),
        "filter" if on_branch || node.starts_with("remote-branch:") => Some(Pick::Filter(name)),
        "copy" if on_branch || on_tag || on_worktree || node.starts_with("remote-branch:") => {
            Some(Pick::Copy(name))
        }
        "fetch-checkout" if node.starts_with("remote-branch:") => Some(Pick::FetchCheckout(name)),
        "apply" if on_stash => Some(Pick::StashApply(name)),
        "pop" if on_stash => Some(Pick::StashPop(name)),
        "drop" if on_stash => Some(Pick::StashDrop(name)),
        "stash" if on_stashes => Some(Pick::StashChanges),
        "stash-staged" if on_stashes => Some(Pick::StashStaged),
        "manage" if on_stashes => Some(Pick::StashManage),
        "manage" if on_submodules || on_submodule => Some(Pick::SubmodulesManage),
        "update-all" if on_submodules => Some(Pick::SubmoduleUpdate(Vec::new())),
        "sync-all" if on_submodules => Some(Pick::SubmoduleSync),
        "open" if on_submodule => Some(Pick::SubmoduleOpen(name)),
        "update" if on_submodule => Some(Pick::SubmoduleUpdate(vec![name])),
        "sync" if on_submodule => Some(Pick::SubmoduleSync),
        "manage" if on_worktrees || on_worktree => Some(Pick::WorktreesManage),
        "open" if on_worktree => Some(Pick::WorktreeOpen(name)),
        "folder" if on_worktree => Some(Pick::WorktreeShow(name)),
        _ => None,
    }
}

fn row(id: &str, label: &str, lead: Lead) -> Entry {
    Entry::Row(Row {
        id: id.to_owned(),
        test_id: format!("left-menu-{id}"),
        label: label.to_owned(),
        lead,
        shortcut: None,
        enabled: true,
        tooltip: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(entries: &[Entry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match e {
                Entry::Row(r) => r.label.clone(),
                _ => "-".to_owned(),
            })
            .collect()
    }

    /// `buildNodeMenu` for a branch: Checkout and Delete are hidden for the current branch; the order is the original's.
    #[test]
    fn a_branch_menu_hides_checkout_and_delete_for_the_current_branch() {
        assert_eq!(
            labels(&entries("branch:feature/x", Some("main"))),
            [
                "Checkout",
                "Merge into current branch…",
                "Rebase current branch on…",
                "Reset current branch to here…",
                "-",
                "Create branch…",
                "Rename…",
                "Delete…",
                "-",
                "Push…",
                "Filter for selected",
                "Copy to clipboard"
            ]
        );
        assert_eq!(
            labels(&entries("branch:main", Some("main"))),
            [
                "Create branch…",
                "Rename…",
                "-",
                "Push…",
                "Filter for selected",
                "Copy to clipboard"
            ],
            "no separator is left at the top"
        );
    }

    #[test]
    fn a_remote_branch_menu_fetches_and_checks_out_filters_and_copies() {
        assert_eq!(
            labels(&entries("remote-branch:origin/main", None)),
            [
                "Fetch & checkout…",
                "Merge into current branch…",
                "Delete remote branch…",
                "-",
                "Filter for selected",
                "Copy to clipboard"
            ]
        );
    }

    /// `buildNodeMenu`: "Merge into current branch…" is hidden for the current branch and opens the Merge sheet on the node's own branch.
    #[test]
    fn merging_is_offered_for_any_other_branch_and_names_it() {
        assert_eq!(
            pick("branch:feature/x", "merge"),
            Some(Pick::Merge("feature/x".to_owned()))
        );
        assert_eq!(
            pick("remote-branch:origin/main", "merge"),
            Some(Pick::Merge("origin/main".to_owned()))
        );
        assert_eq!(pick("tag:v1.0", "merge"), None, "tags have no such row");
        assert!(
            !labels(&entries("branch:main", Some("main"))).contains(&"Merge into current branch…".to_owned()),
            "not for the branch HEAD is on"
        );
    }

    /// `buildNodeMenu`: "Rebase current branch on…" sits under the merge row, is hidden for the current branch (as the merge row is), exists
    /// for local branches only, and opens the Rebase panel with the node's branch typed.
    #[test]
    fn rebasing_is_offered_for_another_local_branch_and_names_it() {
        assert_eq!(
            pick("branch:feature/x", "rebase"),
            Some(Pick::Rebase("feature/x".to_owned()))
        );
        assert_eq!(pick("remote-branch:origin/main", "rebase"), None);
        assert_eq!(pick("tag:v1.0", "rebase"), None);
        assert!(
            !labels(&entries("branch:main", Some("main"))).contains(&"Rebase current branch on…".to_owned()),
            "not for the branch HEAD is on"
        );
    }

    /// `buildNodeMenu`: "Reset current branch to here…" sits under the rebase row, is hidden for the current branch, exists for local branches
    /// only, and opens the Reset sheet with the node's branch as the target.
    #[test]
    fn resetting_is_offered_for_another_local_branch_and_names_it() {
        assert_eq!(
            pick("branch:feature/x", "reset"),
            Some(Pick::Reset("feature/x".to_owned()))
        );
        assert_eq!(pick("remote-branch:origin/main", "reset"), None);
        assert_eq!(pick("tag:v1.0", "reset"), None);
        let other = labels(&entries("branch:topic", Some("main")));
        let at = |l: &str| other.iter().position(|x| x == l).unwrap();
        assert_eq!(
            at("Reset current branch to here…"),
            at("Rebase current branch on…") + 1
        );
        assert!(
            !labels(&entries("branch:main", Some("main")))
                .contains(&"Reset current branch to here…".to_owned()),
            "not for the branch HEAD is on"
        );
    }

    /// `buildNodeMenu` for a tag: Checkout (detached HEAD)… (the revision sheet with the tag typed), Create branch… (starting at the tag),
    /// Delete tag…, a rule, Copy to clipboard.
    #[test]
    fn a_tag_menu_checks_out_creates_a_branch_deletes_the_tag_and_copies() {
        assert_eq!(
            labels(&entries("tag:v1.0", Some("main"))),
            [
                "Checkout (detached HEAD)…",
                "Create branch…",
                "Delete tag…",
                "-",
                "Copy to clipboard"
            ]
        );
        assert_eq!(
            pick("tag:v1.0", "checkout"),
            Some(Pick::CheckoutRevision("v1.0".into()))
        );
        assert_eq!(
            pick("tag:v1.0", "create"),
            Some(Pick::CreateBranch("v1.0".into()))
        );
        assert_eq!(pick("tag:v1.0", "delete"), Some(Pick::DeleteTag("v1.0".into())));
        assert_eq!(pick("tag:v1.0", "copy"), Some(Pick::Copy("v1.0".into())));
        assert_eq!(pick("tag:v1.0", "rename"), None);
    }

    #[test]
    fn the_branches_header_creates_and_deletes() {
        assert_eq!(
            labels(&entries("root:branches", None)),
            ["Create branch…", "Delete branches…"]
        );
        assert!(
            entries("root:tags", None).is_empty(),
            "the Tags header has no menu in the original either"
        );
        assert!(entries("folder:feature", None).is_empty());
    }

    /// `buildNodeMenu` for a stash: Apply, Pop and Drop (which asks); the header's menu stashes, stashes what is staged, or manages.
    #[test]
    fn a_stash_menu_applies_pops_and_drops_and_the_header_stashes_or_manages() {
        assert_eq!(
            labels(&entries("stash:stash@{1}", None)),
            ["Apply stash", "Pop stash", "Drop stash…"]
        );
        assert_eq!(
            labels(&entries("root:stashes", None)),
            ["Stash changes", "Stash staged changes", "Manage stashes…"]
        );
        assert_eq!(
            pick("stash:stash@{1}", "apply"),
            Some(Pick::StashApply("stash@{1}".into()))
        );
        assert_eq!(
            pick("stash:stash@{1}", "pop"),
            Some(Pick::StashPop("stash@{1}".into()))
        );
        assert_eq!(
            pick("stash:stash@{1}", "drop"),
            Some(Pick::StashDrop("stash@{1}".into()))
        );
        assert_eq!(pick("root:stashes", "stash"), Some(Pick::StashChanges));
        assert_eq!(pick("root:stashes", "stash-staged"), Some(Pick::StashStaged));
        assert_eq!(pick("root:stashes", "manage"), Some(Pick::StashManage));
        assert_eq!(pick("stash:stash@{1}", "manage"), None, "a row of the other menu");
    }

    #[test]
    fn a_row_picks_what_it_does_with_the_node_it_was_opened_on() {
        assert_eq!(
            pick("branch:feature/x", "checkout"),
            Some(Pick::Checkout("feature/x".into()))
        );
        assert_eq!(
            pick("branch:feature/x", "create"),
            Some(Pick::CreateBranch("feature/x".into()))
        );
        assert_eq!(
            pick("branch:feature/x", "rename"),
            Some(Pick::Rename("feature/x".into()))
        );
        assert_eq!(
            pick("branch:feature/x", "delete"),
            Some(Pick::Delete(vec!["feature/x".into()]))
        );
        assert_eq!(pick("branch:feature/x", "push"), Some(Pick::Push));
        assert_eq!(
            pick("branch:feature/x", "filter"),
            Some(Pick::Filter("feature/x".into()))
        );
        assert_eq!(
            pick("branch:feature/x", "copy"),
            Some(Pick::Copy("feature/x".into()))
        );
        assert_eq!(
            pick("remote-branch:origin/x", "fetch-checkout"),
            Some(Pick::FetchCheckout("origin/x".into()))
        );
        assert_eq!(
            pick("remote-branch:origin/x", "delete"),
            Some(Pick::DeleteRemote("origin/x".into()))
        );
        assert_eq!(
            pick("root:branches", "create"),
            Some(Pick::CreateBranch(String::new()))
        );
        assert_eq!(pick("root:branches", "delete"), Some(Pick::Delete(Vec::new())));
        assert_eq!(pick("branch:x", "nonsense"), None);
    }

    /// `buildRootMenu` "root:submodules": Manage submodules…, Update all and Synchronize all.
    #[test]
    fn the_submodules_header_manages_updates_and_synchronizes_them_all() {
        assert_eq!(
            labels(&entries("root:submodules", None)),
            [
                "Manage submodules…",
                "Update all submodules",
                "Synchronize all submodules"
            ]
        );
        assert_eq!(pick("root:submodules", "manage"), Some(Pick::SubmodulesManage));
        assert_eq!(
            pick("root:submodules", "update-all"),
            Some(Pick::SubmoduleUpdate(Vec::new()))
        );
        assert_eq!(pick("root:submodules", "sync-all"), Some(Pick::SubmoduleSync));
    }

    /// `buildNodeMenu` "submodule:": Open this repository, Update, Synchronize and Manage submodules…, in that order.
    #[test]
    fn a_submodule_menu_opens_updates_synchronizes_and_manages() {
        assert_eq!(
            labels(&entries("submodule:libs/core", None)),
            [
                "Open this repository",
                "Update",
                "Synchronize",
                "Manage submodules…"
            ]
        );
        assert_eq!(
            pick("submodule:libs/core", "manage"),
            Some(Pick::SubmodulesManage)
        );
        assert_eq!(
            pick("submodule:libs/core", "open"),
            Some(Pick::SubmoduleOpen("libs/core".to_owned()))
        );
        // Update names the one submodule; Synchronize is `syncSubmodules()` with no name: every submodule, as in the original.
        assert_eq!(
            pick("submodule:libs/core", "update"),
            Some(Pick::SubmoduleUpdate(vec!["libs/core".to_owned()]))
        );
        assert_eq!(pick("submodule:libs/core", "sync"), Some(Pick::SubmoduleSync));
    }

    /// `buildNodeMenu` "worktree:": Open this worktree, Show in folder, Copy path and Manage worktrees…. A path may hold a colon: only the
    /// first one splits the id.
    #[test]
    fn a_worktree_menu_opens_shows_and_copies_its_path() {
        assert_eq!(
            labels(&entries("worktree:/work/wt", None)),
            [
                "Open this worktree",
                "Show in folder",
                "Copy path",
                "Manage worktrees…"
            ]
        );
        assert_eq!(
            pick("worktree:/work/wt:2", "open"),
            Some(Pick::WorktreeOpen("/work/wt:2".to_owned()))
        );
        assert_eq!(
            pick("worktree:/work/wt", "folder"),
            Some(Pick::WorktreeShow("/work/wt".to_owned()))
        );
        assert_eq!(
            pick("worktree:/work/wt", "copy"),
            Some(Pick::Copy("/work/wt".to_owned()))
        );
        // Both "Manage worktrees…" rows open the dialog; the header has no other row (`buildRootMenu`).
        assert_eq!(pick("worktree:/work/wt", "manage"), Some(Pick::WorktreesManage));
        assert_eq!(labels(&entries("root:worktrees", None)), ["Manage worktrees…"]);
        assert_eq!(pick("root:worktrees", "manage"), Some(Pick::WorktreesManage));
    }

    /// `openSubmodule`: `joinPath(repoPath, path)`.
    #[test]
    fn a_submodule_opens_under_the_repository_folder() {
        assert_eq!(submodule_folder("/work/app", "libs/core"), "/work/app/libs/core");
        assert_eq!(submodule_folder("/work/app/", "libs/core"), "/work/app/libs/core");
    }
}
