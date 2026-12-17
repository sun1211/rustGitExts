//! Parses `git reflog show -z <ref>` output. Ported: $SRC packages/core/src/git/parsers/reflog.ts.

use crate::text::{decode, is_js_space, split_nul};
use gx_git_model::{try_parse_object_id, ObjectId};

/// One reflog line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReflogEntry {
    pub object_id: ObjectId,
    /// e.g. `HEAD@{0}`.
    pub selector: String,
    /// Keeps its action prefix, e.g. `commit: fix bug`.
    pub message: String,
}

/// `<40..64 hex> <selector>: <message>` as (sha, selector, message), or `None`. Same language as the original
/// regexp `^([0-9a-f]{40,64}) (\S+@\{[^}]*\}): (.*)$` (dot matches newline): the selector is a non-blank prefix,
/// then `@{`, anything but `}`, then `}`; the longest prefix that lets the rest match wins.
fn split_line(token: &str) -> Option<(&str, &str, &str)> {
    // 1. Commit id and the space after it.
    let hex_len = token
        .bytes()
        .take_while(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        .count();
    if !(40..=64).contains(&hex_len) || token.as_bytes().get(hex_len) != Some(&b' ') {
        return None;
    }
    let sha = &token[..hex_len];
    let rest = &token[hex_len + 1..];
    // 2. The non-blank prefix before `@{` cannot contain white space, so `@{` must start before the first blank.
    let first_blank = rest.find(is_js_space).unwrap_or(rest.len());
    // 3. Try the candidates `@{` from the right (the regexp's greedy `\S+` gives back one char at a time).
    let mut candidates: Vec<usize> = rest.match_indices("@{").map(|(at, _)| at).collect();
    candidates.sort_unstable_by(|a, b| b.cmp(a));
    for at in candidates {
        if at == 0 || at > first_blank {
            continue;
        }
        // 4. `[^}]*\}` ends at the first `}` after `@{`; it must be followed by `: `.
        let after = &rest[at + 2..];
        let Some(close) = after.find('}') else {
            continue;
        };
        let selector_end = at + 2 + close + 1;
        if let Some(message) = rest[selector_end..].strip_prefix(": ") {
            return Some((sha, &rest[..selector_end], message));
        }
    }
    None
}

/// One [`ReflogEntry`] per well-formed `-z` token; others are skipped.
pub fn parse_reflog_output(bytes: &[u8]) -> Vec<ReflogEntry> {
    let text = decode(bytes);
    split_nul(&text)
        .into_iter()
        .filter_map(|token| {
            let (sha, selector, message) = split_line(token)?;
            Some(ReflogEntry {
                object_id: try_parse_object_id(sha)?,
                selector: selector.to_string(),
                message: message.to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    // Ported: $SRC test/git/parsers/reflog.test.ts
    #[test]
    fn parsers_b_reflog_parses_selector_and_message() {
        let e = parse_reflog_output(format!("{H} HEAD@{{0}}: commit: fix bug\0").as_bytes());
        assert_eq!(
            (
                e[0].object_id.as_str(),
                e[0].selector.as_str(),
                e[0].message.as_str()
            ),
            (H, "HEAD@{0}", "commit: fix bug")
        );
    }

    #[test]
    fn parsers_b_reflog_skips_a_malformed_entry() {
        assert!(parse_reflog_output(b"not a reflog line\0").is_empty());
    }

    // Edge (P1-08): multi-line message (dot matches newline), selector with a space inside the braces, empty
    // message, branch selector, empty input, 41-hex id (not an id), missing space after the id.
    #[test]
    fn parsers_b_reflog_edge_cases() {
        let e = parse_reflog_output(format!("{H} HEAD@{{1}}: rebase: a\nb\0").as_bytes());
        assert_eq!(e[0].message, "rebase: a\nb");
        let e = parse_reflog_output(format!("{H} HEAD@{{2 days ago}}: x\0").as_bytes());
        assert_eq!(e[0].selector, "HEAD@{2 days ago}");
        let e = parse_reflog_output(format!("{H} refs/heads/main@{{0}}: \0").as_bytes());
        assert_eq!(
            (e[0].selector.as_str(), e[0].message.as_str()),
            ("refs/heads/main@{0}", "")
        );
        // A message that itself looks like `x@{1}: y` must not be mistaken for the selector (the selector is a
        // non-blank prefix, so `@{` after a blank cannot start it).
        let e = parse_reflog_output(format!("{H} HEAD@{{0}}: commit: see foo@{{1}}: bar\0").as_bytes());
        assert_eq!(
            (e[0].selector.as_str(), e[0].message.as_str()),
            ("HEAD@{0}", "commit: see foo@{1}: bar")
        );
        assert!(parse_reflog_output(b"").is_empty());
        assert!(parse_reflog_output(format!("{H}1 HEAD@{{0}}: x\0").as_bytes()).is_empty());
        assert!(parse_reflog_output(format!("{H}HEAD@{{0}}: x\0").as_bytes()).is_empty());
    }
}
