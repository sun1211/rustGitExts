//! Domain rules (Ported: $SRC packages/core/src/domain/rules/*).

pub mod branch_name;
pub mod detached_head;
pub mod pathspec;
pub mod repo_state_gating;

pub use branch_name::*;
pub use detached_head::*;
pub use pathspec::*;
pub use repo_state_gating::*;
