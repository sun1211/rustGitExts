//! The revision grid's right-click menu (spec: `browse/revision-grid/grid-context-menu.ts` `buildRevisionContextMenu`): a menu at the
//! pointer, built from the refs on the commit that was clicked, in the original's order: "Checkout branch <name>" for the other local
//! branches there, "Checkout branch <remote>/<name>…" for the remote ones, "Push branch…", then "Create new branch here…", "Rename branch
//! <name>…", "Delete branch <name>…" (not for the current one), then "Create new tag here…" ("Delete tag <name>…" comes with the Delete tag sheet). Rows that need one
//! commit are hidden when several are selected; a separator is dropped when no row follows it.
//!
//! Left out because what they open is not built yet (`parity/STATUS.md`): the bisect rows, "Copy to clipboard" (its submenu), "Merge into
//! current branch…", "Reset current branch to here…", "Reset another branch to here…", "Checkout this commit…", "Revert…", "Cherry
//! pick…", "Archive…", "Advanced", "Compare", "Navigate", "Select in left panel", "View", and the menu of the uncommitted rows.

use gx_ui_kit::widgets::popover_menu::{Entry, Lead, Row};

/// What the menu knows about the commit that was clicked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Target {
    /// Exactly one commit is selected (`isSingle`).
    pub single: bool,
    /// The local branches on the commit, the remote ones and the tags (peeled tag entries left out).
    pub local: Vec<String>,
    pub remote: Vec<String>,
    pub tags: Vec<String>,
    /// The checked-out branch.
    pub current: Option<String>,
}

/// What a row does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// `branches.checkoutBranch` of this local branch.
    Checkout(String),
    /// The Checkout sheet on the remote branches with this one typed.
    CheckoutRemote(String),
    Push,
    CreateBranch,
    Rename(String),
    Delete(String),
    CreateTag,
}

/// The menu: its rows, and for each row's id what it does.
#[derive(Clone, Debug, Default)]
pub struct Menu {
    pub entries: Vec<Entry>,
    pub picks: Vec<(String, Pick)>,
}

/// The rows for `target`, in the original's order.
pub fn build(target: &Target) -> Menu {
    let others: Vec<&String> = target
        .local
        .iter()
        .filter(|b| Some(b.as_str()) != target.current.as_deref())
        .collect();
    // 1. Three groups, as the original's separators split them; a group with no row leaves no separator.
    let mut groups: Vec<Vec<(Entry, Pick)>> = vec![Vec::new(), Vec::new(), Vec::new()];
    for branch in &others {
        groups[0].push((
            row(
                &format!("checkout-{branch}"),
                &format!("Checkout branch {branch}"),
                Lead::Icon("branch-checkout"),
            ),
            Pick::Checkout((*branch).clone()),
        ));
    }
    for branch in &target.remote {
        groups[0].push((
            row(
                &format!("checkout-remote-{branch}"),
                &format!("Checkout branch {branch}…"),
                Lead::Icon("branch-checkout"),
            ),
            Pick::CheckoutRemote(branch.clone()),
        ));
    }
    if target.single && !target.local.is_empty() {
        groups[0].push((row("push-branch", "Push branch…", Lead::Icon("push")), Pick::Push));
    }
    if target.single {
        groups[1].push((
            row(
                "create-branch",
                "Create new branch here…",
                Lead::Icon("branch-create"),
            ),
            Pick::CreateBranch,
        ));
    }
    for branch in &target.local {
        groups[1].push((
            row(
                &format!("rename-{branch}"),
                &format!("Rename branch {branch}…"),
                Lead::Icon("file-status-renamed"),
            ),
            Pick::Rename(branch.clone()),
        ));
    }
    for branch in &others {
        // The original's "BranchDelete" glyph is not in the icon set: the slot stays empty.
        groups[1].push((
            row(
                &format!("delete-{branch}"),
                &format!("Delete branch {branch}…"),
                Lead::Check(false),
            ),
            Pick::Delete((*branch).clone()),
        ));
    }
    if target.single {
        groups[2].push((
            row("create-tag", "Create new tag here…", Lead::Icon("tag")),
            Pick::CreateTag,
        ));
    }
    // 2. The groups, a rule between two that have rows.
    let mut menu = Menu::default();
    for group in groups.into_iter().filter(|g| !g.is_empty()) {
        if !menu.entries.is_empty() {
            menu.entries.push(Entry::Rule);
        }
        for (entry, pick) in group {
            if let Entry::Row(r) = &entry {
                menu.picks.push((r.id.clone(), pick));
            }
            menu.entries.push(entry);
        }
    }
    menu
}

