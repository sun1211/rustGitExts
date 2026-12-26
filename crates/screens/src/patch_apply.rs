//! Applying single lines or whole hunks from the Commit dialog's viewer (spec `file-viewer.tsx`: the line checkboxes, the hunk's
//! "Stage hunk" / "Unstage hunk" button and the "N selected lines" bar; `commit-dialog.tsx` `applyLines`).

use std::collections::BTreeSet;

use gx_diff_model::{
    build_partial_patch, build_reverse_patch, BuildPartialPatchOptions, DiffLineKind, ParsedDiff,
};
use serde_json::{json, Value};

/// The lines the checkboxes have ticked, each by its hunk's and its own position in the parsed diff (`lineKey`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picked(BTreeSet<(usize, usize)>);

impl Picked {
    /// Ticks the line, or unticks it when it was ticked.
    pub fn toggle(&mut self, hunk: usize, line: usize) {
        // `insert` says whether the line was new: when it was already there the click takes it out.
        if !self.0.insert((hunk, line)) {
            self.0.remove(&(hunk, line));
        }
    }

    pub fn contains(&self, hunk: usize, line: usize) -> bool {
        self.0.contains(&(hunk, line))
    }

    pub fn count(&self) -> usize {
        self.0.len()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

/// Only added and removed lines have a checkbox (`renderCheckbox`).
pub fn is_change(kind: DiffLineKind) -> bool {
    matches!(kind, DiffLineKind::Added | DiffLineKind::Removed)
}

/// The patch for the ticked lines (`buildPartialPatch(parsed, { path }, selected)`), `None` when nothing is ticked.
pub fn picked_patch(diff: &ParsedDiff, path: &str, picked: &Picked) -> Option<String> {
    build_partial_patch(diff, &BuildPartialPatchOptions { path }, &|hunk, line| {
        picked.contains(hunk, line)
    })
}

/// [`picked_patch`] for the staged list: the lines are taken back with `git apply --reverse`, which needs the patch built the other way.
pub fn picked_unstage_patch(diff: &ParsedDiff, path: &str, picked: &Picked) -> Option<String> {
    build_reverse_patch(diff, &BuildPartialPatchOptions { path }, &|hunk, line| {
        picked.contains(hunk, line)
    })
}

/// The patch for every line of one hunk (`apply((hunkIndex) => hunkIndex === index)`).
pub fn hunk_patch(diff: &ParsedDiff, path: &str, hunk: usize) -> Option<String> {
    build_partial_patch(diff, &BuildPartialPatchOptions { path }, &|index, _| {
        index == hunk
    })
}

/// The parameters of `commit.lines`: a file of the staged list gives its lines back (`unstageSelectedLines`), one of the unstaged
/// list stages them (`stageSelectedLines`).
pub fn apply_params(staged: bool, patch: &str) -> Value {
    json!({ "action": if staged { "unstage" } else { "stage" }, "patch": patch })
}

/// The hunk button's label.
pub fn hunk_label(staged: bool) -> &'static str {
    if staged {
        "Unstage hunk"
    } else {
        "Stage hunk"
    }
}

/// The bar's button.
pub fn apply_label(staged: bool) -> &'static str {
    if staged {
        "Unstage"
    } else {
        "Stage"
    }
}

/// The bar's text: "1 selected line", "3 selected lines".
pub fn bar_text(count: usize) -> String {
    format!("{count} selected {}", if count == 1 { "line" } else { "lines" })
}

