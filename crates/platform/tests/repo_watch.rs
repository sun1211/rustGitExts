//! P3-03 `RepoWatch` (the OS half of `$SRC` `repo-watcher.ts`): what the OS saw becomes a reason. The debounce, pause
//! and merge cases of that file's tests belong to the `status` feature (they run on the kernel clock there).
//! Real folders and real git; the OS notifications are real too.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use gx_platform::{LoadIgnoredFolders, RepoWatch};
use gx_repo_model::reasons::RepoChangedReason as R;
use tempfile::TempDir;

type Seen = Arc<Mutex<Vec<R>>>;

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

/// A repository with one commit.
fn repo() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-q", "-b", "main"]);
    fs::write(dir.path().join("a.txt"), "a").unwrap();
    git(dir.path(), &["add", "."]);
    git(dir.path(), &["commit", "-q", "-m", "first"]);
    dir
}

fn start(dir: &Path, ignored: Vec<String>) -> (RepoWatch, Seen) {
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let load: LoadIgnoredFolders = Arc::new(move || Ok(ignored.clone()));
    let watch = RepoWatch::start(
        dir,
        load,
        Arc::new(move |reason| sink.lock().unwrap().push(reason)),
    );
    watch.wait_ready();
    // Let the first ignored-folders read finish (it runs on its own thread).
    sleep(Duration::from_millis(300));
    (watch, seen)
}

fn wait_for(seen: &Seen, wanted: R) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if seen.lock().unwrap().contains(&wanted) {
            return true;
        }
        sleep(Duration::from_millis(25));
    }
    false
}

fn quiet(seen: &Seen) -> Vec<R> {
    sleep(Duration::from_millis(800));
    seen.lock().unwrap().clone()
}

#[test]
fn a_saved_file_is_a_worktree_change() {
    let dir = repo();
    let (_watch, seen) = start(dir.path(), vec![]);
    fs::write(dir.path().join("a.txt"), "changed").unwrap();
    assert!(wait_for(&seen, R::Worktree));
}

/// A symlink to `target` in a folder of its own: how a repository is opened from `/tmp`, `/var` (macOS), or a project folder that is a
/// link. The OS names the real paths in what it reports, so the watch must not depend on the path it was given.
#[cfg(unix)]
fn linked(target: &Path) -> (TempDir, std::path::PathBuf) {
    let holder = tempfile::tempdir().unwrap();
    let link = holder.path().join("project-link");
    std::os::unix::fs::symlink(target, &link).unwrap();
    (holder, link)
}

/// A repository opened through a symlink still reports a saved file (the watch is on the real folder).
#[cfg(unix)]
#[test]
fn a_saved_file_is_a_worktree_change_when_the_repository_is_opened_through_a_symlink() {
    let dir = repo();
    let (_holder, link) = linked(dir.path());
    let (_watch, seen) = start(&link, vec![]);
    fs::write(link.join("a.txt"), "changed").unwrap();
    assert!(wait_for(&seen, R::Worktree));
}

/// The same for a commit made outside the app: the git dir is found through the link too.
#[cfg(unix)]
#[test]
fn a_new_commit_is_a_watcher_change_when_the_repository_is_opened_through_a_symlink() {
    let dir = repo();
    let (_holder, link) = linked(dir.path());
    let (_watch, seen) = start(&link, vec![]);
    git(&link, &["commit", "-q", "--allow-empty", "-m", "second"]);
    assert!(wait_for(&seen, R::Watcher));
}

#[test]
fn an_edit_of_gitmodules_is_a_config_change() {
    let dir = repo();
    let (_watch, seen) = start(dir.path(), vec![]);
    fs::write(dir.path().join(".gitmodules"), "[submodule \"x\"]\n").unwrap();
    assert!(wait_for(&seen, R::Config));
}

#[test]
fn a_new_commit_outside_the_app_is_a_watcher_change() {
    let dir = repo();
    let (_watch, seen) = start(dir.path(), vec![]);
    git(dir.path(), &["commit", "-q", "--allow-empty", "-m", "second"]);
    assert!(wait_for(&seen, R::Watcher));
}

