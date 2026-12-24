//! How the lines of a hunk are laid out (`file-viewer.tsx`: `computeIntraLineHighlights`, `buildSplitRows`, `computeCappedHunks`,
//! `renderUnchangedGap`): the changed part of a line, the pairs of the side-by-side layout, and how much of a huge diff is drawn.

use std::collections::HashMap;
use std::ops::Range;

use crate::{DiffHunk, DiffLine, DiffLineKind};

/// Beyond this many lines the diff is cut (`MAX_RENDERED_DIFF_LINES`).
pub const MAX_RENDERED_DIFF_LINES: usize = 5000;

/// One row of the side-by-side layout: the index of the line on each side, `None` where a side is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SplitRow {
    pub left: Option<usize>,
    pub right: Option<usize>,
}

/// The runs of removed lines and of the added lines right after them, as `(removed, added)`; either may be empty.
fn change_runs(lines: &[DiffLine]) -> Vec<(Range<usize>, Range<usize>)> {
    let run = |from: usize, kind: DiffLineKind| {
        let length = lines[from..].iter().take_while(|l| l.kind == kind).count();
        from..from + length
    };
    let mut runs = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let removed = run(index, DiffLineKind::Removed);
        let added = run(removed.end, DiffLineKind::Added);
        // A line that is neither belongs to no run.
        index = added.end.max(index + 1);
        if !removed.is_empty() || !added.is_empty() {
            runs.push((removed, added));
        }
    }
    runs
}

/// The changed middle of each removed line and of the added line it is paired with, as byte ranges of their contents. A pair that shares
/// neither its start nor its end has none: marking a whole line adds nothing to its colour.
pub fn intra_line_highlights(lines: &[DiffLine]) -> HashMap<usize, Range<usize>> {
    let mut marks = HashMap::new();
    for (removed, added) in change_runs(lines) {
        for (old, new) in removed.zip(added) {
            let (before, after) = (&lines[old].content, &lines[new].content);
            // 1. The shared start, in whole characters.
            let prefix: usize = before
                .chars()
                .zip(after.chars())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a.len_utf8())
                .sum();
            // 2. The shared end of what is left of both.
            let suffix: usize = before[prefix..]
                .chars()
                .rev()
                .zip(after[prefix..].chars().rev())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a.len_utf8())
                .sum();
            if prefix == 0 && suffix == 0 {
                continue;
            }
            marks.insert(old, prefix..before.len() - suffix);
            marks.insert(new, prefix..after.len() - suffix);
        }
    }
    marks
}

/// The rows of the side-by-side layout: an unchanged line on both sides, a removed run beside the added run after it, line by line, the
/// longer run's rest facing an empty side.
pub fn split_rows(lines: &[DiffLine]) -> Vec<SplitRow> {
    let mut rows = Vec::new();
    let mut next = 0;
    let both = |rows: &mut Vec<SplitRow>, range: Range<usize>| {
        rows.extend(range.map(|i| SplitRow {
            left: Some(i),
            right: Some(i),
        }));
    };
    for (removed, added) in change_runs(lines) {
        both(&mut rows, next..removed.start);
        next = added.end;
        for offset in 0..removed.len().max(added.len()) {
            rows.push(SplitRow {
                left: removed.clone().nth(offset),
                right: added.clone().nth(offset),
            });
        }
    }
    both(&mut rows, next..lines.len());
    rows
}

/// How many lines of each hunk are drawn, and how many are left out in all. The cut keeps the start of a hunk, so the indexes still address
/// the whole diff when lines are staged.
pub fn cap_hunks(hunks: &[DiffHunk], limit: usize) -> (Vec<usize>, usize) {
    let mut budget = limit;
    let mut hidden = 0;
    let mut shown = Vec::new();
    for hunk in hunks {
        let kept = hunk.lines.len().min(budget);
        hidden += hunk.lines.len() - kept;
        budget -= kept;
        // A hunk with nothing left to show is not drawn at all.
        if kept > 0 {
            shown.push(kept);
        }
    }
    (shown, hidden)
}

