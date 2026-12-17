//! L1 library repo-model: repository history, repository ids, "create repository" targets, why a repository changed,
//! structural equality of plain data and the interactive-rebase todo list.
//!
//! Ported from `$SRC` `packages/core/src/features/{repo-history,repo-id,repository-target,repo-changed,data,rebase-todo}`.
//! Everything here is pure: no file system, no clock (callers pass `now`), no logging.

pub mod history;
pub mod reasons;
pub mod rebase_todo;
pub mod repo_id;
pub mod repository_target;
pub mod same_data;
pub mod text;
