//! Diff line model: parses unified diff text (`git diff` output) into hunks of typed lines with old/new line numbers,
//! so any renderer can draw it without re-parsing. Ported: $SRC `features/diff/diff-line-model.ts` (Original:
//! `Editor/Diff/*`). The UI renders this model directly (no embedded editor widget).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffLineKind {
    Context,
    Added,
    Removed,
    /// The `\ No newline at end of file` marker line.
    NoNewline,
}

impl DiffLineKind {
    /// The name `$SRC` uses for the kind (`"context"`, `"added"`, `"removed"`, `"no-newline"`).
    pub fn as_str(self) -> &'static str {
        match self {
            DiffLineKind::Context => "context",
            DiffLineKind::Added => "added",
            DiffLineKind::Removed => "removed",
            DiffLineKind::NoNewline => "no-newline",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    /// The line's text, with the leading `+`/`-`/` ` marker already stripped.
    pub content: String,
    pub old_line_number: Option<u64>,
    pub new_line_number: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffHunk {
    pub header: String,
    pub old_start: u64,
    pub old_count: u64,
    pub new_start: u64,
    pub new_count: u64,
    pub lines: Vec<DiffLine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedDiff {
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub is_binary: bool,
    pub hunks: Vec<DiffHunk>,
}

/// Added/removed line totals of a diff.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiffChangeCounts {
    pub added: u64,
    pub removed: u64,
}

/// A hunk while it is being read: the finished fields plus the running line numbers and how many old/new lines the
/// header promised and the body has delivered so far.
struct OpenHunk {
    hunk: DiffHunk,
    old_line: u64,
    new_line: u64,
    old_seen: u64,
    new_seen: u64,
}

impl OpenHunk {
    /// The body still owes lines the header counted: a line starting `--- ` / `+++ ` is then content (a removed line
    /// whose text starts `-- `, an added one starting `++ `), not a file header.
    fn expects_more(&self) -> bool {
        self.old_seen < self.hunk.old_count || self.new_seen < self.hunk.new_count
    }
}

/// The digits at the start of `text` and the rest, or `None` when `text` does not start with an ASCII digit (the
/// regex's `\d`). A number too large for u64 saturates.
fn take_number(text: &str) -> Option<(u64, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    let (digits, rest) = text.split_at(end);
    Some((digits.parse::<u64>().unwrap_or(u64::MAX), rest))
}

/// `,N` right after a start number: the count, or `None` when the header omits it (git omits `,1`).
fn take_count(text: &str) -> (Option<u64>, &str) {
    if let Some(after_comma) = text.strip_prefix(',') {
        if let Some((count, rest)) = take_number(after_comma) {
            return (Some(count), rest);
        }
    }
    (None, text)
}

/// `^@@ -oldStart[,oldCount] +newStart[,newCount] @@` → `(oldStart, oldCount, newStart, newCount)`; a missing count
/// means 1.
fn parse_hunk_header(line: &str) -> Option<(u64, u64, u64, u64)> {
    let rest = line.strip_prefix("@@ -")?;
    let (old_start, rest) = take_number(rest)?;
    let (old_count, rest) = take_count(rest);
    let rest = rest.strip_prefix(" +")?;
    let (new_start, rest) = take_number(rest)?;
    let (new_count, rest) = take_count(rest);
    rest.strip_prefix(" @@")?;
    Some((
        old_start,
        old_count.unwrap_or(1),
        new_start,
        new_count.unwrap_or(1),
    ))
}

/// `^--- (?:a\/)?(.+)$` / `^\+\+\+ (?:b\/)?(.+)$`: the path after the prefix, `None` for `/dev/null` (git's name for the
/// missing side of an add/delete) or a line that does not match.
fn path_from_header(rest: &str, side_prefix: &str) -> Option<String> {
    // 1. `.` does not match a line terminator, so a terminator anywhere fails the whole match.
    if rest.is_empty() || rest.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        return None;
    }
    // 2. The optional `a/` / `b/` is dropped, unless nothing would be left (the regex then backtracks and keeps it).
    let path = match rest.strip_prefix(side_prefix) {
        Some(stripped) if !stripped.is_empty() => stripped,
        _ => rest,
    };
    if path == "/dev/null" {
        None
    } else {
        Some(path.to_string())
    }
}

/// Parses `git diff`/`git diff --cached` unified output for a single file into hunks of typed lines.
pub fn parse_unified_diff(text: &str) -> ParsedDiff {
    // 1. A trailing newline in the source produces one empty final element from split; drop it so it is not mistaken
    //    for a blank context line.
    let body = text.strip_suffix('\n').unwrap_or(text);
    let mut old_path: Option<String> = None;
    let mut new_path: Option<String> = None;
    let mut is_binary = false;
    let mut hunks: Vec<DiffHunk> = Vec::new();
    let mut current: Option<OpenHunk> = None;

    for line in body.split('\n') {
        // 2. Binary markers.
        if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            is_binary = true;
            continue;
        }
        // 3. File headers (`--- `, `+++ `), unless the open hunk still owes body lines: then they are content.
        let in_hunk_body = current.as_ref().is_some_and(OpenHunk::expects_more);
        if !in_hunk_body {
            if let Some(rest) = line.strip_prefix("--- ") {
                old_path = path_from_header(rest, "a/");
                continue;
            }
            if let Some(rest) = line.strip_prefix("+++ ") {
                new_path = path_from_header(rest, "b/");
                continue;
            }
        }
        // 4. A hunk header closes the previous hunk and opens the next.
        if let Some((old_start, old_count, new_start, new_count)) = parse_hunk_header(line) {
            if let Some(open) = current.take() {
                hunks.push(open.hunk);
            }
            current = Some(OpenHunk {
                hunk: DiffHunk {
                    header: line.to_string(),
                    old_start,
                    old_count,
                    new_start,
                    new_count,
                    lines: Vec::new(),
                },
                old_line: old_start,
                new_line: new_start,
                old_seen: 0,
                new_seen: 0,
            });
            continue;
        }
        // 5. Lines before the first hunk (diff --git, index, mode changes) carry no line-number data: skip them.
        let Some(open) = current.as_mut() else {
            continue;
        };
        if let Some(marker) = line.strip_prefix('\\') {
            // 6. "\ No newline at end of file": a marker line, not content (JS `trim()` of the text after the `\`).
            open.hunk.lines.push(DiffLine {
                kind: DiffLineKind::NoNewline,
                content: js_trim(marker).to_string(),
                old_line_number: None,
                new_line_number: None,
            });
        } else if let Some(content) = line.strip_prefix('+') {
            open.hunk.lines.push(DiffLine {
                kind: DiffLineKind::Added,
                content: content.to_string(),
                old_line_number: None,
                new_line_number: Some(open.new_line),
            });
            open.new_line += 1;
            open.new_seen += 1;
        } else if let Some(content) = line.strip_prefix('-') {
            open.hunk.lines.push(DiffLine {
                kind: DiffLineKind::Removed,
                content: content.to_string(),
                old_line_number: Some(open.old_line),
                new_line_number: None,
            });
            open.old_line += 1;
            open.old_seen += 1;
        } else {
            // 7. A context line normally starts with one space; a bare empty line (some git versions trim the
            //    trailing space on blank context lines) counts the same.
            open.hunk.lines.push(DiffLine {
                kind: DiffLineKind::Context,
                content: line.strip_prefix(' ').unwrap_or(line).to_string(),
                old_line_number: Some(open.old_line),
                new_line_number: Some(open.new_line),
            });
            open.old_line += 1;
            open.new_line += 1;
            open.old_seen += 1;
            open.new_seen += 1;
        }
    }
    if let Some(open) = current {
        hunks.push(open.hunk);
    }
    ParsedDiff {
        old_path,
        new_path,
        is_binary,
        hunks,
    }
}

