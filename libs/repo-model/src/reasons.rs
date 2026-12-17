//! Why a repository changed, and what each reason can affect. One place says which part of a repository each reason
//! can have touched, so a service or query reloads only when its answer can differ.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// - `Operation`: a GitExt operation (commit, checkout, fetch, ...) finished.
/// - `Watcher`: HEAD, a ref, the stash or a repository-state marker changed outside GitExt.
/// - `Worktree`: only working-tree files or the index changed; history and refs are untouched.
/// - `Config`: `.git/config`, `.gitmodules` or the linked-worktree list changed; never commits.
/// - `Focus` / `Manual`: the user asked (window focus after a missed event, Refresh): anything may differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepoChangedReason {
    Operation,
    Watcher,
    Worktree,
    Config,
    Focus,
    Manual,
}

/// What a reason can have changed. `Explicit` means "the user or an operation asked: reload everything".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepoDependency {
    History,
    Worktree,
    Config,
    Explicit,
}

/// Every reason, in the order `$SRC` lists them.
pub const ALL_REASONS: [RepoChangedReason; 6] = [
    RepoChangedReason::Operation,
    RepoChangedReason::Watcher,
    RepoChangedReason::Worktree,
    RepoChangedReason::Config,
    RepoChangedReason::Focus,
    RepoChangedReason::Manual,
];

/// The part of a repository `reason` can have changed.
pub fn dependency_of(reason: RepoChangedReason) -> RepoDependency {
    match reason {
        RepoChangedReason::Worktree => RepoDependency::Worktree,
        RepoChangedReason::Config => RepoDependency::Config,
        RepoChangedReason::Watcher => RepoDependency::History,
        RepoChangedReason::Operation | RepoChangedReason::Focus | RepoChangedReason::Manual => {
            RepoDependency::Explicit
        }
    }
}

/// True when commits, refs or the stash may have changed. False for `Worktree` and `Config`.
pub fn is_history_affecting(reason: RepoChangedReason) -> bool {
    !matches!(reason, RepoChangedReason::Worktree | RepoChangedReason::Config)
}

/// Narrows an untyped event payload's `reason` (it crossed a wire) to a known reason, or `None`.
pub fn to_repo_changed_reason(value: &Value) -> Option<RepoChangedReason> {
    // 1. Only a string can name a reason
    let name = value.as_str()?;
    // 2. Exact, case-sensitive match against the six known names
    ALL_REASONS
        .into_iter()
        .find(|reason| serde_json::to_value(reason).ok().as_ref().and_then(Value::as_str) == Some(name))
}
