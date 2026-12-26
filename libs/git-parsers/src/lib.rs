//! L1 library `git-parsers`: turns raw git output BYTES into the `git-model` types. Pure: no I/O, never panics
//! (every parser accepts arbitrary bytes). Ported: $SRC packages/core/src/git/parsers/*.
//!
//! Bytes vs text: the originals parse already-decoded text. Here every parser takes `&[u8]` and decodes it ONCE
//! with [`text::decode`] (UTF-8, invalid sequences become U+FFFD), so a path in a legacy encoding degrades to a
//! readable name instead of failing the whole listing.

pub mod blame;
pub mod branch_tracking;
pub mod config;
pub mod credential;
pub mod diff;
pub mod fsck;
pub mod grep;
pub mod ignored_directories;
pub mod log;
pub mod progress;
pub mod reflog;
pub mod refs;
pub mod status;
pub mod submodule;
pub mod text;
pub mod tree;
pub mod worktree;

pub use blame::parse_blame_porcelain;
pub use branch_tracking::parse_branch_tracking;
pub use config::{get_last_config_value, parse_config_list_output, GitConfigEntry};
pub use credential::{
    build_credential_input, is_authentication_failure, parse_credential_output, FilledCredential,
};
pub use diff::{parse_diff_name_status, parse_diff_numstat, DiffNumstatEntry};
pub use fsck::{parse_fsck_output, FsckObject, FsckObjectType, FsckState};
pub use grep::{parse_grep_output, GrepMatch};
pub use ignored_directories::{parse_ignored_directories, MAX_IGNORED_DIRECTORIES};
pub use log::{parse_log_output, parse_log_record, parse_stash_list_output};
pub use progress::{condense_progress_output, find_latest_progress, parse_git_progress_line, GitProgress};
pub use reflog::{parse_reflog_output, ReflogEntry};
pub use refs::parse_for_each_ref_output;
pub use status::parse_status_porcelain_v2;
pub use submodule::{parse_gitmodules_urls, parse_submodule_status_output};
pub use tree::{
    parse_ls_files_stage_output, parse_ls_tree_output, StagedFileEntry, TreeEntry, TreeEntryKind,
};
pub use worktree::parse_worktree_list_output;
