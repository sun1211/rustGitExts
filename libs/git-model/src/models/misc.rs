//! Small models: remote, submodule, worktree, stash, blame, conflict, gpg.
//! Ported: $SRC packages/core/src/domain/models/{remote,submodule,stash,blame,conflict,gpg}.ts.

use crate::primitives::{ObjectId, RelativePath};
use serde::{Deserialize, Serialize};

/// A configured git remote (Original: `Remote` model backing `git remote -v`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub name: String,
    pub fetch_url: String,
    /// `None` when the remote has no distinct push URL (the fetch URL is used for both).
    pub push_url: Option<String>,
    /// Colour the user gave this remote's branch labels (`remote.<name>.color`, `#rrggbb`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// How many commits the current branch is ahead / behind its upstream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AheadBehind {
    pub ahead: u32,
    pub behind: u32,
}

/// A local branch's upstream and how far it has diverged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchTracking {
    /// Short local branch name, e.g. `feature/x`.
    pub name: String,
    /// Short upstream name (`origin/main`), or `None` when the branch tracks nothing.
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// The configured upstream no longer exists on the remote.
    pub is_upstream_gone: bool,
}

/// Status of a submodule as reported by `git submodule status` (prefix `-`, `+`, `U`, none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SubmoduleState {
    NotInitialized,
    UpToDate,
    DifferentCommit,
    MergeConflicts,
}

/// A submodule entry from `.gitmodules` plus its live status.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Submodule {
    pub name: String,
    pub path: RelativePath,
    pub url: Option<String>,
    pub state: SubmoduleState,
    pub commit_id: ObjectId,
    /// The commit the superproject expects, when it differs from `commit_id`.
    pub expected_commit_id: Option<ObjectId>,
    /// The submodule's own working tree has uncommitted changes.
    pub is_dirty: bool,
}

/// A `git worktree list` entry (Original: `Worktree`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: String,
    pub head_object_id: Option<ObjectId>,
    pub branch: Option<String>,
    pub is_bare: bool,
    pub is_detached: bool,
    pub is_locked: bool,
    pub lock_reason: Option<String>,
    pub is_prunable: bool,
    pub prune_reason: Option<String>,
}

/// A `git stash list` entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stash {
    pub index: u32,
    /// e.g. `stash@{0}`.
    pub reflog_selector: String,
    pub message: String,
    pub object_id: ObjectId,
}

/// One line of `git blame --porcelain` output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlameLine {
    pub object_id: ObjectId,
    pub original_line_number: u32,
    pub final_line_number: u32,
    pub author: String,
    pub author_mail: String,
    /// Unix seconds.
    pub author_time: i64,
    pub author_time_zone: String,
    pub summary: String,
    /// The synthetic boundary commit `git blame` reports past a shallow clone's root.
    pub is_boundary: bool,
    pub content: String,
}

/// One side of a 3-way merge conflict, from an index stage 1/2/3 entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictedFile {
    pub object_id: ObjectId,
    /// Octal file mode text, e.g. `100644`.
    pub mode: String,
}

/// One unresolved conflict. `base` is stage 1; `local` / `remote` are stages 2 / 3; any can be missing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Conflict {
    pub filename: RelativePath,
    pub base: Option<ConflictedFile>,
    pub local: Option<ConflictedFile>,
    pub remote: Option<ConflictedFile>,
}

impl Conflict {
    /// True when the common ancestor (stage 1) exists.
    pub fn has_base(&self) -> bool {
        self.base.is_some()
    }
}

/// GPG signature verification status for a commit / tag (`%G?` in `git log`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GpgSignatureStatus {
    Good,
    Bad,
    UnknownKey,
    ExpiredSignature,
    ExpiredKey,
    RevokedKey,
    Error,
    NoSignature,
}

/// Signature details of one commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpgInfo {
    pub status: GpgSignatureStatus,
    pub signer_name: Option<String>,
    pub signer_key: Option<String>,
}

/// Maps git's single-letter `%G?` code to a [`GpgSignatureStatus`]; unknown codes mean no signature.
pub fn parse_gpg_signature_status_code(code: &str) -> GpgSignatureStatus {
    match code {
        "G" => GpgSignatureStatus::Good,
        "B" => GpgSignatureStatus::Bad,
        "U" => GpgSignatureStatus::UnknownKey,
        "X" => GpgSignatureStatus::ExpiredSignature,
        "Y" => GpgSignatureStatus::ExpiredKey,
        "R" => GpgSignatureStatus::RevokedKey,
        "E" => GpgSignatureStatus::Error,
        _ => GpgSignatureStatus::NoSignature,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::{parse_object_id, to_relative_path};

    #[test]
    fn gpg_codes_map_to_named_states() {
        let table = [
            ("G", GpgSignatureStatus::Good),
            ("B", GpgSignatureStatus::Bad),
            ("U", GpgSignatureStatus::UnknownKey),
            ("X", GpgSignatureStatus::ExpiredSignature),
            ("Y", GpgSignatureStatus::ExpiredKey),
            ("R", GpgSignatureStatus::RevokedKey),
            ("E", GpgSignatureStatus::Error),
            ("N", GpgSignatureStatus::NoSignature),
        ];
        for (code, expected) in table {
            assert_eq!(parse_gpg_signature_status_code(code), expected, "{code}");
        }
    }

    // Edge: empty and unknown codes fall back to "no signature".
    #[test]
    fn gpg_unknown_code_is_no_signature() {
        assert_eq!(
            parse_gpg_signature_status_code(""),
            GpgSignatureStatus::NoSignature
        );
        assert_eq!(
            parse_gpg_signature_status_code("?"),
            GpgSignatureStatus::NoSignature
        );
    }

    #[test]
    fn conflict_base_presence() {
        let file = ConflictedFile {
            object_id: parse_object_id(&"a".repeat(40)).unwrap(),
            mode: "100644".into(),
        };
        let c = Conflict {
            filename: to_relative_path("a"),
            base: Some(file),
            local: None,
            remote: None,
        };
        assert!(c.has_base());
        let d = Conflict { base: None, ..c };
        assert!(!d.has_base());
    }

    // Edge: the optional colour is omitted from JSON when absent, as in $SRC.
    #[test]
    fn remote_color_omitted_when_none() {
        let r = Remote {
            name: "origin".into(),
            fetch_url: "u".into(),
            push_url: None,
            color: None,
        };
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"name":"origin","fetchUrl":"u","pushUrl":null}"#
        );
    }
}
