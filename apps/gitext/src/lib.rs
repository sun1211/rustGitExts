//! The composition root: builds the kernel with real platform pieces and decides what the process is for.

pub mod cli;
pub mod compose;
pub mod dialogs;

/// Test hooks: exist only in e2e builds (`cargo xtask ci` checks the release build has none).
#[cfg(feature = "e2e")]
pub mod e2e;

pub mod intents;
pub mod session;
