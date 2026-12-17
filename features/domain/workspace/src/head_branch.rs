//! Cheap per-repository lookups for the Dashboard: no git process unless the layout is unusual.
//! Ported: `$SRC` `apps/desktop/src/main/head-branch.ts` (`readBranchFromHeadFile`, `mapWithConcurrency`).

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What the HEAD file says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadBranch {
    /// A branch (`ref: refs/heads/<name>`), slashes included.
    Branch(String),
    /// A detached HEAD (a raw object id).
    Detached,
    /// The layout needs git to answer (no repository, a HEAD that is neither a branch nor an id).
    Unknown,
}

/// The checked-out branch of the repository at `path`, read from its HEAD file. A `.git` pointer file (linked
/// worktree, submodule) is followed; anything odd answers [`HeadBranch::Unknown`] so the caller falls back to git.
pub fn read_branch_from_head_file(path: &Path) -> HeadBranch {
    // 1. `.git` must exist; a missing repository is left to git.
    let dot_git = path.join(".git");
    let Ok(info) = fs::metadata(&dot_git) else {
        return HeadBranch::Unknown;
    };
    let git_dir = if info.is_dir() {
        dot_git
    } else {
        // 2. Linked worktrees and submodules: `.git` is a file saying `gitdir: <path>` (relative to the folder).
        let Ok(text) = fs::read_to_string(&dot_git) else {
            return HeadBranch::Unknown;
        };
        let Some(pointer) = parse_gitdir_pointer(&text) else {
            return HeadBranch::Unknown;
        };
        // `Path::join` keeps an absolute pointer as it is, as `path.resolve` does.
        path.join(pointer)
    };
    // 3. The HEAD file.
    let Ok(head) = fs::read_to_string(git_dir.join("HEAD")) else {
        return HeadBranch::Unknown;
    };
    let head = head.trim();
    // 4. `ref: refs/heads/<name>` is a branch.
    if let Some(name) = head.strip_prefix("ref: refs/heads/") {
        if !name.is_empty() {
            return HeadBranch::Branch(name.to_owned());
        }
    }
    // 5. A raw id (40 to 64 lowercase hex digits) is a detached HEAD; anything else is left to git.
    let is_id =
        (40..=64).contains(&head.len()) && head.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if is_id {
        HeadBranch::Detached
    } else {
        HeadBranch::Unknown
    }
}

/// The first line of `text` that reads `gitdir: <path>`, with the path trimmed (`/^gitdir:\s*(.+)$/m`).
fn parse_gitdir_pointer(text: &str) -> Option<&str> {
    text.lines().find_map(|line| {
        let rest = line.strip_prefix("gitdir:")?.trim();
        if rest.is_empty() {
            None
        } else {
            Some(rest)
        }
    })
}