/// The unchanged lines git left out between two hunks.
pub fn unchanged_gap(previous: &DiffHunk, next: &DiffHunk) -> u64 {
    next.old_start
        .saturating_sub(previous.old_start + previous.old_count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_unified_diff;

    fn hunks(body: &str) -> Vec<DiffHunk> {
        let text = format!("diff --git a/f b/f\n--- a/f\n+++ b/f\n{body}");
        parse_unified_diff(&text).hunks
    }

    fn marked(line: &DiffLine, marks: &HashMap<usize, Range<usize>>, index: usize) -> Option<String> {
        marks.get(&index).map(|r| line.content[r.clone()].to_owned())
    }

    /// Spec: lines are paired in order; the middle that differs is marked; a pair with nothing in common is not.
    #[test]
    fn the_differing_middle_of_paired_lines_is_marked() {
        let hunk = &hunks("@@ -1,3 +1,3 @@\n-let a = 1;\n-xyz\n-gone\n+let a = 22;\n+qrs\n ctx\n")[0];
        let marks = intra_line_highlights(&hunk.lines);
        assert_eq!(marked(&hunk.lines[0], &marks, 0).as_deref(), Some("1"));
        assert_eq!(marked(&hunk.lines[3], &marks, 3).as_deref(), Some("22"));
        assert_eq!(marks.len(), 2, "xyz/qrs share nothing, gone has no partner");
    }

    /// Letters of several bytes that begin alike must not be cut in the middle.
    #[test]
    fn marks_fall_on_whole_characters() {
        let hunk = &hunks("@@ -1 +1 @@\n-cà\n+cá\n")[0];
        let marks = intra_line_highlights(&hunk.lines);
        assert_eq!(marked(&hunk.lines[0], &marks, 0).as_deref(), Some("à"));
        assert_eq!(marked(&hunk.lines[1], &marks, 1).as_deref(), Some("á"));
    }

    /// Spec (`buildSplitRows`).
    #[test]
    fn split_rows_pair_the_runs_and_leave_the_longer_ones_rest_alone() {
        let hunk = &hunks("@@ -1,4 +1,4 @@\n a\n-b\n-c\n+B\n d\n+e\n")[0];
        let rows: Vec<_> = split_rows(&hunk.lines)
            .iter()
            .map(|r| (r.left, r.right))
            .collect();
        assert_eq!(
            rows,
            [
                (Some(0), Some(0)),
                (Some(1), Some(3)),
                (Some(2), None),
                (Some(4), Some(4)),
                (None, Some(5)),
            ]
        );
    }

    /// Spec (`computeCappedHunks`): the hunk that passes the limit keeps its start, the ones after it are left out and counted.
    #[test]
    fn a_huge_diff_is_cut_and_what_is_left_out_is_counted() {
        let hunks = hunks("@@ -1,2 +1,2 @@\n a\n b\n@@ -9,3 +9,3 @@\n c\n d\n e\n@@ -20 +20 @@\n f\n");
        assert_eq!(cap_hunks(&hunks, 5000), (vec![2, 3, 1], 0));
        assert_eq!(cap_hunks(&hunks, 4), (vec![2, 2], 2));
        assert_eq!(cap_hunks(&hunks, 2), (vec![2], 4));
    }

    /// Spec (`renderUnchangedGap`): the lines between the end of one hunk and the start of the next, on the old side.
    #[test]
    fn the_gap_counts_the_lines_between_two_hunks() {
        let hunks = hunks("@@ -1,2 +1,2 @@\n a\n b\n@@ -9,3 +9,3 @@\n c\n d\n e\n@@ -12 +12 @@\n f\n");
        assert_eq!(unchanged_gap(&hunks[0], &hunks[1]), 6);
        assert_eq!(unchanged_gap(&hunks[1], &hunks[2]), 0);
    }
}
