//! The revision grid's right-click menu (spec: `browse/revision-grid/grid-context-menu.ts` `buildRevisionContextMenu`): a menu at the
//! pointer, built from the refs on the commit that was clicked, in the original's order: "Checkout branch <name>" for the other local
//! branches there, "Checkout branch <remote>/<name>…" for the remote ones, "Push branch…", then "Create new branch here…", "Rename branch
//! <name>…", "Delete branch <name>…" (not for the current one), then "Create new tag here…" and "Delete tag <name>…" for each tag on the commit.
//! "Merge into current branch…" follows "Push branch…" for one commit while a branch is checked out. Rows that need one
//! commit are hidden when several are selected (the Delete tag rows stay, as in the original); a separator is dropped when no row follows it.
//!
//! "Reset current branch to here…" follows "Merge into current branch…" (the same rule) and "Reset another branch to here…" follows "Create new
//! branch here…".
//!
//! The uncommitted rows have their own small menu (`buildUncommittedMenu`): "Reset changes…" (the work-tree row only) and "Commit…".
//!
//! "Navigate" (P7-03c) opens "Go to parent commit", "Go to child commit", "Go to current revision" and "Go to commit…"; "View" (P7-04)
//! closes the menu, straight after it with no rule, and opens "File history of the selected path…" (always disabled, as in the original)
//! and "Find in this commit's files…", which opens the Grep dialog.
//!
//! "Advanced" (P7-03e, one commit) ends the revision group and opens "Create a fixup commit…", "Create a squash commit…", "Create an
//! amend commit…" (each records `fixup! <subject>` and so on from the staged changes) and "Rebase current branch on this commit…".
//!
//! "Compare" (P7-03d) opens "Compare selected commits" for two or more selected commits, and for one commit "Compare to branch…",
//! "Compare with current branch" and "Compare to working directory".
//!
//! "Copy to clipboard" (P7-03g) opens first, ahead of the checkout rows and a rule: "Commit hash", "Short commit hash", "Message (first
//! line)", "Message (full)", "Author", "Date", and, when the commit has refs, a rule and one row per ref name. It is offered for any
//! selection and copies from the first selected commit.
//!
//! During a bisect (P7-05) four rows lead the menu, ahead of "Copy to clipboard" and a rule: "Mark revision as bad" and "Mark revision as
//! good" (one commit), "Skip revision" and "Stop bisect".
//!
//! "Select in left panel" is there when the commit has a ref; it selects one row, where the original selects every ref of the commit.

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
    /// What "Copy to clipboard" offers for the first selected commit.
    pub copy: CopyTexts,
    /// The repository is in the middle of a bisect (`browse.repoState?.kind === "bisecting"`): the four bisect rows are offered.
    pub bisecting: bool,
}

/// The texts of "Copy to clipboard" for one commit (`revision` of `buildRevisionContextMenu`), but the full message: it may still have to
/// be read, so its row is asked for at the time it is pressed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CopyTexts {
    pub hash: String,
    /// The first eight characters of the hash (`shortId`).
    pub short: String,
    pub subject: String,
    /// `Name <email>`, an unknown part blank.
    pub author: String,
    /// The author date as the original's `formatFullDate`.
    pub date: String,
    /// The refs on the commit except the stash and the peeled tags: the complete name (the row's id) and the name (the row's label).
    pub refs: Vec<(String, String)>,
}

/// A ref the left panel can show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PanelRef {
    Branch(String),
    Remote(String),
    Tag(String),
}

