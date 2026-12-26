//! `GitDirWatcher`: event-driven watching of a repository's `.git` directory, with a REASON for every change.
//!
//! Handles (all closed when the watcher stops):
//!
//! | Handle                                   | Covers                                                    |
//! |------------------------------------------|-----------------------------------------------------------|
//! | git dir, not recursive                   | `HEAD`, `index`, `MERGE_HEAD`, `REBASE_HEAD`, `rebase-*`  |
//! | common dir, not recursive (if different) | `packed-refs`, `config`, `worktrees`                      |
//! | `<common>/refs`, recursive               | every ref, nested names and the stash included            |
//! | `<common>/logs/refs`, recursive          | branch and stash reflogs (only if it exists)              |
//! | `<common>/info`, not recursive           | `exclude` (git-ignore rules)                              |
//!
//! `check_now` is the backstop for window focus and wake from sleep: the OS may coalesce or drop events across a sleep,
//! so it compares a cheap stat snapshot with the last one. If a recursive watch cannot be opened (an unsupported
//! platform, or out of inotify watches) the watcher polls that snapshot instead and says so through `on_fallback`.
//!
//! Ported: `$SRC` `packages/node/src/git-dir-watcher.ts` (`watchGitDirs`). One coordinator thread owns every timer
//! (snapshot refresh, start-up check, fallback poll) and sleeps until the nearest one, so an idle watcher costs nothing.

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, UNIX_EPOCH};

use gx_repo_model::reasons::RepoChangedReason;

use super::backend::{
    native_watch_fn_for_one_owner, relative_to, WatchFn, WatchHandle, WatchOpenError, WatchSignal, WatchSink,
};
use super::git_paths::{classify_git_path, strongest_reason, GitDirs};

/// Re-reading the snapshot after an event is deferred this long, so a burst (a fetch writes hundreds of refs) takes one.
const SNAPSHOT_REFRESH: Duration = Duration::from_millis(300);

/// Called with the strongest reason of a change.
pub type OnChange = Arc<dyn Fn(RepoChangedReason) + Send + Sync>;

/// Reports that a part fell back to polling (diagnostics only).
pub type OnFallback = Arc<dyn Fn(&str) + Send + Sync>;

/// Optional behaviour of the watcher.
#[derive(Clone)]
pub struct GitDirWatcherOptions {
    /// How often the fallback poll runs when a recursive watch could not be opened.
    pub fallback_poll: Duration,
    /// Events this soon after start-up are dropped: macOS replays recent changes.
    pub settle: Duration,
    /// Called once per part that fell back to polling (`refs`, `logs`): diagnostics only.
    pub on_fallback: Option<OnFallback>,
    /// Called when `info/exclude` changed, so the caller can read the ignored folders again.
    pub on_exclude_changed: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Replaces the OS backend (tests make a recursive watch fail, or stay deaf).
    pub watch_fn: Option<WatchFn>,
}

impl Default for GitDirWatcherOptions {
    fn default() -> Self {
        Self {
            fallback_poll: Duration::from_millis(2000),
            settle: Duration::from_millis(250),
            on_fallback: None,
            on_exclude_changed: None,
            watch_fn: None,
        }
    }
}

/// A snapshot of everything a change could show up in, as one comparable value per part.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Snapshot {
    history: String,
    config: String,
    worktree: String,
}

/// `size:mtime`, or `-` when the path does not exist.
fn stat_key(path: &Path) -> String {
    match fs::metadata(path) {
        Ok(meta) => {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            format!("{}:{mtime}", meta.len())
        }
        Err(_) => "-".to_owned(),
    }
}