/// JS `String.prototype.trim`: Unicode space separators, tab/VT/FF, line terminators and U+FEFF — but not U+0085, which
/// Rust's `is_whitespace` includes.
fn js_trim(text: &str) -> &str {
    text.trim_matches(|c: char| (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}')
}

/// Counts added/removed lines across every hunk, for a compact "+N -M" summary badge.
pub fn count_diff_changes(diff: &ParsedDiff) -> DiffChangeCounts {
    let mut counts = DiffChangeCounts { added: 0, removed: 0 };
    for line in diff.hunks.iter().flat_map(|h| h.lines.iter()) {
        match line.kind {
            DiffLineKind::Added => counts.added += 1,
            DiffLineKind::Removed => counts.removed += 1,
            DiffLineKind::Context | DiffLineKind::NoNewline => {}
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_DIFF: &str = "diff --git a/file.txt b/file.txt\nindex abc1234..def5678 100644\n--- a/file.txt\n+++ b/file.txt\n@@ -1,3 +1,4 @@\n line one\n-line two\n+line two changed\n+line new\n line three\n";

    fn line(kind: DiffLineKind, content: &str, old: Option<u64>, new: Option<u64>) -> DiffLine {
        DiffLine {
            kind,
            content: content.to_string(),
            old_line_number: old,
            new_line_number: new,
        }
    }

    // Ported: $SRC test/features/diff/diff-line-model.test.ts
    #[test]
    fn diff_model_parses_old_and_new_paths_from_the_headers() {
        let diff = parse_unified_diff(SAMPLE_DIFF);
        assert_eq!(diff.old_path.as_deref(), Some("file.txt"));
        assert_eq!(diff.new_path.as_deref(), Some("file.txt"));
        assert!(!diff.is_binary);
    }

    #[test]
    fn diff_model_parses_one_hunk_with_start_and_count_from_the_header() {
        let diff = parse_unified_diff(SAMPLE_DIFF);
        assert_eq!(diff.hunks.len(), 1);
        let h = &diff.hunks[0];
        assert_eq!((h.old_start, h.old_count, h.new_start, h.new_count), (1, 3, 1, 4));
        assert_eq!(h.header, "@@ -1,3 +1,4 @@");
    }

    #[test]
    fn diff_model_assigns_kinds_and_line_numbers_to_each_line() {
        let diff = parse_unified_diff(SAMPLE_DIFF);
        assert_eq!(
            diff.hunks[0].lines,
            vec![
                line(DiffLineKind::Context, "line one", Some(1), Some(1)),
                line(DiffLineKind::Removed, "line two", Some(2), None),
                line(DiffLineKind::Added, "line two changed", None, Some(2)),
                line(DiffLineKind::Added, "line new", None, Some(3)),
                line(DiffLineKind::Context, "line three", Some(3), Some(4)),
            ]
        );
    }

    #[test]
    fn diff_model_treats_dev_null_as_no_path() {
        let text = "diff --git a/new.txt b/new.txt\nnew file mode 100644\n--- /dev/null\n+++ b/new.txt\n@@ -0,0 +1 @@\n+hello";
        let diff = parse_unified_diff(text);
        assert_eq!(diff.old_path, None);
        assert_eq!(diff.new_path.as_deref(), Some("new.txt"));
    }

    #[test]
    fn diff_model_marks_a_binary_diff() {
        let diff =
            parse_unified_diff("diff --git a/x.png b/x.png\nBinary files a/x.png and b/x.png differ\n");
        assert!(diff.is_binary);
        assert!(diff.hunks.is_empty());
    }

    #[test]
    fn diff_model_captures_a_no_newline_marker() {
        let diff = parse_unified_diff(
            "--- a/f\n+++ b/f\n@@ -1 +1 @@\n-old\n\\ No newline at end of file\n+new\n\\ No newline at end of file\n",
        );
        let markers: Vec<&DiffLine> = diff.hunks[0]
            .lines
            .iter()
            .filter(|l| l.kind == DiffLineKind::NoNewline)
            .collect();
        assert_eq!(markers.len(), 2);
        assert_eq!(markers[0].content, "No newline at end of file");
    }

    #[test]
    fn diff_model_defaults_an_omitted_hunk_count_to_one() {
        let diff = parse_unified_diff("--- a/f\n+++ b/f\n@@ -5 +5 @@\n-x\n+y\n");
        assert_eq!((diff.hunks[0].old_count, diff.hunks[0].new_count), (1, 1));
    }

    #[test]
    fn diff_model_handles_multiple_hunks_in_one_file() {
        let diff = parse_unified_diff("--- a/f\n+++ b/f\n@@ -1,1 +1,1 @@\n-a\n+b\n@@ -10,1 +10,1 @@\n-c\n+d");
        assert_eq!(diff.hunks.len(), 2);
        assert_eq!(diff.hunks[1].old_start, 10);
    }

    #[test]
    fn diff_model_counts_added_and_removed_lines_across_all_hunks() {
        let counts = count_diff_changes(&parse_unified_diff(SAMPLE_DIFF));
        assert_eq!((counts.added, counts.removed), (2, 1));
    }

    // Edge: nothing, junk, CRLF content, a line whose text looks like a file header, a path that is only `a/`.
    #[test]
    fn diff_model_edge_empty_junk_crlf_and_header_lookalike_content() {
        let empty = parse_unified_diff("");
        assert_eq!(
            (empty.old_path, empty.new_path, empty.is_binary, empty.hunks.len()),
            (None, None, false, 0)
        );
        assert!(parse_unified_diff("not a diff at all\nreally").hunks.is_empty());
        // CRLF files keep the `\r` in the content (the renderer decides how to show it).
        let crlf = parse_unified_diff("--- a/f\n+++ b/f\n@@ -1 +1 @@\n-a\r\n+b\r\n");
        assert_eq!(crlf.hunks[0].lines[0].content, "a\r");
        assert_eq!(crlf.hunks[0].lines[1].content, "b\r");
        // Content `-- x` removed from the file is the diff line `--- x`: it is a removed line, not a new old-path.
        let tricky = parse_unified_diff("--- a/f\n+++ b/f\n@@ -1,2 +1,2 @@\n--- x\n+++ y\n keep\n");
        assert_eq!(tricky.old_path.as_deref(), Some("f"));
        assert_eq!(tricky.new_path.as_deref(), Some("f"));
        assert_eq!(
            tricky.hunks[0].lines[0],
            line(DiffLineKind::Removed, "-- x", Some(1), None)
        );
        assert_eq!(
            tricky.hunks[0].lines[1],
            line(DiffLineKind::Added, "++ y", None, Some(1))
        );
        // `--- a/` keeps `a/` as the path (nothing would be left after the prefix).
        assert_eq!(parse_unified_diff("--- a/\n").old_path.as_deref(), Some("a/"));
    }
}