/// What a row does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// `branches.checkoutBranch` of this local branch.
    Checkout(String),
    /// The Checkout sheet on the remote branches with this one typed.
    CheckoutRemote(String),
    Push,
    /// The Merge branches sheet with this branch typed: the first other local branch on the commit, else the first remote one, else
    /// `None` (the commit's id, `branchOrId`).
    Merge(Option<String>),
    CreateBranch,
    Rename(String),
    Delete(String),
    CreateTag,
    /// The Delete tag sheet with this tag typed.
    DeleteTag(String),
    /// The Reset current branch sheet for the clicked commit.
    ResetCurrent,
    /// The Reset another branch sheet for the clicked commit.
    ResetAnother,
    /// The Reset changes sheet for every change in the working tree (the uncommitted row's menu).
    ResetChanges,
    /// The Commit dialog (the uncommitted rows' menu).
    Commit,
    /// The Checkout revision sheet on the clicked commit ("Checkout this commit…").
    CheckoutRevision,
    /// The Revert commit sheet for the clicked commit.
    Revert,
    /// The Cherry pick sheet with the clicked commit typed.
    CherryPick,
    /// The Archive revision dialog with the clicked commit typed.
    Archive,
    /// A fixup, squash or amend commit of the commit (`commit.fixup` with this kind).
    CreateFixup(&'static str),
    /// The Rebase panel with the commit typed (`rebase-onto`).
    RebaseOnto,
    /// The Grep dialog over the clicked commit's files ("Find in this commit's files…").
    Grep,
    /// A bisect mark: `good` and `bad` of the clicked commit, `skip` and `stop` of the bisect (`history.bisect` with this action).
    Bisect(&'static str),
    /// The Compare sheet for the two selected commits (`cmp-selected`).
    CompareSelected,
    /// The Compare to branch sheet (`cmp-branch`).
    CompareToBranch,
    /// The Compare sheet for the commit and HEAD (`cmp-current` and `cmp-worktree`).
    CompareWithCurrent,
    /// Reveal and select this ref's row in the left panel (`selectInLeftPanel`).
    SelectInPanel(PanelRef),
    /// Select the first selected commit's first parent (`goToParent`).
    GoToParent,
    /// Select the first commit listed that has the selected commit as a parent (`goToChild`).
    GoToChild,
    /// Select the current branch's commit (`goToCurrentRevision`).
    GoToCurrent,
    /// The Go to commit sheet.
    GoToCommit,
    /// Puts this text on the clipboard ("Copy to clipboard" ▸ every row but the full message).
    Copy(String),
    /// Puts the first selected commit's whole message on the clipboard (it is read first when only a preview of it is known).
    CopyFullMessage,
}

/// The menu: its rows, and for each row's id what it does.
#[derive(Clone, Debug, Default)]
pub struct Menu {
    pub entries: Vec<Entry>,
    pub picks: Vec<(String, Pick)>,
    /// The rows each row with a submenu opens, by the id of that row (their picks are in `picks`).
    pub submenus: Vec<(String, Vec<Entry>)>,
}

/// The rows for `target`, in the original's order.
pub fn build(target: &Target) -> Menu {
    let others: Vec<&String> = target
        .local
        .iter()
        .filter(|b| Some(b.as_str()) != target.current.as_deref())
        .collect();
    // 1. Four groups, as the original's separators split them; a group with no row leaves no separator.
    let mut groups: Vec<Vec<(Entry, Pick)>> = vec![Vec::new(), Vec::new(), Vec::new(), Vec::new()];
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
    // `hidden: !isSingle || browse.isDetached`: with no branch checked out there is nothing to merge into.
    if target.single && target.current.is_some() {
        let branch = others
            .first()
            .map(|b| (*b).clone())
            .or_else(|| target.remote.first().cloned());
        groups[0].push((
            row(
                "merge-into",
                "Merge into current branch…",
                Lead::Icon("pull-merge"),
            ),
            Pick::Merge(branch),
        ));
        // `reset-current` has the same rule as `merge-into` and follows it.
        groups[0].push((
            row(
                "reset-current",
                "Reset current branch to here…",
                Lead::Icon("reset-current-branch-to-here"),
            ),
            Pick::ResetCurrent,
        ));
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
        // `reset-another` is hidden only for several commits and follows "Create new branch here…".
        groups[1].push((
            row(
                "reset-another",
                "Reset another branch to here…",
                Lead::Icon("reset-current-branch-to-here"),
            ),
            Pick::ResetAnother,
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
    // The original does not hide these for several commits.
    for tag in &target.tags {
        // The original's "TagDelete" glyph is not in the icon set: the slot stays empty.
        groups[2].push((
            row(
                &format!("delete-tag-{tag}"),
                &format!("Delete tag {tag}…"),
                Lead::Check(false),
            ),
            Pick::DeleteTag(tag.clone()),
        ));
    }
    // The revision group (`s-revision`): Checkout and Revert are for one commit, Cherry pick for any selection.
    if target.single {
        groups[3].push((
            row(
                "checkout-commit",
                "Checkout this commit…",
                Lead::Icon("branch-checkout"),
            ),
            Pick::CheckoutRevision,
        ));
        groups[3].push((
            row("revert", "Revert this commit…", Lead::Icon("revert-commit")),
            Pick::Revert,
        ));
    }
    groups[3].push((
        row(
            "cherry-pick",
            "Cherry pick this commit…",
            Lead::Icon("cherry-pick"),
        ),
        Pick::CherryPick,
    ));
    // "Archive this commit…" (`hidden: !isSingle`) follows Cherry pick, still in the revision group.
    if target.single {
        groups[3].push((
            row("archive", "Archive this commit…", Lead::Icon("file-archive")),
            Pick::Archive,
        ));
    }
    // 2. During a bisect its rows come first (`hidden: !isBisecting`, and `!isSingle` for the two marks of one commit) and a rule
    //    (`s-bisect`) after them; then "Copy to clipboard" (no `hidden`: any selection has it) and the groups, a rule between two that
    //    have rows.
    let mut menu = Menu::default();
    bisect_rows(&mut menu, target);
    copy_rows(&mut menu, &target.copy);
    for group in groups.into_iter().filter(|g| !g.is_empty()) {
        if !menu.entries.is_empty() {
            menu.entries.push(Entry::Rule);
        }
        for (mut entry, pick) in group {
            if let Entry::Row(r) = &mut entry {
                // A branch called `tag-v1` and a tag called `v1` would both be `delete-tag-v1`; the later row gets a number, so a
                // press on "Delete tag v1…" can never delete the branch.
                let plain = r.id.clone();
                let mut n = 1;
                while menu.picks.iter().any(|(id, _)| *id == r.id) {
                    n += 1;
                    r.id = format!("{plain}~{n}");
                    r.test_id = format!("grid-menu-{}", r.id);
                }
                menu.picks.push((r.id.clone(), pick));
            }
            menu.entries.push(entry);
        }
    }
    // 2b. "Advanced" (the sliders glyph, one commit only) ends the revision group: three commits that fix up an older one from the staged
    //     changes, a rule, and "Rebase current branch on this commit…".
    if target.single {
        menu.entries
            .push(icon_submenu_row("advanced", "Advanced", "sliders-horizontal"));
        let mut advanced = Vec::new();
        for (id, label, pick) in [
            ("fixup", "Create a fixup commit…", Pick::CreateFixup("fixup")),
            ("squash", "Create a squash commit…", Pick::CreateFixup("squash")),
            ("amend", "Create an amend commit…", Pick::CreateFixup("amend")),
        ] {
            advanced.push(row(id, label, Lead::Check(false)));
            menu.picks.push((id.to_owned(), pick));
        }
        advanced.push(Entry::Rule);
        advanced.push(row(
            "rebase-onto",
            "Rebase current branch on this commit…",
            Lead::Check(false),
        ));
        menu.picks.push(("rebase-onto".to_owned(), Pick::RebaseOnto));
        menu.submenus.push(("advanced".to_owned(), advanced));
    }
    // 3. "Compare" (the diff icon) opens the rows the number of selected commits allows (`hidden: second === undefined` for the one that
    //    compares the selected commits, `second !== undefined` for the three that compare one commit with something else); a rule
    //    stands before it and another between it and "Navigate".
    if !menu.entries.is_empty() {
        menu.entries.push(Entry::Rule);
    }
    menu.entries.push(icon_submenu_row("compare", "Compare", "diff"));
    let compare_rows: Vec<(&str, &str, Pick)> = if target.single {
        vec![
            ("cmp-branch", "Compare to branch…", Pick::CompareToBranch),
            (
                "cmp-current",
                "Compare with current branch",
                Pick::CompareWithCurrent,
            ),
            // The original opens the very same comparison (the commit against HEAD) for the working directory.
            (
                "cmp-worktree",
                "Compare to working directory",
                Pick::CompareWithCurrent,
            ),
        ]
    } else {
        vec![("cmp-selected", "Compare selected commits", Pick::CompareSelected)]
    };
    let mut compare_children = Vec::new();
    for (id, label, pick) in compare_rows {
        compare_children.push(row(id, label, Lead::Check(false)));
        menu.picks.push((id.to_owned(), pick));
    }
    menu.submenus.push(("compare".to_owned(), compare_children));
    // 4. "Navigate" (no `hidden`: any selection has it) closes the menu after a rule; it has no icon and opens four rows.
    menu.entries.push(Entry::Rule);
    menu.entries.push(submenu_row("navigate", "Navigate"));
    let mut children = Vec::new();
    for (id, label, icon, pick) in [
        ("nav-parent", "Go to parent commit", "arrow-up", Pick::GoToParent),
        ("nav-child", "Go to child commit", "arrow-down", Pick::GoToChild),
        (
            "nav-head",
            "Go to current revision",
            "locate-fixed",
            Pick::GoToCurrent,
        ),
        ("nav-commit", "Go to commit…", "locate", Pick::GoToCommit),
    ] {
        children.push(row(id, label, Lead::Icon(icon)));
        menu.picks.push((id.to_owned(), pick));
    }
    menu.submenus.push(("navigate".to_owned(), children));
    // 4b. "Select in left panel" is there when the commit has a ref (`hidden: refs.length === 0`). The panel selects one row, so it is the
    //     first local branch, else the first remote one, else the first tag.
    let first = |names: &[String]| names.first().cloned();
    let shown = first(&target.local)
        .map(PanelRef::Branch)
        .or_else(|| first(&target.remote).map(PanelRef::Remote))
        .or_else(|| first(&target.tags).map(PanelRef::Tag));
    if let Some(shown) = shown {
        menu.entries
            .push(row("select-in-panel", "Select in left panel", Lead::Check(false)));
        menu.picks
            .push(("select-in-panel".to_owned(), Pick::SelectInPanel(shown)));
    }
    // 5. "View" follows with no rule (the original puts "Select in left panel" and then "View" straight after "Navigate"): "File history of
    //    the selected path…" is always disabled (`disabled: true`, its dialog is opened from a file, not from here), and "Find in this
    //    commit's files…" opens the Grep dialog.
    menu.entries.push(submenu_row("view", "View"));
    let mut view = vec![Entry::Row(Row {
        id: "view-history".to_owned(),
        test_id: "grid-menu-view-history".to_owned(),
        label: "File history of the selected path…".to_owned(),
        lead: Lead::Check(false),
        shortcut: None,
        enabled: false,
        tooltip: None,
    })];
    view.push(row(
        "view-grep",
        "Find in this commit's files…",
        Lead::Check(false),
    ));
    menu.picks.push(("view-grep".to_owned(), Pick::Grep));
    menu.submenus.push(("view".to_owned(), view));
    menu
}

/// The bisect rows and the rule after them, when the repository is being bisected.
fn bisect_rows(menu: &mut Menu, target: &Target) {
    if !target.bisecting {
        return;
    }
    // `bisect-bad` and `bisect-good` mark the clicked commit, so they need exactly one; `bisect-skip` and `bisect-stop` act on the bisect.
    let rows: [(&str, &str, &str, &'static str, bool); 4] = [
        ("bisect-bad", "Mark revision as bad", "x", "bad", true),
        ("bisect-good", "Mark revision as good", "check", "good", true),
        ("bisect-skip", "Skip revision", "skip-forward", "skip", false),
        ("bisect-stop", "Stop bisect", "square", "stop", false),
    ];
    for (id, label, icon, action, needs_one) in rows {
        if needs_one && !target.single {
            continue;
        }
        menu.entries.push(row(id, label, Lead::Icon(icon)));
        menu.picks.push((id.to_owned(), Pick::Bisect(action)));
    }
    menu.entries.push(Entry::Rule);
}

/// The "Copy to clipboard" row and the rows it opens: six texts of the commit, then a rule and one row per ref.
fn copy_rows(menu: &mut Menu, copy: &CopyTexts) {
    menu.entries
        .push(icon_submenu_row("copy", "Copy to clipboard", "copy"));
    // 1. The six texts, in the original's order.
    let mut rows: Vec<(String, String, Pick)> = [
        ("copy-hash", "Commit hash", Pick::Copy(copy.hash.clone())),
        ("copy-short", "Short commit hash", Pick::Copy(copy.short.clone())),
        (
            "copy-subject",
            "Message (first line)",
            Pick::Copy(copy.subject.clone()),
        ),
        ("copy-message", "Message (full)", Pick::CopyFullMessage),
        ("copy-author", "Author", Pick::Copy(copy.author.clone())),
        ("copy-date", "Date", Pick::Copy(copy.date.clone())),
    ]
    .into_iter()
    .map(|(id, label, pick)| (id.to_owned(), label.to_owned(), pick))
    .collect();
    let plain = rows.len();
    // 2. One row per ref, named by it.
    for (complete, name) in &copy.refs {
        rows.push((
            format!("copy-ref-{complete}"),
            name.clone(),
            Pick::Copy(name.clone()),
        ));
    }
    // 3. The refs follow after a rule (`separator("s-copy-refs")`).
    let mut children = Vec::new();
    for (index, (id, label, pick)) in rows.into_iter().enumerate() {
        if index == plain {
            children.push(Entry::Rule);
        }
        children.push(row(&id, &label, Lead::Check(false)));
        menu.picks.push((id, pick));
    }
    menu.submenus.push(("copy".to_owned(), children));
}

/// Which of the two uncommitted rows was clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uncommitted {
    /// "Uncommitted changes" (`WORK_TREE_ROW_ID`).
    WorkTree,
    /// "Staged" (`INDEX_ROW_ID`).
    Index,
}

/// The menu of an uncommitted row (`buildUncommittedMenu`): "Reset changes…" only on the work-tree row, "Commit…" on both.
pub fn build_uncommitted(row_kind: Uncommitted) -> Menu {
    let mut menu = Menu::default();
    let mut add = |id: &str, label: &str, lead: Lead, pick: Pick| {
        menu.entries.push(row(id, label, lead));
        menu.picks.push((id.to_owned(), pick));
    };
    if row_kind == Uncommitted::WorkTree {
        add(
            "reset-changes",
            "Reset changes…",
            Lead::Icon("rotate-ccw"),
            Pick::ResetChanges,
        );
    }
    // `RepoStateStaged` is the design's check mark.
    add("commit", "Commit…", Lead::Icon("check"), Pick::Commit);
    menu
}

/// A row that opens a submenu and has a glyph (Advanced, Compare), with the submenu's mark.
fn icon_submenu_row(id: &str, label: &str, icon: &'static str) -> Entry {
    Entry::Row(Row {
        id: id.to_owned(),
        test_id: format!("grid-menu-{id}"),
        label: label.to_owned(),
        lead: Lead::Icon(icon),
        shortcut: Some("▸".to_owned()),
        enabled: true,
        tooltip: None,
    })
}

/// A row that opens a submenu: no glyph, and the submenu's mark (`▸`, `ui-menu-arrow`) where a shortcut would be.
fn submenu_row(id: &str, label: &str) -> Entry {
    Entry::Row(Row {
        id: id.to_owned(),
        test_id: format!("grid-menu-{id}"),
        label: label.to_owned(),
        lead: Lead::Check(false),
        shortcut: Some("▸".to_owned()),
        enabled: true,
        tooltip: None,
    })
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
            copy: CopyTexts {
                hash: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                short: "01234567".to_owned(),
                subject: "Fix the thing".to_owned(),
                author: "Ann Lee <ann@example.com>".to_owned(),
                date: "3/1/2025, 10:00:00 AM".to_owned(),
                refs: vec![
                    ("refs/heads/main".to_owned(), "main".to_owned()),
                    ("refs/tags/v1".to_owned(), "v1".to_owned()),
                ],
            },
            bisecting: false,
        }
    }

    /// `buildRevisionContextMenu` "Copy to clipboard": six texts of the commit, then a rule and one row per ref, each copying its own text.
    #[test]
    fn copy_to_clipboard_opens_six_texts_then_the_refs_after_a_rule() {
        let menu = build(&target());
        let children = &menu.submenus.iter().find(|(id, _)| id == "copy").unwrap().1;
        let words: Vec<String> = children
            .iter()
            .map(|e| match e {
                Entry::Row(r) => r.label.clone(),
                _ => "-".to_owned(),
            })
            .collect();
        assert_eq!(
            words,
            [
                "Commit hash",
                "Short commit hash",
                "Message (first line)",
                "Message (full)",
                "Author",
                "Date",
                "-",
                "main",
                "v1"
            ]
        );
        let pick = |id: &str| {
            menu.picks
                .iter()
                .find(|(p, _)| p == id)
                .map(|(_, pick)| pick.clone())
        };
        let copy = target().copy;
        assert_eq!(pick("copy-hash"), Some(Pick::Copy(copy.hash)));
        assert_eq!(pick("copy-short"), Some(Pick::Copy(copy.short)));
        assert_eq!(pick("copy-subject"), Some(Pick::Copy(copy.subject)));
        assert_eq!(pick("copy-message"), Some(Pick::CopyFullMessage));
        assert_eq!(pick("copy-author"), Some(Pick::Copy(copy.author)));
        assert_eq!(pick("copy-date"), Some(Pick::Copy(copy.date)));
        assert_eq!(pick("copy-ref-refs/heads/main"), Some(Pick::Copy("main".into())));
        assert_eq!(pick("copy-ref-refs/tags/v1"), Some(Pick::Copy("v1".into())));
    }

    /// The Copy row is for every selection (no `hidden`), and a commit with no refs has no rule and no ref rows.
    #[test]
    fn copy_to_clipboard_is_offered_for_several_commits_and_a_bare_commit_has_no_ref_rows() {
        let several = Target {
            single: false,
            copy: CopyTexts {
                refs: Vec::new(),
                ..target().copy
            },
            ..target()
        };
        let menu = build(&several);
        assert_eq!(labels(&menu)[0], "Copy to clipboard");
        let children = &menu.submenus.iter().find(|(id, _)| id == "copy").unwrap().1;
        assert_eq!(children.len(), 6, "six texts, no rule, no refs");
    }

    /// `buildRevisionContextMenu`: the four bisect rows are `hidden: !isBisecting`, so outside a bisect none of them is there (the original's
    /// e2e "bisect entries do not appear outside a bisect").
    #[test]
    fn no_bisect_row_is_offered_outside_a_bisect() {
        let menu = build(&target());
        assert!(
            menu.picks.iter().all(|(id, _)| !id.starts_with("bisect-")),
            "{:?}",
            menu.picks
        );
        assert_eq!(labels(&menu)[0], "Copy to clipboard");
    }

    /// During a bisect and for one commit the menu starts with "Mark revision as bad", "Mark revision as good", "Skip revision" and "Stop
    /// bisect", a rule (`s-bisect`), and then the rows it always has; each row does its own mark.
    #[test]
    fn during_a_bisect_the_four_rows_come_first_then_a_rule() {
        let menu = build(&Target {
            bisecting: true,
            ..target()
        });
        assert_eq!(
            labels(&menu)[..6],
            [
                "Mark revision as bad",
                "Mark revision as good",
                "Skip revision",
                "Stop bisect",
                "-",
                "Copy to clipboard"
            ]
        );
        let pick = |id: &str| {
            menu.picks
                .iter()
                .find(|(p, _)| p == id)
                .map(|(_, pick)| pick.clone())
        };
        assert_eq!(pick("bisect-bad"), Some(Pick::Bisect("bad")));
        assert_eq!(pick("bisect-good"), Some(Pick::Bisect("good")));
        assert_eq!(pick("bisect-skip"), Some(Pick::Bisect("skip")));
        assert_eq!(pick("bisect-stop"), Some(Pick::Bisect("stop")));
    }

    /// Marking needs one commit (`hidden: !isBisecting || !isSingle`); skipping and stopping do not.
    #[test]
    fn with_several_commits_a_bisect_offers_only_skip_and_stop() {
        let menu = build(&Target {
            single: false,
            bisecting: true,
            ..target()
        });
        assert_eq!(
            labels(&menu)[..4],
            ["Skip revision", "Stop bisect", "-", "Copy to clipboard"]
        );
        assert!(menu
            .picks
            .iter()
            .all(|(id, _)| id != "bisect-bad" && id != "bisect-good"));
    }

    /// `buildRevisionContextMenu` for one commit with a current branch, another branch, a remote branch and a tag.
    #[test]
    fn a_commit_with_refs_offers_their_rows_in_the_originals_order() {
        assert_eq!(
            labels(&build(&target())),
            [
                "Copy to clipboard",
                "-",
                "Checkout branch side",
                "Checkout branch origin/main…",
                "Push branch…",
                "Merge into current branch…",
                "Reset current branch to here…",
                "-",
                "Create new branch here…",
                "Reset another branch to here…",
                "Rename branch main…",
                "Rename branch side…",
                "Delete branch side…",
                "-",
                "Create new tag here…",
                "Delete tag v1…",
                "-",
                "Checkout this commit…",
                "Revert this commit…",
                "Cherry pick this commit…",
                "Archive this commit…",
                "Advanced",
                "-",
                "Compare",
                "-",
                "Navigate",
                "Select in left panel",
                "View",
            ]
        );
    }

    /// The current branch is neither checked out nor deleted; a commit with no refs offers the merge of the commit itself and the two
    /// "create" rows.
    #[test]
    fn a_bare_commit_offers_merging_it_and_create_branch_and_create_tag() {
        let bare = Target {
            single: true,
            current: Some("main".to_owned()),
            ..Target::default()
        };
        assert_eq!(
            labels(&build(&bare)),
            [
                "Copy to clipboard",
                "-",
                "Merge into current branch…",
                "Reset current branch to here…",
                "-",
                "Create new branch here…",
                "Reset another branch to here…",
                "-",
                "Create new tag here…",
                "-",
                "Checkout this commit…",
                "Revert this commit…",
                "Cherry pick this commit…",
                "Archive this commit…",
                "Advanced",
                "-",
                "Compare",
                "-",
                "Navigate",
                "View",
            ]
        );
    }

    /// `hidden: !isSingle || browse.isDetached` and `branchOrId(otherBranches, remoteBranches, id)`: the sheet is opened on the first
    /// other local branch on the commit, else the first remote one, else the commit itself (`None` here: the caller holds its id).
    #[test]
    fn merge_into_is_for_one_commit_with_a_branch_checked_out_and_names_a_branch_before_the_commit() {
        let merge_of = |target: &Target| {
            build(target)
                .picks
                .into_iter()
                .find(|(id, _)| id == "merge-into")
                .map(|(_, pick)| pick)
        };
        assert_eq!(
            merge_of(&target()),
            Some(Pick::Merge(Some("side".to_owned()))),
            "the current branch is not an \"other\" branch"
        );
        let remote_only = Target {
            local: names(&["main"]),
            ..target()
        };
        assert_eq!(
            merge_of(&remote_only),
            Some(Pick::Merge(Some("origin/main".to_owned())))
        );
        let nothing = Target {
            local: Vec::new(),
            remote: Vec::new(),
            ..target()
        };
        assert_eq!(merge_of(&nothing), Some(Pick::Merge(None)));
        let detached = Target {
            current: None,
            ..target()
        };
        assert_eq!(merge_of(&detached), None, "no branch to merge into");
        let several = Target {
            single: false,
            ..target()
        };
        assert_eq!(merge_of(&several), None, "needs one commit");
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
                "Copy to clipboard",
                "-",
                "Checkout branch side",
                "Checkout branch origin/main…",
                "-",
                "Rename branch main…",
                "Rename branch side…",
                "Delete branch side…",
                "-",
                "Delete tag v1…",
                "-",
                "Cherry pick this commit…",
                "-",
                "Compare",
                "-",
                "Navigate",
                "Select in left panel",
                "View",
            ]
        );
    }

    /// `revert` is `hidden: !isSingle`, `cherry-pick` has no `hidden`; each opens its own sheet.
    /// Spec (`buildRevisionContextMenu`): "Reset current branch to here…" follows "Merge into current branch…" in the first group and is
    /// hidden for several commits and on a detached HEAD; "Reset another branch to here…" follows "Create new branch here…" in the second
    /// and is hidden only for several commits.
    #[test]
    fn the_reset_rows_sit_where_the_original_puts_them_and_hide_by_its_rules() {
        let menu = build(&target());
        let all = labels(&menu);
        let at = |label: &str| all.iter().position(|l| l == label).unwrap();
        assert_eq!(
            at("Reset current branch to here…"),
            at("Merge into current branch…") + 1
        );
        assert_eq!(
            at("Reset another branch to here…"),
            at("Create new branch here…") + 1
        );
        let pick = |t: &Target, id: &str| build(t).picks.into_iter().find(|(i, _)| i == id).map(|(_, p)| p);
        assert_eq!(pick(&target(), "reset-current"), Some(Pick::ResetCurrent));
        assert_eq!(pick(&target(), "reset-another"), Some(Pick::ResetAnother));
        let several = Target {
            single: false,
            ..target()
        };
        assert_eq!(pick(&several, "reset-current"), None, "needs one commit");
        assert_eq!(pick(&several, "reset-another"), None, "needs one commit");
        let detached = Target {
            current: None,
            ..target()
        };
        assert_eq!(
            pick(&detached, "reset-current"),
            None,
            "nothing to reset on a detached HEAD"
        );
        assert_eq!(pick(&detached, "reset-another"), Some(Pick::ResetAnother));
    }

    /// Spec (`buildUncommittedMenu`): the "Uncommitted changes" row offers "Reset changes…" and "Commit…"; the "Staged" row only "Commit…".
    #[test]
    fn the_uncommitted_rows_have_their_own_small_menus() {
        let work = build_uncommitted(Uncommitted::WorkTree);
        assert_eq!(labels(&work), ["Reset changes…", "Commit…"]);
        assert_eq!(
            work.picks,
            [
                ("reset-changes".to_owned(), Pick::ResetChanges),
                ("commit".to_owned(), Pick::Commit)
            ]
        );
        let index = build_uncommitted(Uncommitted::Index);
        assert_eq!(labels(&index), ["Commit…"]);
        assert_eq!(index.picks, [("commit".to_owned(), Pick::Commit)]);
    }

    /// Spec (`buildRevisionContextMenu`): "Checkout this commit…" opens the revision sheet; it is `hidden: !isSingle`, first in the
    /// revision group (before Revert), and is there on a detached HEAD too (a commit can always be checked out).
    #[test]
    fn checkout_this_commit_is_for_one_commit_and_opens_the_revision_sheet() {
        let pick_of = |target: &Target| {
            build(target)
                .picks
                .into_iter()
                .find(|(row, _)| row == "checkout-commit")
                .map(|(_, pick)| pick)
        };
        assert_eq!(pick_of(&target()), Some(Pick::CheckoutRevision));
        let several = Target {
            single: false,
            ..target()
        };
        assert_eq!(pick_of(&several), None);
        let detached = Target {
            current: None,
            ..target()
        };
        assert_eq!(pick_of(&detached), Some(Pick::CheckoutRevision));
        let all = labels(&build(&target()));
        let at = |label: &str| all.iter().position(|l| l == label).unwrap();
        assert_eq!(at("Checkout this commit…") + 1, at("Revert this commit…"));
    }

    #[test]
    fn revert_is_for_one_commit_and_cherry_pick_for_any() {
        let pick_of = |target: &Target, id: &str| {
            build(target)
                .picks
                .into_iter()
                .find(|(row, _)| row == id)
                .map(|(_, pick)| pick)
        };
        assert_eq!(pick_of(&target(), "revert"), Some(Pick::Revert));
        assert_eq!(pick_of(&target(), "cherry-pick"), Some(Pick::CherryPick));
        let several = Target {
            single: false,
            ..target()
        };
        assert_eq!(pick_of(&several, "revert"), None);
        assert_eq!(pick_of(&several, "cherry-pick"), Some(Pick::CherryPick));
        // Neither depends on a branch being checked out.
        let detached = Target {
            current: None,
            ..target()
        };
        assert_eq!(pick_of(&detached, "revert"), Some(Pick::Revert));
        assert_eq!(pick_of(&detached, "cherry-pick"), Some(Pick::CherryPick));
    }

    /// `grid-context-menu.ts` "archive": "Archive this commit…" (`hidden: !isSingle`) follows Cherry pick in the revision group, before
    /// Advanced, and opens the Archive dialog; with several commits selected it is not there.
    #[test]
    fn archive_is_for_one_commit_and_follows_cherry_pick() {
        let menu = build(&target());
        let at = |label: &str| {
            labels(&menu)
                .iter()
                .position(|l| l == label)
                .unwrap_or_else(|| panic!("no row {label}"))
        };
        assert_eq!(at("Cherry pick this commit…") + 1, at("Archive this commit…"));
        assert_eq!(at("Archive this commit…") + 1, at("Advanced"));
        let pick = menu.picks.iter().find(|(id, _)| id == "archive");
        assert_eq!(pick.map(|(_, p)| p), Some(&Pick::Archive));
        let several = build(&Target {
            single: false,
            ..target()
        });
        assert!(several.picks.iter().all(|(id, _)| id != "archive"));
        assert!(labels(&several).iter().all(|l| l != "Archive this commit…"));
    }

    /// A branch called `tag-v1` and a tag called `v1` get the same row id in the original (`delete-tag-v1`); a press on "Delete tag v1…"
    /// must never delete the branch, so the rows are told apart by their ids.
    #[test]
    fn rows_with_the_same_id_are_told_apart_by_what_they_pick() {
        let menu = build(&Target {
            local: names(&["side", "tag-v1"]),
            ..target()
        });
        let pick_of = |label: &str| {
            let id = menu
                .entries
                .iter()
                .find_map(|e| match e {
                    Entry::Row(r) if r.label == label => Some(r.id.clone()),
                    _ => None,
                })
                .unwrap();
            menu.picks.iter().find(|(i, _)| *i == id).map(|(_, p)| p.clone())
        };
        assert_eq!(pick_of("Delete tag v1…"), Some(Pick::DeleteTag("v1".into())));
        assert_eq!(
            pick_of("Delete branch tag-v1…"),
            Some(Pick::Delete("tag-v1".into()))
        );
    }

    /// Every row's id picks what it says, with the name it carries.
    #[test]
    fn each_row_picks_its_own_action() {
        let menu = build(&target());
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
        assert_eq!(pick("delete-tag-v1"), Some(Pick::DeleteTag("v1".into())));
        let ids: Vec<&String> = menu.picks.iter().map(|(i, _)| i).collect();
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len(), "{ids:?}");
        // Every row that acts has a pick, and every pick a row: a row that opens a submenu acts through its children, and a disabled row
        // (the View submenu's "File history of the selected path…") does not act.
        let opens: Vec<&String> = menu.submenus.iter().map(|(row, _)| row).collect();
        let rows: Vec<String> = menu
            .entries
            .iter()
            .chain(menu.submenus.iter().flat_map(|(_, children)| children.iter()))
            .filter_map(|e| match e {
                Entry::Row(r) if r.enabled && !opens.contains(&&r.id) => Some(r.id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(rows.len(), menu.picks.len());
        for id in rows {
            assert!(pick(&id).is_some(), "{id}");
        }
    }

    /// `grid-context-menu.ts` "advanced": for one commit a row with the sliders glyph that opens "Create a fixup commit…", "Create a squash
    /// commit…", "Create an amend commit…", a rule and "Rebase current branch on this commit…"; it ends the revision group (after
    /// "Cherry pick this commit…") and is not there for several commits (`hidden: !isSingle`).
    #[test]
    fn advanced_opens_the_three_fixup_commits_a_rule_and_the_rebase_for_one_commit_only() {
        let menu = build(&target());
        let labels: Vec<String> = menu
            .entries
            .iter()
            .map(|e| match e {
                Entry::Row(r) => r.label.clone(),
                _ => "-".to_owned(),
            })
            .collect();
        let at = labels
            .iter()
            .position(|l| l == "Advanced")
            .expect("an Advanced row");
        assert_eq!(
            labels[at - 1],
            "Archive this commit…",
            "it ends the revision group"
        );
        assert_eq!(labels[at + 1], "-");
        assert_eq!(labels[at + 2], "Compare");
        let Some(Entry::Row(opener)) = menu.entries.get(at) else {
            panic!("not a row");
        };
        assert_eq!(opener.id, "advanced");
        assert_eq!(opener.lead, Lead::Icon("sliders-horizontal"));
        assert_eq!(opener.shortcut.as_deref(), Some("▸"));
        let children = &menu
            .submenus
            .iter()
            .find(|(row, _)| row == "advanced")
            .expect("an Advanced submenu")
            .1;
        let shown: Vec<(String, String)> = children
            .iter()
            .map(|e| match e {
                Entry::Row(r) => (r.id.clone(), r.label.clone()),
                _ => ("-".to_owned(), "-".to_owned()),
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("fixup".to_owned(), "Create a fixup commit…".to_owned()),
                ("squash".to_owned(), "Create a squash commit…".to_owned()),
                ("amend".to_owned(), "Create an amend commit…".to_owned()),
                ("-".to_owned(), "-".to_owned()),
                (
                    "rebase-onto".to_owned(),
                    "Rebase current branch on this commit…".to_owned()
                ),
            ]
        );
        let pick = |id: &str| menu.picks.iter().find(|(i, _)| i == id).map(|(_, p)| p.clone());
        assert_eq!(pick("fixup"), Some(Pick::CreateFixup("fixup")));
        assert_eq!(pick("squash"), Some(Pick::CreateFixup("squash")));
        assert_eq!(pick("amend"), Some(Pick::CreateFixup("amend")));
        assert_eq!(pick("rebase-onto"), Some(Pick::RebaseOnto));
        // Several commits: no Advanced row and no submenu for it.
        let several = build(&Target {
            single: false,
            ..target()
        });
        assert!(several.submenus.iter().all(|(row, _)| row != "advanced"));
        assert!(several
            .entries
            .iter()
            .all(|e| !matches!(e, Entry::Row(r) if r.id == "advanced")));
    }

    /// `grid-context-menu.ts` `buildCompareEntries`: "Compare" (the diff icon) opens rows that depend on how many commits are selected:
    /// two or more offer "Compare selected commits" alone; one offers "Compare to branch…", "Compare with current branch" and "Compare to
    /// working directory" (`hidden: second === undefined` / `second !== undefined`).
    #[test]
    fn compare_opens_the_rows_the_number_of_selected_commits_allows() {
        let rows_of = |single: bool| -> (Menu, Vec<(String, String)>) {
            let menu = build(&Target { single, ..target() });
            let children = menu
                .submenus
                .iter()
                .find(|(row, _)| row == "compare")
                .map(|(_, c)| c.clone())
                .expect("a Compare submenu");
            let rows = children
                .iter()
                .filter_map(|e| match e {
                    Entry::Row(r) => Some((r.id.clone(), r.label.clone())),
                    _ => None,
                })
                .collect();
            (menu, rows)
        };
        let (one, one_rows) = rows_of(true);
        assert_eq!(
            one_rows,
            [
                ("cmp-branch".to_owned(), "Compare to branch…".to_owned()),
                ("cmp-current".to_owned(), "Compare with current branch".to_owned()),
                (
                    "cmp-worktree".to_owned(),
                    "Compare to working directory".to_owned()
                ),
            ]
        );
        let (several, several_rows) = rows_of(false);
        assert_eq!(
            several_rows,
            [("cmp-selected".to_owned(), "Compare selected commits".to_owned())]
        );
        // The opener is a row with the diff icon and the submenu's mark, between two rules, just before Navigate.
        for menu in [&one, &several] {
            let Some(Entry::Row(opener)) = menu
                .entries
                .iter()
                .find(|e| matches!(e, Entry::Row(r) if r.id == "compare"))
            else {
                panic!("no Compare row");
            };
            assert_eq!(opener.label, "Compare");
            assert_eq!(opener.shortcut.as_deref(), Some("▸"));
            assert_eq!(opener.lead, Lead::Icon("diff"));
        }
        let pick = |menu: &Menu, id: &str| menu.picks.iter().find(|(i, _)| i == id).map(|(_, p)| p.clone());
        assert_eq!(pick(&one, "cmp-branch"), Some(Pick::CompareToBranch));
        assert_eq!(pick(&one, "cmp-current"), Some(Pick::CompareWithCurrent));
        assert_eq!(pick(&one, "cmp-worktree"), Some(Pick::CompareWithCurrent));
        assert_eq!(pick(&several, "cmp-selected"), Some(Pick::CompareSelected));
        for kind in [Uncommitted::WorkTree, Uncommitted::Index] {
            assert!(build_uncommitted(kind).submenus.is_empty());
        }
    }

    /// `grid-context-menu.ts` "select-in-panel": hidden without a ref; the panel shows the local branch first, then the remote one, then
    /// the tag.
    #[test]
    fn select_in_left_panel_names_the_first_ref_and_is_hidden_without_one() {
        let picked = |local: &[&str], remote: &[&str], tags: &[&str]| {
            let own = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
            let menu = build(&Target {
                local: own(local),
                remote: own(remote),
                tags: own(tags),
                ..target()
            });
            let found = menu.picks.into_iter().find(|(id, _)| id == "select-in-panel");
            found.map(|(_, pick)| pick)
        };
        let branch = PanelRef::Branch("a/b".into());
        assert_eq!(
            picked(&["a/b", "c"], &["o/x"], &["v1"]),
            Some(Pick::SelectInPanel(branch))
        );
        let remote = PanelRef::Remote("o/x".into());
        assert_eq!(picked(&[], &["o/x"], &["v1"]), Some(Pick::SelectInPanel(remote)));
        let tag = PanelRef::Tag("v1".into());
        assert_eq!(picked(&[], &[], &["v1"]), Some(Pick::SelectInPanel(tag)));
        assert_eq!(picked(&[], &[], &[]), None);
    }

    /// `grid-context-menu.ts` "view": a row with no icon that opens "File history of the selected path…" (`disabled: true`, no action) and
    /// "Find in this commit's files…" (the Grep dialog); nothing hides it, so it is there for one commit and for several, and it is the
    /// last row, after "Navigate" and "Select in left panel" with no rule between them.
    #[test]
    fn view_opens_a_disabled_file_history_row_and_the_grep_dialog() {
        for single in [true, false] {
            let menu = build(&Target { single, ..target() });
            let labels: Vec<&str> = menu
                .entries
                .iter()
                .rev()
                .take(3)
                .filter_map(|e| match e {
                    Entry::Row(r) => Some(r.label.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                labels,
                ["View", "Select in left panel", "Navigate"],
                "View is last, after Select in left panel (single: {single})"
            );
            let (_, children) = menu
                .submenus
                .iter()
                .find(|(row, _)| row == "view")
                .expect("its rows");
            let rows: Vec<(&str, &str, bool)> = children
                .iter()
                .filter_map(|e| match e {
                    Entry::Row(r) => Some((r.id.as_str(), r.label.as_str(), r.enabled)),
                    _ => None,
                })
                .collect();
            assert_eq!(
                rows,
                [
                    ("view-history", "File history of the selected path…", false),
                    ("view-grep", "Find in this commit's files…", true),
                ]
            );
            let picks: Vec<&Pick> = menu
                .picks
                .iter()
                .filter(|(id, _)| id.starts_with("view-"))
                .map(|(_, pick)| pick)
                .collect();
            assert_eq!(picks, [&Pick::Grep], "only the Grep row does something");
        }
    }

    /// `grid-context-menu.ts` "navigate": a row with no icon that opens four rows, in this order and with these words; it is there for one
    /// commit and for several (nothing hides it), and the uncommitted rows' menus do not have it.
    #[test]
    fn navigate_opens_parent_child_current_revision_and_go_to_commit() {
        for single in [true, false] {
            let menu = build(&Target { single, ..target() });
            let Some(Entry::Row(parent)) = menu
                .entries
                .iter()
                .find(|e| matches!(e, Entry::Row(r) if r.id == "navigate"))
            else {
                panic!("no Navigate row (single: {single})");
            };
            assert_eq!(parent.label, "Navigate");
            assert_eq!(parent.shortcut.as_deref(), Some("▸"), "the submenu's mark");
            let (_, children) = menu
                .submenus
                .iter()
                .find(|(row, _)| row == "navigate")
                .expect("its rows");
            let rows: Vec<(String, String)> = children
                .iter()
                .map(|e| match e {
                    Entry::Row(r) => (r.id.clone(), r.label.clone()),
                    _ => ("-".to_owned(), "-".to_owned()),
                })
                .collect();
            let expected: Vec<(String, String)> = [
                ("nav-parent", "Go to parent commit"),
                ("nav-child", "Go to child commit"),
                ("nav-head", "Go to current revision"),
                ("nav-commit", "Go to commit…"),
            ]
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect();
            assert_eq!(rows, expected);
            let pick = |id: &str| menu.picks.iter().find(|(i, _)| i == id).map(|(_, p)| p.clone());
            assert_eq!(pick("nav-parent"), Some(Pick::GoToParent));
            assert_eq!(pick("nav-child"), Some(Pick::GoToChild));
            assert_eq!(pick("nav-head"), Some(Pick::GoToCurrent));
            assert_eq!(pick("nav-commit"), Some(Pick::GoToCommit));
        }
        for kind in [Uncommitted::WorkTree, Uncommitted::Index] {
            assert!(build_uncommitted(kind).submenus.is_empty());
        }
    }
}