/// Every directory under `root` as `path:mtime:sorted-names`. A ref moves by `<ref>.lock` being renamed over `<ref>`,
/// which changes its directory's mtime; a ref created or deleted changes the names. So directories (hundreds) are
/// enough, without a `stat` per ref (thousands).
fn list_tree(root: &Path, relative: &str) -> String {
    let dir = if relative.is_empty() {
        root.to_path_buf()
    } else {
        root.join(relative)
    };
    let Ok(reader) = fs::read_dir(&dir) else {
        return String::new();
    };
    let mut names: Vec<String> = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    for entry in reader.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            folders.push(name.clone());
        }
        names.push(name);
    }
    names.sort();
    folders.sort();
    let mtime = fs::metadata(&dir)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or_else(|| "-".to_owned(), |d| d.as_nanos().to_string());
    let mut parts = vec![format!("{relative}/:{mtime}:{}", names.join(","))];
    for folder in folders {
        let child = if relative.is_empty() {
            folder
        } else {
            format!("{relative}/{folder}")
        };
        parts.push(list_tree(root, &child));
    }
    parts.join("|")
}

fn take_snapshot(dirs: &GitDirs) -> Snapshot {
    let head = stat_key(&dirs.git_dir.join("HEAD"));
    let packed_refs = stat_key(&dirs.common_dir.join("packed-refs"));
    let refs = list_tree(&dirs.common_dir.join("refs"), "");
    let head_log = stat_key(&dirs.git_dir.join("logs").join("HEAD"));
    let config = stat_key(&dirs.common_dir.join("config"));
    let index = stat_key(&dirs.git_dir.join("index"));
    let worktrees = list_tree(&dirs.common_dir.join("worktrees"), "");
    let exclude = stat_key(&dirs.common_dir.join("info").join("exclude"));
    // The stash is a ref and its reflog: `refs/stash` is inside `refs`, `logs/refs/stash` moves with it.
    Snapshot {
        history: [head, packed_refs, refs, head_log].join("|"),
        config: [config, worktrees].join("|"),
        worktree: [index, exclude].join("|"),
    }
}

fn diff_snapshots(before: &Snapshot, after: &Snapshot) -> Option<RepoChangedReason> {
    let mut reason = None;
    if before.history != after.history {
        reason = strongest_reason(reason, Some(RepoChangedReason::Watcher));
    }
    if before.config != after.config {
        reason = strongest_reason(reason, Some(RepoChangedReason::Config));
    }
    if before.worktree != after.worktree {
        reason = strongest_reason(reason, Some(RepoChangedReason::Worktree));
    }
    reason
}

#[derive(Default)]
struct Core {
    snapshot: Snapshot,
    refresh_deadline: Option<Instant>,
    next_poll: Option<Instant>,
    ready_at: Option<Instant>,
    ready: bool,
    polling: bool,
    stopped: bool,
}

struct Shared {
    dirs: GitDirs,
    on_change: OnChange,
    options: GitDirWatcherOptions,
    started_at: Instant,
    polling_enabled: AtomicBool,
    core: Mutex<Core>,
    wake: Condvar,
    /// Serialises snapshot comparisons: two overlapping checks never both report the same change.
    check_lock: Mutex<()>,
}

impl Shared {
    fn core(&self) -> MutexGuard<'_, Core> {
        self.core.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_stopped(&self) -> bool {
        self.core().stopped
    }

    /// Keeps the snapshot current after an event, so a later `check_now` reports only what is new since the event.
    fn schedule_refresh(&self) {
        let mut core = self.core();
        core.refresh_deadline = Some(Instant::now() + SNAPSHOT_REFRESH);
        self.wake.notify_all();
    }

    /// Polling the snapshot is slower than events but never goes deaf. One timer covers every part that failed.
    fn fall_back(&self, part: &str) {
        if let Some(callback) = &self.options.on_fallback {
            callback(part);
        }
        let mut core = self.core();
        if core.polling || core.stopped {
            return;
        }
        core.polling = true;
        core.next_poll = Some(Instant::now() + self.options.fallback_poll);
        self.wake.notify_all();
    }

    /// One comparison; returns the reason when something changed.
    fn run_check(&self) -> Option<RepoChangedReason> {
        let _serial = self.check_lock.lock().unwrap_or_else(PoisonError::into_inner);
        {
            let mut core = self.core();
            if core.stopped {
                return None;
            }
            // An event just announced a change and its snapshot refresh has not run yet: take it now, so the change
            // is not announced a second time as if it were new.
            if core.refresh_deadline.take().is_some() {
                drop(core);
                let fresh = take_snapshot(&self.dirs);
                self.core().snapshot = fresh;
                return None;
            }
        }
        let before = self.core().snapshot.clone();
        let after = take_snapshot(&self.dirs);
        let mut core = self.core();
        if core.stopped {
            return None;
        }
        core.snapshot = after.clone();
        drop(core);
        diff_snapshots(&before, &after)
    }

