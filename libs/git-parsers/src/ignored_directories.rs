//! Parses `commands::read::list_ignored_directories()` output: NUL-separated paths, of which only the entries
//! ending in `/` (a whole ignored folder) are kept. Ported: $SRC packages/core/src/git/parsers/ignored-directories.ts.
//!
//! Why only folders: with `--directory` git lists a folder as one entry only when nothing in it is tracked, so a
//! tracked file inside an ignored folder is never skipped by a watcher that ignores the folder. Individual ignored
//! files (`.DS_Store`, `*.log`) are not worth a rule: they come as separate entries without a trailing slash.

use crate::text::decode;
use std::cmp::Ordering;

/// The most folders handed to a watcher: more would cost more to match on every event than they save.
pub const MAX_IGNORED_DIRECTORIES: usize = 500;

/// Stand-in for `String.prototype.localeCompare` (ICU): case-insensitive, ties broken by the raw text.
fn locale_like(a: &str, b: &str) -> Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
}

/// The ignored folders as relative paths without the trailing slash (`dist`, `packages/app/build`), shortest paths
/// first (the outermost folders cover the ones inside them), at most [`MAX_IGNORED_DIRECTORIES`].
pub fn parse_ignored_directories(bytes: &[u8]) -> Vec<String> {
    let text = decode(bytes);
    let mut folders: Vec<&str> = text
        .split('\0')
        // A lone `/` is not a folder name.
        .filter(|entry| entry.len() > 1)
        .filter_map(|entry| entry.strip_suffix('/'))
        .collect();
    // Shortest first (JS string length = UTF-16 units), then alphabetical so the result is stable; the cap then
    // drops the deepest ones.
    folders.sort_by(|a, b| {
        a.encode_utf16()
            .count()
            .cmp(&b.encode_utf16().count())
            .then_with(|| locale_like(a, b))
    });
    folders
        .into_iter()
        .take(MAX_IGNORED_DIRECTORIES)
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/git/parsers/ignored-directories.test.ts
    #[test]
    fn parsers_b_ignored_keeps_whole_folders_and_drops_single_files() {
        let text = [
            "dist/",
            ".DS_Store",
            "build/",
            "logs/app.log",
            "packages/app/.next/",
            "",
        ]
        .join("\0");
        assert_eq!(
            parse_ignored_directories(text.as_bytes()),
            ["dist", "build", "packages/app/.next"]
        );
    }

    #[test]
    fn parsers_b_ignored_shortest_first_alphabetical_among_equals() {
        let text = ["zz/", "aa/", "deep/er/path/", "mid/dle/"].join("\0");
        assert_eq!(
            parse_ignored_directories(text.as_bytes()),
            ["aa", "zz", "mid/dle", "deep/er/path"]
        );
    }

    #[test]
    fn parsers_b_ignored_nothing_for_empty_output_and_a_lone_slash() {
        assert!(parse_ignored_directories(b"").is_empty());
        assert!(parse_ignored_directories(b"/\0").is_empty());
    }

    #[test]
    fn parsers_b_ignored_caps_the_list_dropping_the_deepest() {
        let text: Vec<String> = (0..MAX_IGNORED_DIRECTORIES + 50)
            .map(|i| format!("d{i:04}/"))
            .collect();
        let folders = parse_ignored_directories(text.join("\0").as_bytes());
        assert_eq!(folders.len(), MAX_IGNORED_DIRECTORIES);
        assert_eq!(folders[0], "d0000");
    }

    // Edge (P1-08): unicode folder names, non-UTF-8 name, duplicates are kept as git printed them.
    #[test]
    fn parsers_b_ignored_edge_cases() {
        assert_eq!(parse_ignored_directories("功能/\0ü/\0".as_bytes()), ["ü", "功能"]);
        assert_eq!(parse_ignored_directories(b"a\xff/\0"), ["a\u{fffd}"]);
    }
}
