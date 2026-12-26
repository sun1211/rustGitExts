//! `FileSystem` (ARCHITECTURE 7.4): read, atomic write, list, stat, mkdir and remove.
//!
//! Ported: `$SRC` `packages/node/src/node-file-system.ts`. Deviations: `write_file` is atomic (temp file in the same
//! folder, flushed, then renamed over the target) so a crash never leaves a half-written settings file; `read_dir`
//! returns the names sorted, so callers do not depend on the OS listing order.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// What `stat` reports about a path (`$SRC` `FileStat`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FileStat {
    /// The path is a folder.
    pub is_directory: bool,
    /// The path is a regular file.
    pub is_file: bool,
    /// Size in bytes.
    pub size: u64,
    /// Last modification, milliseconds since the Unix epoch (fractional like Node's `mtimeMs`); `0.0` when unknown.
    pub mtime_ms: f64,
}

/// File access the kernel and features use instead of `std::fs`.
pub trait FileSystem: Send + Sync {
    /// Reads the whole file.
    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>>;
    /// Writes the whole file atomically; missing parent folders are NOT created (as Node `writeFile`).
    fn write_file(&self, path: &Path, data: &[u8]) -> io::Result<()>;
    /// `None` when the path does not exist (or cannot be examined), like the `$SRC` adapter.
    fn stat(&self, path: &Path) -> Option<FileStat>;
    /// Entry names (not paths) of a folder, sorted.
    fn read_dir(&self, path: &Path) -> io::Result<Vec<String>>;
    /// Creates the folder and its parents; succeeds when it already exists.
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;
    /// Removes a file or (with `recursive`) a folder; a missing path is not an error (Node `rm` with `force`).
    fn remove(&self, path: &Path, recursive: bool) -> io::Result<()>;
}

/// The production implementation over `std::fs`.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdFileSystem;

/// The name of the temporary file used to write `target`: same folder (so the rename stays on one volume), hidden,
/// and unique per process so two app instances never share one.
fn temp_path_for(target: &Path) -> PathBuf {
    // 1. A target without a file name cannot be written anyway; the rename will report it, so use a placeholder here.
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // 2. `.name.<pid>.tmp` next to the target.
    let temp_name = format!(".{name}.{}.tmp", std::process::id());
    target.with_file_name(temp_name)
}

/// Atomic write with a seam: `before_rename` runs after the temp file is complete and before it replaces the target.
/// Tests use the seam to stand in for a crash at the worst moment.
pub fn write_atomic_with(
    target: &Path,
    data: &[u8],
    before_rename: &dyn Fn() -> io::Result<()>,
) -> io::Result<()> {
    let temp = temp_path_for(target);
    // 1. Write and flush the temp file completely; any failure removes the temp and leaves the target untouched.
    let staged = (|| -> io::Result<()> {
        let mut file = fs::File::create(&temp)?;
        file.write_all(data)?;
        // 1b. The temp file replaces the target, so it takes the target's mode (executable, private); a new file keeps the default.
        #[cfg(unix)]
        match fs::metadata(target) {
            Ok(old) => file.set_permissions(old.permissions())?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        // 2. `sync_all` makes the bytes durable before the rename makes them visible.
        file.sync_all()?;
        before_rename()
    })();
    if let Err(error) = staged {
        // 3. Best effort cleanup; the original error is the one worth reporting.
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    // 4. The rename is the commit point: readers see the old file or the new one, never a mix.
    if let Err(error) = fs::rename(&temp, target) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

/// Writes `data` to `target` atomically (see [`write_atomic_with`]).
pub fn write_atomic(target: &Path, data: &[u8]) -> io::Result<()> {
    write_atomic_with(target, data, &|| Ok(()))
}

impl FileSystem for StdFileSystem {
    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn write_file(&self, path: &Path, data: &[u8]) -> io::Result<()> {
        write_atomic(path, data)
    }

    fn stat(&self, path: &Path) -> Option<FileStat> {
        // 1. Follow symlinks like Node `stat`; any error (missing, denied, dangling link) is "no such thing".
        let meta = fs::metadata(path).ok()?;
        // 2. Milliseconds with the sub-millisecond part, as `mtimeMs`; unknown clocks report 0.
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0.0, |d| d.as_secs_f64() * 1000.0);
        Some(FileStat {
            is_directory: meta.is_dir(),
            is_file: meta.is_file(),
            size: meta.len(),
            mtime_ms,
        })
    }

    fn read_dir(&self, path: &Path) -> io::Result<Vec<String>> {
        // 1. Collect the names; a name that is not valid Unicode is shown lossily (never skipped silently).
        let mut names = Vec::new();
        for entry in fs::read_dir(path)? {
            names.push(entry?.file_name().to_string_lossy().into_owned());
        }
        // 2. Sorted so the order does not depend on the OS.
        names.sort();
        Ok(names)
    }

    fn create_dir_all(&self, path: &Path) -> io::Result<()> {
        fs::create_dir_all(path)
    }

    fn remove(&self, path: &Path, recursive: bool) -> io::Result<()> {
        // 1. `symlink_metadata`: removing a link must remove the link, never what it points to.
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            // 2. Missing is fine (`force`).
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        // 3. Files and links: plain remove.
        if !meta.is_dir() {
            return fs::remove_file(path);
        }
        // 4. Folders need `recursive`, otherwise Node `rm` fails with ERR_FS_EISDIR; an empty folder is not special.
        if recursive {
            fs::remove_dir_all(path)
        } else {
            Err(io::Error::new(
                io::ErrorKind::IsADirectory,
                "path is a directory; pass recursive to remove it",
            ))
        }
    }
}
