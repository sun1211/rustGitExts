//! Finds the git repositories below a folder: what "Open" does when the chosen folder is not a repository itself but a
//! parent of many. Plain file-system reads, no git process: a folder is a repository when it holds `.git` (a directory,
//! or the pointer file of a worktree or submodule).
//!
//! Ported: `$SRC` `packages/node/src/repository-scanner.ts`. Breadth-first, so when a limit cuts the walk short the
//! shallow repositories survive; folders are read in batches on scoped threads; the result says which limit (if any)
//! ended the walk. Deviations: cancellation is a [`CancelToken`] (returns [`ScanCancelled`]); names sort by a
//! case-insensitive comparison with lower case first (an approximation of ICU `localeCompare`, which Rust's std lacks).

use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use gx_contracts::CancelToken;

/// Deep enough for `~/work/<org>/<team>/<group>/<repo>`; the folder and time budgets bound the cost, not the depth.
pub const SCAN_DEFAULT_MAX_DEPTH: usize = 10;
/// More repositories than anyone opens from one folder: past this the list is cut and the caller says so.
pub const SCAN_DEFAULT_MAX_RESULTS: usize = 1_000;
/// Folders read before a scan gives up: a few seconds of reads, never a whole disk.
pub const SCAN_DEFAULT_MAX_FOLDERS: usize = 30_000;
/// Wall-clock budget of one scan.
pub const SCAN_DEFAULT_MAX_DURATION_MS: i64 = 15_000;
/// Folders read in parallel: enough to hide disk latency, few enough not to exhaust file handles.
pub const SCAN_DEFAULT_CONCURRENCY: usize = 16;

/// Dependency, build-output and cache folders: they hold copies of repositories (or none) and are the biggest folders
/// on a developer machine, so they are never searched inside.
pub const DEFAULT_IGNORED_FOLDERS: [&str; 18] = [
    "node_modules",
    "bower_components",
    "dist",
    "build",
    "target",
    "vendor",
    ".cache",
    ".npm",
    ".pnpm-store",
    ".yarn",
    ".gradle",
    ".m2",
    ".cargo",
    ".rustup",
    ".venv",
    "venv",
    "__pycache__",
    ".Trash",
];

/// One repository found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundRepository {
    /// Where it is (as reached from the scan root, symlinks not resolved).
    pub path: PathBuf,
    /// The folder's own name.
    pub name: String,
}

/// What ended a scan early.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanLimit {
    /// Too many repositories.
    Results,
    /// Too many folders read.
    Folders,
    /// The time budget.
    Time,
}

/// The outcome of a scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanResult {
    /// Sorted by name, then path.
    pub repositories: Vec<FoundRepository>,
    /// Set when a limit stopped the walk before every folder was seen: the list may be incomplete.
    pub truncated_by: Option<ScanLimit>,
    /// How many folders were read (the cost of the scan).
    pub folders_visited: usize,
}

/// The scan was cancelled through its token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("repository scan cancelled")]
pub struct ScanCancelled;

/// Scan settings; `Default` gives the `$SRC` defaults.
pub struct ScanOptions<'a> {
    /// Folder levels searched below the root (`0` = only the root itself).
    pub max_depth: usize,
    /// Most repositories returned.
    pub max_results: usize,
    /// Most folders read in total.
    pub max_folders: usize,
    /// Time budget in milliseconds.
    pub max_duration_ms: i64,
    /// Folder names never searched inside; a repository with such a name is still found.
    pub ignored_folders: Vec<String>,
    /// Search a repository's own sub-folders too (nested repositories of a monorepo).
    pub descend_into_repositories: bool,
    /// Follow symbolic links to folders (cycles and repeats are detected).
    pub follow_symlinks: bool,
    /// Folders read at the same time.
    pub concurrency: usize,
    /// Cancels the scan.
    pub cancel: Option<&'a CancelToken>,
    /// Clock in milliseconds for the time budget (tests inject one).
    pub now: Option<&'a (dyn Fn() -> i64 + Sync)>,
}

