//! What the Commit dialog lists and decides, as plain data (spec: `commit-dialog.tsx`, `file-status-list.tsx` `buildPathTree`,
//! `renderSummary`, `renderHeading`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use gx_git_model::models::repo_state::RepoState;
use gx_git_model::models::status::StagedStatus;
use gx_git_model::GitItemStatus;

use crate::diff_model::{filter_names, status_of, FileStatus};
use crate::file_grouping::{GroupMode, Grouping};

/// The subject length the counter measures against (`SUBJECT_LENGTH_GUIDE`).
pub const SUBJECT_GUIDE: usize = 72;

/// One file of a list. The key says which list it is in (`w:` unstaged, `i:` staged): a path can be in both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub key: String,
    /// The path from the repository root.
    pub name: String,
    pub status: FileStatus,
}

/// One drawn row of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Folder {
        /// `dir:<path>` of the deepest folder of a dense chain.
        id: String,
        label: String,
        depth: usize,
        expanded: bool,
    },
    /// A group of the extension and status groupings (`group:<name>`): bold, not selectable, folds like a folder.
    Group {
        id: String,
        /// "`.ts (2)`".
        label: String,
        expanded: bool,
        /// The extension groups have a folder glyph, the status ones none.
        folder_icon: bool,
    },
    File {
        key: String,
        /// The path from the repository root (what Stage and Unstage send).
        name: String,
        /// The last path segment.
        label: String,
        /// The folder the file is in with its trailing slash, drawn muted before the name where the list does not show folders
        /// (the flat and grouped layouts); empty in the tree.
        dir: String,
        depth: usize,
        status: FileStatus,
    },
}

/// The unstaged list (every file not in the index) and the staged one (every file in it), in the status' order.
pub fn split(files: &[GitItemStatus]) -> (Vec<Item>, Vec<Item>) {
    let mut unstaged = Vec::new();
    let mut staged = Vec::new();
    for file in files {
        // 1. A file in the index is staged; anything else is a working-tree change.
        let in_index = file.staged == StagedStatus::Index;
        let item = Item {
            key: format!("{}:{}", if in_index { "i" } else { "w" }, file.name),
            name: file.name.clone(),
            status: status_of(file),
        };
        if in_index {
            staged.push(item);
        } else {
            unstaged.push(item);
        }
    }
    (unstaged, staged)
}

/// A folder while the tree is built.
#[derive(Default)]
struct Folder<'a> {
    name: String,
    path: String,
    folders: BTreeMap<String, Folder<'a>>,
    files: Vec<&'a Item>,
}