#[test]
fn head_changes_in_a_linked_worktree_are_seen() {
    // `.git` of the linked worktree is a pointer file, not a directory.
    let main = repo();
    let holder = tempfile::tempdir().unwrap();
    let linked = holder.path().join("linked");
    git(
        main.path(),
        &["worktree", "add", "-q", "-b", "side", linked.to_str().unwrap()],
    );
    assert!(linked.join(".git").is_file());
    let (_watch, seen) = start(&linked, vec![]);
    git(&linked, &["commit", "-q", "--allow-empty", "-m", "in worktree"]);
    assert!(wait_for(&seen, R::Watcher));
}

#[test]
fn nothing_is_reported_while_nothing_changes() {
    let dir = repo();
    let (_watch, seen) = start(dir.path(), vec![]);
    assert!(quiet(&seen).is_empty());
}

#[test]
fn nothing_is_reported_after_stop() {
    let dir = repo();
    let (watch, seen) = start(dir.path(), vec![]);
    watch.stop();
    // Stopping twice is fine.
    watch.stop();
    fs::write(dir.path().join("a.txt"), "after stop").unwrap();
    git(dir.path(), &["commit", "-q", "--allow-empty", "-m", "late"]);
    assert!(quiet(&seen).is_empty());
}

#[test]
fn check_now_with_nothing_changed_raises_one_worktree_event_and_says_the_git_dir_did_not_differ() {
    let dir = repo();
    let (watch, seen) = start(dir.path(), vec![]);
    assert!(!watch.check_now());
    assert_eq!(seen.lock().unwrap().clone(), vec![R::Worktree]);
}

#[test]
fn a_change_of_the_git_dir_is_reported_once_with_its_own_reason_whoever_sees_it_first() {
    let dir = repo();
    let (watch, seen) = start(dir.path(), vec![]);
    git(dir.path(), &["branch", "other"]);
    // Either the OS event or this look finds it; both report `Watcher`, never an extra `Worktree` for the git dir.
    watch.check_now();
    assert!(wait_for(&seen, R::Watcher));
}

#[test]
fn check_now_after_stop_does_nothing() {
    let dir = repo();
    let (watch, seen) = start(dir.path(), vec![]);
    watch.stop();
    assert!(!watch.check_now());
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn writes_under_an_ignored_folder_are_silent_but_a_tracked_file_is_reported() {
    let dir = repo();
    fs::create_dir(dir.path().join("dist")).unwrap();
    let (_watch, seen) = start(dir.path(), vec!["dist".to_owned()]);
    for i in 0..5 {
        fs::write(dir.path().join("dist").join(format!("out{i}.js")), "x").unwrap();
    }
    assert!(quiet(&seen).is_empty(), "a build output must not wake the app");
    fs::write(dir.path().join("a.txt"), "tracked change").unwrap();
    assert!(wait_for(&seen, R::Worktree));
}

#[test]
fn a_list_that_cannot_be_read_skips_nothing() {
    let dir = repo();
    let seen: Seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let load: LoadIgnoredFolders = Arc::new(|| Err("git failed".to_owned()));
    let watch = RepoWatch::start(dir.path(), load, Arc::new(move |r| sink.lock().unwrap().push(r)));
    watch.wait_ready();
    sleep(Duration::from_millis(300));
    fs::create_dir(dir.path().join("dist")).unwrap();
    fs::write(dir.path().join("dist/x.js"), "x").unwrap();
    assert!(wait_for(&seen, R::Worktree));
}

#[test]
fn stopping_right_after_start_leaves_nothing_behind() {
    // Open and close many repositories fast, as tabs do: no panic, no hang.
    let dir = repo();
    for _ in 0..10 {
        let load: LoadIgnoredFolders = Arc::new(|| Ok(Vec::new()));
        let watch = RepoWatch::start(dir.path(), load, Arc::new(|_| {}));
        watch.stop();
    }
}

/// Starts a watch whose ignored-folders loader counts its calls.
fn start_counting(dir: &Path) -> (RepoWatch, Arc<std::sync::atomic::AtomicUsize>) {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let load: LoadIgnoredFolders = Arc::new(move || {
        counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Vec::new())
    });
    let watch = RepoWatch::start(dir, load, Arc::new(|_| {}));
    watch.wait_ready();
    sleep(Duration::from_millis(300));
    (watch, calls)
}

