//! Parses `git diff --name-status -z` and `--numstat -z` output.
//! Ported: $SRC packages/core/src/git/parsers/diff.ts (Original: `GetAllChangedFilesOutputParser`, diff mode).

use crate::text::{decode, parse_int, skip_chars, split_nul};
use gx_git_model::{compute_item_status_path, GitItemStatus, StagedStatus};

/// `--name-status -z` emits one status-code token, then one path token (two for a rename/copy: OLD path then NEW
/// path, the reverse of status porcelain v2's rename record).
pub fn parse_diff_name_status(bytes: &[u8]) -> Vec<GitItemStatus> {
    let text = decode(bytes);
    let tokens = split_nul(&text);
    let mut results = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let code = tokens[i];
        // 1. An empty code token carries nothing.
        let Some(letter) = code.chars().next() else {
            i += 1;
            continue;
        };
        if letter == 'R' || letter == 'C' {
            // 2. Rename/copy: `R100`, old path, new path. A missing new path ends the (truncated) output.
            let old_name = tokens.get(i + 1).copied();
            let Some(name) = tokens.get(i + 2).copied() else {
                break;
            };
            i += 3;
            results.push(build_entry(name, letter, old_name, Some(skip_chars(code, 1))));
            continue;
        }
        // 3. Everything else: code, path.
        let Some(name) = tokens.get(i + 1).copied() else {
            break;
        };
        i += 2;
        results.push(build_entry(name, letter, None, None));
    }
    results
}

fn build_entry(
    name: &str,
    letter: char,
    old_name: Option<&str>,
    similarity: Option<String>,
) -> GitItemStatus {
    GitItemStatus {
        name: name.to_string(),
        old_name: old_name.map(String::from),
        path: compute_item_status_path(name),
        rename_copy_percentage: similarity,
        staged: StagedStatus::None,
        is_tracked: true,
        is_deleted: letter == 'D',
        is_changed: letter == 'M' || letter == 'T',
        is_new: letter == 'A',
        is_renamed: letter == 'R',
        is_copied: letter == 'C',
        is_unmerged: letter == 'U',
        ..Default::default()
    }
}

/// One `--numstat` row. A count is `None` for a binary file (`-`) or when it is not a number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffNumstatEntry {
    pub path: String,
    pub old_path: Option<String>,
    pub added: Option<i64>,
    pub removed: Option<i64>,
}