impl Default for ScanOptions<'_> {
    fn default() -> Self {
        Self {
            max_depth: SCAN_DEFAULT_MAX_DEPTH,
            max_results: SCAN_DEFAULT_MAX_RESULTS,
            max_folders: SCAN_DEFAULT_MAX_FOLDERS,
            max_duration_ms: SCAN_DEFAULT_MAX_DURATION_MS,
            ignored_folders: DEFAULT_IGNORED_FOLDERS.iter().map(|s| (*s).to_owned()).collect(),
            descend_into_repositories: false,
            follow_symlinks: true,
            concurrency: SCAN_DEFAULT_CONCURRENCY,
            cancel: None,
            now: None,
        }
    }
}

/// A folder waiting to be read, with where it really is on disk (for symlink cycle detection).
struct PendingFolder {
    path: PathBuf,
    real_path: PathBuf,
    depth: usize,
}

/// A sub-folder to search next.
struct ChildFolder {
    name: String,
    path: PathBuf,
    /// `<parent real>/<name>`, or the resolved target of a symlink.
    real_path: PathBuf,
    is_ignored: bool,
}

/// What reading one folder found.
struct FolderListing {
    is_repository: bool,
    children: Vec<ChildFolder>,
}

/// `true` when `folder/.git` exists (a directory, or the pointer file of a worktree or submodule).
fn has_git_entry(folder: &Path) -> bool {
    fs::metadata(folder.join(".git")).is_ok()
}

/// Reads one folder: it is a repository when its listing holds `.git`, and every sub-folder (real or a followed
/// symlink) becomes a child. Unreadable folders list as empty.
fn list_folder(folder: &PendingFolder, follow_symlinks: bool, ignored: &HashSet<&str>) -> FolderListing {
    // 1. Unreadable folder (permissions, removed meanwhile): skip it rather than fail the whole scan.
    let Ok(reader) = fs::read_dir(&folder.path) else {
        return FolderListing {
            is_repository: false,
            children: Vec::new(),
        };
    };
    // 2. Names with their kind; an entry that cannot be examined is skipped.
    let mut entries: Vec<(String, fs::FileType)> = Vec::new();
    for entry in reader.flatten() {
        if let Ok(kind) = entry.file_type() {
            entries.push((entry.file_name().to_string_lossy().into_owned(), kind));
        }
    }
    let is_repository = entries.iter().any(|(name, _)| name == ".git");
    // 3. Sorted, so the walk (and what survives a limit) does not depend on the file system's own order.
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut children = Vec::new();
    for (name, kind) in entries {
        // 4. `.git` is the repository's own data, never a folder to search.
        if name == ".git" {
            continue;
        }
        let path = folder.path.join(&name);
        let mut real_path = folder.real_path.join(&name);
        if kind.is_symlink() {
            if !follow_symlinks {
                continue;
            }
            // 5. A link counts only when it points at a folder; broken links and links to files are skipped.
            match (fs::metadata(&path), fs::canonicalize(&path)) {
                (Ok(meta), Ok(resolved)) if meta.is_dir() => real_path = resolved,
                _ => continue,
            }
        } else if !kind.is_dir() {
            continue;
        }
        let is_ignored = ignored.contains(name.as_str());
        children.push(ChildFolder {
            name,
            path,
            real_path,
            is_ignored,
        });
    }
    FolderListing {
        is_repository,
        children,
    }
}

/// Orders two strings like a case-insensitive locale compare, lower case before upper case on a tie.
fn locale_like(a: &str, b: &str) -> Ordering {
    let fold = a.to_lowercase().cmp(&b.to_lowercase());
    if fold != Ordering::Equal {
        return fold;
    }
    // Same letters, different case: `a` < `A`, so reverse the byte order (upper case has the smaller byte).
    b.cmp(a)
}

/// Compares two found repositories: by name, then by path, so the order is the same on every machine.
fn compare_repositories(a: &FoundRepository, b: &FoundRepository) -> Ordering {
    let by_name = locale_like(&a.name, &b.name);
    if by_name == Ordering::Equal {
        locale_like(&a.path.to_string_lossy(), &b.path.to_string_lossy())
    } else {
        by_name
    }
}

