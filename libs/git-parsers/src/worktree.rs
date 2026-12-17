//! Parses `git worktree list --porcelain -z` output. Ported: $SRC packages/core/src/git/parsers/worktree.ts.

use crate::text::decode;
use gx_git_model::{try_parse_object_id, Worktree};

const BRANCH_REF_PREFIX: &str = "refs/heads/";

/// Blank-line separated records of `key value` lines. With `-z` the separators are NULs, so NUL is normalized to
/// a line break first.
pub fn parse_worktree_list_output(bytes: &[u8]) -> Vec<Worktree> {
    let text = decode(bytes).replace('\0', "\n");
    let mut worktrees = Vec::new();
    // The record being built; `None` between records.
    let mut current: Option<Worktree> = None;

    // A record without a path is not a worktree and is dropped.
    let flush = |current: &mut Option<Worktree>, out: &mut Vec<Worktree>| {
        if let Some(w) = current.take() {
            if !w.path.is_empty() {
                out.push(w);
            }
        }
    };

    for line in text.split('\n') {
        // 1. A blank line ends the record.
        if line.is_empty() {
            flush(&mut current, &mut worktrees);
            continue;
        }
        let w = current.get_or_insert_with(|| Worktree {
            path: String::new(),
            head_object_id: None,
            branch: None,
            is_bare: false,
            is_detached: false,
            is_locked: false,
            lock_reason: None,
            is_prunable: false,
            prune_reason: None,
        });
        // 2. `key value` (the value may be absent: `bare`, `detached`, `locked`).
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        let non_empty = |v: &str| (!v.is_empty()).then(|| v.to_string());
        match key {
            "worktree" => w.path = value.to_string(),
            "HEAD" => w.head_object_id = try_parse_object_id(value),
            "branch" => {
                w.branch = Some(value.strip_prefix(BRANCH_REF_PREFIX).unwrap_or(value).to_string());
            }
            "bare" => w.is_bare = true,
            "detached" => w.is_detached = true,
            "locked" => {
                w.is_locked = true;
                w.lock_reason = non_empty(value);
            }
            "prunable" => {
                w.is_prunable = true;
                w.prune_reason = non_empty(value);
            }
            // Unknown keys (future git versions) are ignored.
            _ => {}
        }
    }
    flush(&mut current, &mut worktrees);
    worktrees
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    // Ported: $SRC test/git/parsers/worktree.test.ts
    #[test]
    fn parsers_a_worktree_parses_two_worktrees_separated_by_a_blank_line() {
        let text = [
            "worktree /repo",
            &format!("HEAD {H}"),
            "branch refs/heads/main",
            "",
            "worktree /repo-feature",
            &format!("HEAD {H}"),
            "detached",
            "",
        ]
        .join("\n");
        let w = parse_worktree_list_output(text.as_bytes());
        assert_eq!(w.len(), 2);
        assert_eq!(
            (w[0].path.as_str(), w[0].branch.as_deref(), w[0].is_detached),
            ("/repo", Some("main"), false)
        );
        assert_eq!((w[1].path.as_str(), w[1].is_detached), ("/repo-feature", true));
    }

    #[test]
    fn parsers_a_worktree_parses_a_locked_worktree_with_its_reason() {
        let text = ["worktree /repo", &format!("HEAD {H}"), "locked reason text", ""].join("\n");
        let w = parse_worktree_list_output(text.as_bytes());
        assert!(w[0].is_locked);
        assert_eq!(w[0].lock_reason.as_deref(), Some("reason text"));
    }

    // Edge (P1-07): empty output, `-z` NUL separators, record without a path, bare + prunable flags, no trailing
    // blank line, unknown key.
    #[test]
    fn parsers_a_worktree_edge_cases() {
        assert!(parse_worktree_list_output(b"").is_empty());
        let z = "worktree /a\0HEAD x\0bare\0\0worktree /b\0prunable gitdir file missing\0\0";
        let w = parse_worktree_list_output(z.as_bytes());
        assert_eq!(w.len(), 2);
        assert!(w[0].is_bare);
        assert_eq!(w[0].head_object_id, None);
        assert!(w[1].is_prunable);
        assert_eq!(w[1].prune_reason.as_deref(), Some("gitdir file missing"));
        assert!(parse_worktree_list_output(b"HEAD abc\n\n").is_empty());
        assert_eq!(parse_worktree_list_output(b"worktree /x\nfuture-key v").len(), 1);
    }
}