/// What the core calls the operation of an apply (its label in the operations list).
pub fn operation_labels() -> [&'static str; 2] {
    ["Stage lines", "Unstage lines"]
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_diff_model::parse_unified_diff;

    /// Two hunks in one file: the first changes lines 2 and 3, the second line 20.
    const TWO_HUNKS: &str = "diff --git a/f.txt b/f.txt\n--- a/f.txt\n+++ b/f.txt\n@@ -1,4 +1,5 @@\n one\n-two\n+TWO\n+TWO MORE\n three\n four\n@@ -19,3 +20,3 @@\n nineteen\n-twenty\n+TWENTY\n twenty-one\n";

    fn changed(patch: &str) -> (usize, usize) {
        let parsed = parse_unified_diff(patch);
        let count = |kind| {
            parsed
                .hunks
                .iter()
                .flat_map(|h| h.lines.iter())
                .filter(|l| l.kind == kind)
                .count()
        };
        (count(DiffLineKind::Added), count(DiffLineKind::Removed))
    }

    /// Spec (`toggle`): a click ticks, the next one unticks.
    #[test]
    fn a_line_is_ticked_and_unticked_by_the_same_checkbox() {
        let mut picked = Picked::default();
        picked.toggle(0, 2);
        picked.toggle(1, 1);
        assert!(picked.contains(0, 2) && picked.contains(1, 1) && !picked.contains(0, 1));
        assert_eq!(picked.count(), 2);
        picked.toggle(0, 2);
        assert_eq!(picked.count(), 1);
        picked.clear();
        assert_eq!(picked, Picked::default());
    }

    /// Spec (`renderCheckbox`): added and removed lines only.
    #[test]
    fn only_changed_lines_have_a_checkbox() {
        assert!(is_change(DiffLineKind::Added));
        assert!(is_change(DiffLineKind::Removed));
        assert!(!is_change(DiffLineKind::Context));
        assert!(!is_change(DiffLineKind::NoNewline));
    }

    /// Spec (`buildPartialPatch`): ticking one of the two added lines of the first hunk gives a patch with that one line.
    #[test]
    fn the_patch_holds_only_the_ticked_lines() {
        let diff = parse_unified_diff(TWO_HUNKS);
        // Hunk 0's lines: one, -two, +TWO, +TWO MORE, three, four: the added "TWO MORE" is line 3.
        assert_eq!(diff.hunks[0].lines[3].content, "TWO MORE");
        let mut picked = Picked::default();
        picked.toggle(0, 3);
        let patch = picked_patch(&diff, "f.txt", &picked).expect("a line is ticked");
        assert_eq!(changed(&patch), (1, 0), "one added line, the removal stays out");
        assert!(patch.contains("+TWO MORE") && !patch.contains("+TWENTY"));
        // The other hunk is not in it.
        assert_eq!(parse_unified_diff(&patch).hunks.len(), 1);
    }

    /// Spec (`apply`): nothing ticked is no patch.
    #[test]
    fn nothing_ticked_is_no_patch() {
        let diff = parse_unified_diff(TWO_HUNKS);
        assert_eq!(picked_patch(&diff, "f.txt", &Picked::default()), None);
    }

    /// Spec (`getHunkApplier`): the hunk's button applies every change of that hunk and of no other.
    #[test]
    fn a_hunk_button_takes_all_of_its_hunk_and_nothing_else() {
        let diff = parse_unified_diff(TWO_HUNKS);
        let first = hunk_patch(&diff, "f.txt", 0).expect("hunk 0 changes something");
        assert_eq!(changed(&first), (2, 1));
        let second = hunk_patch(&diff, "f.txt", 1).expect("hunk 1 changes something");
        assert_eq!(changed(&second), (1, 1));
        assert!(second.contains("+TWENTY") && !second.contains("+TWO"));
        assert_eq!(hunk_patch(&diff, "f.txt", 2), None, "there is no third hunk");
    }

    /// Spec (`applyLines`): a staged file's lines are unstaged, an unstaged file's are staged.
    #[test]
    fn the_side_of_the_file_decides_stage_or_unstage() {
        assert_eq!(
            apply_params(false, "P"),
            json!({ "action": "stage", "patch": "P" })
        );
        assert_eq!(
            apply_params(true, "P"),
            json!({ "action": "unstage", "patch": "P" })
        );
    }

    /// Spec (`renderHunkButton`, `renderApplyBar`, `pick`).
    #[test]
    fn the_labels_follow_the_side_and_the_count() {
        assert_eq!(hunk_label(false), "Stage hunk");
        assert_eq!(hunk_label(true), "Unstage hunk");
        assert_eq!(apply_label(false), "Stage");
        assert_eq!(apply_label(true), "Unstage");
        assert_eq!(bar_text(1), "1 selected line");
        assert_eq!(bar_text(2), "2 selected lines");
        assert_eq!(bar_text(12), "12 selected lines");
    }
}