/// `--numstat -z`: `<added>\t<removed>\t<path>` per file, NUL-terminated; binary files use `-`. A rename/copy
/// (`-M`/`-C`) is the same record with an EMPTY path followed by the old and the new path as two more tokens.
pub fn parse_diff_numstat(bytes: &[u8]) -> Vec<DiffNumstatEntry> {
    let text = decode(bytes);
    let tokens = split_nul(&text);
    let mut results = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index];
        let mut parts = token.split('\t');
        let added = parts.next().unwrap_or("");
        // 1. No tab at all: a stray token, not a record.
        let Some(removed) = parts.next() else {
            index += 1;
            continue;
        };
        // 2. A path may itself contain tabs: everything after the second tab is the path.
        let path = parts.collect::<Vec<_>>().join("\t");
        let count = |text: &str| if text == "-" { None } else { parse_int(text) };
        let (added, removed) = (count(added), count(removed));
        if path.is_empty() {
            // 3. Rename/copy: the next two tokens are the old and the new path; the entry is keyed by the new one.
            let old_path = tokens.get(index + 1).map(|s| (*s).to_string());
            let Some(new_path) = tokens.get(index + 2) else {
                break;
            };
            index += 3;
            results.push(DiffNumstatEntry {
                path: (*new_path).to_string(),
                old_path,
                added,
                removed,
            });
            continue;
        }
        results.push(DiffNumstatEntry {
            path,
            old_path: None,
            added,
            removed,
        });
        index += 1;
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, old: Option<&str>, added: Option<i64>, removed: Option<i64>) -> DiffNumstatEntry {
        DiffNumstatEntry {
            path: path.to_string(),
            old_path: old.map(String::from),
            added,
            removed,
        }
    }

    // Ported: $SRC test/git/parsers/diff.test.ts
    #[test]
    fn parsers_b_diff_name_status_added_modified_deleted() {
        let e = parse_diff_name_status(b"A\0new.txt\0M\0changed.txt\0D\0removed.txt\0");
        assert_eq!(e.len(), 3);
        assert_eq!((e[0].name.as_str(), e[0].is_new), ("new.txt", true));
        assert_eq!((e[1].name.as_str(), e[1].is_changed), ("changed.txt", true));
        assert_eq!((e[2].name.as_str(), e[2].is_deleted), ("removed.txt", true));
    }

    #[test]
    fn parsers_b_diff_name_status_rename_is_code_old_new() {
        let e = parse_diff_name_status(b"R100\0old.txt\0new.txt\0");
        assert_eq!(
            (
                e[0].name.as_str(),
                e[0].old_name.as_deref(),
                e[0].is_renamed,
                e[0].rename_copy_percentage.as_deref()
            ),
            ("new.txt", Some("old.txt"), true, Some("100"))
        );
    }

    #[test]
    fn parsers_b_diff_numstat_added_and_removed() {
        assert_eq!(
            parse_diff_numstat(b"5\t2\tfile.txt\0"),
            vec![entry("file.txt", None, Some(5), Some(2))]
        );
    }

    #[test]
    fn parsers_b_diff_numstat_binary_counts_are_none() {
        let e = parse_diff_numstat(b"-\t-\tbinary.png\0");
        assert_eq!((e[0].added, e[0].removed), (None, None));
    }

    #[test]
    fn parsers_b_diff_numstat_several_records() {
        let e = parse_diff_numstat(b"7\t2\ta.ts\x0064\t0\tb.ts\x00");
        let rows: Vec<(&str, Option<i64>, Option<i64>)> =
            e.iter().map(|x| (x.path.as_str(), x.added, x.removed)).collect();
        assert_eq!(rows, [("a.ts", Some(7), Some(2)), ("b.ts", Some(64), Some(0))]);
    }

    #[test]
    fn parsers_b_diff_numstat_rename_record() {
        let e = parse_diff_numstat(b"3\t1\t\0old.txt\0new.txt\0\x32\t0\tafter.txt\0");
        assert_eq!(e[0], entry("new.txt", Some("old.txt"), Some(3), Some(1)));
        // The two path tokens must not be read as records of their own.
        assert_eq!(e[1], entry("after.txt", None, Some(2), Some(0)));
    }

    #[test]
    fn parsers_b_diff_numstat_ignores_a_stray_token() {
        assert!(parse_diff_numstat(b"garbage\0").is_empty());
    }

    // Edge (P1-08): truncated rename (missing new path), truncated name-status, empty input, path with a tab,
    // copy and unmerged codes, non-numeric count.
    #[test]
    fn parsers_b_diff_edge_cases() {
        assert!(parse_diff_name_status(b"").is_empty());
        assert!(parse_diff_name_status(b"R100\0old.txt\0").is_empty());
        assert!(parse_diff_name_status(b"M\0").is_empty());
        let e = parse_diff_name_status(b"C75\0a\0b\0U\0conflict\0");
        assert_eq!(
            (e[0].is_copied, e[0].rename_copy_percentage.as_deref()),
            (true, Some("75"))
        );
        assert!(e[1].is_unmerged);
        assert!(parse_diff_numstat(b"3\t1\t\0old.txt\0").is_empty());
        assert_eq!(parse_diff_numstat(b"1\t2\ta\tb\0")[0].path, "a\tb");
        assert_eq!(parse_diff_numstat(b"x\t2\tp\0")[0].added, None);
    }
}
