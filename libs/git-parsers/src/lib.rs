//! L1 library `git-parsers`: turns raw git output BYTES into the `git-model` types. Pure: no I/O, never panics
//! (every parser accepts arbitrary bytes). Ported: $SRC packages/core/src/git/parsers/*.
//!
//! Bytes vs text: the originals parse already-decoded text. Here every parser takes `&[u8]` and decodes it ONCE
//! with [`text::decode`] (UTF-8, invalid sequences become U+FFFD), so a path in a legacy encoding degrades to a
//! readable name instead of failing the whole listing.

pub mod branch_tracking;
pub mod config;
pub mod log;
pub mod refs;
pub mod status;
pub mod submodule;
pub mod text;
pub mod tree;
pub mod worktree;

pub use branch_tracking::parse_branch_tracking;
pub use config::{get_last_config_value, parse_config_list_output, GitConfigEntry};
pub use log::{parse_log_output, parse_log_record, parse_stash_list_output};
pub use refs::parse_for_each_ref_output;
pub use status::parse_status_porcelain_v2;
pub use submodule::{parse_gitmodules_urls, parse_submodule_status_output};
pub use tree::{
    parse_ls_files_stage_output, parse_ls_tree_output, StagedFileEntry, TreeEntry, TreeEntryKind,
};
pub use worktree::parse_worktree_list_output;
