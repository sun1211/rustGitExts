//! L1 library `git-model`: the plain data types and rules every other git library shares.
//! Ported: $SRC packages/core/src/domain/** and src/errors/index.ts.

pub mod errors;
pub mod models;
pub mod platform;
pub mod primitives;
pub mod rules;

pub use errors::*;
pub use models::*;
pub use platform::*;
pub use primitives::*;
pub use rules::*;
