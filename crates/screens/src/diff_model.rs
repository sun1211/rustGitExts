//! What the Diff tab lists and shows, as plain data (spec: `file-status-list.tsx`, `status-name.ts`, `diff-tab.tsx`,
//! `file-viewer.tsx`).

use gx_git_model::GitItemStatus;

/// The names a changed file's status goes by (`getStatusName`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileStatus {
    Unmerged,
    Modified,
    Added,
    Removed,
    Renamed,
    Copied,
    Untracked,
}

/// The colour family of a status pill (`file-badge-<tone>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Modified,
    Added,
    Removed,
    Neutral,
}

impl FileStatus {
    /// `getStatusName`'s text: what a status group is called. The variants are declared in the original's `STATUS_ORDER`, which is how
    /// the groups are ordered.
    pub fn name(self) -> &'static str {
        match self {
            FileStatus::Unmerged => "Unmerged",
            FileStatus::Modified => "Modified",
            FileStatus::Added => "Added",
            FileStatus::Removed => "Removed",
            FileStatus::Renamed => "Renamed",
            FileStatus::Copied => "Copied",
            FileStatus::Untracked => "Untracked",
        }
    }

    /// The one-letter pill (`STATUS_LETTERS`).
    pub fn letter(self) -> &'static str {
        match self {
            FileStatus::Unmerged => "U",
            FileStatus::Modified => "M",
            FileStatus::Added => "A",
            FileStatus::Removed => "D",
            FileStatus::Renamed => "R",
            FileStatus::Copied => "C",
            FileStatus::Untracked => "?",
        }
    }

    pub fn tone(self) -> Tone {
        match self {
            FileStatus::Unmerged | FileStatus::Removed => Tone::Removed,
            FileStatus::Modified | FileStatus::Renamed => Tone::Modified,
            FileStatus::Added | FileStatus::Copied => Tone::Added,
            FileStatus::Untracked => Tone::Neutral,
        }
    }

    /// The icon in front of the name (`getStatusIcon`; the original has no icon of its own for unmerged files).
    pub fn icon(self) -> &'static str {
        match self {
            FileStatus::Unmerged | FileStatus::Modified => "file-status-modified",
            FileStatus::Untracked | FileStatus::Added => "file-status-added",
            FileStatus::Removed => "file-status-removed",
            FileStatus::Renamed => "file-status-renamed",
            FileStatus::Copied => "file-status-copied",
        }
    }
}

/// `getStatusName`.
pub fn status_of(item: &GitItemStatus) -> FileStatus {
    // 1. The first matching flag wins, in the original's order.
    if item.is_unmerged {
        return FileStatus::Unmerged;
    }
    if item.is_new && !item.is_tracked {
        return FileStatus::Untracked;
    }
    if item.is_new {
        return FileStatus::Added;
    }
    if item.is_deleted {
        return FileStatus::Removed;
    }
    if item.is_renamed {
        return FileStatus::Renamed;
    }
    if item.is_copied {
        return FileStatus::Copied;
    }
    FileStatus::Modified
}

/// A path's own file name and its folder ("" for a file at the root).
pub fn split_path(path: &str) -> (&str, &str) {
    match path.rsplit_once('/') {
        Some((dir, file)) => (file, dir),
        None => (path, ""),
    }
}

/// The pattern a filter's text stands for (`compileFilter`: `new RegExp(text, "i")`), or `None` when the text is not one.
fn compile_filter(filter: &str) -> Option<regex::Regex> {
    regex::RegexBuilder::new(filter)
        .case_insensitive(true)
        .build()
        .ok()
}

/// Whether a filter's text is not a regular expression (the field turns red; the list then shows everything). Empty text is fine.
pub fn filter_is_invalid(filter: &str) -> bool {
    !filter.is_empty() && compile_filter(filter).is_none()
}

/// The indices of `names` that match `filter` (a case-insensitive regular expression searched anywhere in the path; empty or invalid
/// keeps all).
pub fn filter_names(names: &[&str], filter: &str) -> Vec<usize> {
    // 1. An empty filter keeps every file; so does text that is not a pattern (an empty list would hide the typo's cause).
    let pattern = match compile_filter(filter) {
        Some(pattern) if !filter.is_empty() => pattern,
        _ => return (0..names.len()).collect(),
    };
    // 2. The pattern is searched anywhere in the path, as `RegExp.test` does.
    names
        .iter()
        .enumerate()
        .filter(|(_, name)| pattern.is_match(name))
        .map(|(i, _)| i)
        .collect()
}

