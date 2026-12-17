//! Repository watching (P2-09): `.git` path rules, ignored folders, the working-tree watchers and the `.git` watcher.

pub mod backend;
pub mod git_dir;
pub mod git_paths;
pub mod ignored_folders;
pub mod native;
pub mod polling;