/// `localeCompare` for the names a repository has: letters compare without their case first, the case only breaks a tie.
fn locale_cmp(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

/// The rows of the path tree (dense: a folder whose only child is a folder is one row) of the files matching `filter`; folders in
/// `collapsed` (by their id) hide what is under them.
pub fn path_tree(items: &[Item], filter: &str, collapsed: &BTreeSet<String>, dense: bool) -> Vec<Row> {
    // 1. The files that match the filter (an empty filter keeps all).
    let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    let shown: Vec<&Item> = filter_names(&names, filter)
        .into_iter()
        .map(|i| &items[i])
        .collect();
    // 2. Each file goes into the folder its path names, creating the folders on the way.
    let mut root = Folder::default();
    for item in shown {
        let mut parts: Vec<&str> = item.name.split('/').collect();
        parts.pop();
        let mut folder = &mut root;
        for part in parts {
            let path = if folder.path.is_empty() {
                part.to_owned()
            } else {
                format!("{}/{part}", folder.path)
            };
            folder = folder.folders.entry(part.to_owned()).or_insert_with(|| Folder {
                name: part.to_owned(),
                path,
                ..Folder::default()
            });
        }
        folder.files.push(item);
    }
    // 3. Flatten it, folders before files.
    let mut rows = Vec::new();
    children(&root, 0, collapsed, dense, &mut rows);
    rows
}

/// The rows under `folder`: its folders by name, then its files by path.
fn children(
    folder: &Folder<'_>,
    depth: usize,
    collapsed: &BTreeSet<String>,
    dense: bool,
    rows: &mut Vec<Row>,
) {
    let mut folders: Vec<&Folder<'_>> = folder.folders.values().collect();
    folders.sort_by(|a, b| locale_cmp(&a.name, &b.name));
    for child in folders {
        // 1. Dense: follow a chain of folders that hold nothing but one folder.
        let mut current = child;
        let mut label = child.name.clone();
        while dense && current.files.is_empty() && current.folders.len() == 1 {
            let Some(only) = current.folders.values().next() else {
                break;
            };
            label = format!("{label}/{}", only.name);
            current = only;
        }
        // 2. The folder's own row, then its children unless it is collapsed.
        let id = format!("dir:{}", current.path);
        let expanded = !collapsed.contains(&id);
        rows.push(Row::Folder {
            id,
            label,
            depth,
            expanded,
        });
        if expanded {
            children(current, depth + 1, collapsed, dense, rows);
        }
    }
    let mut files: Vec<&Item> = folder.files.clone();
    files.sort_by(|a, b| locale_cmp(&a.name, &b.name));
    for item in files {
        rows.push(Row::File {
            key: item.key.clone(),
            name: item.name.clone(),
            label: item.name.rsplit('/').next().unwrap_or(&item.name).to_owned(),
            dir: String::new(),
            depth,
            status: item.status,
        });
    }
}

/// The rows of a list under its grouping (`buildNodes`): the path tree, the files flat by path, or the files in groups by extension or by
/// status; only the files matching `filter` are in it, and groups in `collapsed` (by id) hide their files.
pub fn rows(items: &[Item], filter: &str, collapsed: &BTreeSet<String>, grouping: &Grouping) -> Vec<Row> {
    match grouping.mode {
        GroupMode::PathTree => path_tree(items, filter, collapsed, grouping.dense),
        GroupMode::PathFlat => shown(items, filter)
            .into_iter()
            .map(|item| path_file(item, 0))
            .collect(),
        GroupMode::ExtensionTree | GroupMode::ExtensionFlat => groups(
            &shown(items, filter),
            collapsed,
            |item| extension_of(&item.name).to_owned(),
            compare_extensions,
            true,
        ),
        GroupMode::StatusTree | GroupMode::StatusFlat => groups(
            &shown(items, filter),
            collapsed,
            |item| item.status.name().to_owned(),
            |a, b| status_rank(a).cmp(&status_rank(b)),
            false,
        ),
    }
}

/// The items that match `filter`, in the order they come.
pub fn shown<'a>(items: &'a [Item], filter: &str) -> Vec<&'a Item> {
    let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    filter_names(&names, filter)
        .into_iter()
        .map(|i| &items[i])
        .collect()
}

/// A file row of the flat and grouped layouts: the name with its folder (and slash) in front.
fn path_file(item: &Item, depth: usize) -> Row {
    let (label, dir) = match item.name.rfind('/') {
        Some(slash) => (&item.name[slash + 1..], &item.name[..=slash]),
        None => (item.name.as_str(), ""),
    };
    Row::File {
        key: item.key.clone(),
        name: item.name.clone(),
        label: label.to_owned(),
        dir: dir.to_owned(),
        depth,
        status: item.status,
    }
}

