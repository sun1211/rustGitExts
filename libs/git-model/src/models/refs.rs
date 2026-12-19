//! Git refs. Ported: $SRC packages/core/src/domain/models/refs.ts (Original: GitRef).

use crate::primitives::ObjectId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The kind of a ref, determined from its `refs/...` prefix (Original: GitRefType).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RefKind {
    Head,
    Remote,
    Tag,
    Stash,
    Bisect,
    BisectGood,
    BisectBad,
    Other,
}

const REFS_HEADS_PREFIX: &str = "refs/heads/";
const REFS_REMOTES_PREFIX: &str = "refs/remotes/";
const REFS_TAGS_PREFIX: &str = "refs/tags/";
const REFS_STASH_PREFIX: &str = "refs/stash";
const REFS_BISECT_GOOD_PREFIX: &str = "refs/bisect/good";
const REFS_BISECT_BAD_PREFIX: &str = "refs/bisect/bad";
const REFS_BISECT_PREFIX: &str = "refs/bisect/";
const TAG_DEREFERENCE_SUFFIX: &str = "^{}";

/// Splits `for-each-ref --contains` names into local branches, remote-tracking branches and tags (short names). Pure.
pub fn split_containing(names: &[String]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let strip = |prefix: &str, keep: &dyn Fn(&str) -> bool| -> Vec<String> {
        names
            .iter()
            .filter(|n| n.starts_with(prefix) && keep(n))
            .map(|n| n[prefix.len()..].to_owned())
            .collect()
    };
    (
        strip(REFS_HEADS_PREFIX, &|_| true),
        // 1. `origin/HEAD` is a symbolic alias of another remote branch, not a branch worth listing.
        strip(REFS_REMOTES_PREFIX, &|n| !n.ends_with("/HEAD")),
        strip(REFS_TAGS_PREFIX, &|_| true),
    )
}

/// A single git ref (branch, remote branch, tag, stash, or bisect marker). Original: `GitRef`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitRef {
    pub object_id: ObjectId,
    pub complete_name: String,
    pub name: String,
    pub kind: RefKind,
    /// The remote name this ref belongs to, for `kind == Remote`; empty otherwise.
    pub remote: String,
    /// True for a tag's peeled (`^{}`) dereference entry from `for-each-ref` / `show-ref`.
    pub is_dereference: bool,
}

/// Classifies a ref by its `refs/...` prefix (Original: GitRef.DetermineType).
pub fn determine_ref_kind(complete_name: &str) -> RefKind {
    // 1. Order matters: the specific bisect prefixes must be tested before the generic one.
    if complete_name.starts_with(REFS_HEADS_PREFIX) {
        RefKind::Head
    } else if complete_name.starts_with(REFS_TAGS_PREFIX) {
        RefKind::Tag
    } else if complete_name.starts_with(REFS_REMOTES_PREFIX) {
        RefKind::Remote
    } else if complete_name.starts_with(REFS_STASH_PREFIX) {
        RefKind::Stash
    } else if complete_name.starts_with(REFS_BISECT_GOOD_PREFIX) {
        RefKind::BisectGood
    } else if complete_name.starts_with(REFS_BISECT_BAD_PREFIX) {
        RefKind::BisectBad
    } else if complete_name.starts_with(REFS_BISECT_PREFIX) {
        RefKind::Bisect
    } else {
        RefKind::Other
    }
}

/// Strips the `refs/heads|remotes|tags/` prefix (and a tag's `^{}` suffix) to get the display name.
pub fn parse_ref_name(complete_name: &str) -> String {
    let kind = determine_ref_kind(complete_name);
    let is_dereference = kind == RefKind::Tag && complete_name.ends_with(TAG_DEREFERENCE_SUFFIX);
    parse_ref_name_for_kind(complete_name, kind, is_dereference)
}

fn parse_ref_name_for_kind(complete_name: &str, kind: RefKind, is_dereference: bool) -> String {
    let name = match kind {
        RefKind::Head => &complete_name[REFS_HEADS_PREFIX.len()..],
        RefKind::Remote => &complete_name[REFS_REMOTES_PREFIX.len()..],
        RefKind::Tag => {
            // A dereferenced tag entry (`refs/tags/v1^{}`) points at the same tag name.
            let end = complete_name.len()
                - if is_dereference {
                    TAG_DEREFERENCE_SUFFIX.len()
                } else {
                    0
                };
            &complete_name[REFS_TAGS_PREFIX.len()..end]
        }
        // Why: stash and bisect refs show what follows the first `refs/`.
        _ => complete_name
            .find("refs/")
            .map_or("", |i| &complete_name[i + "refs/".len()..]),
    };
    // Nothing after the prefix (a malformed or bare "refs/heads/" entry) → fall back to the full name.
    if name.is_empty() {
        complete_name.to_string()
    } else {
        name.to_string()
    }
}

/// For a remote branch, strips the leading `<remote>/` from `name` (`origin/main` → `main`).
/// Returns `name` unchanged for local refs (Original: GitRef.ComputeLocalName).
pub fn compute_local_ref_name(is_remote: bool, remote: &str, name: &str) -> String {
    // 1. Only remote refs with a non-empty remote and a longer name are stripped.
    if !is_remote || remote.is_empty() || name.len() <= remote.len() {
        return name.to_string();
    }
    // 2. The name must be exactly `<remote>/...`.
    if name.as_bytes()[remote.len()] != b'/' || !name.starts_with(remote) {
        return name.to_string();
    }
    name[remote.len() + 1..].to_string()
}