/// What a patch line is, by its first character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    /// `diff --git`, `index`, `---`, `+++`, `\ No newline...`: not file content.
    Meta,
    Hunk,
    Context,
    Added,
    Removed,
}

/// The lines of a unified patch with their kinds (the header lines before the first hunk are `Meta`).
pub fn patch_lines(patch: &str) -> Vec<(LineKind, &str)> {
    let mut in_hunk = false;
    patch
        .lines()
        .map(|line| {
            // 1. Before the first `@@` everything is header; after it a line's first character says what it is.
            let kind = if line.starts_with("@@") {
                in_hunk = true;
                LineKind::Hunk
            } else if !in_hunk || line.starts_with('\\') {
                LineKind::Meta
            } else if line.starts_with('+') {
                LineKind::Added
            } else if line.starts_with('-') {
                LineKind::Removed
            } else {
                LineKind::Context
            };
            (kind, line)
        })
        .collect()
}

/// The "entire file" context value and the default (`ENTIRE_FILE_CONTEXT`, `DEFAULT_DIFF_OPTIONS`).
pub const ENTIRE_FILE_CONTEXT: u32 = 99_999;
pub const DEFAULT_CONTEXT: u32 = 3;

/// `-`: one line less, never below zero.
pub fn less_context(lines: u32) -> u32 {
    lines.saturating_sub(1)
}

/// `+` (`nextContext`): one line more, except for the entire file.
pub fn more_context(lines: u32) -> u32 {
    if lines >= ENTIRE_FILE_CONTEXT {
        lines
    } else {
        lines + 1
    }
}

/// The entire-file button (`toggleEntireFile`).
pub fn toggle_entire_file(lines: u32) -> u32 {
    if lines >= ENTIRE_FILE_CONTEXT {
        DEFAULT_CONTEXT
    } else {
        ENTIRE_FILE_CONTEXT
    }
}

