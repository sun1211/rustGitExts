//! A `FileWatcher` on the OS's own change notifications (inotify on Linux, FSEvents on macOS, ReadDirectoryChangesW on
//! Windows). The OS pushes only what changed, so an idle repository costs nothing; polling re-read every directory.
//!
//! Ported: `$SRC` `packages/node/src/native-file-watcher.ts`. Falls back to [`watch_by_polling`] when the platform
//! cannot watch recursively (or the watch dies), so changes are still noticed, just less cheaply.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::backend::{native_watch_fn, relative_to, WatchFn, WatchHandle, WatchSignal};
use super::git_paths::is_under_ignored_path;
use super::polling::{watch_by_polling, FsEvent, FsEventKind, FsListener, WatchGuard, WatchOptions};

/// Changes arriving within this window are reported as one batch (a checkout touches thousands of files).
pub const BATCH: Duration = Duration::from_millis(50);

/// Events delivered this soon after starting are dropped: FSEvents replays changes made just before the stream opened
/// (even the watched folder's own creation), which would make every freshly opened repository look changed.
pub const SETTLE: Duration = Duration::from_millis(250);

/// True when any segment of `relative_path` is an ignored name (`.git`, `node_modules`, ...).
fn is_ignored(relative_path: &str, ignore: &HashSet<String>) -> bool {
    relative_path
        .split(['/', '\\'])
        .any(|segment| ignore.contains(segment))
}

/// What the worker thread is told.
enum Msg {
    Changed(Vec<PathBuf>),
    Failed,
    Stop,
}

/// The working-tree watcher.
pub struct NativeFileWatcher {
    fallback_interval: Duration,
    settle: Duration,
    watch_fn: WatchFn,
}

impl NativeFileWatcher {
    /// With the fallback poll interval (the app uses 2 s) and the real OS backend.
    pub fn new(fallback_interval: Duration) -> Self {
        Self {
            fallback_interval,
            settle: SETTLE,
            watch_fn: native_watch_fn(),
        }
    }

    /// Replaces the OS backend (tests make it fail or stay deaf).
    #[must_use]
    pub fn with_watch_fn(mut self, watch_fn: WatchFn) -> Self {
        self.watch_fn = watch_fn;
        self
    }

    /// Replaces the start-up settle window.
    #[must_use]
    pub fn with_settle(mut self, settle: Duration) -> Self {
        self.settle = settle;
        self
    }

    /// Watches `root` recursively; `listener` gets batches on a worker thread. Dropping the guard stops everything.
    pub fn watch(&self, root: &Path, options: &WatchOptions, listener: FsListener) -> WatchGuard {
        let mut ignore: HashSet<String> = [".git", "node_modules"].iter().map(|s| (*s).to_owned()).collect();
        ignore.extend(options.ignore.iter().cloned());
        let (tx, rx) = mpsc::channel::<Msg>();
        let started_at = Instant::now();
        let root = root.to_path_buf();

        // 1. Open the recursive handle; the sink only forwards to the worker (None = the handle died).
        let sink_tx = tx.clone();
        let sink: super::backend::WatchSink = Arc::new(move |signal| {
            let _ = match signal {
                WatchSignal::Changed(paths) => sink_tx.send(Msg::Changed(paths)),
                WatchSignal::Failed => sink_tx.send(Msg::Failed),
            };
        });
        let opened: Result<WatchHandle, _> = (self.watch_fn)(&root, true, sink);

        let worker_root = root.clone();
        let worker_options = options.clone();
        let fallback_interval = self.fallback_interval;
        let settle = self.settle;
        let worker = std::thread::spawn(move || {
            // 2. An open that failed means "poll instead" from the start.
            let mut handle: Option<WatchHandle> = None;
            let mut poller: Option<WatchGuard> = None;
            match opened {
                Ok(h) => handle = Some(h),
                Err(_) => {
                    poller = Some(watch_by_polling(
                        &worker_root,
                        &worker_options,
                        fallback_interval,
                        Arc::clone(&listener),
                    ));
                }
            }
            let mut pending: Vec<FsEvent> = Vec::new();
            let mut flush_at: Option<Instant> = None;
            loop {
                // 3. Wait for the next signal, or for the batch window to end.
                let received = match flush_at {
                    Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };
                match received {
                    // 4. The handle died (folder removed, queue overflow): keep noticing changes the slow way.
                    Ok(Msg::Failed) => {
                        handle = None;
                        if poller.is_none() {
                            poller = Some(watch_by_polling(
                                &worker_root,
                                &worker_options,
                                fallback_interval,
                                Arc::clone(&listener),
                            ));
                        }
                    }
                    Ok(Msg::Changed(paths)) => {
                        if started_at.elapsed() < settle {
                            continue;
                        }
                        for path in paths {
                            // 5. The root itself means "something in the tree changed": reported with an empty path.
                            let relative = if path == worker_root {
                                Some(String::new())
                            } else {
                                relative_to(&worker_root, &path)
                            };
                            let Some(relative) = relative else { continue };
                            if !relative.is_empty() && is_ignored(&relative, &ignore) {
                                continue;
                            }
                            // 6. Folders git ignores: read on every event, as the caller may fill the list in later.
                            if !relative.is_empty() {
                                if let Some(ignore_paths) = &worker_options.ignore_paths {
                                    if is_under_ignored_path(&relative, &ignore_paths()) {
                                        continue;
                                    }
                                }
                            }
                            // 7. The OS cannot tell create/update/delete apart reliably; callers only need "it changed".
                            pending.push(FsEvent {
                                kind: FsEventKind::Update,
                                path: relative,
                            });
                            flush_at.get_or_insert_with(|| Instant::now() + BATCH);
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        flush_at = None;
                        let events = std::mem::take(&mut pending);
                        if !events.is_empty() {
                            listener(&events);
                        }
                    }
                    // 8. The guard asked to stop (or every sender is gone): close everything and leave.
                    Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                }
            }
            drop(handle);
            drop(poller);
        });

        WatchGuard::new(move || {
            // The OS handle's sink holds a sender too, so dropping ours would not end the worker: say so explicitly.
            let _ = tx.send(Msg::Stop);
            let _ = worker.join();
        })
    }
}