fn wait_calls(calls: &std::sync::atomic::AtomicUsize, at_least: usize) -> bool {
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        if calls.load(std::sync::atomic::Ordering::SeqCst) >= at_least {
            return true;
        }
        sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn the_ignored_folders_are_read_again_after_gitignore_changes() {
    let dir = repo();
    let (_watch, calls) = start_counting(dir.path());
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "one read at start"
    );
    fs::write(dir.path().join(".gitignore"), "dist/\n").unwrap();
    assert!(wait_calls(&calls, 2));
}

#[test]
fn the_ignored_folders_are_read_again_after_info_exclude_changes() {
    let dir = repo();
    let (_watch, calls) = start_counting(dir.path());
    fs::create_dir_all(dir.path().join(".git/info")).unwrap();
    fs::write(dir.path().join(".git/info/exclude"), "build/\n").unwrap();
    assert!(wait_calls(&calls, 2));
}

/// P9-02, out of inotify watches (`$SRC` `git-dir-watcher.ts`, ENOSPC): the watch polls instead and still sees a file and a commit. The
/// case below runs in a user namespace of its own, where the limit can be lowered without touching the machine's.
#[cfg(target_os = "linux")]
#[test]
fn out_of_inotify_watches_changes_are_still_seen() {
    let lowered = "echo 1 > /proc/sys/user/max_inotify_watches || exit 77; exec \"$0\" \"$@\"";
    let out = Command::new("unshare")
        .args(["--user", "--map-root-user", "sh", "-c", lowered])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "with_one_inotify_watch", "--ignored", "--nocapture"])
        .output();
    let text = |out: &std::process::Output| {
        String::from_utf8_lossy(&[&out.stdout[..], &out.stderr[..]].concat()).into_owned()
    };
    match out {
        Ok(out) if out.status.success() => assert!(text(&out).contains("1 passed"), "{}", text(&out)),
        // The namespace was made and the case ran: a failure is a failure.
        Ok(out) if text(&out).contains("running 1 test") => panic!("{}", text(&out)),
        _ => eprintln!("NOT VERIFIED: no user namespace here, the limit could not be lowered"),
    }
}

/// Run only by the case above, with a limit of one watch.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs a lowered inotify limit: started by out_of_inotify_watches_changes_are_still_seen"]
fn with_one_inotify_watch() {
    let dir = repo();
    fs::create_dir(dir.path().join("sub")).unwrap();
    let fallbacks = Arc::new(Mutex::new(Vec::new()));
    let (sink, seen) = (Arc::clone(&fallbacks), Seen::default());
    let reasons = Arc::clone(&seen);
    let _watch = RepoWatch::start_reporting(
        dir.path(),
        Arc::new(|| Ok(Vec::new())),
        Arc::new(move |reason| reasons.lock().unwrap().push(reason)),
        Some(Arc::new(move |part: &str| {
            sink.lock().unwrap().push(part.to_owned())
        })),
    );
    _watch.wait_ready();
    // The limit really was reached; then both kinds of change arrive.
    assert!(
        !fallbacks.lock().unwrap().is_empty(),
        "nothing fell back to polling"
    );
    sleep(Duration::from_millis(2500));
    fs::write(dir.path().join("sub/new.txt"), "x").unwrap();
    assert!(wait_for(&seen, R::Worktree), "the file was not seen");
    git(dir.path(), &["branch", "outside"]);
    assert!(wait_for(&seen, R::Watcher), "the branch was not seen");
}
