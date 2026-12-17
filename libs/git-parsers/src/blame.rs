//! Parses `git blame --porcelain` output. Ported: $SRC packages/core/src/git/parsers/blame.ts
//! (Original: `GitBlameParser`).
//!
//! Output is a sequence of blocks: a header line (`<sha> <origLine> <finalLine> [<numLines>]`), commit metadata
//! lines the FIRST time a commit appears (`author `, `author-mail `, `author-time `, `author-tz `, `summary `,
//! optionally `boundary`), then the content line prefixed with a tab.

use crate::text::{decode, parse_int, skip_chars};
use gx_git_model::{try_parse_object_id, BlameLine};
use std::collections::HashMap;

/// What the metadata lines of one commit say.
#[derive(Clone, Default)]
struct CommitInfo {
    author: String,
    author_mail: String,
    author_time: i64,
    author_time_zone: String,
    summary: String,
    is_boundary: bool,
}

/// `<40..64 hex> <digits> <digits> [<digits>]` as (sha, original line, final line), or `None`. Same language as the
/// original regexp `^([0-9a-f]{40,64}) (\d+) (\d+)(?: (\d+))?$`.
fn parse_header_line(line: &str) -> Option<(&str, &str, &str)> {
    let parts: Vec<&str> = line.split(' ').collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let is_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let sha = parts[0];
    let sha_ok =
        (40..=64).contains(&sha.len()) && sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    (sha_ok && parts[1..].iter().all(|p| is_digits(p))).then_some((sha, parts[1], parts[2]))
}

fn line_number(text: &str) -> u32 {
    u32::try_from(parse_int(text).unwrap_or(0)).unwrap_or(u32::MAX)
}

/// Applies one metadata line to the commit it describes.
fn apply_meta_line(commit: &mut CommitInfo, line: &str) {
    if line == "boundary" {
        commit.is_boundary = true;
        return;
    }
    let Some((key, value)) = line.split_once(' ') else {
        return;
    };
    match key {
        "author" => commit.author = value.to_string(),
        // `<alice@example.com>`: one leading `<` and one trailing `>` are removed.
        "author-mail" => {
            let inner = value.strip_prefix('<').unwrap_or(value);
            commit.author_mail = inner.strip_suffix('>').unwrap_or(inner).to_string();
        }
        "author-time" => commit.author_time = parse_int(value).unwrap_or(0),
        "author-tz" => commit.author_time_zone = value.to_string(),
        "summary" => commit.summary = value.to_string(),
        _ => {}
    }
}

/// Parses porcelain blame output into one [`BlameLine`] per content line.
pub fn parse_blame_porcelain(bytes: &[u8]) -> Vec<BlameLine> {
    let text = decode(bytes);
    let lines: Vec<&str> = text.split('\n').collect();
    let mut commits: HashMap<&str, CommitInfo> = HashMap::new();
    let mut result = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        // 1. Anything that is not a header line is skipped (blank tail, stray text).
        let Some((sha, original, final_line)) = parse_header_line(lines[index]) else {
            index += 1;
            continue;
        };
        index += 1;
        let object_id = try_parse_object_id(sha);
        let commit = commits.entry(sha).or_default();
        // 2. Metadata lines (only present the first time a commit is seen) run up to the tab-prefixed content line.
        while index < lines.len() && !lines[index].starts_with('\t') {
            apply_meta_line(commit, lines[index]);
            index += 1;
        }
        // 3. The content line, without its leading tab.
        let content = skip_chars(lines.get(index).copied().unwrap_or(""), 1);
        index += 1;
        if let Some(object_id) = object_id {
            result.push(BlameLine {
                object_id,
                original_line_number: line_number(original),
                final_line_number: line_number(final_line),
                author: commit.author.clone(),
                author_mail: commit.author_mail.clone(),
                author_time: commit.author_time,
                author_time_zone: commit.author_time_zone.clone(),
                summary: commit.summary.clone(),
                is_boundary: commit.is_boundary,
                content,
            });
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    // Ported: $SRC test/git/parsers/blame.test.ts
    #[test]
    fn parsers_b_blame_single_commit_single_line() {
        let text = [
            &format!("{H} 1 1 1"),
            "author Alice",
            "author-mail <alice@example.com>",
            "author-time 1700000000",
            "author-tz +0000",
            "summary Initial commit",
            "\tconsole.log('hi');",
        ]
        .join("\n");
        let lines = parse_blame_porcelain(text.as_bytes());
        let l = &lines[0];
        assert_eq!(l.object_id.as_str(), H);
        assert_eq!((l.original_line_number, l.final_line_number), (1, 1));
        assert_eq!(
            (l.author.as_str(), l.author_mail.as_str()),
            ("Alice", "alice@example.com")
        );
        assert_eq!(
            (l.summary.as_str(), l.content.as_str()),
            ("Initial commit", "console.log('hi');")
        );
        assert_eq!(
            (l.author_time, l.author_time_zone.as_str()),
            (1_700_000_000, "+0000")
        );
    }

    #[test]
    fn parsers_b_blame_reuses_metadata_for_a_second_line_of_the_same_commit() {
        let text = [
            &format!("{H} 1 1 2"),
            "author Alice",
            "author-mail <alice@example.com>",
            "author-time 1700000000",
            "author-tz +0000",
            "summary Initial commit",
            "\tline one",
            &format!("{H} 2 2"),
            "\tline two",
        ]
        .join("\n");
        let lines = parse_blame_porcelain(text.as_bytes());
        assert_eq!(lines.len(), 2);
        assert_eq!(
            (lines[1].author.as_str(), lines[1].content.as_str()),
            ("Alice", "line two")
        );
    }

    #[test]
    fn parsers_b_blame_marks_a_boundary_commit() {
        let text = [&format!("{H} 1 1 1"), "boundary", "author Alice", "\tcontent"].join("\n");
        assert!(parse_blame_porcelain(text.as_bytes())[0].is_boundary);
    }

    // Edge (P1-08): empty input, header without content (truncated), non-hex header, content that is empty or
    // starts with spaces, a content line with a tab inside, non-UTF-8 content.
    #[test]
    fn parsers_b_blame_edge_cases() {
        assert!(parse_blame_porcelain(b"").is_empty());
        assert!(parse_blame_porcelain(format!("{H} 1 1 1\nauthor A").as_bytes()).len() <= 1);
        assert!(parse_blame_porcelain(b"zzzz 1 1 1\n\tx").is_empty());
        let text = format!("{H} 1 1 2\n\t\n{H} 2 2\n\t  indented\ttab");
        let lines = parse_blame_porcelain(text.as_bytes());
        assert_eq!(
            (lines[0].content.as_str(), lines[1].content.as_str()),
            ("", "  indented\ttab")
        );
        let mut raw = format!("{H} 1 1 1\n\tbad").into_bytes();
        raw.push(0xff);
        assert_eq!(parse_blame_porcelain(&raw)[0].content, "bad\u{fffd}");
    }
}
