//! The OS notification primitive the watchers share: watch one folder, get changed paths, close by dropping.
//!
//! Wraps the `notify` crate (inotify, FSEvents, ReadDirectoryChangesW). The watchers take the primitive as a value
//! ([`WatchFn`]), so tests can swap it for one that is deaf or that fails the way an exhausted inotify does.

use std::path::{Path, PathBuf};
use std::sync::Arc;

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
        // 2. macOS reports real paths, whatever path was asked for (`/var` is a link; the common dir of a linked worktree is
        //    `<git dir>/../..`). The watchers compare with the path they gave, so what comes back is put in those words.
        let given = path.to_path_buf();
        let real = path.canonicalize().unwrap_or_else(|_| given.clone());
        // 3. The handler runs on notify's thread: translate and forward, never block.
        let handler_sink = Arc::clone(&sink);
        let mut watcher =
            notify::recommended_watcher(move |result: notify::Result<notify::Event>| match result {
                Ok(event) => {
                    // 4. Reading a file (git reads the index all the time) must not look like a change.
                    if matches!(event.kind, EventKind::Access(_)) || event.paths.is_empty() {
                        return;
                    }
                    let paths = event.paths.into_iter();
                    handler_sink(WatchSignal::Changed(
                        paths.map(|p| as_asked_for(&given, &real, p)).collect(),
                    ));
                }
                Err(_) => handler_sink(WatchSignal::Failed),
            })
            .map_err(|e| WatchOpenError::Other(e.to_string()))?;
        // 5. Recursive for trees (`refs`, the working tree), shallow for single folders.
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

/// `path` as a path under `given`, the folder the caller asked to watch, when the OS reported it under that folder's `real` path. Any
/// other path stays as it is: Linux and Windows already report under the given folder.
fn as_asked_for(given: &Path, real: &Path, path: PathBuf) -> PathBuf {
    // 1. Already in the caller's words.
    if path.starts_with(given) {
        return path;
    }
    match path.strip_prefix(real) {
        // 2. The folder itself: joining an empty rest would add a trailing separator.
        Ok(rest) if rest.as_os_str().is_empty() => given.to_path_buf(),
        Ok(rest) => given.join(rest),
        Err(_) => path,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// What the watchers see of `reported` when they watch `given`.
    fn seen(given: &str, real: &str, reported: &str) -> Option<String> {
        let path = as_asked_for(Path::new(given), Path::new(real), PathBuf::from(reported));
        relative_to(Path::new(given), &path)
    }

    /// macOS: `/var` is a link to `/private/var`, and the events name the latter.
    #[test]
    fn a_change_below_a_folder_reached_through_a_link_is_seen() {
        let seen = seen(
            "/var/t/repo",
            "/private/var/t/repo",
            "/private/var/t/repo/src/a.txt",
        );
        assert_eq!(seen.as_deref(), Some("src/a.txt"));
    }

    /// The common dir of a linked worktree is written with `../..`, as git's `commondir` file has it.
    #[test]
    fn a_change_below_a_folder_written_with_dots_is_seen() {
        let seen = seen(
            "/r/.git/worktrees/w/../../refs",
            "/r/.git/refs",
            "/r/.git/refs/heads/side",
        );
        assert_eq!(seen.as_deref(), Some("heads/side"));
    }

    #[test]
    fn the_watched_folder_itself_is_the_given_path_and_others_are_left_alone() {
        let (given, real) = (Path::new("/var/r"), Path::new("/private/var/r"));
        assert_eq!(
            as_asked_for(given, real, real.to_path_buf()).as_os_str(),
            "/var/r"
        );
        // Linux and Windows: reported under the given folder.
        assert_eq!(as_asked_for(given, real, given.join("a")), given.join("a"));
        // A neighbour with the same beginning is not inside.
        let neighbour = PathBuf::from("/private/var/repo2/a");
        assert_eq!(as_asked_for(given, real, neighbour.clone()), neighbour);
    }
}