    fn check(&self) -> bool {
        match self.run_check() {
            Some(reason) => {
                (self.on_change)(reason);
                true
            }
            None => false,
        }
    }

    /// The coordinator: sleeps until the nearest timer, runs what is due, repeats.
    fn run(&self) {
        let mut core = self.core();
        loop {
            if core.stopped {
                return;
            }
            let now = Instant::now();
            // 1. The snapshot refresh after an event.
            if core.refresh_deadline.is_some_and(|d| d <= now) {
                core.refresh_deadline = None;
                drop(core);
                {
                    let _serial = self.check_lock.lock().unwrap_or_else(PoisonError::into_inner);
                    let fresh = take_snapshot(&self.dirs);
                    self.core().snapshot = fresh;
                }
                core = self.core();
                continue;
            }
            // 2. The start-up check: events inside the settle window were dropped, so compare with the start snapshot.
            if !core.ready && core.ready_at.is_some_and(|d| d <= now) {
                drop(core);
                let _ = self.check();
                core = self.core();
                core.ready = true;
                self.wake.notify_all();
                continue;
            }
            // 3. The fallback poll (only while enabled; paused polls just reschedule).
            if core.polling && core.next_poll.is_some_and(|d| d <= now) {
                core.next_poll = Some(now + self.options.fallback_poll);
                drop(core);
                if self.polling_enabled.load(Ordering::SeqCst) {
                    let _ = self.check();
                }
                core = self.core();
                continue;
            }
            // 4. Sleep to the nearest deadline, or until something arms one.
            let mut nearest: Option<Instant> = core.refresh_deadline;
            if !core.ready {
                nearest = min_instant(nearest, core.ready_at);
            }
            if core.polling {
                nearest = min_instant(nearest, core.next_poll);
            }
            core = match nearest {
                Some(deadline) => {
                    self.wake
                        .wait_timeout(core, deadline.saturating_duration_since(now))
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self.wake.wait(core).unwrap_or_else(PoisonError::into_inner),
            };
        }
    }
}

fn min_instant(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, None) | (None, x) => x,
    }
}

