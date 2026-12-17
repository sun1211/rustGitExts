//! Detached-HEAD labels. Ported: $SRC packages/core/src/domain/rules/detached-head.ts (Original: DetachedHeadParser).

/// Label git / GitExt use for "no branch".
pub const DETACHED_BRANCH_LABEL: &str = "(no branch)";
/// Placeholder for an unknown branch name.
pub const UNKNOWN_BRANCH_NAME: &str = "???";

const DETACHED_PREFIXES: [&str; 3] = ["(no branch", "(detached from ", "(HEAD detached at "];

/// True when `branch` is one of the synthetic labels meaning a detached HEAD.
pub fn is_detached_head_label(branch: Option<&str>) -> bool {
    branch.is_some_and(|b| DETACHED_PREFIXES.iter().any(|p| b.starts_with(p)))
}

/// Extracts the short SHA from a detached-HEAD label, e.g. `(HEAD detached at abc1234)` → `abc1234`.
/// Mirrors the regex `^\(.* (?<sha1>.*)\)$`: the SHA is what follows the last space inside the parentheses.
pub fn try_parse_detached_head_sha(text: &str) -> Option<String> {
    // 1. Only detached labels qualify.
    if !is_detached_head_label(Some(text)) {
        return None;
    }
    // 2. `.` of the regex never matches a line break.
    if text.contains('\n') || text.contains('\r') {
        return None;
    }
    // 3. Must be `( ... )` with a space inside.
    let inner = text.strip_prefix('(')?.strip_suffix(')')?;
    let space = inner.rfind(' ')?;
    Some(inner[space + 1..].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/domain/rules/detached-head.test.ts
    #[test]
    fn recognizes_detached_labels() {
        for label in [
            "(no branch)",
            "(detached from origin/main)",
            "(HEAD detached at abc1234)",
        ] {
            assert!(is_detached_head_label(Some(label)), "{label}");
        }
    }

    #[test]
    fn rejects_real_branch_names() {
        assert!(!is_detached_head_label(Some("main")));
        assert!(!is_detached_head_label(None));
    }

    #[test]
    fn sha_from_detached_at() {
        assert_eq!(
            try_parse_detached_head_sha("(HEAD detached at abc1234)").as_deref(),
            Some("abc1234")
        );
    }

    #[test]
    fn sha_from_detached_from() {
        assert_eq!(
            try_parse_detached_head_sha("(detached from origin/main abc1234)").as_deref(),
            Some("abc1234")
        );
    }

    #[test]
    fn non_detached_is_none() {
        assert_eq!(try_parse_detached_head_sha("main"), None);
    }

    // Edge: a label without a closing parenthesis or with a line break yields nothing.
    #[test]
    fn malformed_labels_yield_none() {
        assert_eq!(try_parse_detached_head_sha("(HEAD detached at abc"), None);
        assert_eq!(try_parse_detached_head_sha("(HEAD detached at a\nb)"), None);
    }
}