fn row(id: &str, label: &str, lead: Lead) -> Entry {
    Entry::Row(Row {
        id: id.to_owned(),
        test_id: format!("grid-menu-{id}"),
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

    fn names(of: &[&str]) -> Vec<String> {
        of.iter().map(|s| (*s).to_owned()).collect()
    }

    fn labels(menu: &Menu) -> Vec<String> {
        menu.entries
            .iter()
            .map(|e| match e {
                Entry::Row(r) => r.label.clone(),
                _ => "-".to_owned(),
            })
            .collect()
    }

    fn target() -> Target {
        Target {
            single: true,
            local: names(&["main", "side"]),
            remote: names(&["origin/main"]),
            tags: names(&["v1"]),
            current: Some("main".to_owned()),
        }
    }

    /// `buildRevisionContextMenu` for one commit with a current branch, another branch, a remote branch and a tag.
    #[test]
    fn a_commit_with_refs_offers_their_rows_in_the_originals_order() {
        assert_eq!(
            labels(&build(&target())),
            [
                "Checkout branch side",
                "Checkout branch origin/main…",
                "Push branch…",
                "-",
                "Create new branch here…",
                "Rename branch main…",
                "Rename branch side…",
                "Delete branch side…",
                "-",
                "Create new tag here…",
            ]
        );
    }

    /// The current branch is neither checked out nor deleted; a commit with no refs offers only the two "create" rows.
    #[test]
    fn a_bare_commit_offers_create_branch_and_create_tag() {
        let bare = Target {
            single: true,
            current: Some("main".to_owned()),
            ..Target::default()
        };
        assert_eq!(
            labels(&build(&bare)),
            ["Create new branch here…", "-", "Create new tag here…"]
        );
    }

    /// Several selected commits: the rows that need one commit are hidden (and the separators around them go).
    #[test]
    fn rows_that_need_one_commit_are_hidden_for_several() {
        let many = Target {
            single: false,
            ..target()
        };
        assert_eq!(
            labels(&build(&many)),
            [
                "Checkout branch side",
                "Checkout branch origin/main…",
                "-",
                "Rename branch main…",
                "Rename branch side…",
                "Delete branch side…",
            ]
        );
    }

    /// Every row's id picks what it says, with the name it carries; ids are unique even when a branch is called `tag-v1`.
    #[test]
    fn each_row_picks_its_own_action() {
        let menu = build(&Target {
            local: names(&["side", "tag-v1"]),
            ..target()
        });
        let pick = |id: &str| menu.picks.iter().find(|(i, _)| i == id).map(|(_, p)| p.clone());
        assert_eq!(pick("checkout-side"), Some(Pick::Checkout("side".into())));
        assert_eq!(
            pick("checkout-remote-origin/main"),
            Some(Pick::CheckoutRemote("origin/main".into()))
        );
        assert_eq!(pick("push-branch"), Some(Pick::Push));
        assert_eq!(pick("create-branch"), Some(Pick::CreateBranch));
        assert_eq!(pick("rename-side"), Some(Pick::Rename("side".into())));
        assert_eq!(pick("delete-side"), Some(Pick::Delete("side".into())));
        assert_eq!(pick("create-tag"), Some(Pick::CreateTag));
        let ids: Vec<&String> = menu.picks.iter().map(|(i, _)| i).collect();
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "{ids:?}");
        // Every row of the menu has a pick, and every pick a row.
        let rows: Vec<String> = menu
            .entries
            .iter()
            .filter_map(|e| match e {
                Entry::Row(r) => Some(r.id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(rows.len(), menu.picks.len());
        for id in rows {
            assert!(pick(&id).is_some(), "{id}");
        }
    }
}
