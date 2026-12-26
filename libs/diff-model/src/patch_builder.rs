//! Line/hunk-level patch building: builds a unified diff containing only the caller-selected added/removed lines from
//! a [`ParsedDiff`], suitable for `git apply --cached` (stage) or `git apply --cached --reverse` (unstage). Ported:
//! $SRC `features/patches/patch-builder.ts` (Original: `PatchManager`, `PatchProcessor`).
//!
//! The algorithm is the one `git add -p` / `git reset -p` use: a selected removed line stays removed; an unselected
//! removed line becomes context (its content is kept, we are not removing it in this patch); a selected added line
//! stays added; an unselected added line is dropped. Hunks left with no real change are dropped.

use crate::diff_line_model::{DiffHunk, DiffLine, DiffLineKind, ParsedDiff};

/// What the patch is for.
#[derive(Clone, Copy, Debug)]
pub struct BuildPartialPatchOptions<'a> {
    /// The file's path, used when the diff names neither side.
    pub path: &'a str,
}

/// The text of one diff line, with its marker.
fn format_diff_line(line: &DiffLine) -> String {
    match line.kind {
        DiffLineKind::Context => format!(" {}", line.content),
        DiffLineKind::Added => format!("+{}", line.content),
        DiffLineKind::Removed => format!("-{}", line.content),
        DiffLineKind::NoNewline => format!("\\ {}", line.content),
    }
}

struct RebuiltHunk {
    header: String,
    lines: Vec<DiffLine>,
    /// The hunk still contains a real add/remove after the selection filter.
    has_change: bool,
}

/// Rebuilds one hunk keeping only the selected add/remove lines, converting unselected removed lines to context and
/// dropping unselected added lines, and recomputing the `@@ ... @@` counts.
fn rebuild_hunk(
    hunk: &DiffHunk,
    hunk_index: usize,
    is_selected: &dyn Fn(usize, usize) -> bool,
    reverse: bool,
) -> RebuiltHunk {
    // An unselected line of the side the patch is matched against stays as context, one of the other side is dropped. A forward patch is
    // matched against the old side, a reversed one against the new side.
    let (dropped, kept) = match reverse {
        false => (DiffLineKind::Added, DiffLineKind::Removed),
        true => (DiffLineKind::Removed, DiffLineKind::Added),
    };
    let mut lines: Vec<DiffLine> = Vec::new();
    let mut old_line = hunk.old_start;
    let mut new_line = hunk.new_start;
    let mut old_count: u64 = 0;
    let mut new_count: u64 = 0;
    let mut has_change = false;

    for (line_index, line) in hunk.lines.iter().enumerate() {
        match line.kind {
            // 1. The "no newline" marker describes the line right before it. It rides along unchanged unless that line
            //    was an added line the selection drops: a marker left behind would then attach to the previous line
            //    and git would refuse the patch ("patch does not apply"). Deviation from $SRC, found by the real-git
            //    apply test (e.g. a file losing its final newline, staging only the removal).
            DiffLineKind::NoNewline => {
                let follows_dropped = line_index > 0
                    && hunk.lines[line_index - 1].kind == dropped
                    && !is_selected(hunk_index, line_index - 1);
                if !follows_dropped {
                    lines.push(line.clone());
                }
            }
            // 2. Context counts on both sides.
            DiffLineKind::Context => {
                lines.push(DiffLine {
                    old_line_number: Some(old_line),
                    new_line_number: Some(new_line),
                    ..line.clone()
                });
                old_line += 1;
                new_line += 1;
                old_count += 1;
                new_count += 1;
            }
            // 3. A selected change stays as it is.
            DiffLineKind::Removed if is_selected(hunk_index, line_index) => {
                lines.push(DiffLine {
                    old_line_number: Some(old_line),
                    new_line_number: None,
                    ..line.clone()
                });
                old_line += 1;
                old_count += 1;
                has_change = true;
            }
            DiffLineKind::Added if is_selected(hunk_index, line_index) => {
                lines.push(DiffLine {
                    old_line_number: None,
                    new_line_number: Some(new_line),
                    ..line.clone()
                });
                new_line += 1;
                new_count += 1;
                has_change = true;
            }
            // 4. Not selected, and part of what the patch is matched against: keep the content as unchanged context.
            kind if kind == kept => {
                lines.push(DiffLine {
                    kind: DiffLineKind::Context,
                    content: line.content.clone(),
                    old_line_number: Some(old_line),
                    new_line_number: Some(new_line),
                });
                old_line += 1;
                new_line += 1;
                old_count += 1;
                new_count += 1;
            }
            // 5. Not selected, and not there on the matched side: dropped entirely (no counter moves).
            DiffLineKind::Removed | DiffLineKind::Added => {}
        }
    }

    // A new file's hunk starts at line 0; once unselected lines stay as context the old side has a first line.
    let old_start = match hunk.old_start == 0 && old_count > 0 {
        true => 1,
        false => hunk.old_start,
    };
    let header = format!(
        "@@ -{},{} +{},{} @@",
        old_start, old_count, hunk.new_start, new_count
    );
    RebuiltHunk {
        header,
        lines,
        has_change,
    }
}