/// A running watcher of one repository's git directories.
pub struct GitDirWatcher {
    shared: Arc<Shared>,
    handles: Mutex<Vec<WatchHandle>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl GitDirWatcher {
    /// Blocks until the handles are open and the start-up settle window has passed: changes after this are seen.
    pub fn wait_ready(&self) {
        let mut core = self.shared.core();
        while !core.ready && !core.stopped {
            core = self
                .shared
                .wake
                .wait(core)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Compares the repository's metadata with what was last seen, reports a difference through `on_change` (with the
    /// strongest reason found) and returns whether there was one. The backstop for focus and wake from sleep.
    pub fn check_now(&self) -> bool {
        self.shared.check()
    }

    /// Pauses (`false`) or resumes (`true`) the fallback poll, which is the only timer this watcher can have.
    pub fn set_polling_enabled(&self, enabled: bool) {
        self.shared.polling_enabled.store(enabled, Ordering::SeqCst);
    }

    /// True while a part is watched by polling instead of by the OS.
    pub fn is_polling(&self) -> bool {
        self.shared.core().polling
    }

    /// Stops: closes the handles, ends the thread and waits for it. Nothing is reported afterwards. Idempotent.
    pub fn stop(&self) {
        {
            let mut core = self.shared.core();
            core.stopped = true;
            self.shared.wake.notify_all();
        }
        self.handles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        let worker = self.worker.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }
}

impl Drop for GitDirWatcher {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Opens one handle; a failure to open a recursive watch (other than "folder missing") falls back to polling.
fn open_handle(
    shared: &Arc<Shared>,
    watch_fn: &WatchFn,
    path: &Path,
    recursive: bool,
    prefix: &'static str,
    part: &'static str,
    handles: &mut Vec<WatchHandle>,
) {
    let root = path.to_path_buf();
    let sink_shared = Arc::clone(shared);
    let sink: WatchSink = Arc::new(move |signal| match signal {
        WatchSignal::Failed => sink_shared.fall_back(part),
        WatchSignal::Changed(paths) => {
            // 1. Events inside the settle window (or after stop) are dropped.
            if sink_shared.is_stopped() || sink_shared.started_at.elapsed() < sink_shared.options.settle {
                return;
            }
            // 2. The handle's own folder is part of the path git classifies (`refs/heads/x`, `logs/refs/stash`).
            let mut reason: Option<RepoChangedReason> = None;
            for path in &paths {
                let Some(name) = relative_to(&root, path) else {
                    continue;
                };
                let full = if prefix.is_empty() {
                    name.clone()
                } else {
                    format!("{prefix}/{name}")
                };
                if prefix == "info" && name == "exclude" {
                    if let Some(callback) = &sink_shared.options.on_exclude_changed {
                        callback();
                    }
                }
                reason = strongest_reason(reason, classify_git_path(&full));
            }
            // 3. One report per OS batch, with its strongest reason; the snapshot refresh keeps `check_now` quiet.
            if let Some(reason) = reason {
                sink_shared.schedule_refresh();
                (sink_shared.on_change)(reason);
            }
        }
    });
    match watch_fn(path, recursive, sink) {
        Ok(handle) => handles.push(handle),
        // A folder that does not exist (no `logs/refs` before the first reflog entry) is not a failure; anything else
        // on a recursive watch (an unsupported platform, out of inotify watches) is: poll instead.
        Err(WatchOpenError::NotFound) => {}
        Err(WatchOpenError::Other(_)) => {
            if recursive {
                shared.fall_back(part);
            }
        }
    }
}

/// Starts watching `dirs`; `on_change` is called on OS threads, with the reason of the change.
pub fn watch_git_dirs(dirs: GitDirs, on_change: OnChange, options: GitDirWatcherOptions) -> GitDirWatcher {
    let watch_fn = options
        .watch_fn
        .clone()
        .unwrap_or_else(native_watch_fn_for_one_owner);
    let settle = options.settle;
    // 1. The start snapshot comes first: anything that changes after it is found by the start-up check or an event.
    let snapshot = take_snapshot(&dirs);
    let started_at = Instant::now();
    let shared = Arc::new(Shared {
        dirs: dirs.clone(),
        on_change,
        options,
        started_at,
        polling_enabled: AtomicBool::new(true),
        core: Mutex::new(Core {
            snapshot,
            ready_at: Some(started_at + settle + Duration::from_millis(20)),
            ..Core::default()
        }),
        wake: Condvar::new(),
        check_lock: Mutex::new(()),
    });
    // 2. Open the handles.
    let mut handles: Vec<WatchHandle> = Vec::new();
    open_handle(
        &shared,
        &watch_fn,
        &dirs.git_dir,
        false,
        "",
        "gitDir",
        &mut handles,
    );
    if dirs.common_dir != dirs.git_dir {
        open_handle(
            &shared,
            &watch_fn,
            &dirs.common_dir,
            false,
            "",
            "commonDir",
            &mut handles,
        );
    }
    open_handle(
        &shared,
        &watch_fn,
        &dirs.common_dir.join("refs"),
        true,
        "refs",
        "refs",
        &mut handles,
    );
    open_handle(
        &shared,
        &watch_fn,
        &dirs.common_dir.join("logs").join("refs"),
        true,
        "logs/refs",
        "logs",
        &mut handles,
    );
    open_handle(
        &shared,
        &watch_fn,
        &dirs.common_dir.join("info"),
        false,
        "info",
        "info",
        &mut handles,
    );
    // 3. The coordinator thread owns every timer.
    let worker_shared = Arc::clone(&shared);
    let worker = std::thread::spawn(move || worker_shared.run());
    GitDirWatcher {
        shared,
        handles: Mutex::new(handles),
        worker: Mutex::new(Some(worker)),
    }
}
