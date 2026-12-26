//! Parses `git log` / `git stash list` output in the Contract format (`-z`-terminated records of 9 header lines,
//! then the message). Ported: $SRC packages/core/src/git/parsers/log.ts (Original: `RevisionReader`).

use crate::text::{decode, parse_int, split_nul};
use std::sync::Arc;

use gx_git_model::{try_parse_object_id, GitRevision, ObjectId, Stash};

/// Header lines before the message (`formats::LOG_RECORD_FORMAT` has exactly this many `%n`). The value is the
/// Contract; `gx-git-engine` asserts it equals `gx_git_commands::formats::LOG_RECORD_HEADER_FIELD_COUNT`.
pub const LOG_RECORD_HEADER_FIELD_COUNT: usize = 9;

/// The 9 fixed header fields of one record plus the remaining message lines.
struct Header<'a> {
    object_id: ObjectId,
    tree_id: Option<ObjectId>,
    parent_ids: Vec<ObjectId>,
    author_unix_time: i64,
    commit_unix_time: i64,
    author: &'a str,
    author_email: &'a str,
    committer: &'a str,
    committer_email: &'a str,
    body_lines: &'a [&'a str],
}

/// Splits one record's lines into the header fields and body lines; `None` for a truncated or malformed record.
fn parse_header<'a>(lines: &'a [&'a str]) -> Option<Header<'a>> {
    // 1. A record cut mid-batch has fewer than 9 lines: the caller skips it.
    if lines.len() < LOG_RECORD_HEADER_FIELD_COUNT {
        return None;
    }
    // 2. The first line must be a valid object id.
    let object_id = try_parse_object_id(lines[0])?;
    // 3. Parents are space-separated ids; an invalid one makes the record malformed. (The original throws and
    //    loses the whole output; skipping just this record is the deliberate, safer behaviour.)
    let parents_field = lines[2];
    let parent_ids = if parents_field.is_empty() {
        Vec::new()
    } else {
        parents_field
            .split(' ')
            .map(try_parse_object_id)
            .collect::<Option<Vec<_>>>()?
    };
    Some(Header {
        object_id,
        tree_id: try_parse_object_id(lines[1]),
        parent_ids,
        author_unix_time: parse_int(lines[3]).unwrap_or(0),
        commit_unix_time: parse_int(lines[4]).unwrap_or(0),
        author: lines[5],
        author_email: lines[6],
        committer: lines[7],
        committer_email: lines[8],
        body_lines: &lines[LOG_RECORD_HEADER_FIELD_COUNT..],
    })
}

/// `%B` ends with a blank line git adds after the message: strip exactly that one.
fn trim_trailing_blank_line<'a>(lines: &'a [&'a str]) -> &'a [&'a str] {
    match lines.split_last() {
        Some((&"", rest)) => rest,
        _ => lines,
    }
}

/// `Some(text)` unless empty (the model uses `None` for "not set").
fn non_empty(text: &str) -> Option<Arc<str>> {
    (!text.is_empty()).then(|| Arc::from(text))
}

fn build_revision(h: &Header<'_>, reflog_selector: Option<String>) -> GitRevision {
    let body_lines = trim_trailing_blank_line(h.body_lines);
    let subject = body_lines.first().copied().unwrap_or("").to_string();
    let has_multi_line_message = body_lines.len() > 1;
    GitRevision {
        object_id: h.object_id.clone(),
        // Refs are joined from a separate for-each-ref read.
        refs: Vec::new(),
        parent_ids: Some(h.parent_ids.clone()),
        tree_id: h.tree_id.clone(),
        author: non_empty(h.author),
        author_email: non_empty(h.author_email),
        author_unix_time: h.author_unix_time,
        committer: non_empty(h.committer),
        committer_email: non_empty(h.committer_email),
        commit_unix_time: h.commit_unix_time,
        subject,
        // An explicit body is stored only when it differs from "just the subject" (memory saving, as in the original).
        body: has_multi_line_message.then(|| body_lines.join("\n")),
        has_multi_line_message,
        is_body_truncated: false,
        notes: None,
        is_autostash: false,
        reflog_selector,
    }
}

/// Parses `-z`-terminated `git log --pretty=format:<LOG_RECORD_FORMAT>` output; malformed records are skipped.
pub fn parse_log_output(bytes: &[u8]) -> Vec<GitRevision> {
    let text = decode(bytes);
    split_nul(&text)
        .into_iter()
        .filter_map(parse_record_text)
        .collect()
}

/// One record (the bytes between two NULs), or `None` when truncated or malformed. Lets a reader parse records as
/// they stream in instead of waiting for the whole log.
pub fn parse_log_record(record: &[u8]) -> Option<GitRevision> {
    parse_record_text(&decode(record))
}

fn parse_record_text(record: &str) -> Option<GitRevision> {
    let lines: Vec<&str> = record.split('\n').collect();
    let header = parse_header(&lines)?;
    Some(build_revision(&header, None))
}

/// `stash@{N}` → `N`; `None` for any other text.
fn stash_index(selector: &str) -> Option<u32> {
    let digits = selector.strip_prefix("stash@{")?.strip_suffix('}')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // A number beyond u32 cannot be a real stash index: saturate rather than fail.
    Some(digits.parse::<u32>().unwrap_or(u32::MAX))
}

/// Parses `-z`-terminated `git stash list --pretty=format:<STASH_RECORD_FORMAT>` output.
pub fn parse_stash_list_output(bytes: &[u8]) -> Vec<Stash> {
    let text = decode(bytes);
    let mut stashes: Vec<Stash> = Vec::new();
    for record in split_nul(&text) {
        let lines: Vec<&str> = record.split('\n').collect();
        // 1. The first line is the reflog selector; the 9 header fields follow.
        let selector = lines.first().copied().unwrap_or("");
        let Some(header) = parse_header(lines.get(1..).unwrap_or(&[])) else {
            continue;
        };
        // 2. Without a `stash@{N}` selector the position in the list is the index.
        let index = stash_index(selector).unwrap_or_else(|| u32::try_from(stashes.len()).unwrap_or(u32::MAX));
        stashes.push(Stash {
            index,
            reflog_selector: selector.to_string(),
            message: trim_trailing_blank_line(header.body_lines).join("\n"),
            object_id: header.object_id,
        });
    }
    stashes
}

#[cfg(test)]
mod tests {
    use super::*;

    const H1: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const T1: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const P1: &str = "cccccccccccccccccccccccccccccccccccccccc";
    const P2: &str = "dddddddddddddddddddddddddddddddddddddddd";

    fn record(fields: &[&str], body: &str) -> String {
        let mut all: Vec<&str> = fields.to_vec();
        all.push(body);
        all.join("\n")
    }

    // Ported: $SRC test/git/parsers/log.test.ts
    #[test]
    fn parsers_a_log_parses_a_single_line_message_commit() {
        let text = record(
            &[
                H1,
                T1,
                "",
                "1700000000",
                "1700000100",
                "Alice",
                "alice@example.com",
                "Bob",
                "bob@example.com",
            ],
            "Subject only",
        ) + "\0";
        let revs = parse_log_output(text.as_bytes());
        let rev = &revs[0];
        assert_eq!(rev.object_id.as_str(), H1);
        assert_eq!(rev.tree_id.as_ref().map(ObjectId::as_str), Some(T1));
        assert_eq!(rev.parent_ids, Some(vec![]));
        assert_eq!(rev.author_unix_time, 1_700_000_000);
        assert_eq!(rev.author.as_deref(), Some("Alice"));
        assert_eq!(rev.author_email.as_deref(), Some("alice@example.com"));
        assert_eq!(rev.subject, "Subject only");
        assert!(!rev.has_multi_line_message);
        assert_eq!(rev.body, None);
    }

    #[test]
    fn parsers_a_log_parses_two_space_separated_parent_ids() {
        let text = record(
            &[H1, T1, &format!("{P1} {P2}"), "0", "0", "", "", "", ""],
            "merge",
        ) + "\0";
        let revs = parse_log_output(text.as_bytes());
        let parents: Vec<&str> = revs[0]
            .parent_ids
            .iter()
            .flatten()
            .map(ObjectId::as_str)
            .collect();
        assert_eq!(parents, [P1, P2]);
    }

    #[test]
    fn parsers_a_log_joins_body_lines_after_the_subject() {
        let text = record(
            &[H1, T1, "", "0", "0", "", "", "", ""],
            "Subject\n\nBody line 1\nBody line 2",
        ) + "\0";
        let revs = parse_log_output(text.as_bytes());
        assert_eq!(revs[0].subject, "Subject");
        assert!(revs[0].has_multi_line_message);
        assert_eq!(
            revs[0].body.as_deref(),
            Some("Subject\n\nBody line 1\nBody line 2")
        );
    }

    #[test]
    fn parsers_a_log_parses_multiple_nul_terminated_records() {
        let r1 = record(&[H1, T1, "", "0", "0", "", "", "", ""], "first");
        let r2 = record(&[P1, T1, "", "0", "0", "", "", "", ""], "second");
        let revs = parse_log_output(format!("{r1}\0{r2}\0").as_bytes());
        assert_eq!(revs.len(), 2);
        assert_eq!(revs[0].subject, "first");
        assert_eq!(revs[1].subject, "second");
    }

    #[test]
    fn parsers_a_log_skips_a_truncated_record() {
        assert!(parse_log_output(b"not-a-valid-record\0").is_empty());
    }

    #[test]
    fn parsers_a_log_returns_empty_for_empty_input() {
        assert!(parse_log_output(b"").is_empty());
    }

    #[test]
    fn parsers_a_stash_extracts_selector_and_index() {
        let text = ["stash@{0}", H1, T1, "", "0", "0", "", "", "", "", "WIP on main"].join("\n") + "\0";
        let stashes = parse_stash_list_output(text.as_bytes());
        assert_eq!(stashes[0].reflog_selector, "stash@{0}");
        assert_eq!(stashes[0].index, 0);
        assert_eq!(stashes[0].object_id.as_str(), H1);
        assert_eq!(stashes[0].message, "WIP on main");
    }

    // Edge (P1-07): truncated record (header cut after 5 lines), a bad parent id skips ONLY that record, a
    // non-UTF-8 author is decoded lossily, and a trailing blank line of %B is stripped exactly once.
    #[test]
    fn parsers_a_log_edge_cases() {
        let truncated = [H1, T1, "", "0", "0"].join("\n") + "\0";
        assert!(parse_log_output(truncated.as_bytes()).is_empty());

        let bad = record(&[H1, T1, "zz", "0", "0", "", "", "", ""], "bad parent");
        let good = record(&[P1, T1, "", "0", "0", "", "", "", ""], "good");
        let revs = parse_log_output(format!("{bad}\0{good}\0").as_bytes());
        assert_eq!(revs.len(), 1);
        assert_eq!(revs[0].subject, "good");

        let mut raw = record(&[H1, T1, "", "0", "0", "Al", "a@b", "", ""], "s").into_bytes();
        raw.splice(
            raw.iter().position(|b| *b == b'A').unwrap_or(0) + 1
                ..raw.iter().position(|b| *b == b'A').unwrap_or(0) + 2,
            [0xff],
        );
        let revs = parse_log_output(&raw);
        assert_eq!(revs[0].author.as_deref(), Some("A\u{fffd}"));

        let blank_tail = record(&[H1, T1, "", "0", "0", "", "", "", ""], "subject\n") + "\0";
        let revs = parse_log_output(blank_tail.as_bytes());
        assert_eq!(revs[0].subject, "subject");
        assert!(!revs[0].has_multi_line_message);
    }
}
