//! A polling `FileWatcher`: walks the watched root every interval, compares modification times and reports what
//! changed. The slow fallback when OS notifications are unavailable.
//!
//! Ported: `$SRC` `packages/node/src/polling-file-watcher.ts`. The first walk is the baseline, not a burst of
//! "created" events (reporting it made every freshly opened repository look changed).

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, UNIX_EPOCH};

/// What happened to a path (the polling watcher can tell; the native one only says `Update`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsEventKind {
    /// A new file.
    Create,
    /// A changed file.
    Update,
    /// A removed file.
    Delete,
}

/// One change, with the path relative to the watched root (`/` separators).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsEvent {
    /// What happened.
    pub kind: FsEventKind,
    /// Relative path; empty means "something in the tree changed".
    pub path: String,
}

/// Receives batches of events on the watcher's thread.
pub type FsListener = Arc<dyn Fn(&[FsEvent]) + Send + Sync>;

/// Source of the ignored folder paths, read on every event because the caller may fill the list in later.
pub type IgnorePaths = Arc<dyn Fn() -> Arc<Vec<String>> + Send + Sync>;

/// What to watch.
#[derive(Clone, Default)]
pub struct WatchOptions {
    /// Folder names never reported or descended into (in addition to `.git` and `node_modules`).
    pub ignore: Vec<String>,
    /// Folder paths (relative, `/` separated) whose events are dropped.
    pub ignore_paths: Option<IgnorePaths>,
}

/// Stops its watcher when dropped or when [`WatchGuard::stop`] is called.
pub struct WatchGuard {
    stop: Option<Box<dyn FnOnce() + Send>>,
}

impl WatchGuard {
    /// Builds a guard from a stop action.
    pub fn new(stop: impl FnOnce() + Send + 'static) -> Self {
        Self {
            stop: Some(Box::new(stop)),
        }
    }

    /// Stops now (and waits for the watcher's thread). Idempotent.
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop();
        }
    }
}

impl Drop for WatchGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

/// `(modified nanoseconds, size)`: either changing means the file changed.
type FileKey = (u128, u64);

fn snapshot(root: &Path, ignore: &[String]) -> HashMap<String, FileKey> {
    let mut result = HashMap::new();
    walk(root, root, ignore, &mut result);
    result
}

fn walk(root: &Path, dir: &Path, ignore: &[String], out: &mut HashMap<String, FileKey>) {
    // 1. An unreadable folder contributes nothing this cycle.
    let Ok(reader) = fs::read_dir(dir) else {
        return;
    };
    for entry in reader.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if ignore.contains(&name) {
            continue;
        }
        let path = entry.path();
        // 2. Follow links like Node's `stat`; a file deleted between listing and stat is absent this cycle.
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            // 3. Real folders only: a link cycle would never end.
            if entry.file_type().is_ok_and(|t| !t.is_symlink()) {
                walk(root, &path, ignore, out);
            }
            continue;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        if let Some(relative) = super::backend::relative_to(root, &path) {
            out.insert(relative, (mtime, meta.len()));
        }
    }
}

fn diff(previous: &HashMap<String, FileKey>, next: &HashMap<String, FileKey>) -> Vec<FsEvent> {
    let mut events = Vec::new();
    // Sorted so the batch order does not depend on hash order.
    let mut next_paths: Vec<&String> = next.keys().collect();
    next_paths.sort();
    for path in next_paths {
        match previous.get(path) {
            None => events.push(FsEvent {
                kind: FsEventKind::Create,
                path: path.clone(),
            }),
            Some(old) if old != &next[path] => events.push(FsEvent {
                kind: FsEventKind::Update,
                path: path.clone(),
            }),
            Some(_) => {}
        }
    }
    let mut gone: Vec<&String> = previous.keys().filter(|p| !next.contains_key(*p)).collect();
    gone.sort();
    for path in gone {
        events.push(FsEvent {
            kind: FsEventKind::Delete,
            path: path.clone(),
        });
    }
    events
}

/// Watches `root` by polling every `interval`.
pub fn watch_by_polling(
    root: &Path,
    options: &WatchOptions,
    interval: Duration,
    listener: FsListener,
) -> WatchGuard {
    let mut ignore = vec![".git".to_owned(), "node_modules".to_owned()];
    ignore.extend(options.ignore.iter().cloned());
    let root = root.to_path_buf();
    let stop_flag = Arc::new((Mutex::new(false), Condvar::new()));
    let worker_flag = Arc::clone(&stop_flag);
    let handle: JoinHandle<()> = std::thread::spawn(move || {
        // `None` until the first walk: that walk is the baseline.
        let mut previous: Option<HashMap<String, FileKey>> = None;
        loop {
            let next = snapshot(&root, &ignore);
            // A stop during a long walk drops its result.
            if *worker_flag.0.lock().unwrap_or_else(PoisonError::into_inner) {
                return;
            }
            let events = previous.as_ref().map_or_else(Vec::new, |p| diff(p, &next));
            previous = Some(next);
            if !events.is_empty() {
                listener(&events);
            }
            // Sleep one interval, woken early by a stop.
            let guard = worker_flag.0.lock().unwrap_or_else(PoisonError::into_inner);
            let (guard, _) = worker_flag
                .1
                .wait_timeout_while(guard, interval, |stopped| !*stopped)
                .unwrap_or_else(PoisonError::into_inner);
            if *guard {
                return;
            }
        }
    });
    WatchGuard::new(move || {
        *stop_flag.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
        stop_flag.1.notify_all();
        let _ = handle.join();
    })
}
