//! One watch per open repository: external changes (an editor, a terminal `git commit`, a `git fetch`) become
//! [`RepoChangedReason`]s without the user pressing Refresh.
//! Ported: `$SRC` `apps/desktop/src/main/repo-watcher.ts` (`watchRepoForChanges`) without the debounce, the pause and
//! the "strongest reason wins" merge: those are decisions about *when* to tell the app, so the `status` feature owns
//! them (on the kernel clock, where tests control time). This type only reports what the OS saw.
//!
//! - The working tree: [`NativeFileWatcher`]; a batch is `Worktree`, or `Config` when it touches `.gitmodules`.
//! - The git dir: [`watch_git_dirs`], which classifies each change as `Watcher`, `Config` or `Worktree`.
//! - Folders git ignores are skipped (a build writes thousands of files there); the list is read in the background
//!   after start and again when `.gitignore` / `info/exclude` changes or a new top-level folder appears.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use gx_repo_model::reasons::RepoChangedReason;

use crate::watch::git_dir::{watch_git_dirs, GitDirWatcher, GitDirWatcherOptions, OnChange, OnFallback};
use crate::watch::git_paths::resolve_git_dirs;
use crate::watch::ignored_folders::{IgnoredFolders, IgnoredFoldersOptions, IGNORED_FOLDERS_RELOAD};
use crate::watch::native::NativeFileWatcher;
use crate::watch::polling::{FsEvent, FsListener, WatchGuard, WatchOptions};

/// How often the fallback poll runs where the OS cannot watch recursively (the app uses 2 s).
const FALLBACK_POLL: Duration = Duration::from_millis(2000);

/// Reads the folders git ignores (give it the repository's background view).
pub type LoadIgnoredFolders = Arc<dyn Fn() -> Result<Vec<String>, String> + Send + Sync>;

/// Tells what the OS saw.
pub type OnRepoChange = Arc<dyn Fn(RepoChangedReason) + Send + Sync>;

/// How to start a watch; the `status` feature takes this as a service so tests can replace it.
pub type RepoWatchStarter = Arc<dyn Fn(&Path, LoadIgnoredFolders, OnRepoChange) -> RepoWatch + Send + Sync>;

/// True when a batch of working-tree paths includes the submodule list, whose change is a `config` change.
fn touches_gitmodules(paths: &[String]) -> bool {
    paths
        .iter()
        .any(|p| p == ".gitmodules" || p.ends_with("/.gitmodules") || p.ends_with("\\.gitmodules"))
}

/// True when a batch includes a `.gitignore` (at any depth): the set of ignored folders may have changed.
fn touches_gitignore(paths: &[String]) -> bool {
    paths
        .iter()
        .any(|p| p == ".gitignore" || p.ends_with("/.gitignore") || p.ends_with("\\.gitignore"))
}

/// A running watch of one repository.
pub struct RepoWatch {
    working_tree: Mutex<Option<WatchGuard>>,
    git_dir: GitDirWatcher,
    ignored: Arc<IgnoredFolders>,
    on_change: OnRepoChange,
    stopped: AtomicBool,
}

impl RepoWatch {
    /// Starts watching `working_dir`; `on_change` is called on a watcher thread.
    pub fn start(working_dir: &Path, load_ignored: LoadIgnoredFolders, on_change: OnRepoChange) -> Self {
        Self::start_reporting(working_dir, load_ignored, on_change, None)
    }

