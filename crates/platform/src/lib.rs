//! L1 platform: one module per platform trait (ARCHITECTURE section 7.4), the native implementations and the fakes.
//!
//! This crate (with `apps/gitext`) is the only place allowed to start processes, touch the OS or use `unsafe`.
//! Ported from `$SRC` `packages/node/src/*` (P2-07 to P2-10).

pub mod askpass;
pub mod clock_log;
pub mod credentials;
pub mod displays;
pub mod file_system;
pub mod git_discovery;
pub mod git_late;
pub mod git_runner;
pub mod http_client;
pub mod js_path;
pub mod key_value_store;
pub mod launcher;
pub mod linux_os;
pub mod mac_os;
pub mod memory;
pub mod native;
pub mod paths;
mod process;
pub mod repo_watch;
pub mod repository_scanner;
pub mod secure_store;
pub mod single_instance;
pub mod text_codec;
pub mod watch;
#[cfg(windows)]
pub mod windows_os;

pub use askpass::{
    run_askpass_client, start_askpass_session, start_askpass_session_with_timeout, AskpassSession, OnPrompt,
    ENV_PORT, ENV_TOKEN,
};
pub use clock_log::{Clock, FileLogSink, LogEntry, LogLevel, LogSink, SystemClock};
pub use credentials::{AskpassSetup, CredentialBroker, Notifier, PromptNotice};
pub use displays::displays;
pub use file_system::{write_atomic, write_atomic_with, FileStat, FileSystem, StdFileSystem};
pub use git_discovery::{
    discover_git, discover_system_git, resolve_direct_git, windows_path_prepend_for, DiscoveredGit,
    DiscoveryDeps, DiscoveryPlatform, SystemDiscoveryDeps,
};
pub use git_late::LateGitRunner;
pub use git_runner::StdGitRunner;
pub use http_client::{
    HttpClient, HttpError, HttpLimits, HttpMethod, HttpRequest, HttpResponse, UreqHttpClient,
};
pub use key_value_store::{JsonFileStore, KeyValueStore};
pub use launcher::{LaunchKind, LaunchRequest, LaunchResult, Launcher, StdLauncher, SUPPORTED_KINDS};
pub use linux_os::LinuxOsIntegration;
pub use mac_os::MacOsIntegration;
pub use memory::{return_free_memory, share_one_store};
pub use native::{
    Dialogs, NativeMenu, NativeMenuItem, OnMenuCommand, OsIntegration, SystemColors, Unsupported,
    UnsupportedPlatform,
};
pub use paths::{is_wsl, Paths};
pub use repo_watch::{
    native_repo_watch_starter, LoadIgnoredFolders, OnRepoChange, RepoWatch, RepoWatchStarter,
};
pub use repository_scanner::{
    scan_repositories, FoundRepository, ScanCancelled, ScanLimit, ScanOptions, ScanResult,
    DEFAULT_IGNORED_FOLDERS, SCAN_DEFAULT_MAX_DEPTH,
};
pub use secure_store::{KeyringSecureStore, MemorySecureStore, SecureStore, SecureStoreError};
pub use single_instance::{
    acquire as acquire_single_instance,
    acquire_with_read_timeout as acquire_single_instance_with_read_timeout, forward_to_primary, Acquired,
    OnSecondInstance, PrimaryInstance,
};
pub use text_codec::{EncodingRsCodec, TextCodec, TextCodecError};
pub use watch::backend::{native_watch_fn, WatchFn, WatchHandle, WatchOpenError, WatchSignal, WatchSink};
pub use watch::git_dir::OnFallback;
pub use watch::git_dir::{watch_git_dirs, GitDirWatcher, GitDirWatcherOptions, OnChange};
pub use watch::git_paths::{
    classify_git_path, is_under_ignored_path, resolve_git_dirs, strongest_reason, top_level_folder_names,
    GitDirs,
};
pub use watch::ignored_folders::{IgnoredFolders, IgnoredFoldersOptions, IGNORED_FOLDERS_RELOAD};
pub use watch::native::NativeFileWatcher;
pub use watch::polling::{watch_by_polling, FsEvent, FsEventKind, FsListener, WatchGuard, WatchOptions};
#[cfg(windows)]
pub use windows_os::WindowsOsIntegration;