/// Runs `work` over `items`, at most `limit` at a time, and returns the results in the order of `items`.
pub fn map_with_concurrency<T: Sync, R: Send>(
    items: &[T],
    limit: usize,
    work: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    // 1. Workers take the next index from a shared counter, so no more than `limit` run at once.
    let next = AtomicUsize::new(0);
    let workers = limit.max(1).min(items.len());
    let mut slots: Vec<Option<R>> = (0..items.len()).map(|_| None).collect();
    let results = std::sync::Mutex::new(&mut slots);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::SeqCst);
                let Some(item) = items.get(index) else {
                    return;
                };
                let value = work(item);
                // 2. A poisoned lock only means another worker panicked; the slot is still ours to fill.
                let mut guard = results.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                guard[index] = Some(value);
            });
        }
    });
    slots.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    use super::*;

    fn repo_with_head(text: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("temp dir");
        fs::create_dir(dir.path().join(".git")).expect("mkdir");
        fs::write(dir.path().join(".git/HEAD"), text).expect("write");
        dir
    }

    #[test]
    fn reads_the_branch_name_slashes_included() {
        let repo = repo_with_head("ref: refs/heads/feature/x\n");
        assert_eq!(
            read_branch_from_head_file(repo.path()),
            HeadBranch::Branch("feature/x".into())
        );
    }

    #[test]
    fn a_raw_id_is_a_detached_head() {
        let repo = repo_with_head(&format!("{}\n", "a".repeat(40)));
        assert_eq!(read_branch_from_head_file(repo.path()), HeadBranch::Detached);
        // The edges of the hex alphabet count too.
        let repo = repo_with_head(&format!("{}{}", "0".repeat(20), "9f".repeat(10)));
        assert_eq!(read_branch_from_head_file(repo.path()), HeadBranch::Detached);
        // A 64-digit (sha256) id too.
        let repo = repo_with_head(&"b".repeat(64));
        assert_eq!(read_branch_from_head_file(repo.path()), HeadBranch::Detached);
    }

    #[test]
    fn a_dot_git_pointer_file_is_followed() {
        let repo = tempfile::tempdir().expect("temp dir");
        let real = tempfile::tempdir().expect("temp dir");
        fs::write(real.path().join("HEAD"), "ref: refs/heads/wt\n").expect("write");
        fs::write(
            repo.path().join(".git"),
            format!("gitdir: {}\n", real.path().display()),
        )
        .expect("write");
        assert_eq!(
            read_branch_from_head_file(repo.path()),
            HeadBranch::Branch("wt".into())
        );
    }

    #[test]
    fn a_relative_pointer_is_resolved_against_the_repository_folder() {
        let repo = tempfile::tempdir().expect("temp dir");
        fs::create_dir_all(repo.path().join("modules/sub")).expect("mkdir");
        fs::write(repo.path().join("modules/sub/HEAD"), "ref: refs/heads/rel\n").expect("write");
        fs::write(repo.path().join(".git"), "gitdir: modules/sub\n").expect("write");
        assert_eq!(
            read_branch_from_head_file(repo.path()),
            HeadBranch::Branch("rel".into())
        );
    }

    #[test]
    fn unusual_layouts_are_left_to_git() {
        // 1. No repository.
        let missing = tempfile::tempdir().expect("temp dir");
        assert_eq!(
            read_branch_from_head_file(&missing.path().join("missing")),
            HeadBranch::Unknown
        );
        // 2. A HEAD that is neither a branch nor an id.
        let repo = repo_with_head("ref: refs/remotes/origin/main\n");
        assert_eq!(read_branch_from_head_file(repo.path()), HeadBranch::Unknown);
        // 3. A `.git` file without a pointer.
        let odd = tempfile::tempdir().expect("temp dir");
        fs::write(odd.path().join(".git"), "nonsense\n").expect("write");
        assert_eq!(read_branch_from_head_file(odd.path()), HeadBranch::Unknown);
        // 4. An id that is too short or not hex.
        assert_eq!(
            read_branch_from_head_file(repo_with_head(&"a".repeat(39)).path()),
            HeadBranch::Unknown
        );
        assert_eq!(
            read_branch_from_head_file(repo_with_head(&"g".repeat(40)).path()),
            HeadBranch::Unknown
        );
        // 5. `ref: refs/heads/` with no name.
        assert_eq!(
            read_branch_from_head_file(repo_with_head("ref: refs/heads/\n").path()),
            HeadBranch::Unknown
        );
    }

    #[test]
    fn never_runs_more_than_the_limit_at_once_and_finishes_every_item() {
        let running = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let items = [1, 2, 3, 4, 5, 6, 7];
        let out = map_with_concurrency(&items, 3, |item| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(20));
            running.fetch_sub(1, Ordering::SeqCst);
            item * 10
        });
        // The results keep the order of the items.
        assert_eq!(out, vec![10, 20, 30, 40, 50, 60, 70]);
        assert_eq!(peak.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn an_empty_list_and_a_zero_limit_still_work() {
        let none: [i32; 0] = [];
        assert!(map_with_concurrency(&none, 4, |x| *x).is_empty());
        assert_eq!(map_with_concurrency(&[5], 0, |x| *x), vec![5]);
    }
}
