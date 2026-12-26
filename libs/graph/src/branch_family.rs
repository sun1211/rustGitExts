//! Branch-family classification (architect §4.3 `features/graph`): groups a branch name by its conventional prefix
//! (`feature/*`, `hotfix/*`, ...) so the graph and ref badges give every branch of the same kind the same colour.
//! Not part of the original app: a deliberate deviation ($SRC docs/design/mac-refresh/branch-colors.html).
//! Ported: $SRC packages/core/src/features/graph/branch-family.ts.

/// A conventional branch kind. The order of [`BRANCH_FAMILIES`] is the graph's family colour-slot index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BranchFamily {
    Main,
    Develop,
    Feature,
    Release,
    Hotfix,
    Bugfix,
    Chore,
    Refactor,
    Docs,
}

/// Stable order: also the graph's family colour-slot index and the tokens' family key order.
pub const BRANCH_FAMILIES: [BranchFamily; 9] = [
    BranchFamily::Main,
    BranchFamily::Develop,
    BranchFamily::Feature,
    BranchFamily::Release,
    BranchFamily::Hotfix,
    BranchFamily::Bugfix,
    BranchFamily::Chore,
    BranchFamily::Refactor,
    BranchFamily::Docs,
];

impl BranchFamily {
    /// The position in [`BRANCH_FAMILIES`].
    pub fn index(self) -> usize {
        BRANCH_FAMILIES.iter().position(|f| *f == self).unwrap_or(0)
    }

    /// The lower-case key `$SRC` uses.
    pub fn key(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Develop => "develop",
            Self::Feature => "feature",
            Self::Release => "release",
            Self::Hotfix => "hotfix",
            Self::Bugfix => "bugfix",
            Self::Chore => "chore",
            Self::Refactor => "refactor",
            Self::Docs => "docs",
        }
    }
}

/// Classifies a branch's short name (not `refs/heads/...`) by its conventional prefix; `None` when it matches none.
/// Checked in family order, the first match wins. `main`/`develop` match the exact name; the others a `prefix/`.
pub fn classify_branch_family(branch_name: &str) -> Option<BranchFamily> {
    // 1. Exact names first (`^(main|master)$`, `^(develop|dev)$`).
    if matches!(branch_name, "main" | "master") {
        return Some(BranchFamily::Main);
    }
    if matches!(branch_name, "develop" | "dev") {
        return Some(BranchFamily::Develop);
    }
    // 2. Then the `prefix/` conventions; `bugfix` also covers the shorter `fix/`.
    let prefixes: [(&[&str], BranchFamily); 7] = [
        (&["feature/"], BranchFamily::Feature),
        (&["release/"], BranchFamily::Release),
        (&["hotfix/"], BranchFamily::Hotfix),
        (&["bugfix/", "fix/"], BranchFamily::Bugfix),
        (&["chore/"], BranchFamily::Chore),
        (&["refactor/"], BranchFamily::Refactor),
        (&["docs/"], BranchFamily::Docs),
    ];
    prefixes
        .iter()
        .find(|(starts, _)| starts.iter().any(|p| branch_name.starts_with(p)))
        .map(|(_, family)| *family)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ported: $SRC test/features/graph/branch-family.test.ts
    #[test]
    fn graph_branch_family_classifies_each_conventional_name() {
        let cases = [
            ("main", "main"),
            ("master", "main"),
            ("develop", "develop"),
            ("dev", "develop"),
            ("feature/login", "feature"),
            ("release/v2.1", "release"),
            ("hotfix/auth", "hotfix"),
            ("bugfix/crash", "bugfix"),
            ("fix/crash", "bugfix"),
            ("chore/deps", "chore"),
            ("refactor/api", "refactor"),
            ("docs/setup", "docs"),
        ];
        for (name, family) in cases {
            assert_eq!(
                classify_branch_family(name).map(BranchFamily::key),
                Some(family),
                "{name}"
            );
        }
    }

    #[test]
    fn graph_branch_family_returns_none_for_a_name_matching_no_known_prefix() {
        assert_eq!(classify_branch_family("spike/try-something"), None);
    }

    #[test]
    fn graph_branch_family_requires_the_exact_name_for_main_and_develop_not_just_a_prefix() {
        assert_eq!(classify_branch_family("maintenance"), None);
        assert_eq!(classify_branch_family("developer-notes"), None);
    }

    // Edge: the colour-slot index follows the family order, and an empty name matches nothing.
    #[test]
    fn graph_branch_family_edge_index_order_and_empty_name() {
        assert_eq!(BranchFamily::Feature.index(), 2);
        assert_eq!(BranchFamily::Docs.index(), 8);
        assert_eq!(classify_branch_family(""), None);
        assert_eq!(classify_branch_family("feature"), None);
    }
}
