//! The OS notification primitive the watchers share: watch one folder, get changed paths, close by dropping.
//!
//! Wraps the `notify` crate (inotify, FSEvents, ReadDirectoryChangesW). The watchers take the primitive as a value
//! ([`WatchFn`]), so tests can swap it for one that is deaf or that fails the way an exhausted inotify does.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use notify::event::ModifyKind;
use notify::{EventKind, RecursiveMode, Watcher};

/// What an open handle tells its sink.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchSignal {
    /// These paths (absolute, as the OS reported them) changed. Access-only events are never reported.
    Changed(Vec<PathBuf>),
    /// The handle died (the watched folder was removed, the OS queue overflowed): the caller should poll instead.
    Failed,
}

/// Why a handle could not be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchOpenError {
    /// The folder does not exist (not a failure for optional folders such as `logs/refs`).
    NotFound,
    /// Anything else: an unsupported platform, or out of inotify watches.
    Other(String),
}

/// Receives what a handle reports; called on the backend's own thread.
pub type WatchSink = Arc<dyn Fn(WatchSignal) + Send + Sync>;

/// An open watch; dropping it closes the OS handle.
pub type WatchHandle = Box<dyn Send>;

/// Opens a watch on `path` (recursively or not) and reports to `sink`.
pub type WatchFn = Arc<dyn Fn(&Path, bool, WatchSink) -> Result<WatchHandle, WatchOpenError> + Send + Sync>;

/// The production [`WatchFn`] over `notify`.
pub fn native_watch_fn() -> WatchFn {
    Arc::new(|path, recursive, sink| {
        // 1. A missing folder is its own case: the caller decides whether that matters.
        if !path.exists() {
            return Err(WatchOpenError::NotFound);
        }
        // 2. The handler runs on notify's thread: translate and forward, never block.
        let handler_sink = Arc::clone(&sink);
        let mut watcher =
            notify::recommended_watcher(move |result: notify::Result<notify::Event>| match result {
                Ok(event) => {
                    // 3. Reading a file (git reads the index all the time) must not look like a change.
                    if matches!(event.kind, EventKind::Access(_)) || event.paths.is_empty() {
                        return;
                    }
                    if only_says_a_folder_changed(&event) {
                        return;
                    }
                    handler_sink(WatchSignal::Changed(event.paths));
                }
                Err(_) => handler_sink(WatchSignal::Failed),
            })
            .map_err(|e| WatchOpenError::Other(e.to_string()))?;
        // 4. Recursive for trees (`refs`, the working tree), shallow for single folders.
        let mode = if recursive {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        watcher.watch(path, mode).map_err(|e| match &e.kind {
            notify::ErrorKind::PathNotFound => WatchOpenError::NotFound,
            _ => WatchOpenError::Other(e.to_string()),
        })?;
        Ok(Box::new(watcher) as WatchHandle)
    })
}

/// Windows also reports a folder as modified when something inside it changes (inotify and FSEvents as used here do not). The change
/// itself has its own event, and the folder's would pass for a change of `logs/` or of an ignored build folder. A folder that is
/// made, renamed or removed is another kind of event and is kept.
fn only_says_a_folder_changed(event: &notify::Event) -> bool {
    cfg!(windows)
        && event.kind == EventKind::Modify(ModifyKind::Any)
        && event.paths.iter().all(|path| path.is_dir())
}

/// The path relative to `root` with `/` separators; `None` when it is outside `root` or is `root` itself.
pub fn relative_to(root: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(root).ok()?;
    let text = rest
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    (!text.is_empty()).then_some(text)
}
