//! Pure path rules of the repository watchers: which `.git` path means which change reason, how the git directories of
//! a linked worktree are found, and which working-tree paths are inside an ignored folder.
//!
//! Ported: `$SRC` `packages/node/src/{git-dir-watcher,native-file-watcher,ignored-folders}.ts` (the pure functions).

use std::fs;
use std::path::{Path, PathBuf};

use gx_repo_model::reasons::RepoChangedReason;

/// The two directories a repository's metadata lives in (they are the same unless this is a linked worktree).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitDirs {
    /// This checkout's own directory: `HEAD`, `index`, `MERGE_HEAD`, `rebase-*`.
    pub git_dir: PathBuf,
    /// Where refs, `packed-refs`, `config`, `logs` and `worktrees` live.
    pub common_dir: PathBuf,
}

/// `working_dir/.git` is a directory for a normal clone. A linked worktree or a submodule has a FILE there holding
/// `gitdir: <path>` (maybe relative to `working_dir`); without resolving it every stat and listing silently misses.
fn resolve_git_dir(working_dir: &Path) -> PathBuf {
    let dot_git = working_dir.join(".git");
    // 1. A directory: the normal case.
    if fs::metadata(&dot_git).is_ok_and(|m| m.is_dir()) {
        return dot_git;
    }
    // 2. A pointer file: the first `gitdir:` line (JS `/^gitdir:\s*(.+)$/m`).
    if let Ok(bytes) = fs::read(&dot_git) {
        let text = String::from_utf8_lossy(&bytes);
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("gitdir:") {
                let pointed = rest.trim();
                if !pointed.is_empty() {
                    let path = Path::new(pointed);
                    return if path.is_absolute() {
                        path.to_path_buf()
                    } else {
                        working_dir.join(path)
                    };
                }
                break;
            }
        }
    }
    // 3. Neither (e.g. `.git` does not exist yet): the plain-directory guess.
    dot_git
}

/// Both directories of `working_dir`. A linked worktree's git dir holds a `commondir` file naming the main
/// repository's git dir (usually `../..`), where refs, `packed-refs` and the config are.
pub fn resolve_git_dirs(working_dir: &Path) -> GitDirs {
    let git_dir = resolve_git_dir(working_dir);
    if let Ok(text) = fs::read_to_string(git_dir.join("commondir")) {
        let pointed = text.trim();
        if !pointed.is_empty() {
            let path = Path::new(pointed);
            let common_dir = if path.is_absolute() {
                path.to_path_buf()
            } else {
                git_dir.join(path)
            };
            return GitDirs { git_dir, common_dir };
        }
    }
    GitDirs {
        common_dir: git_dir.clone(),
        git_dir,
    }
}

/// The first path segments that mean "history, refs or a repository-state marker changed".
const WATCHER_ROOTS: [&str; 11] = [
    "HEAD",
    "packed-refs",
    "refs",
    "MERGE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "REBASE_HEAD",
    "rebase-merge",
    "rebase-apply",
    "BISECT_LOG",
    "sequencer",
];

/// What a change at `relative_path` (relative to a git dir or the common dir) means, or `None` when it is noise.
///
/// - `*.lock` is ignored: git writes `<file>.lock` and renames it over `<file>`, and that rename produces the event.
/// - `FETCH_HEAD`, `ORIG_HEAD`, `COMMIT_EDITMSG`, `gc.pid`, `objects`, `hooks`, `modules`... are noise.
/// - `info/exclude` is a working-tree change (it decides which files status shows).
pub fn classify_git_path(relative_path: &str) -> Option<RepoChangedReason> {
    // 1. Either separator, empty segments dropped (`a//b`, leading `/`).
    let normalized = relative_path.replace('\\', "/");
    let segments: Vec<&str> = normalized.split('/').filter(|s| !s.is_empty()).collect();
    let first = *segments.first()?;
    let last = *segments.last()?;
    // 2. Git's temporary lock files.
    if last.ends_with(".lock") {
        return None;
    }
    // 3. History, refs and state markers.
    if WATCHER_ROOTS.contains(&first) {
        return Some(RepoChangedReason::Watcher);
    }
    match first {
        // 4. Only the reflogs that move with history: HEAD's and every ref's (branches, the stash).
        "logs" => {
            matches!(segments.get(1), Some(&"HEAD") | Some(&"refs")).then_some(RepoChangedReason::Watcher)
        }
        // 5. The index changes whenever something is staged.
        "index" => Some(RepoChangedReason::Worktree),
        "config" | "config.worktree" | "worktrees" => Some(RepoChangedReason::Config),
        "info" if segments.get(1) == Some(&"exclude") => Some(RepoChangedReason::Worktree),
        _ => None,
    }
}

/// How much a reload a reason causes: `Watcher` 3, `Config` 2, `Worktree` 1, any other 0.
fn strength(reason: RepoChangedReason) -> u8 {
    match reason {
        RepoChangedReason::Watcher => 3,
        RepoChangedReason::Config => 2,
        RepoChangedReason::Worktree => 1,
        _ => 0,
    }
}

/// The reason that makes a caller reload the most: `Watcher` > `Config` > `Worktree`. A tie keeps `a`.
pub fn strongest_reason(
    a: Option<RepoChangedReason>,
    b: Option<RepoChangedReason>,
) -> Option<RepoChangedReason> {
    match (a, b) {
        (None, other) | (other, None) => other,
        (Some(x), Some(y)) => Some(if strength(x) >= strength(y) { x } else { y }),
    }
}

/// True when `relative_path` is one of `ignore_paths` or inside one, matched on whole path segments: `dist` covers
/// `dist` and `dist/a.js` but not `distribution/x`. Both `/` and `\` separate segments.
pub fn is_under_ignored_path(relative_path: &str, ignore_paths: &[String]) -> bool {
    if ignore_paths.is_empty() {
        return false;
    }
    let normalized = relative_path.replace('\\', "/");
    ignore_paths.iter().any(|ignored| {
        normalized == *ignored
            || normalized
                .strip_prefix(ignored.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// The names of the top-level folders a batch of working-tree paths lies inside. A path of one segment is not counted
/// (it could be a file); a deeper path proves its first segment is a folder. `.git` is never a candidate.
pub fn top_level_folder_names(paths: &[String]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for path in paths {
        // 1. Slashes, then one leading `./` dropped (JS `.replace(/^\.\//, "")`).
        let slashed = path.replace('\\', "/");
        let trimmed = slashed.strip_prefix("./").unwrap_or(&slashed);
        let segments: Vec<&str> = trimmed.split('/').collect();
        let first = segments[0];
        // 2. At least two segments, a non-empty first one, never `.git`; each name once, in first-seen order.
        if segments.len() >= 2 && !first.is_empty() && first != ".git" && !names.iter().any(|n| n == first) {
            names.push(first.to_owned());
        }
    }
    names
}