    /// [`RepoWatch::start`] that also says when a part of the git dir's watch fell back to polling (diagnostics).
    pub fn start_reporting(
        working_dir: &Path,
        load_ignored: LoadIgnoredFolders,
        on_change: OnRepoChange,
        on_fallback: Option<OnFallback>,
    ) -> Self {
        // 0. The OS names real paths in what it reports (macOS `/var` and `/tmp` are links, and so is any project folder
        //    that is one), so everything below works on the real folder, whatever path the repository was opened by.
        let real = real_folder(working_dir);
        let working_dir = real.as_path();
        // 1. The ignored folders: filled in after start-up (nothing is skipped until then, as before).
        let ignored = Arc::new(IgnoredFolders::new(IgnoredFoldersOptions {
            working_dir: working_dir.to_path_buf(),
            load: load_ignored,
            reload_delay: IGNORED_FOLDERS_RELOAD,
            list_entries: None,
        }));

        // 2. The working tree: OS notifications, not a polling walk. The ignore list is read on every event, so a
        //    new list takes effect at once.
        let for_ignore = Arc::clone(&ignored);
        let for_batches = Arc::clone(&ignored);
        let for_tree = Arc::clone(&on_change);
        let listener: FsListener = Arc::new(move |events: &[FsEvent]| {
            let paths: Vec<String> = events.iter().map(|e| e.path.clone()).collect();
            // A `.gitignore` changed: the set of ignored folders may differ.
            if touches_gitignore(&paths) {
                for_batches.rules_changed();
            }
            // A folder the last read could not list (`dist/` made by a build that started after open) asks again.
            for_batches.note_batch(&paths);
            for_tree(if touches_gitmodules(&paths) {
                RepoChangedReason::Config
            } else {
                RepoChangedReason::Worktree
            });
        });
        let guard = NativeFileWatcher::new(FALLBACK_POLL).watch(
            working_dir,
            &WatchOptions {
                ignore: Vec::new(),
                ignore_paths: Some(Arc::new(move || for_ignore.paths())),
            },
            listener,
        );
        ignored.start();

        // 3. The git dirs (a linked worktree's `.git` is a pointer file, resolved here).
        let for_exclude = Arc::clone(&ignored);
        let for_git: OnChange = Arc::clone(&on_change);
        let git_dir = watch_git_dirs(
            resolve_git_dirs(working_dir),
            for_git,
            GitDirWatcherOptions {
                // `.git/info/exclude` is the other place ignore rules live.
                on_exclude_changed: Some(Arc::new(move || for_exclude.rules_changed())),
                on_fallback,
                ..GitDirWatcherOptions::default()
            },
        );

        Self {
            working_tree: Mutex::new(Some(guard)),
            git_dir,
            ignored,
            on_change,
            stopped: AtomicBool::new(false),
        }
    }

    /// Blocks until both watchers are open and past their start-up settle window: later changes are seen.
    pub fn wait_ready(&self) {
        self.git_dir.wait_ready();
    }

    /// Looks right now (the backstop for events the OS dropped, e.g. across a sleep): the git dir's metadata is
    /// compared with what was last seen and a difference is reported with its own reason; when it had none the
    /// working tree is reported once as `Worktree` (it has no snapshot to compare: a file the OS watcher missed shows
    /// up after one status, not never). Returns whether the git dir differed.
    pub fn check_now(&self) -> bool {
        // 1. Stopped: nothing to look at.
        if self.stopped.load(Ordering::SeqCst) {
            return false;
        }
        // 2. The git dir reports its own difference through `on_change`.
        let differed = self.git_dir.check_now();
        // 3. Otherwise one working-tree event, so one status is read.
        if !differed {
            (self.on_change)(RepoChangedReason::Worktree);
        }
        differed
    }

    /// Tells the watch whether any window is visible: the fallback poll (if there is one) sleeps while none is.
    pub fn set_window_visible(&self, visible: bool) {
        self.git_dir.set_polling_enabled(visible);
    }

    /// Stops both watchers; nothing is reported afterwards. Idempotent.
    pub fn stop(&self) {
        // 1. Only the first call does the work.
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        self.ignored.stop();
        if let Some(mut guard) = self
            .working_tree
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            guard.stop();
        }
        self.git_dir.stop();
    }
}

impl Drop for RepoWatch {
    fn drop(&mut self) {
        // A dropped watch must not leave threads behind.
        self.stop();
    }
}

/// `working_dir` with its links resolved (the OS reports these paths); the given path when it cannot be resolved. Unix only: a
/// Windows path would come back in its `\\?\` form, which the event paths do not use.
fn real_folder(working_dir: &Path) -> std::path::PathBuf {
    #[cfg(unix)]
    {
        std::fs::canonicalize(working_dir).unwrap_or_else(|_| working_dir.to_path_buf())
    }
    #[cfg(not(unix))]
    {
        working_dir.to_path_buf()
    }
}

/// The real starter.
pub fn native_repo_watch_starter() -> RepoWatchStarter {
    Arc::new(RepoWatch::start)
}
