//! Parses `commands.branch_tracking()` output: `<refname>\t<upstream>\t<track>` per local branch, where `track` is
//! git's own text (`ahead 2`, `behind 1`, `ahead 2, behind 1`, `gone`, or empty).
//! Ported: $SRC packages/core/src/git/parsers/branch-tracking.ts.

use crate::text::{decode, is_js_space, parse_int};
use gx_git_model::BranchTracking;

const LOCAL_PREFIX: &str = "refs/heads/";
const REMOTE_PREFIX: &str = "refs/remotes/";

/// One entry per `refs/heads/*` line; every other line is ignored.
pub fn parse_branch_tracking(bytes: &[u8]) -> Vec<BranchTracking> {
    let text = decode(bytes);
    let mut result = Vec::new();
    for line in text.split('\n') {
        let mut cols = line.split('\t');
        let ref_name = cols.next().unwrap_or("");
        let upstream = cols.next();
        let track = cols.next();
        // 1. Only local branches are listed.
        let Some(name) = ref_name.strip_prefix(LOCAL_PREFIX) else {
            continue;
        };
        result.push(BranchTracking {
            name: name.to_string(),
            upstream: short_upstream(upstream),
            ahead: read_count(track, "ahead"),
            behind: read_count(track, "behind"),
            is_upstream_gone: track.is_some_and(|t| t.trim_matches(is_js_space) == "gone"),
        });
    }
    result
}

/// `refs/remotes/origin/a` → `origin/a`. An upstream may also be a LOCAL branch (`branch.x.remote = .`), so both
/// prefixes are stripped. Empty / missing → `None`.
fn short_upstream(reference: Option<&str>) -> Option<String> {
    let reference = reference.filter(|r| !r.is_empty())?;
    let short = reference
        .strip_prefix(REMOTE_PREFIX)
        .or_else(|| reference.strip_prefix(LOCAL_PREFIX))
        .unwrap_or(reference);
    Some(short.to_string())
}

/// The number after `<word> ` (JS `new RegExp(`${word} (\d+)`)`); 0 when absent.
fn read_count(track: Option<&str>, word: &str) -> u32 {
    let Some(track) = track else {
        return 0;
    };
    let needle = format!("{word} ");
    // The first occurrence followed by a digit wins (the regex scans left to right).
    for (at, _) in track.match_indices(&needle) {
        let after = &track[at + needle.len()..];
        if after.bytes().next().is_some_and(|b| b.is_ascii_digit()) {
            let value = parse_int(after).unwrap_or(0);
            return u32::try_from(value).unwrap_or(u32::MAX);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(name: &str, upstream: Option<&str>, ahead: u32, behind: u32, gone: bool) -> BranchTracking {
        BranchTracking {
            name: name.to_string(),
            upstream: upstream.map(String::from),
            ahead,
            behind,
            is_upstream_gone: gone,
        }
    }

    // Ported: $SRC test/git/parsers/branch-tracking.test.ts
    #[test]
    fn parsers_a_branch_tracking_parses_every_track_state() {
        let text = [
            "refs/heads/a\trefs/remotes/origin/a\tahead 2",
            "refs/heads/b\trefs/remotes/origin/b\tbehind 3",
            "refs/heads/c\trefs/remotes/origin/c\tahead 1, behind 4",
            "refs/heads/d\trefs/remotes/origin/d\t",
            "refs/heads/e\trefs/remotes/origin/e\tgone",
            "refs/heads/f\t\t",
        ]
        .join("\n");
        assert_eq!(
            parse_branch_tracking(text.as_bytes()),
            vec![
                t("a", Some("origin/a"), 2, 0, false),
                t("b", Some("origin/b"), 0, 3, false),
                t("c", Some("origin/c"), 1, 4, false),
                t("d", Some("origin/d"), 0, 0, false),
                t("e", Some("origin/e"), 0, 0, true),
                t("f", None, 0, 0, false),
            ]
        );
    }

    #[test]
    fn parsers_a_branch_tracking_ignores_blank_and_non_branch_lines() {
        assert!(parse_branch_tracking(b"\nrefs/tags/x\t\t\n").is_empty());
    }

    // Edge (P1-07): local-branch upstream, a line with no tabs at all, huge counts saturate, empty input.
    #[test]
    fn parsers_a_branch_tracking_edge_cases() {
        let r = parse_branch_tracking(b"refs/heads/x\trefs/heads/main\tahead 1");
        assert_eq!(r, vec![t("x", Some("main"), 1, 0, false)]);
        assert_eq!(
            parse_branch_tracking(b"refs/heads/only"),
            vec![t("only", None, 0, 0, false)]
        );
        let r = parse_branch_tracking(b"refs/heads/h\tu\tahead 99999999999");
        assert_eq!(r[0].ahead, u32::MAX);
        assert!(parse_branch_tracking(b"").is_empty());
    }
}
