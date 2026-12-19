//! What the Commit dialog lists and decides, as plain data (spec: `commit-dialog.tsx`, `file-status-list.tsx` `buildPathTree`,
//! `renderSummary`, `renderHeading`).

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use gx_git_model::models::status::StagedStatus;
use gx_git_model::GitItemStatus;

use crate::diff_model::{filter_names, status_of, FileStatus};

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
    File {
        key: String,
        /// The path from the repository root (what Stage and Unstage send).
        name: String,
        /// The last path segment.
        label: String,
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
pub fn path_tree(items: &[Item], filter: &str, collapsed: &BTreeSet<String>) -> Vec<Row> {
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
    children(&root, 0, collapsed, &mut rows);
    rows
}

/// The rows under `folder`: its folders by name, then its files by path.
fn children(folder: &Folder<'_>, depth: usize, collapsed: &BTreeSet<String>, rows: &mut Vec<Row>) {
    let mut folders: Vec<&Folder<'_>> = folder.folders.values().collect();
    folders.sort_by(|a, b| locale_cmp(&a.name, &b.name));
    for child in folders {
        // 1. Dense: follow a chain of folders that hold nothing but one folder.
        let mut current = child;
        let mut label = child.name.clone();
        while current.files.is_empty() && current.folders.len() == 1 {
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
            children(current, depth + 1, collapsed, rows);
        }
    }
    let mut files: Vec<&Item> = folder.files.clone();
    files.sort_by(|a, b| locale_cmp(&a.name, &b.name));
    for item in files {
        rows.push(Row::File {
            key: item.key.clone(),
            name: item.name.clone(),
            label: item.name.rsplit('/').next().unwrap_or(&item.name).to_owned(),
            depth,
            status: item.status,
        });
    }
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
        let rows = path_tree(&items(&["a/b/c/x.rs", "a/b/c/y.rs"]), "", &BTreeSet::new());
        assert_eq!(
            labels(&rows),
            [
                (0, "a/b/c/".to_owned()),
                (1, "x.rs".to_owned()),
                (1, "y.rs".to_owned())
            ]
        );
        // A folder that also holds a file is not merged into its child.
        let rows = path_tree(&items(&["a/f.rs", "a/b/g.rs"]), "", &BTreeSet::new());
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
        let rows = path_tree(&all, "", &collapsed);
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
        let rows = path_tree(&all, "UTIL", &BTreeSet::new());
        assert_eq!(
            labels(&rows),
            [(0, "src/lib/".to_owned()), (1, "util.ts".to_owned())]
        );
        assert!(path_tree(&all, "nothing", &BTreeSet::new()).is_empty());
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
}