/// The wall clock in milliseconds.
fn wall_clock_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The git repositories under `root` (the root itself included when it is one), breadth-first and within the options'
/// limits. A root that does not exist or cannot be read yields an empty result.
pub fn scan_repositories(root: &Path, options: &ScanOptions<'_>) -> Result<ScanResult, ScanCancelled> {
    let concurrency = options.concurrency.max(1);
    let now = |options: &ScanOptions<'_>| options.now.map_or_else(wall_clock_ms, |clock| clock());
    let started_at = now(options);
    let ignored: HashSet<&str> = options.ignored_folders.iter().map(String::as_str).collect();

    let mut found: Vec<FoundRepository> = Vec::new();
    // Real paths already queued: stops symlink loops and lists a folder reached by two routes once.
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut folders_visited = 0usize;
    let mut truncated_by: Option<ScanLimit> = None;

    // A missing or unreadable root has nothing to list; `list_folder` returns an empty listing for it.
    let root_real = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    seen.insert(root_real.clone());
    let mut wave = vec![PendingFolder {
        path: root.to_path_buf(),
        real_path: root_real,
        depth: 0,
    }];

    while !wave.is_empty() && truncated_by.is_none() {
        if options.cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(ScanCancelled);
        }
        let mut next: Vec<PendingFolder> = Vec::new();
        // 1. Read the wave's folders `concurrency` at a time; the listings come back in queue order.
        let mut start = 0usize;
        while start < wave.len() && truncated_by.is_none() {
            let end = (start + concurrency).min(wave.len());
            let batch = &wave[start..end];
            let listings: Vec<FolderListing> = if batch.len() == 1 {
                vec![list_folder(&batch[0], options.follow_symlinks, &ignored)]
            } else {
                std::thread::scope(|scope| {
                    let handles: Vec<_> = batch
                        .iter()
                        .map(|folder| scope.spawn(|| list_folder(folder, options.follow_symlinks, &ignored)))
                        .collect();
                    // A reader thread that panicked reads as an empty folder; the scan goes on.
                    handles
                        .into_iter()
                        .map(|h| {
                            h.join().unwrap_or(FolderListing {
                                is_repository: false,
                                children: Vec::new(),
                            })
                        })
                        .collect()
                })
            };
            folders_visited += batch.len();
            // 2. Merge them one by one in order, so the result does not depend on which read finished first.
            for (folder, listing) in batch.iter().zip(listings) {
                if listing.is_repository {
                    found.push(FoundRepository {
                        path: folder.path.clone(),
                        name: base_name(&folder.path),
                    });
                    // One more than allowed proves the list is cut; exactly `max_results` and nothing left is complete.
                    if found.len() > options.max_results {
                        truncated_by = Some(ScanLimit::Results);
                        break;
                    }
                }
                // A repository is not searched further unless the caller wants its nested repositories.
                if (listing.is_repository && !options.descend_into_repositories)
                    || folder.depth >= options.max_depth
                {
                    continue;
                }
                for child in listing.children {
                    if !seen.insert(child.real_path.clone()) {
                        continue;
                    }
                    if child.is_ignored {
                        // An ignored name is never searched inside, but a repository that carries it still is one.
                        if has_git_entry(&child.path) {
                            found.push(FoundRepository {
                                path: child.path,
                                name: child.name,
                            });
                        }
                        continue;
                    }
                    next.push(PendingFolder {
                        path: child.path,
                        real_path: child.real_path,
                        depth: folder.depth + 1,
                    });
                }
            }
            // 3. Budgets: checked between batches so the walk stays responsive, and only when work is left.
            let work_left = !next.is_empty() || end < wave.len();
            if truncated_by.is_none() && folders_visited >= options.max_folders && work_left {
                truncated_by = Some(ScanLimit::Folders);
            } else if truncated_by.is_none()
                && now(options) - started_at >= options.max_duration_ms
                && work_left
            {
                truncated_by = Some(ScanLimit::Time);
            }
            start = end;
        }
        wave = next;
    }

    // Drop the extras in discovery (breadth-first) order, before sorting, so the shallow repositories are the ones kept.
    // This also covers a repository with an ignored name, which is added outside the check inside the loop.
    if found.len() > options.max_results {
        found.truncate(options.max_results);
        truncated_by = truncated_by.or(Some(ScanLimit::Results));
    }
    found.sort_by(compare_repositories);
    Ok(ScanResult {
        repositories: found,
        truncated_by,
        folders_visited,
    })
}

/// The last path segment, or the whole path when it has none (a root).
fn base_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.to_string_lossy().into_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}