/// Builds a [`GitRef`] from a `for-each-ref` record (object id + complete ref name).
pub fn create_git_ref(object_id: ObjectId, complete_name: &str, remote: &str) -> GitRef {
    let kind = determine_ref_kind(complete_name);
    let is_dereference = complete_name.ends_with(TAG_DEREFERENCE_SUFFIX);
    GitRef {
        object_id,
        complete_name: complete_name.to_string(),
        name: parse_ref_name_for_kind(complete_name, kind, is_dereference && kind == RefKind::Tag),
        kind,
        remote: remote.to_string(),
        is_dereference,
    }
}

impl GitRef {
    pub fn is_head(&self) -> bool {
        self.kind == RefKind::Head
    }
    pub fn is_remote(&self) -> bool {
        self.kind == RefKind::Remote
    }
    pub fn is_tag(&self) -> bool {
        self.kind == RefKind::Tag
    }
    pub fn is_stash(&self) -> bool {
        self.kind == RefKind::Stash
    }
    /// The ref's `LocalName` (Original: GitRef.LocalName).
    pub fn local_name(&self) -> String {
        compute_local_ref_name(self.is_remote(), &self.remote, &self.name)
    }
}

/// Every ref `name` shared by two or more refs in the list (ambiguous for lookup by name).
pub fn get_ambiguous_ref_names(refs: &[GitRef]) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut ambiguous = BTreeSet::new();
    for r in refs {
        // 1. A name already seen once becomes ambiguous.
        if !seen.insert(r.name.clone()) {
            ambiguous.insert(r.name.clone());
        }
    }
    ambiguous
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::parse_object_id;

    fn id(c: &str) -> ObjectId {
        parse_object_id(&c.repeat(40)).unwrap()
    }

    // Ported: $SRC test/domain/models/refs.test.ts
    #[test]
    fn determine_ref_kind_table() {
        let cases = [
            ("refs/heads/main", RefKind::Head),
            ("refs/remotes/origin/main", RefKind::Remote),
            ("refs/tags/v1.0.0", RefKind::Tag),
            ("refs/stash", RefKind::Stash),
            ("refs/bisect/good-abc", RefKind::BisectGood),
            ("refs/bisect/bad", RefKind::BisectBad),
            ("refs/bisect/abc", RefKind::Bisect),
            ("refs/notes/commits", RefKind::Other),
        ];
        for (name, kind) in cases {
            assert_eq!(determine_ref_kind(name), kind, "{name}");
        }
    }

    #[test]
    fn parse_ref_name_strips_prefixes() {
        assert_eq!(parse_ref_name("refs/heads/feature/x"), "feature/x");
        assert_eq!(parse_ref_name("refs/tags/v1.0.0^{}"), "v1.0.0");
        assert_eq!(parse_ref_name("refs/tags/v1.0.0"), "v1.0.0");
        assert_eq!(parse_ref_name("refs/remotes/origin/main"), "origin/main");
    }

    #[test]
    fn compute_local_ref_name_cases() {
        assert_eq!(compute_local_ref_name(true, "origin", "origin/main"), "main");
        assert_eq!(compute_local_ref_name(false, "", "main"), "main");
        assert_eq!(
            compute_local_ref_name(true, "origin", "upstream/main"),
            "upstream/main"
        );
    }

    #[test]
    fn create_git_ref_remote() {
        let r = create_git_ref(id("a"), "refs/remotes/origin/main", "origin");
        assert_eq!(r.kind, RefKind::Remote);
        assert_eq!(r.name, "origin/main");
        assert_eq!(r.local_name(), "main");
    }

    #[test]
    fn create_git_ref_marks_dereference() {
        let r = create_git_ref(id("b"), "refs/tags/v1^{}", "");
        assert!(r.is_dereference);
        assert_eq!(r.name, "v1");
    }

    #[test]
    fn ambiguous_names_none_when_names_differ() {
        let refs = [
            create_git_ref(id("c"), "refs/heads/main", ""),
            create_git_ref(id("c"), "refs/remotes/origin/main", "origin"),
            create_git_ref(id("c"), "refs/tags/v1", ""),
        ];
        assert!(get_ambiguous_ref_names(&refs).is_empty());
    }

    #[test]
    fn ambiguous_names_flags_a_real_collision() {
        let refs = [
            create_git_ref(id("d"), "refs/heads/main", ""),
            create_git_ref(id("d"), "refs/heads/main", ""),
        ];
        assert!(get_ambiguous_ref_names(&refs).contains("main"));
    }

    // Edge: a bare prefix falls back to the full name; unicode and option-looking names survive.
    #[test]
    fn ref_name_edge_cases() {
        assert_eq!(parse_ref_name("refs/heads/"), "refs/heads/");
        assert_eq!(parse_ref_name("refs/heads/功能/-x"), "功能/-x");
        assert_eq!(parse_ref_name(""), "");
    }
}
