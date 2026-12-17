//! Argument building and path helpers (Ported: $SRC packages/core/src/git/args/*).

mod builder;
mod path_utils;

pub(crate) use builder::js_trim;
pub use builder::*;
pub use path_utils::*;