/// The group rows, each followed by its files unless folded (`buildGroups`): `key_of` names a file's group, `compare` orders the names.
fn groups(
    items: &[&Item],
    collapsed: &BTreeSet<String>,
    key_of: impl Fn(&Item) -> String,
    compare: impl Fn(&str, &str) -> Ordering,
    folder_icon: bool,
) -> Vec<Row> {
    // 1. Each file goes into its group, the files keeping the order they came in.
    let mut by_key: BTreeMap<String, Vec<&Item>> = BTreeMap::new();
    for item in items {
        by_key.entry(key_of(item)).or_default().push(item);
    }
    let mut keys: Vec<&String> = by_key.keys().collect();
    keys.sort_by(|a, b| compare(a, b));
    // 2. A group's row, then its files one level under it.
    let mut rows = Vec::new();
    for key in keys {
        let members = &by_key[key];
        let id = format!("group:{key}");
        let expanded = !collapsed.contains(&id);
        rows.push(Row::Group {
            id,
            label: format!("{key} ({})", members.len()),
            expanded,
            folder_icon,
        });
        if expanded {
            rows.extend(members.iter().map(|item| path_file(item, 1)));
        }
    }
    rows
}

/// A file's extension with its dot (`extensionOf`); "(no extension)" for a name without one and for a dotfile.
fn extension_of(name: &str) -> &str {
    let base = name.rsplit('/').next().unwrap_or(name);
    match base.rfind('.') {
        Some(dot) if dot > 0 => &base[dot..],
        _ => NO_EXTENSION,
    }
}

/// The group that holds the files without an extension.
const NO_EXTENSION: &str = "(no extension)";

/// The order of the extension groups: by name as `localeCompare` has it, which puts a dot before a parenthesis, so "(no extension)" is
/// last (every other group starts with a dot).
fn compare_extensions(a: &str, b: &str) -> Ordering {
    (a == NO_EXTENSION)
        .cmp(&(b == NO_EXTENSION))
        .then_with(|| locale_cmp(a, b))
}

/// A status group's place (`statusRank`): the order of `STATUS_ORDER`, which is how `FileStatus` is declared.
fn status_rank(name: &str) -> usize {
    [
        FileStatus::Unmerged,
        FileStatus::Modified,
        FileStatus::Added,
        FileStatus::Removed,
        FileStatus::Renamed,
        FileStatus::Copied,
        FileStatus::Untracked,
    ]
    .iter()
    .position(|status| status.name() == name)
    .unwrap_or(7)
}

/// "2 files changed" under a list; nothing when the list is empty.
pub fn summary(count: usize) -> Option<String> {
    if count == 0 {
        return None;
    }
    Some(format!(
        "{count} {} changed",
        if count == 1 { "file" } else { "files" }
    ))
}

/// A list's heading as drawn: the title with the count, in capitals (`text-transform: uppercase`).
pub fn heading(title: &str, count: usize) -> String {
    format!("{title} ({count})").to_uppercase()
}

/// The counter beside the Amend box: the first line's length (as a browser counts, in UTF-16 units) against the guide.
pub fn counter(message: &str) -> String {
    let subject = message.split('\n').next().unwrap_or("");
    format!("{}/{SUBJECT_GUIDE}", subject.encode_utf16().count())
}

/// What the viewer's node says about a patch: the file and how many lines it adds and removes (the `+++` / `---` headers are not lines).
pub fn patch_summary(name: &str, patch: &str) -> String {
    // 1. Count by the first character of each line; the file headers start with the same signs.
    let added = patch
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .count();
    let removed = patch
        .lines()
        .filter(|l| l.starts_with('-') && !l.starts_with("---"))
        .count();
    format!("Changes of {name}: +{added} -{removed}")
}

/// The caret of the message box as `(line, column)`, both from 1 (`cursorOf`); `char_index` counts characters before the caret.
pub fn caret_position(message: &str, char_index: usize) -> (usize, usize) {
    // 1. The text before the caret (a position past the end is the end).
    let before: String = message.chars().take(char_index).collect();
    // 2. The line is the number of line breaks before it plus one; the column the characters after the last break plus one.
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |tail| tail.chars().count()) + 1;
    (line, column)
}

/// Why a commit cannot start (`commitNow`): the sentence for the status strip.
pub fn commit_problem(message: &str, staged: usize) -> Option<&'static str> {
    if let Some(problem) = amend_problem(message) {
        return Some(problem);
    }
    if staged == 0 {
        return Some("There are no staged changes to commit.");
    }
    None
}

