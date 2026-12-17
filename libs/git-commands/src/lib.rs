//! L1 library `git-commands`: builds argv for every git call. Never spawns anything.
//! Ported: $SRC packages/core/src/git/{args,commands,formats,version}.

pub mod args;
pub mod command;

pub use command::{mutate_command, read_command, remote_command, GitCommand, GitCommandKind};