/// Builds a unified diff patch containing only the selected lines, or `None` when nothing was selected (nothing to
/// stage/unstage). `is_selected(hunk_index, line_index)` identifies a line by its hunk and position within it. The
/// caller applies the patch with `git apply --check` first, then `git apply --cached` (or `--cached --reverse` to
/// unstage): convention §11.4's line-staging safety rule.
pub fn build_partial_patch(
    diff: &ParsedDiff,
    options: &BuildPartialPatchOptions<'_>,
    is_selected: &dyn Fn(usize, usize) -> bool,
) -> Option<String> {
    build(diff, options, is_selected, false)
}

/// [`build_partial_patch`] for a patch that is applied with `--reverse` (unstage, discard): unselected added lines stay as context and
/// unselected removed lines are dropped.
pub fn build_reverse_patch(
    diff: &ParsedDiff,
    options: &BuildPartialPatchOptions<'_>,
    is_selected: &dyn Fn(usize, usize) -> bool,
) -> Option<String> {
    build(diff, options, is_selected, true)
}

fn build(
    diff: &ParsedDiff,
    options: &BuildPartialPatchOptions<'_>,
    is_selected: &dyn Fn(usize, usize) -> bool,
    reverse: bool,
) -> Option<String> {
    // 1. Rebuild every hunk and keep those that still change something.
    let rebuilt: Vec<RebuiltHunk> = diff
        .hunks
        .iter()
        .enumerate()
        .map(|(index, hunk)| rebuild_hunk(hunk, index, is_selected, reverse))
        .filter(|h| h.has_change)
        .collect();
    if rebuilt.is_empty() {
        return None;
    }

    // 2. File header: both sides fall back to the other side, then to the caller's path.
    let old_path = diff
        .old_path
        .as_deref()
        .or(diff.new_path.as_deref())
        .unwrap_or(options.path);
    let new_path = diff
        .new_path
        .as_deref()
        .or(diff.old_path.as_deref())
        .unwrap_or(options.path);
    let mut header_lines = vec![format!("diff --git a/{old_path} b/{new_path}")];
    // A new file stays "new" only while nothing of it remains: with context left, a reversed patch edits the file.
    let stays = reverse
        && rebuilt
            .iter()
            .any(|h| h.lines.iter().any(|l| l.kind == DiffLineKind::Context));
    if diff.old_path.is_none() && !stays {
        header_lines.push("new file mode 100644".to_string());
        header_lines.push("--- /dev/null".to_string());
    } else {
        header_lines.push(format!("--- a/{old_path}"));
    }
    header_lines.push(format!("+++ b/{new_path}"));

    // 3. Hunks: header line, then each body line.
    let hunk_text = rebuilt.iter().map(|hunk| {
        let mut parts = vec![hunk.header.clone()];
        parts.extend(hunk.lines.iter().map(format_diff_line));
        parts.join("\n")
    });
    let mut all = header_lines;
    all.extend(hunk_text);
    Some(all.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff_line_model::parse_unified_diff;

    const DIFF_TEXT: &str =
        "--- a/file.txt\n+++ b/file.txt\n@@ -1,3 +1,4 @@\n line one\n-line two\n+line two changed\n+line new\n line three\n";

    fn opts(path: &str) -> BuildPartialPatchOptions<'_> {
        BuildPartialPatchOptions { path }
    }

    // Ported: $SRC test/features/patches/patch-builder.test.ts
    #[test]
    fn diff_model_patch_returns_none_when_nothing_is_selected() {
        let diff = parse_unified_diff(DIFF_TEXT);
        assert_eq!(build_partial_patch(&diff, &opts("file.txt"), &|_, _| false), None);
    }

    #[test]
    fn diff_model_patch_keeps_a_selected_added_line_and_drops_the_unselected_one() {
        let diff = parse_unified_diff(DIFF_TEXT);
        let patch = build_partial_patch(&diff, &opts("file.txt"), &|_, line| line == 2).unwrap_or_default();
        assert!(patch.contains("+line two changed"));
        assert!(!patch.contains("+line new"));
    }

    #[test]
    fn diff_model_patch_converts_an_unselected_removed_line_to_context() {
        let diff = parse_unified_diff(DIFF_TEXT);
        let patch = build_partial_patch(&diff, &opts("file.txt"), &|_, line| line == 3).unwrap_or_default();
        assert!(patch.contains(" line two"));
        assert!(!patch.contains("-line two"));
        assert!(patch.contains("+line new"));
    }

    #[test]
    fn diff_model_patch_recomputes_the_hunk_header_counts_for_the_selected_subset() {
        let diff = parse_unified_diff(DIFF_TEXT);
        let patch = build_partial_patch(&diff, &opts("file.txt"), &|_, line| line == 1 || line == 2)
            .unwrap_or_default();
        assert!(patch.contains("@@ -1,3 +1,3 @@"));
    }

    #[test]
    fn diff_model_patch_includes_the_file_header_lines_needed_by_git_apply() {
        let diff = parse_unified_diff(DIFF_TEXT);
        let patch = build_partial_patch(&diff, &opts("file.txt"), &|_, line| line == 2).unwrap_or_default();
        assert!(patch.contains("--- a/file.txt"));
        assert!(patch.contains("+++ b/file.txt"));
        assert!(patch.contains("diff --git a/file.txt b/file.txt"));
    }

    #[test]
    fn diff_model_patch_marks_a_new_files_patch_with_dev_null_and_new_file_mode() {
        let diff = parse_unified_diff("--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1,2 @@\n+hello\n+world");
        let patch = build_partial_patch(&diff, &opts("new.txt"), &|_, _| true).unwrap_or_default();
        assert!(patch.contains("--- /dev/null"));
        assert!(patch.contains("new file mode 100644"));
    }

    #[test]
    fn diff_model_patch_drops_a_hunk_entirely_when_none_of_its_lines_are_selected() {
        let diff = parse_unified_diff("--- a/f\n+++ b/f\n@@ -1,1 +1,1 @@\n-a\n+b\n@@ -10,1 +10,1 @@\n-c\n+d");
        let patch =
            build_partial_patch(&diff, &opts("f"), &|hunk, line| hunk == 1 && line == 1).unwrap_or_default();
        assert!(!patch.contains("-a"));
        assert!(!patch.contains("@@ -1,1"));
        assert!(patch.contains("+d"));
    }

    // Edge: the final newline removed, staging only the removal: the marker of the dropped added line must go too.
    #[test]
    fn diff_model_patch_edge_drops_the_no_newline_marker_of_a_dropped_added_line() {
        let diff = parse_unified_diff(
            "--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n a\n-c\n+c\n\\ No newline at end of file\n",
        );
        let patch = build_partial_patch(&diff, &opts("f"), &|_, line| line == 1).unwrap_or_default();
        assert_eq!(
            patch,
            "diff --git a/f b/f\n--- a/f\n+++ b/f\n@@ -1,2 +1,1 @@\n a\n-c\n"
        );
        // Selecting the added line keeps its marker.
        let patch = build_partial_patch(&diff, &opts("f"), &|_, line| line == 2).unwrap_or_default();
        assert!(patch.ends_with("+c\n\\ No newline at end of file\n"), "{patch}");
    }

    // Edge: with no paths in the diff the caller's path names both sides; as in `$SRC`, a missing old path means a
    // new file (`/dev/null`).
    #[test]
    fn diff_model_patch_edge_uses_the_callers_path_when_the_diff_names_none() {
        let diff = parse_unified_diff("@@ -1 +1 @@\n-a\n+b\n");
        let patch = build_partial_patch(&diff, &opts("dir/f.txt"), &|_, _| true).unwrap_or_default();
        assert!(patch.starts_with(
            "diff --git a/dir/f.txt b/dir/f.txt\nnew file mode 100644\n--- /dev/null\n+++ b/dir/f.txt\n"
        ));
    }
}
