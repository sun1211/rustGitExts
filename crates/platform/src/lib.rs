//! L1 platform: one module per platform trait (ARCHITECTURE section 7.4), the native implementations and the fakes.
//!
//! This crate (with `apps/gitext`) is the only place allowed to start processes, touch the OS or use `unsafe`.
//! Ported from `$SRC` `packages/node/src/*` (P2-07 to P2-10).

pub mod askpass;
pub mod clock_log;
pub mod file_system;
pub mod git_discovery;
pub mod git_runner;
pub mod js_path;
pub mod key_value_store;
pub mod launcher;
pub mod paths;
pub mod repository_scanner;
pub mod text_codec;
pub mod watch;

pub use askpass::{
    run_askpass_client, start_askpass_session, start_askpass_session_with_timeout, AskpassSession, OnPrompt,
    ENV_PORT, ENV_TOKEN,
};
pub use clock_log::{Clock, FileLogSink, LogEntry, LogLevel, LogSink, SystemClock};
pub use file_system::{write_atomic, write_atomic_with, FileStat, FileSystem, StdFileSystem};
pub use git_discovery::{
    discover_git, discover_system_git, resolve_direct_git, windows_path_prepend_for, DiscoveredGit,
    DiscoveryDeps, DiscoveryPlatform, SystemDiscoveryDeps,
};
pub use git_runner::StdGitRunner;
pub use key_value_store::{JsonFileStore, KeyValueStore};
pub use launcher::{LaunchKind, LaunchRequest, LaunchResult, Launcher, StdLauncher, SUPPORTED_KINDS};
pub use paths::Paths;
pub use repository_scanner::{
    scan_repositories, FoundRepository, ScanCancelled, ScanLimit, ScanOptions, ScanResult,
    DEFAULT_IGNORED_FOLDERS, SCAN_DEFAULT_MAX_DEPTH,
};
pub use text_codec::{EncodingRsCodec, TextCodec, TextCodecError};
pub use watch::backend::{native_watch_fn, WatchFn, WatchHandle, WatchOpenError, WatchSignal, WatchSink};
pub use watch::git_dir::{watch_git_dirs, GitDirWatcher, GitDirWatcherOptions, OnChange};
pub use watch::git_paths::{
    classify_git_path, is_under_ignored_path, resolve_git_dirs, strongest_reason, top_level_folder_names,
    GitDirs,
};
pub use watch::ignored_folders::{IgnoredFolders, IgnoredFoldersOptions, IGNORED_FOLDERS_RELOAD};
pub use watch::native::NativeFileWatcher;
pub use watch::polling::{watch_by_polling, FsEvent, FsEventKind, FsListener, WatchGuard, WatchOptions};
