//! L1 platform: one module per platform trait (ARCHITECTURE section 7.4), the native implementations and the fakes.
//!
//! This crate (with `apps/gitext`) is the only place allowed to start processes, touch the OS or use `unsafe`.
//! Ported from `$SRC` `packages/node/src/*` (P2-07 to P2-10).

pub mod clock_log;
pub mod file_system;
pub mod git_discovery;
pub mod git_runner;
pub mod js_path;
pub mod key_value_store;
pub mod paths;
pub mod text_codec;

pub use clock_log::{Clock, FileLogSink, LogEntry, LogLevel, LogSink, SystemClock};
pub use file_system::{write_atomic, write_atomic_with, FileStat, FileSystem, StdFileSystem};
pub use git_discovery::{
    discover_git, discover_system_git, resolve_direct_git, windows_path_prepend_for, DiscoveredGit,
    DiscoveryDeps, DiscoveryPlatform, SystemDiscoveryDeps,
};
pub use git_runner::StdGitRunner;
pub use key_value_store::{JsonFileStore, KeyValueStore};
pub use paths::Paths;
pub use text_codec::{EncodingRsCodec, TextCodec, TextCodecError};