/// The count between the buttons (`getContextLabel`).
pub fn context_label(lines: u32) -> String {
    if lines >= ENTIRE_FILE_CONTEXT {
        "all".to_owned()
    } else {
        lines.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_model::GitItemStatus;
    use serde_json::json;

    fn item(name: &str, patch: serde_json::Value) -> GitItemStatus {
        let mut value = json!({
            "name": name, "oldName": null, "path": "", "errorMessage": null, "treeId": null, "renameCopyPercentage": null,
            "staged": "none", "isTracked": true, "isDeleted": false, "isChanged": true, "isNew": false, "isIgnored": false,
            "isRenamed": false, "isCopied": false, "isUnmerged": false, "isAssumeUnchanged": false, "isSkipWorktree": false,
            "isSubmodule": false, "isDirty": false, "isStatusOnly": false, "isRangeDiff": false
        });
        for (key, v) in patch.as_object().unwrap() {
            value[key] = v.clone();
        }
        serde_json::from_value(value).unwrap()
    }

    // Spec `getStatusName`: unmerged first, then untracked (new and not tracked), added, removed, renamed, copied; else modified.
    #[test]
    fn a_status_is_named_in_the_originals_order() {
        assert_eq!(
            status_of(&item("a", json!({"isUnmerged": true, "isNew": true}))),
            FileStatus::Unmerged
        );
        assert_eq!(
            status_of(&item("a", json!({"isNew": true, "isTracked": false}))),
            FileStatus::Untracked
        );
        assert_eq!(status_of(&item("a", json!({"isNew": true}))), FileStatus::Added);
        assert_eq!(
            status_of(&item("a", json!({"isDeleted": true}))),
            FileStatus::Removed
        );
        assert_eq!(
            status_of(&item("a", json!({"isRenamed": true}))),
            FileStatus::Renamed
        );
        assert_eq!(
            status_of(&item("a", json!({"isCopied": true}))),
            FileStatus::Copied
        );
        assert_eq!(status_of(&item("a", json!({}))), FileStatus::Modified);
    }

    // Spec `STATUS_LETTERS` and `getStatusIcon`.
    #[test]
    fn each_status_has_a_letter_a_tone_and_an_icon() {
        let table = [
            (FileStatus::Unmerged, "U", Tone::Removed, "file-status-modified"),
            (FileStatus::Modified, "M", Tone::Modified, "file-status-modified"),
            (FileStatus::Added, "A", Tone::Added, "file-status-added"),
            (FileStatus::Removed, "D", Tone::Removed, "file-status-removed"),
            (FileStatus::Renamed, "R", Tone::Modified, "file-status-renamed"),
            (FileStatus::Copied, "C", Tone::Added, "file-status-copied"),
            (FileStatus::Untracked, "?", Tone::Neutral, "file-status-added"),
        ];
        for (status, letter, tone, icon) in table {
            assert_eq!(
                (status.letter(), status.tone(), status.icon()),
                (letter, tone, icon),
                "{status:?}"
            );
        }
    }

    // The row shows the file's own name and, quieter, its folder.
    #[test]
    fn a_path_splits_into_file_name_and_folder() {
        assert_eq!(split_path("src/app/main.rs"), ("main.rs", "src/app"));
        assert_eq!(split_path("README.md"), ("README.md", ""));
    }

    // Spec `applyFilter` / `compileFilter` (`new RegExp(text, "i")`, `pattern.test(name)`): the filter is a case-insensitive regular
    // expression searched anywhere in the path, so anchors, alternatives and classes work.
    #[test]
    fn the_filter_is_a_case_insensitive_regular_expression() {
        let names = ["src/login.ts", "README.md", "docs/Guide.md", "lib/a.rs"];
        assert_eq!(filter_names(&names, r"\.md$"), [1, 2], "an anchor at the end");
        assert_eq!(filter_names(&names, "^src/"), [0], "an anchor at the start");
        assert_eq!(
            filter_names(&names, "login|guide"),
            [0, 2],
            "alternatives, any case"
        );
        assert_eq!(
            filter_names(&names, "[a-c]\\.rs"),
            [3],
            "a class and an escaped dot"
        );
        assert_eq!(filter_names(&names, "GUIDE"), [2], "the case does not matter");
        assert_eq!(filter_names(&names, "^readme"), [1]);
        assert_eq!(filter_names(&names, "zzz"), Vec::<usize>::new());
    }

    // Spec `applyFilter`: "An invalid regex shows everything (and the box turns red) rather than an empty list."
    #[test]
    fn text_that_is_not_a_pattern_shows_everything_and_is_called_invalid() {
        let names = ["src/login.ts", "README.md"];
        for text in ["(", "a(b", "[", "*abc", "\\"] {
            assert!(filter_is_invalid(text), "{text:?} is not a pattern");
            assert_eq!(filter_names(&names, text), [0, 1], "{text:?} keeps every file");
        }
        for text in ["", "login", r"\.md$", "a|b", "src/.*"] {
            assert!(!filter_is_invalid(text), "{text:?} is a pattern");
        }
    }

    // Spec `applyFilter`: an empty filter keeps everything; otherwise names that match (case-insensitively) stay.
    #[test]
    fn the_filter_keeps_the_names_that_match() {
        let names = ["src/login.ts", "README.md", "docs/Guide.md"];
        assert_eq!(filter_names(&names, ""), [0, 1, 2]);
        assert_eq!(filter_names(&names, "guide"), [2]);
        assert_eq!(filter_names(&names, ".md"), [1, 2]);
        assert_eq!(filter_names(&names, "zzz"), Vec::<usize>::new());
    }

    // The viewer colours a patch line by its first character; the file header lines are not content.
    #[test]
    fn patch_lines_are_classified_by_their_first_character() {
        let patch = "diff --git a/x b/x\nindex 1..2 100644\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@ fn f()\n ctx\n-old\n+new\n\\ No newline at end of file\n";
        let kinds: Vec<LineKind> = patch_lines(patch).iter().map(|(k, _)| *k).collect();
        assert_eq!(
            kinds,
            [
                LineKind::Meta,
                LineKind::Meta,
                LineKind::Meta,
                LineKind::Meta,
                LineKind::Hunk,
                LineKind::Context,
                LineKind::Removed,
                LineKind::Added,
                LineKind::Meta
            ]
        );
        assert_eq!(patch_lines(patch)[6].1, "-old");
    }

    // Spec `file-viewer.tsx`: `-` is max(0, n - 1), `+` is `nextContext` (n + 1 below the entire-file value), the third button toggles
    // between the entire file (99999) and the default 3, and the count reads "all" for the entire file.
    #[test]
    fn the_context_buttons_follow_the_viewers_rules() {
        assert_eq!(ENTIRE_FILE_CONTEXT, 99_999);
        assert_eq!(less_context(3), 2);
        assert_eq!(less_context(0), 0);
        assert_eq!(more_context(3), 4);
        assert_eq!(more_context(ENTIRE_FILE_CONTEXT), ENTIRE_FILE_CONTEXT);
        assert_eq!(toggle_entire_file(3), ENTIRE_FILE_CONTEXT);
        assert_eq!(toggle_entire_file(ENTIRE_FILE_CONTEXT), DEFAULT_CONTEXT);
        assert_eq!(context_label(3), "3");
        assert_eq!(context_label(ENTIRE_FILE_CONTEXT), "all");
    }
}
