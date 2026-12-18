//! L1 library `git-commands`: builds argv for every git call. Never spawns anything.
//! Ported: $SRC packages/core/src/git/{args,commands,formats,version}.

pub mod args;
pub mod command;
pub mod commands;
pub mod formats;
pub mod operation;
pub mod version;

pub use command::{mutate_command, read_command, remote_command, GitCommand, GitCommandKind};