/// Where one item of the Amend row sits: its line (0 = the first) and its left edge from the row's left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub line: usize,
    pub x: f32,
}

/// `.commit-buttons` (`flex-wrap: wrap`, `gap` between items): items go in order, `gap` apart; one that does not fit starts the next
/// line. The last item (the Commit pair, `margin-left: auto`) takes the free space before it, so it ends at the right edge of the line it
/// lands on. An item wider than the row sits alone on its line.
pub fn wrap_row(widths: &[f32], available: f32, gap: f32) -> Vec<Place> {
    let mut places = Vec::with_capacity(widths.len());
    let (mut line, mut x) = (0_usize, 0.0_f32);
    for (index, width) in widths.iter().enumerate() {
        // 1. The first item of a line needs no gap; any other needs it, and starts a new line when it would pass the right edge.
        if x > 0.0 && x + gap + width > available {
            line += 1;
            x = 0.0;
        } else if x > 0.0 {
            x += gap;
        }
        // 2. The last item hugs the right edge; the others stay where the flow put them.
        let at = if index + 1 == widths.len() {
            available - width
        } else {
            x
        };
        places.push(Place { line, x: at });
        x += width;
    }
    places
}

/// Why an amend cannot start: only the message can be missing, what is staged is optional (the last commit can be reworded alone).
pub fn amend_problem(message: &str) -> Option<&'static str> {
    if message.trim().is_empty() {
        return Some("Please enter a commit message.");
    }
    None
}

