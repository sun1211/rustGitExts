//! The left panel's context menus (spec: `browse/left-panel/repo-objects-tree.tsx` `buildNodeMenu`, `buildRootMenu`): a right click on a
//! node opens a menu for its kind. A local branch offers Checkout (not for the current one), Create branch…, Rename…, Delete… (not for
//! the current one), Push…, Filter for selected and Copy to clipboard; a remote branch Fetch & checkout…, Filter and Copy; the
//! "Branches" header Create branch… and Delete branches….
//!
//! Left out because what they open is not built yet (they are listed in `parity/STATUS.md`): Merge into current branch…, Rebase current
//! branch on…, Reset current branch to here… (P7), "Delete remote branch…", the tag menu's Checkout (detached HEAD)… and Delete tag…,
//! and the menus of stashes, remotes, worktrees and submodules.

use gx_ui_kit::widgets::popover_menu::{Entry, Lead, Row};

/// What a row of a menu does, with the node it was opened on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// `branches.checkoutBranch` of the local branch.
    Checkout(String),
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
}

/// The rows of the menu of node `id` (`branch:main`, `remote-branch:origin/main`, `tag:v1`, `root:branches`), in the original's order;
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
        rule(&mut rows);
        rows.push(row("filter", "Filter for selected", Lead::Icon("filter")));
        rows.push(row("copy", "Copy to clipboard", Lead::Icon("copy")));
    } else if id == "root:branches" {
        rows.push(row("create", "Create branch…", Lead::Icon("branch-create")));
        rows.push(row("delete", "Delete branches…", Lead::Check(false)));
    }
    rows
}

/// The pick a row of node `node`'s menu makes.
pub fn pick(node: &str, row: &str) -> Option<Pick> {
    let on_branch = node.starts_with("branch:");
    let on_header = node == "root:branches";
    // A header names no ref ("branches" is its title, not a branch).
    let name = if on_header {
        String::new()
    } else {
        node.split_once(':').map_or("", |(_, name)| name).to_owned()
    };
    match row {
        "checkout" if on_branch => Some(Pick::Checkout(name)),
        "create" if on_branch || on_header => Some(Pick::CreateBranch(name)),
        "rename" if on_branch => Some(Pick::Rename(name)),
        "delete" if on_branch => Some(Pick::Delete(vec![name])),
        "delete" if on_header => Some(Pick::Delete(Vec::new())),
        "push" if on_branch => Some(Pick::Push),
        "filter" if on_branch || node.starts_with("remote-branch:") => Some(Pick::Filter(name)),
        "copy" if on_branch || node.starts_with("remote-branch:") => Some(Pick::Copy(name)),
        "fetch-checkout" if node.starts_with("remote-branch:") => Some(Pick::FetchCheckout(name)),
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
                "-",
                "Filter for selected",
                "Copy to clipboard"
            ]
        );
    }

    #[test]
    fn the_branches_header_creates_and_deletes() {
        assert_eq!(
            labels(&entries("root:branches", None)),
            ["Create branch…", "Delete branches…"]
        );
        assert!(
            entries("root:tags", None).is_empty(),
            "no menu for what is not built"
        );
        assert!(entries("folder:feature", None).is_empty());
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
            pick("root:branches", "create"),
            Some(Pick::CreateBranch(String::new()))
        );
        assert_eq!(pick("root:branches", "delete"), Some(Pick::Delete(Vec::new())));
        assert_eq!(pick("branch:x", "nonsense"), None);
    }
}
