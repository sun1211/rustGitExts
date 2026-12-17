//! Parses `git grep -n -I -z` output: `<path>\0<line>\0<text>` per match line (the path is prefixed `<revision>:`
//! when a revision was searched). Ported: $SRC packages/core/src/git/parsers/grep.ts.

use crate::text::{decode, parse_int};

/// One matching line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrepMatch {
    pub path: String,
    pub line_number: i64,
    pub text: String,
}

/// One [`GrepMatch`] per well-formed record; records without separators or with a non-numeric line are skipped.
pub fn parse_grep_output(bytes: &[u8]) -> Vec<GrepMatch> {
    let text = decode(bytes);
    let mut matches = Vec::new();
    for record in text.split('\n') {
        let mut parts = record.split('\0');
        let (Some(path), Some(line)) = (parts.next(), parts.next()) else {
            continue;
        };
        // The matched text may itself contain NUL; it is everything after the line number.
        let rest: Vec<&str> = parts.collect();
        if rest.is_empty() {
            continue;
        }
        let Some(line_number) = parse_int(line) else {
            continue;
        };
        matches.push(GrepMatch {
            path: path.to_string(),
            line_number,
            text: rest.join("\0"),
        });
    }
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(path: &str, line: i64, text: &str) -> GrepMatch {
        GrepMatch {
            path: path.to_string(),
            line_number: line,
            text: text.to_string(),
        }
    }

    // Ported: $SRC test/git/parsers/grep.test.ts
    #[test]
    fn parsers_b_grep_parses_path_line_and_text() {
        let text = "src/a.ts\x003\x00const x = 1;\nsrc/b.ts\x0012\x00// x: y\n";
        assert_eq!(
            parse_grep_output(text.as_bytes()),
            vec![m("src/a.ts", 3, "const x = 1;"), m("src/b.ts", 12, "// x: y")]
        );
    }

    #[test]
    fn parsers_b_grep_skips_malformed_records() {
        assert!(parse_grep_output(b"no-separators\nfile\x00notanumber\x00x\n").is_empty());
    }

    // Edge (P1-08): text with a NUL inside, revision-prefixed path, empty text, empty input, missing text part.
    #[test]
    fn parsers_b_grep_edge_cases() {
        assert_eq!(
            parse_grep_output(b"v1:a.ts\x001\x00a\x00b"),
            vec![m("v1:a.ts", 1, "a\0b")]
        );
        assert_eq!(parse_grep_output(b"a\x002\x00"), vec![m("a", 2, "")]);
        assert!(parse_grep_output(b"").is_empty());
        assert!(parse_grep_output(b"a\x002").is_empty());
    }
}