/// Whether the dialog offers "Solve merge conflicts" (`commit-dialog.tsx`: `hasConflicts = repoState.data?.kind === "merging" &&
/// repoState.data.hasConflicts`): a merge with unresolved conflicts, and nothing else (a rebase, cherry-pick or revert stopped on a
/// conflict does not show it).
pub fn offers_conflict_button(state: Option<RepoState>) -> bool {
    matches!(state, Some(RepoState::Merging { has_conflicts: true }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::models::status::StagedStatus;
    use gx_git_model::GitItemStatus;
    use std::collections::BTreeSet;

    fn file(name: &str, staged: StagedStatus, is_new: bool, tracked: bool) -> GitItemStatus {
        GitItemStatus {
            name: name.to_owned(),
            staged,
            is_new,
            is_tracked: tracked,
            ..GitItemStatus::default()
        }
    }

    fn items(names: &[&str]) -> Vec<Item> {
        names
            .iter()
            .map(|n| Item {
                key: format!("w:{n}"),
                name: (*n).to_owned(),
                status: crate::diff_model::FileStatus::Modified,
            })
            .collect()
    }

    fn labels(rows: &[Row]) -> Vec<(usize, String)> {
        rows.iter()
            .map(|r| match r {
                Row::Folder { label, depth, .. } => (*depth, format!("{label}/")),
                Row::Group { label, .. } => (0, format!("[{label}]")),
                Row::File { label, depth, .. } => (*depth, label.clone()),
            })
            .collect()
    }

    /// Spec (`commit-dialog.tsx`): the unstaged list is every file not in the index, the staged list every file in it; each key says
    /// which list it is in so one path can be in both.
    #[test]
    fn the_status_splits_into_unstaged_and_staged() {
        let files = [
            file("app.ts", StagedStatus::None, false, true),
            file("notes.txt", StagedStatus::None, true, false),
            file("app.ts", StagedStatus::Index, false, true),
        ];
        let (unstaged, staged) = split(&files);
        assert_eq!(
            unstaged.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(),
            ["w:app.ts", "w:notes.txt"]
        );
        assert_eq!(
            staged.iter().map(|i| i.key.as_str()).collect::<Vec<_>>(),
            ["i:app.ts"]
        );
        assert_eq!(unstaged[1].status, crate::diff_model::FileStatus::Untracked);
    }

    /// Spec (`buildPathTree`, picture `020`): folders first (by name), then files (by path, `localeCompare`: case does not decide), a
    /// folder's files one level deeper.
    #[test]
    fn the_path_tree_lists_folders_before_files() {
        let rows = path_tree(
            &items(&["notes.txt", "src/app.ts", "README.md"]),
            "",
            &BTreeSet::new(),
            true,
        );
        assert_eq!(
            labels(&rows),
            [
                (0, "src/".to_owned()),
                (1, "app.ts".to_owned()),
                (0, "notes.txt".to_owned()),
                (0, "README.md".to_owned()),
            ]
        );
    }

    /// Spec (`folderNode`, dense tree): a folder whose only child is a folder shows as one row "a/b/c".
    #[test]
    fn a_chain_of_single_folders_is_one_dense_row() {
        let rows = path_tree(&items(&["a/b/c/x.rs", "a/b/c/y.rs"]), "", &BTreeSet::new(), true);
        assert_eq!(
            labels(&rows),
            [
                (0, "a/b/c/".to_owned()),
                (1, "x.rs".to_owned()),
                (1, "y.rs".to_owned())
            ]
        );
        // A folder that also holds a file is not merged into its child.
        let rows = path_tree(&items(&["a/f.rs", "a/b/g.rs"]), "", &BTreeSet::new(), true);
        assert_eq!(
            labels(&rows),
            [
                (0, "a/".to_owned()),
                (1, "b/".to_owned()),
                (2, "g.rs".to_owned()),
                (1, "f.rs".to_owned())
            ]
        );
    }

    /// Spec (`collectExpandable`): lists open fully expanded; a collapsed folder hides what is under it.
    #[test]
    fn a_collapsed_folder_hides_its_rows() {
        let all = items(&["src/app.ts", "notes.txt"]);
        let collapsed: BTreeSet<String> = ["dir:src".to_owned()].into_iter().collect();
        let rows = path_tree(&all, "", &collapsed, true);
        assert_eq!(
            labels(&rows),
            [(0, "src/".to_owned()), (0, "notes.txt".to_owned())]
        );
        match &rows[0] {
            Row::Folder { expanded, id, .. } => {
                assert!(!expanded);
                assert_eq!(id, "dir:src");
            }
            other => panic!("a folder row, got {other:?}"),
        }
    }

    /// Spec (`applyFilter`): the filter keeps the files whose path matches, case-insensitively; a folder shows only with a match under it.
    #[test]
    fn the_filter_keeps_matching_files_and_their_folders() {
        let all = items(&["src/app.ts", "src/lib/util.ts", "notes.txt"]);
        let rows = path_tree(&all, "UTIL", &BTreeSet::new(), true);
        assert_eq!(
            labels(&rows),
            [(0, "src/lib/".to_owned()), (1, "util.ts".to_owned())]
        );
        assert!(path_tree(&all, "nothing", &BTreeSet::new(), true).is_empty());
    }

    fn with_status(name: &str, status: FileStatus) -> Item {
        Item {
            key: format!("w:{name}"),
            name: name.to_owned(),
            status,
        }
    }

    fn grouped(mode: GroupMode, items: &[Item], filter: &str, collapsed: &[&str]) -> Vec<Row> {
        let collapsed: BTreeSet<String> = collapsed.iter().map(|s| (*s).to_owned()).collect();
        rows(items, filter, &collapsed, &Grouping { mode, dense: true })
    }

    /// The files of a flat or grouped layout as (depth, folder, name).
    fn files(rows: &[Row]) -> Vec<(usize, &str, &str)> {
        rows.iter()
            .filter_map(|r| match r {
                Row::File {
                    depth, dir, label, ..
                } => Some((*depth, dir.as_str(), label.as_str())),
                _ => None,
            })
            .collect()
    }

    /// Spec (`folderNode`: `while (dense && …)`): with Dense tree off a chain of single folders is one row per folder.
    #[test]
    fn without_dense_every_folder_is_its_own_row() {
        let rows = path_tree(&items(&["a/b/c/x.rs"]), "", &BTreeSet::new(), false);
        assert_eq!(
            labels(&rows),
            [
                (0, "a/".to_owned()),
                (1, "b/".to_owned()),
                (2, "c/".to_owned()),
                (3, "x.rs".to_owned())
            ]
        );
    }

    /// Spec (`buildNodes` `path-flat`: `items.map(fileNode(item, "path"))`): no folders, the files in the order they come, each with its
    /// folder in front (muted in the drawing).
    #[test]
    fn the_flat_path_layout_keeps_the_order_and_shows_the_folder() {
        let all = items(&["b/y.rs", "a/x.rs", "z.rs"]);
        let rows = grouped(GroupMode::PathFlat, &all, "", &[]);
        assert_eq!(
            files(&rows),
            [(0, "b/", "y.rs"), (0, "a/", "x.rs"), (0, "", "z.rs")]
        );
        assert_eq!(rows.len(), 3, "no folder rows");
    }

    /// Spec (`buildGroups` with `extensionOf`, `localeCompare`): one group per extension — "(no extension)" for a file without one or a
    /// dotfile — as "`.ts (2)`", sorted by name with "(no extension)" last, files in the order they come, one level under it, with
    /// their folder in front. The tree and the flat form are the same list.
    #[test]
    fn the_extension_groups_are_counted_sorted_and_hold_the_files() {
        let all = items(&[
            "x.ts",
            "a.md",
            "src/y.ts",
            "Makefile",
            ".gitignore",
            "pack.tar.gz",
        ]);
        let rows = grouped(GroupMode::ExtensionTree, &all, "", &[]);
        let texts: Vec<String> = labels(&rows).into_iter().map(|r| r.1).collect();
        assert_eq!(
            texts,
            [
                "[.gz (1)]",
                "pack.tar.gz",
                "[.md (1)]",
                "a.md",
                "[.ts (2)]",
                "x.ts",
                "y.ts",
                "[(no extension) (2)]",
                "Makefile",
                ".gitignore"
            ]
        );
        assert_eq!(files(&rows)[3], (1, "src/", "y.ts"));
        assert_eq!(rows, grouped(GroupMode::ExtensionFlat, &all, "", &[]));
        match &rows[0] {
            Row::Group { id, folder_icon, .. } => {
                assert_eq!(id, "group:.gz");
                assert!(folder_icon, "an extension group has a folder glyph");
            }
            other => panic!("a group, got {other:?}"),
        }
    }

    /// Spec (`STATUS_ORDER`, `statusRank`): the status groups follow Unmerged, Modified, Added, Removed, Renamed, Copied, Untracked,
    /// whatever order the files come in, and have no glyph.
    #[test]
    fn the_status_groups_follow_the_originals_order() {
        let all = [
            with_status("n.txt", FileStatus::Untracked),
            with_status("m1.rs", FileStatus::Modified),
            with_status("a.rs", FileStatus::Added),
            with_status("m2.rs", FileStatus::Modified),
            with_status("u.rs", FileStatus::Unmerged),
        ];
        let rows = grouped(GroupMode::StatusFlat, &all, "", &[]);
        let groups: Vec<String> = labels(&rows)
            .into_iter()
            .filter(|r| r.1.starts_with('['))
            .map(|r| r.1)
            .collect();
        assert_eq!(
            groups,
            [
                "[Unmerged (1)]",
                "[Modified (2)]",
                "[Added (1)]",
                "[Untracked (1)]"
            ]
        );
        assert!(rows.iter().all(|r| !matches!(
            r,
            Row::Group {
                folder_icon: true,
                ..
            }
        )));
        assert_eq!(rows, grouped(GroupMode::StatusTree, &all, "", &[]));
    }

    /// A folded group (by its id) hides its files, as a folded folder does; the filter is applied before the groups are made, so a group
    /// without a match is not there and the counts are of what is shown.
    #[test]
    fn a_folded_group_hides_its_files_and_the_filter_comes_first() {
        let all = items(&["x.ts", "y.ts", "a.md"]);
        let rows = grouped(GroupMode::ExtensionTree, &all, "", &["group:.ts"]);
        let texts: Vec<String> = labels(&rows).into_iter().map(|r| r.1).collect();
        assert_eq!(texts, ["[.md (1)]", "a.md", "[.ts (2)]"]);
        match &rows[2] {
            Row::Group { expanded, .. } => assert!(!expanded),
            other => panic!("a group, got {other:?}"),
        }
        let rows = grouped(GroupMode::ExtensionTree, &all, "^x", &[]);
        let texts: Vec<String> = labels(&rows).into_iter().map(|r| r.1).collect();
        assert_eq!(texts, ["[.ts (1)]", "x.ts"]);
    }

    /// Spec (`renderSummary`, `renderHeading`): "2 files changed", "1 file changed", nothing for an empty list; the heading carries the count.
    #[test]
    fn the_summary_and_heading_texts() {
        assert_eq!(summary(2).as_deref(), Some("2 files changed"));
        assert_eq!(summary(1).as_deref(), Some("1 file changed"));
        assert_eq!(summary(0), None);
        assert_eq!(heading("Unstaged changes", 2), "UNSTAGED CHANGES (2)");
        assert_eq!(heading("Staged changes", 0), "STAGED CHANGES (0)");
    }

    /// Spec (`getSubjectLength`, `SUBJECT_LENGTH_GUIDE`): the counter is the first line's length against 72.
    #[test]
    fn the_counter_counts_the_first_line() {
        assert_eq!(counter(""), "0/72");
        assert_eq!(counter("Fix the thing"), "13/72");
        assert_eq!(counter("Fix the thing\n\nlong body text"), "13/72");
    }

    /// Spec (`commitNow`): an empty (or blank) message and an empty index each stop the commit with their own sentence (amending, which
    /// needs no staged file, is not built yet).
    #[test]
    fn what_stops_a_commit() {
        assert_eq!(commit_problem("  \n", 1), Some("Please enter a commit message."));
        assert_eq!(
            commit_problem("msg", 0),
            Some("There are no staged changes to commit.")
        );
        assert_eq!(commit_problem("msg", 2), None);
    }

    /// Spec (`mac.css` `.commit-buttons`: `flex-wrap: wrap; gap: 8px 12px`, the last item `margin-left: auto`): items sit in order 12 px
    /// apart; one that does not fit starts the next line; the last one (Commit and Commit & push) hugs the right edge of its line.
    #[test]
    fn the_amend_row_wraps_like_a_flex_row() {
        let place = |line, x| Place { line, x };
        // Without the extras: the four items fill the first line and the Commit pair, which does not fit beside them, wraps alone.
        let plain = wrap_row(&[115.0, 30.0, 175.0, 155.0, 245.0], 665.0, 12.0);
        assert_eq!(
            plain,
            vec![
                place(0, 0.0),
                place(0, 127.0),
                place(0, 169.0),
                place(0, 356.0),
                place(1, 420.0)
            ]
        );
        // With the extras (219 wide) Reset all no longer fits on the first line: it wraps, and the Commit pair fits beside it.
        let extras = wrap_row(&[115.0, 219.0, 30.0, 175.0, 155.0, 245.0], 665.0, 12.0);
        assert_eq!(
            extras,
            vec![
                place(0, 0.0),
                place(0, 127.0),
                place(0, 358.0),
                place(0, 400.0),
                place(1, 0.0),
                place(1, 420.0)
            ]
        );
        // A wide enough row keeps everything, the pair at the right edge, on one line.
        let wide = wrap_row(&[100.0, 50.0, 80.0], 600.0, 12.0);
        assert_eq!(wide, vec![place(0, 0.0), place(0, 112.0), place(0, 520.0)]);
        // An item wider than the row sits alone on its line; nothing loops or disappears.
        let narrow = wrap_row(&[100.0, 700.0, 50.0], 665.0, 12.0);
        assert_eq!(narrow, vec![place(0, 0.0), place(1, 0.0), place(2, 615.0)]);
        assert!(wrap_row(&[], 665.0, 12.0).is_empty());
        // The gap counts when deciding: 300 + 360 fits in 665 but 300 + 12 + 360 does not, so the second item wraps.
        let edge = wrap_row(&[300.0, 360.0], 665.0, 12.0);
        assert_eq!(edge, vec![place(0, 0.0), place(1, 305.0)]);
        // And an item that fits exactly, gap included, stays: 300 + 12 + 353 = 665.
        let exact = wrap_row(&[300.0, 353.0], 665.0, 12.0);
        assert_eq!(exact, vec![place(0, 0.0), place(0, 312.0)]);
    }

    /// Spec (`commitNow`): an amend needs a message but no staged change (`staged.length === 0 && !amending`): the last commit can be
    /// reworded on its own.
    #[test]
    fn an_amend_needs_a_message_and_nothing_staged() {
        assert_eq!(amend_problem("  \n"), Some("Please enter a commit message."));
        assert_eq!(amend_problem("msg"), None);
    }

    /// Spec (`cursorOf`): the caret as a line and a column, both counted from 1; the column counts the characters since the line began.
    #[test]
    fn the_caret_is_a_line_and_a_column() {
        assert_eq!(caret_position("", 0), (1, 1));
        assert_eq!(caret_position("abc", 2), (1, 3));
        assert_eq!(caret_position("abc\nde", 5), (2, 2));
        assert_eq!(caret_position("abc\n", 4), (2, 1));
        // A position past the text is the end of it.
        assert_eq!(caret_position("ab", 9), (1, 3));
    }

    /// Spec: the viewer's node names the file and counts the lines the patch adds and removes (not the `+++` / `---` headers).
    #[test]
    fn a_patch_is_summed_up_by_its_added_and_removed_lines() {
        let patch = "diff --git a/src/app.ts b/src/app.ts\n--- a/src/app.ts\n+++ b/src/app.ts\n@@ -1,3 +1,4 @@\n keep\n-old\n+new\n+more\n keep\n";
        assert_eq!(patch_summary("src/app.ts", patch), "Changes of src/app.ts: +2 -1");
        assert_eq!(patch_summary("a", ""), "Changes of a: +0 -0");
    }
    /// Spec (`hasConflicts`): only a merge that has conflicts.
    #[test]
    fn the_conflict_button_is_for_a_merge_with_conflicts_only() {
        let merging = |has_conflicts| Some(RepoState::Merging { has_conflicts });
        assert!(offers_conflict_button(merging(true)));
        assert!(
            !offers_conflict_button(merging(false)),
            "a merge whose conflicts are all resolved"
        );
        assert!(!offers_conflict_button(None), "the state was not read yet");
        assert!(!offers_conflict_button(Some(RepoState::Clean)));
        assert!(!offers_conflict_button(Some(RepoState::Bisecting)));
        let stopped = |state| !offers_conflict_button(Some(state));
        assert!(stopped(RepoState::CherryPicking { has_conflicts: true }));
        assert!(stopped(RepoState::Reverting { has_conflicts: true }));
        assert!(stopped(RepoState::Rebasing {
            step: 1,
            total: 2,
            has_conflicts: true
        }));
        assert!(stopped(RepoState::RebasingInteractive {
            step: 1,
            total: 2,
            has_conflicts: true
        }));
        assert!(stopped(RepoState::ApplyingMailbox { has_conflicts: true }));
    }
}
