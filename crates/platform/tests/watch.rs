//! P2-09 watchers: ports of `$SRC` git-dir-watcher (24), native-file-watcher (6), polling-file-watcher (2) and
//! ignored-folders (15) tests, plus cases for what the thread model adds (stop joins its threads, no thread is left
//! after closing many repositories).
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use gx_platform::{
    classify_git_path, is_under_ignored_path, resolve_git_dirs, strongest_reason, top_level_folder_names,
    watch_by_polling, watch_git_dirs, FsEvent, FsEventKind, GitDirWatcher, GitDirWatcherOptions,
    IgnoredFolders, IgnoredFoldersOptions, NativeFileWatcher, WatchFn, WatchHandle, WatchOpenError,
    WatchOptions,
};
use gx_repo_model::reasons::RepoChangedReason as R;
use tempfile::{tempdir, TempDir};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Polls `read` until it is true or `limit` passes; returns the last answer.
fn wait_until(limit: Duration, mut read: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if read() {
            return true;
        }
        sleep(ms(25));
    }
    read()
}

fn git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.email=t@example.com", "-c", "user.name=T"])
        .args(args)
        .current_dir(cwd)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn make_repo() -> (TempDir, PathBuf) {
    let dir = tempdir().unwrap();
    let path = gx_test_support::real_path(dir.path()).unwrap();
    git(&path, &["init", "-q", "-b", "main"]);
    fs::write(path.join("a.txt"), "one\n").unwrap();
    git(&path, &["add", "a.txt"]);
    git(&path, &["commit", "-q", "-m", "first"]);
    (dir, path)
}

type Reasons = Arc<Mutex<Vec<R>>>;

fn recorder() -> (Reasons, gx_platform::OnChange) {
    let reasons: Reasons = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&reasons);
    (reasons, Arc::new(move |r| sink.lock().unwrap().push(r)))
}

fn has(reasons: &Reasons, reason: R) -> bool {
    reasons.lock().unwrap().contains(&reason)
}

fn start(dir: &Path, options: GitDirWatcherOptions) -> (Reasons, GitDirWatcher) {
    let (reasons, on_change) = recorder();
    let watcher = watch_git_dirs(resolve_git_dirs(dir), on_change, options);
    watcher.wait_ready();
    (reasons, watcher)
}

/// A backend whose handles never report anything: the events a sleeping machine drops.
fn deaf_fn() -> WatchFn {
    Arc::new(|_, _, _| Ok(Box::new(()) as WatchHandle))
}

/// A backend that cannot open recursive watches (out of inotify watches) and is deaf otherwise.
fn no_recursive_fn() -> WatchFn {
    Arc::new(|_, recursive, _| {
        if recursive {
            Err(WatchOpenError::Other("out of inotify watches".into()))
        } else {
            Ok(Box::new(()) as WatchHandle)
        }
    })
}

// ---------------- classify_git_path ----------------

#[test]
fn watch_classify_table() {
    let table: &[(&str, Option<R>)] = &[
        ("HEAD", Some(R::Watcher)),
        ("packed-refs", Some(R::Watcher)),
        ("refs/heads/main", Some(R::Watcher)),
        ("refs/heads/feature/x", Some(R::Watcher)),
        ("refs/remotes/origin/feature/x", Some(R::Watcher)),
        ("refs/tags/v1", Some(R::Watcher)),
        ("refs/stash", Some(R::Watcher)),
        ("logs/HEAD", Some(R::Watcher)),
        ("logs/refs/heads/main", Some(R::Watcher)),
        ("logs/refs/stash", Some(R::Watcher)),
        ("MERGE_HEAD", Some(R::Watcher)),
        ("CHERRY_PICK_HEAD", Some(R::Watcher)),
        ("REVERT_HEAD", Some(R::Watcher)),
        ("REBASE_HEAD", Some(R::Watcher)),
        ("rebase-merge", Some(R::Watcher)),
        ("rebase-merge/done", Some(R::Watcher)),
        ("rebase-apply/applying", Some(R::Watcher)),
        ("BISECT_LOG", Some(R::Watcher)),
        ("sequencer/todo", Some(R::Watcher)),
        ("index", Some(R::Worktree)),
        ("info/exclude", Some(R::Worktree)),
        ("config", Some(R::Config)),
        ("config.worktree", Some(R::Config)),
        ("worktrees", Some(R::Config)),
        ("worktrees/wt/HEAD", Some(R::Config)),
        // Git's temporary files: the rename that completes the update produces the real path's event.
        ("index.lock", None),
        ("HEAD.lock", None),
        ("packed-refs.lock", None),
        ("refs/heads/main.lock", None),
        ("config.lock", None),
        // Rewritten by every fetch / commit / gc: noise.
        ("FETCH_HEAD", None),
        ("ORIG_HEAD", None),
        ("COMMIT_EDITMSG", None),
        ("gc.pid", None),
        ("objects/ab/cdef", None),
        ("hooks/pre-commit", None),
        ("info/refs", None),
        ("modules/sub/HEAD", None),
        ("logs", None),
        ("logs/other", None),
        ("description", None),
        ("", None),
    ];
    for (path, expected) in table {
        assert_eq!(classify_git_path(path), *expected, "{path}");
    }
}

#[test]
fn watch_classify_understands_windows_separators() {
    assert_eq!(classify_git_path("refs\\heads\\feature\\x"), Some(R::Watcher));
    assert_eq!(classify_git_path("logs\\refs\\stash"), Some(R::Watcher));
    assert_eq!(classify_git_path("worktrees\\wt\\HEAD"), Some(R::Config));
    assert_eq!(classify_git_path("objects\\ab\\cdef"), None);
    assert_eq!(classify_git_path("refs\\heads\\main.lock"), None);
}

#[test]
fn watch_strongest_reason_ranks_watcher_over_config_over_worktree() {
    assert_eq!(
        strongest_reason(Some(R::Worktree), Some(R::Watcher)),
        Some(R::Watcher)
    );
    assert_eq!(
        strongest_reason(Some(R::Config), Some(R::Worktree)),
        Some(R::Config)
    );
    assert_eq!(
        strongest_reason(Some(R::Watcher), Some(R::Config)),
        Some(R::Watcher)
    );
    assert_eq!(strongest_reason(None, Some(R::Worktree)), Some(R::Worktree));
    assert_eq!(strongest_reason(Some(R::Config), None), Some(R::Config));
    assert_eq!(strongest_reason(None, None), None);
}

// ---------------- resolve_git_dirs ----------------

#[test]
fn watch_resolve_is_one_directory_for_a_normal_repository() {
    let (_g, dir) = make_repo();
    let dirs = resolve_git_dirs(&dir);
    assert_eq!(dirs.git_dir, dir.join(".git"));
    assert_eq!(dirs.common_dir, dir.join(".git"));
}

#[test]
fn watch_resolve_splits_a_linked_worktree_into_git_dir_and_common_dir() {
    let (_g, dir) = make_repo();
    let holder = tempdir().unwrap();
    let wt = gx_test_support::real_path(holder.path()).unwrap().join("wt");
    git(
        &dir,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "wtbranch"],
    );
    let dirs = resolve_git_dirs(&wt);
    assert_eq!(dirs.git_dir, dir.join(".git").join("worktrees").join("wt"));
    assert_eq!(
        gx_test_support::real_path(&dirs.common_dir).unwrap(),
        dir.join(".git")
    );
}

#[test]
fn watch_resolve_a_relative_gitdir_pointer_is_relative_to_the_working_dir() {
    let holder = tempdir().unwrap();
    let work = holder.path().join("work");
    fs::create_dir_all(work.join("real-git")).unwrap();
    fs::write(work.join(".git"), "gitdir: real-git\n").unwrap();
    assert_eq!(resolve_git_dirs(&work).git_dir, work.join("real-git"));
}

#[test]
fn watch_resolve_without_a_dot_git_guesses_the_plain_directory() {
    let holder = tempdir().unwrap();
    assert_eq!(
        resolve_git_dirs(holder.path()).git_dir,
        holder.path().join(".git")
    );
}

// ---------------- GitDirWatcher with real git ----------------

#[test]
fn watch_reports_a_branch_created_in_a_nested_folder() {
    let (_g, dir) = make_repo();
    let (reasons, _w) = start(&dir, GitDirWatcherOptions::default());
    git(&dir, &["branch", "feature/x"]);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Watcher)));
}

#[test]
fn watch_reports_a_change_made_inside_the_start_up_settle_window_once_it_is_over() {
    let (_g, dir) = make_repo();
    // No wait_ready: the branch is created right after the watcher starts, inside its first 250 ms, where events are
    // dropped on purpose (macOS replays older ones); the start-up check finds it.
    let (reasons, on_change) = recorder();
    let watcher = watch_git_dirs(resolve_git_dirs(&dir), on_change, GitDirWatcherOptions::default());
    git(&dir, &["branch", "made-in-the-settle-window"]);
    assert!(wait_until(Duration::from_secs(3), || has(&reasons, R::Watcher)));
    drop(watcher);
}

#[test]
fn watch_does_not_report_what_happened_before_it_started() {
    let (_g, dir) = make_repo();
    git(&dir, &["branch", "made-before-start"]);
    let (reasons, _w) = start(&dir, GitDirWatcherOptions::default());
    sleep(ms(700));
    assert!(
        reasons.lock().unwrap().is_empty(),
        "{:?}",
        reasons.lock().unwrap()
    );
}

#[test]
fn watch_reports_a_remote_tracking_ref_written_the_way_a_fetch_writes_it() {
    let (_g, dir) = make_repo();
    let (reasons, _w) = start(&dir, GitDirWatcherOptions::default());
    git(&dir, &["update-ref", "refs/remotes/origin/a", "HEAD"]);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Watcher)));
}

#[test]
fn watch_reports_a_moved_nested_remote_ref() {
    let (_g, dir) = make_repo();
    git(&dir, &["update-ref", "refs/remotes/origin/feature/x", "HEAD"]);
    let (reasons, _w) = start(&dir, GitDirWatcherOptions::default());
    fs::write(dir.join("b.txt"), "two\n").unwrap();
    git(&dir, &["add", "b.txt"]);
    git(&dir, &["commit", "-q", "-m", "second"]);
    reasons.lock().unwrap().clear();
    git(&dir, &["update-ref", "refs/remotes/origin/feature/x", "HEAD"]);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Watcher)));
}

#[test]
fn watch_reports_a_stash() {
    let (_g, dir) = make_repo();
    fs::write(dir.join("a.txt"), "changed\n").unwrap();
    let (reasons, _w) = start(&dir, GitDirWatcherOptions::default());
    git(&dir, &["stash", "push", "-q", "-m", "wip"]);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Watcher)));
}

#[test]
fn watch_reports_a_config_change_as_config_only() {
    let (_g, dir) = make_repo();
    let (reasons, _w) = start(&dir, GitDirWatcherOptions::default());
    git(&dir, &["config", "user.email", "x@example.com"]);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Config)));
    assert!(!has(&reasons, R::Watcher));
}

#[test]
fn watch_reports_staging_as_worktree_only() {
    let (_g, dir) = make_repo();
    fs::write(dir.join("c.txt"), "new\n").unwrap();
    let (reasons, _w) = start(&dir, GitDirWatcherOptions::default());
    git(&dir, &["add", "c.txt"]);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Worktree)));
    assert!(!has(&reasons, R::Watcher));
}

#[test]
fn watch_survives_git_gc_and_reports_it_as_history() {
    let (_g, dir) = make_repo();
    git(&dir, &["branch", "b1"]);
    git(&dir, &["branch", "b2"]);
    let (reasons, _w) = start(&dir, GitDirWatcherOptions::default());
    git(&dir, &["gc", "-q"]);
    assert!(wait_until(Duration::from_secs(4), || !reasons
        .lock()
        .unwrap()
        .is_empty()));
    sleep(ms(300));
    let seen = reasons.lock().unwrap().clone();
    assert!(
        seen.iter().all(|r| matches!(r, R::Watcher | R::Worktree)),
        "{seen:?}"
    );
    assert!(seen.contains(&R::Watcher));
}

#[test]
fn watch_is_silent_for_gits_own_noise() {
    let (_g, dir) = make_repo();
    let (reasons, _w) = start(&dir, GitDirWatcherOptions::default());
    fs::write(dir.join(".git/index.lock"), "").unwrap();
    fs::write(dir.join(".git/FETCH_HEAD"), "x\n").unwrap();
    fs::write(dir.join(".git/COMMIT_EDITMSG"), "x\n").unwrap();
    fs::write(dir.join(".git/refs/heads/pending.lock"), "").unwrap();
    sleep(ms(700));
    assert!(
        reasons.lock().unwrap().is_empty(),
        "{:?}",
        reasons.lock().unwrap()
    );
}

#[test]
fn watch_reports_changes_in_a_linked_worktree_and_in_the_main_checkout() {
    let (_g, dir) = make_repo();
    let holder = tempdir().unwrap();
    let wt = gx_test_support::real_path(holder.path()).unwrap().join("wt");
    git(
        &dir,
        &["worktree", "add", "-q", wt.to_str().unwrap(), "-b", "wtbranch"],
    );
    let (reasons, _w) = start(&wt, GitDirWatcherOptions::default());
    // A commit made in the worktree moves its branch, which lives in the common dir.
    fs::write(wt.join("w.txt"), "w\n").unwrap();
    git(&wt, &["add", "w.txt"]);
    git(&wt, &["commit", "-q", "-m", "in the worktree"]);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Watcher)));
    // A branch created in the main checkout is a ref of the very same repository.
    sleep(ms(500));
    reasons.lock().unwrap().clear();
    git(&dir, &["branch", "made-in-main"]);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Watcher)));
}

#[test]
fn watch_check_now_reports_a_change_the_events_missed_with_the_right_reason() {
    let (_g, dir) = make_repo();
    let options = GitDirWatcherOptions {
        watch_fn: Some(deaf_fn()),
        settle: ms(10),
        ..GitDirWatcherOptions::default()
    };
    let (reasons, w) = start(&dir, options);
    assert!(!w.check_now());
    assert!(reasons.lock().unwrap().is_empty());
    git(&dir, &["branch", "while-asleep"]);
    assert!(w.check_now());
    assert_eq!(*reasons.lock().unwrap(), vec![R::Watcher]);
    // Reported once: the snapshot moved on.
    assert!(!w.check_now());
}

#[test]
fn watch_check_now_reports_config_and_worktree_with_their_own_reason_and_the_strongest_when_several() {
    let (_g, dir) = make_repo();
    let options = GitDirWatcherOptions {
        watch_fn: Some(deaf_fn()),
        settle: ms(10),
        ..GitDirWatcherOptions::default()
    };
    let (reasons, w) = start(&dir, options);
    git(&dir, &["config", "user.name", "Someone"]);
    assert!(w.check_now());
    assert_eq!(*reasons.lock().unwrap(), vec![R::Config]);
    fs::write(dir.join("z.txt"), "z\n").unwrap();
    git(&dir, &["add", "z.txt"]);
    assert!(w.check_now());
    assert_eq!(*reasons.lock().unwrap(), vec![R::Config, R::Worktree]);
    // Both at once: one report, the stronger reason.
    git(&dir, &["config", "user.name", "Another"]);
    git(&dir, &["branch", "both"]);
    reasons.lock().unwrap().clear();
    assert!(w.check_now());
    assert_eq!(*reasons.lock().unwrap(), vec![R::Watcher]);
}

#[test]
fn watch_does_not_announce_an_events_change_a_second_time_when_check_now_follows() {
    let (_g, dir) = make_repo();
    let (reasons, w) = start(&dir, GitDirWatcherOptions::default());
    git(&dir, &["branch", "once"]);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Watcher)));
    // Right after the event (its snapshot refresh may still be pending) the check must find nothing new. The count of
    // reports is not asserted: one git command writes several files, so later events of the SAME command may still land.
    assert!(!w.check_now());
    sleep(ms(500));
    assert!(!w.check_now());
}

#[test]
fn watch_falls_back_to_polling_when_a_recursive_watch_cannot_be_opened_and_still_sees_a_nested_ref() {
    let (_g, dir) = make_repo();
    let fallbacks: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&fallbacks);
    let options = GitDirWatcherOptions {
        watch_fn: Some(no_recursive_fn()),
        fallback_poll: ms(80),
        settle: ms(10),
        on_fallback: Some(Arc::new(move |part| sink.lock().unwrap().push(part.to_owned()))),
        ..GitDirWatcherOptions::default()
    };
    let (reasons, w) = start(&dir, options);
    assert!(w.is_polling());
    assert!(fallbacks.lock().unwrap().contains(&"refs".to_owned()));
    fs::create_dir_all(dir.join(".git/refs/remotes/origin/feature")).unwrap();
    git(&dir, &["update-ref", "refs/remotes/origin/feature/x", "HEAD"]);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Watcher)));
}

#[test]
fn watch_does_not_poll_just_because_logs_refs_does_not_exist_yet() {
    let (_g, dir) = make_repo();
    // A backend that reports "folder missing" for everything that does not exist, as the real one does.
    let fallbacks = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&fallbacks);
    let options = GitDirWatcherOptions {
        on_fallback: Some(Arc::new(move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        })),
        ..GitDirWatcherOptions::default()
    };
    let (_reasons, w) = start(&dir, options);
    assert_eq!(fallbacks.load(Ordering::SeqCst), 0);
    assert!(!w.is_polling());
}

#[test]
fn watch_can_pause_the_fallback_poll_and_resume_it() {
    let (_g, dir) = make_repo();
    let options = GitDirWatcherOptions {
        watch_fn: Some(no_recursive_fn()),
        fallback_poll: ms(60),
        settle: ms(10),
        ..GitDirWatcherOptions::default()
    };
    let (reasons, w) = start(&dir, options);
    w.set_polling_enabled(false);
    git(&dir, &["branch", "while-paused"]);
    sleep(ms(400));
    assert!(reasons.lock().unwrap().is_empty());
    w.set_polling_enabled(true);
    assert!(wait_until(Duration::from_secs(4), || has(&reasons, R::Watcher)));
}

#[test]
fn watch_reports_nothing_after_stop() {
    let (_g, dir) = make_repo();
    let (reasons, w) = start(&dir, GitDirWatcherOptions::default());
    w.stop();
    git(&dir, &["branch", "after-stop"]);
    sleep(ms(600));
    assert!(reasons.lock().unwrap().is_empty());
    assert!(!w.check_now());
}

#[test]
fn watch_tells_the_caller_when_the_ignore_rules_change() {
    let (_g, dir) = make_repo();
    let changes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&changes);
    let options = GitDirWatcherOptions {
        on_exclude_changed: Some(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })),
        ..GitDirWatcherOptions::default()
    };
    let (reasons, _w) = start(&dir, options);
    fs::create_dir_all(dir.join(".git/info")).unwrap();
    fs::write(dir.join(".git/info/exclude"), "secret/\n").unwrap();
    assert!(wait_until(Duration::from_secs(4), || changes
        .load(Ordering::SeqCst)
        > 0));
    assert!(wait_until(Duration::from_secs(2), || has(&reasons, R::Worktree)));
}

// ---------------- start-up replay (macOS FSEvents) ----------------

/// A backend that reports a change the moment a handle opens: what FSEvents does with recent history.
fn replaying_fn() -> WatchFn {
    Arc::new(|path, _recursive, sink| {
        sink(gx_platform::WatchSignal::Changed(vec![path.join("HEAD")]));
        Ok(Box::new(()) as WatchHandle)
    })
}

#[test]
fn watch_drops_events_replayed_inside_the_settle_window() {
    let (_g, dir) = make_repo();
    // A long settle window, so everything the backend replays at open falls inside it.
    let options = GitDirWatcherOptions {
        watch_fn: Some(replaying_fn()),
        settle: ms(400),
        ..GitDirWatcherOptions::default()
    };
    let (reasons, on_change) = recorder();
    let watcher = watch_git_dirs(resolve_git_dirs(&dir), on_change, options);
    sleep(ms(200));
    assert!(
        reasons.lock().unwrap().is_empty(),
        "{:?}",
        reasons.lock().unwrap()
    );
    drop(watcher);
}

#[test]
fn watch_native_drops_events_replayed_inside_the_settle_window() {
    let dir = tempdir().unwrap();
    let replay: WatchFn = Arc::new(|path, _r, sink| {
        sink(gx_platform::WatchSignal::Changed(vec![path.join("replayed.txt")]));
        Ok(Box::new(()) as WatchHandle)
    });
    let (events, listener) = collecting_listener();
    let guard = NativeFileWatcher::new(ms(20)).with_watch_fn(replay).watch(
        dir.path(),
        &WatchOptions::default(),
        listener,
    );
    sleep(ms(200));
    drop(guard);
    assert!(events.lock().unwrap().is_empty(), "{:?}", events.lock().unwrap());
}

// ---------------- polling watcher ----------------

fn collecting_listener() -> (Arc<Mutex<Vec<FsEvent>>>, gx_platform::FsListener) {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    (
        events,
        Arc::new(move |batch: &[FsEvent]| sink.lock().unwrap().extend_from_slice(batch)),
    )
}

#[test]
fn watch_polling_reports_a_created_file_on_the_next_poll() {
    let dir = tempdir().unwrap();
    let (events, listener) = collecting_listener();
    let guard = watch_by_polling(dir.path(), &WatchOptions::default(), ms(20), listener);
    sleep(ms(80));
    fs::write(dir.path().join("new.txt"), "hi").unwrap();
    assert!(wait_until(Duration::from_secs(2), || events
        .lock()
        .unwrap()
        .iter()
        .any(|e| e.kind == FsEventKind::Create && e.path == "new.txt")));
    drop(guard);
}

#[test]
fn watch_polling_treats_the_first_walk_as_the_baseline() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("existing.txt"), "already here").unwrap();
    let (events, listener) = collecting_listener();
    let guard = watch_by_polling(dir.path(), &WatchOptions::default(), ms(20), listener);
    sleep(ms(200));
    drop(guard);
    assert!(events.lock().unwrap().is_empty());
}

#[test]
fn watch_polling_reports_update_and_delete_and_skips_git_and_node_modules() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("keep.txt"), "1").unwrap();
    fs::write(dir.path().join("gone.txt"), "1").unwrap();
    fs::create_dir_all(dir.path().join(".git")).unwrap();
    fs::create_dir_all(dir.path().join("node_modules")).unwrap();
    let (events, listener) = collecting_listener();
    let guard = watch_by_polling(dir.path(), &WatchOptions::default(), ms(20), listener);
    sleep(ms(100));
    fs::write(dir.path().join("keep.txt"), "changed content").unwrap();
    fs::remove_file(dir.path().join("gone.txt")).unwrap();
    fs::write(dir.path().join(".git/index"), "x").unwrap();
    fs::write(dir.path().join("node_modules/pkg.js"), "x").unwrap();
    assert!(wait_until(Duration::from_secs(2), || events
        .lock()
        .unwrap()
        .len()
        >= 2));
    sleep(ms(100));
    drop(guard);
    let seen = events.lock().unwrap().clone();
    assert!(
        seen.contains(&FsEvent {
            kind: FsEventKind::Update,
            path: "keep.txt".into()
        }),
        "{seen:?}"
    );
    assert!(
        seen.contains(&FsEvent {
            kind: FsEventKind::Delete,
            path: "gone.txt".into()
        }),
        "{seen:?}"
    );
    assert!(
        !seen
            .iter()
            .any(|e| e.path.contains("index") || e.path.contains("pkg.js")),
        "{seen:?}"
    );
}

#[test]
fn watch_polling_reports_nothing_after_the_guard_is_dropped() {
    let dir = tempdir().unwrap();
    let (events, listener) = collecting_listener();
    let guard = watch_by_polling(dir.path(), &WatchOptions::default(), ms(20), listener);
    sleep(ms(60));
    drop(guard);
    fs::write(dir.path().join("late.txt"), "x").unwrap();
    sleep(ms(200));
    assert!(events.lock().unwrap().is_empty());
}

// ---------------- native watcher ----------------

#[test]
fn watch_native_reports_a_changed_file_batched() {
    let dir = tempdir().unwrap();
    let (events, listener) = collecting_listener();
    let guard = NativeFileWatcher::new(ms(20)).watch(dir.path(), &WatchOptions::default(), listener);
    // Past the start-up settle window, so the change is a real one.
    sleep(ms(400));
    fs::write(dir.path().join("a.txt"), "1").unwrap();
    fs::write(dir.path().join("b.txt"), "2").unwrap();
    assert!(wait_until(Duration::from_secs(3), || events
        .lock()
        .unwrap()
        .iter()
        .any(|e| e.path.ends_with("a.txt"))));
    drop(guard);
}

#[test]
fn watch_native_ignores_git_and_node_modules() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join(".git")).unwrap();
    fs::create_dir(dir.path().join("node_modules")).unwrap();
    let (events, listener) = collecting_listener();
    let guard = NativeFileWatcher::new(ms(20)).watch(dir.path(), &WatchOptions::default(), listener);
    sleep(ms(400));
    fs::write(dir.path().join(".git/index"), "x").unwrap();
    fs::write(dir.path().join("node_modules/pkg.js"), "x").unwrap();
    sleep(ms(600));
    drop(guard);
    assert!(!events
        .lock()
        .unwrap()
        .iter()
        .any(|e| e.path.contains("index") || e.path.contains("pkg.js")));
}

#[test]
fn watch_native_does_not_report_what_happened_before_it_started() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("existing.txt"), "already here").unwrap();
    let (events, listener) = collecting_listener();
    let guard = NativeFileWatcher::new(ms(20)).watch(dir.path(), &WatchOptions::default(), listener);
    sleep(ms(500));
    drop(guard);
    assert!(events.lock().unwrap().is_empty());
}

#[test]
fn watch_native_ignore_paths_drops_an_ignored_folder_and_follows_a_list_filled_in_later() {
    let dir = tempdir().unwrap();
    fs::create_dir(dir.path().join("dist")).unwrap();
    fs::create_dir(dir.path().join("distribution")).unwrap();
    let ignored: Arc<Mutex<Arc<Vec<String>>>> = Arc::new(Mutex::new(Arc::new(Vec::new())));
    let source = Arc::clone(&ignored);
    let options = WatchOptions {
        ignore: Vec::new(),
        ignore_paths: Some(Arc::new(move || Arc::clone(&source.lock().unwrap()))),
    };
    let (events, listener) = collecting_listener();
    let guard = NativeFileWatcher::new(ms(20)).watch(dir.path(), &options, listener);
    sleep(ms(400));
    // Nothing is ignored yet: behaviour as before.
    fs::write(dir.path().join("dist/early.js"), "x").unwrap();
    assert!(wait_until(Duration::from_secs(2), || events
        .lock()
        .unwrap()
        .iter()
        .any(|e| e.path.contains("early.js"))));
    events.lock().unwrap().clear();
    *ignored.lock().unwrap() = Arc::new(vec!["dist".to_owned()]);
    fs::write(dir.path().join("dist/late.js"), "x").unwrap();
    fs::write(dir.path().join("distribution/kept.js"), "x").unwrap();
    fs::write(dir.path().join("tracked.txt"), "x").unwrap();
    assert!(wait_until(Duration::from_secs(3), || {
        let paths: Vec<String> = events.lock().unwrap().iter().map(|e| e.path.clone()).collect();
        paths.iter().any(|p| p.contains("kept.js")) && paths.iter().any(|p| p.contains("tracked.txt"))
    }));
    assert!(!events.lock().unwrap().iter().any(|e| e.path.contains("late.js")));
    drop(guard);
}

#[test]
fn watch_native_falls_back_to_polling_when_the_recursive_watch_cannot_open() {
    let dir = tempdir().unwrap();
    let (events, listener) = collecting_listener();
    let watcher = NativeFileWatcher::new(ms(30)).with_watch_fn(no_recursive_fn());
    let guard = watcher.watch(dir.path(), &WatchOptions::default(), listener);
    sleep(ms(150));
    fs::write(dir.path().join("polled.txt"), "x").unwrap();
    assert!(wait_until(Duration::from_secs(3), || events
        .lock()
        .unwrap()
        .iter()
        .any(|e| e.path == "polled.txt")));
    drop(guard);
}

#[test]
fn watch_native_stop_ends_its_threads() {
    let dir = tempdir().unwrap();
    let (events, listener) = collecting_listener();
    let mut guard = NativeFileWatcher::new(ms(20)).watch(dir.path(), &WatchOptions::default(), listener);
    sleep(ms(300));
    guard.stop();
    fs::write(dir.path().join("after.txt"), "x").unwrap();
    sleep(ms(300));
    assert!(events.lock().unwrap().is_empty());
}

// ---------------- is_under_ignored_path / top_level_folder_names ----------------

#[test]
fn watch_ignored_path_matches_the_folder_itself_and_anything_inside_on_whole_segments() {
    let d = |s: &str| vec![s.to_owned()];
    assert!(is_under_ignored_path("dist", &d("dist")));
    assert!(is_under_ignored_path("dist/a.js", &d("dist")));
    assert!(is_under_ignored_path("dist/deep/er/a.js", &d("dist")));
    assert!(!is_under_ignored_path("distribution/x", &d("dist")));
    assert!(!is_under_ignored_path("src/dist/a.js", &d("dist")));
    assert!(is_under_ignored_path(
        "packages/app/build/x.js",
        &d("packages/app/build")
    ));
    assert!(!is_under_ignored_path(
        "packages/app/buildings/x.js",
        &d("packages/app/build")
    ));
}

#[test]
fn watch_ignored_path_understands_windows_separators_and_an_empty_list() {
    assert!(is_under_ignored_path("dist\\a.js", &["dist".to_owned()]));
    assert!(!is_under_ignored_path("dist/a.js", &[]));
}

fn strs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn watch_top_level_names_the_first_segment_of_every_path_inside_a_folder() {
    assert_eq!(
        top_level_folder_names(&strs(&["dist/a.js", "dist/sub/b.js", "src/x.ts"])),
        ["dist", "src"]
    );
}

#[test]
fn watch_top_level_does_not_count_a_path_of_one_segment() {
    assert!(top_level_folder_names(&strs(&["README.md", "dist"])).is_empty());
}

#[test]
fn watch_top_level_reads_windows_separators_and_a_leading_dot_slash() {
    assert_eq!(
        top_level_folder_names(&strs(&["target\\debug\\app.exe", "./out/a.js"])),
        ["target", "out"]
    );
}

#[test]
fn watch_top_level_never_names_dot_git() {
    assert!(top_level_folder_names(&strs(&[".git/index", ".git/refs/heads/main"])).is_empty());
}

// ---------------- IgnoredFolders (real timers, 100 ms quiet period) ----------------

struct Fixture {
    ignored: IgnoredFolders,
    reads: Arc<AtomicUsize>,
}

/// `lists[n]` is git's answer on the n-th read (the last repeats); `entries` is the top level on every listing.
fn ignored_fixture(lists: Vec<Vec<&'static str>>, entries: Arc<Mutex<Vec<String>>>) -> Fixture {
    let reads = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&reads);
    let ignored = IgnoredFolders::new(IgnoredFoldersOptions {
        working_dir: PathBuf::from("/repo"),
        load: Arc::new(move || {
            let n = counter.fetch_add(1, Ordering::SeqCst);
            Ok(lists[n.min(lists.len() - 1)]
                .iter()
                .map(|s| (*s).to_owned())
                .collect())
        }),
        reload_delay: ms(100),
        list_entries: Some(Arc::new(move |_| Ok(entries.lock().unwrap().clone()))),
    });
    Fixture { ignored, reads }
}

fn entries_of(items: &[&str]) -> Arc<Mutex<Vec<String>>> {
    Arc::new(Mutex::new(strs(items)))
}

impl Fixture {
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
    fn paths(&self) -> Vec<String> {
        self.ignored.paths().as_ref().clone()
    }
}

#[test]
fn watch_ignored_reads_once_at_start_and_nothing_is_skipped_before_that() {
    let f = ignored_fixture(vec![vec!["dist"]], entries_of(&["src"]));
    assert!(f.paths().is_empty());
    f.ignored.start();
    assert!(wait_until(Duration::from_secs(2), || f.paths() == ["dist"]));
    assert_eq!(f.reads(), 1);
}

#[test]
fn watch_ignored_reads_again_after_the_quiet_period_when_a_new_top_level_folder_appears() {
    let f = ignored_fixture(vec![vec![], vec!["dist"]], entries_of(&["src"]));
    f.ignored.start();
    assert!(wait_until(Duration::from_secs(2), || f.reads() == 1));
    sleep(ms(30));
    assert!(f.paths().is_empty());
    f.ignored.note_batch(&strs(&["dist/main.js", "dist/vendor.js"]));
    sleep(ms(50));
    assert_eq!(f.reads(), 1, "must wait for the quiet period");
    assert!(wait_until(Duration::from_secs(2), || f.reads() == 2));
    assert!(wait_until(Duration::from_secs(1), || f.paths() == ["dist"]));
}

#[test]
fn watch_ignored_asks_for_one_read_per_new_folder_however_many_events() {
    let entries = entries_of(&["src"]);
    let f = ignored_fixture(vec![vec![], vec!["dist"]], Arc::clone(&entries));
    f.ignored.start();
    assert!(wait_until(Duration::from_secs(2), || f.reads() == 1));
    entries.lock().unwrap().push("dist".to_owned());
    for i in 0..50 {
        f.ignored.note_batch(&[format!("dist/chunk-{i}.js")]);
        sleep(ms(10));
    }
    sleep(ms(500));
    // Neither one read per event, nor a read kept waiting for the build to go quiet.
    assert_eq!(f.reads(), 2);
}

#[test]
fn watch_ignored_does_not_read_again_for_folders_that_existed_at_the_last_read() {
    let f = ignored_fixture(vec![vec!["out"]], entries_of(&["src", "out"]));
    f.ignored.start();
    assert!(wait_until(Duration::from_secs(2), || f.reads() == 1));
    f.ignored.note_batch(&strs(&["src/a.ts", "out/b.js"]));
    sleep(ms(400));
    assert_eq!(f.reads(), 1);
}

#[test]
fn watch_ignored_does_not_read_again_for_a_one_segment_path_or_dot_git() {
    let f = ignored_fixture(vec![vec![]], entries_of(&["src"]));
    f.ignored.start();
    assert!(wait_until(Duration::from_secs(2), || f.reads() == 1));
    f.ignored.note_batch(&strs(&["NEWFILE.md", "dist", ".git/index"]));
    sleep(ms(400));
    assert_eq!(f.reads(), 1);
}

#[test]
fn watch_ignored_compares_what_arrived_before_the_first_read_finished_with_its_listing() {
    // The first listing is slow: both batches arrive while it is running.
    let reads = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&reads);
    let ignored = IgnoredFolders::new(IgnoredFoldersOptions {
        working_dir: PathBuf::from("/repo"),
        load: Arc::new(move || {
            let n = counter.fetch_add(1, Ordering::SeqCst);
            Ok(if n == 0 { vec![] } else { vec!["dist".to_owned()] })
        }),
        reload_delay: ms(100),
        list_entries: Some(Arc::new(|_| {
            sleep(ms(150));
            Ok(vec!["src".to_owned()])
        })),
    });
    ignored.start();
    sleep(ms(30));
    // `src` existed (the listing has it); `dist` did not, and its events came while the first read was still running.
    ignored.note_batch(&strs(&["src/a.ts", "dist/a.js"]));
    assert!(wait_until(Duration::from_secs(3), || reads
        .load(Ordering::SeqCst)
        == 2));
    assert!(wait_until(Duration::from_secs(1), || ignored.paths().as_ref()
        == &["dist".to_owned()]));
}

#[test]
fn watch_ignored_reads_again_when_the_rules_change_debounced() {
    let f = ignored_fixture(vec![vec![], vec!["out"]], entries_of(&["src"]));
    f.ignored.start();
    assert!(wait_until(Duration::from_secs(2), || f.reads() == 1));
    f.ignored.rules_changed();
    f.ignored.rules_changed();
    assert!(wait_until(Duration::from_secs(2), || f.paths() == ["out"]));
    sleep(ms(300));
    assert_eq!(f.reads(), 2, "two triggers inside the quiet period are one read");
}

#[test]
fn watch_ignored_keeps_the_last_list_when_a_read_fails_and_works_afterwards() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let ignored = IgnoredFolders::new(IgnoredFoldersOptions {
        working_dir: PathBuf::from("/repo"),
        load: Arc::new(move || match counter.fetch_add(1, Ordering::SeqCst) + 1 {
            1 => Ok(vec!["dist".to_owned()]),
            2 => Err("git failed".to_owned()),
            _ => Ok(vec!["dist".to_owned(), "out".to_owned()]),
        }),
        reload_delay: ms(100),
        list_entries: Some(Arc::new(|_| Ok(vec!["src".to_owned()]))),
    });
    ignored.start();
    assert!(wait_until(Duration::from_secs(2), || calls
        .load(Ordering::SeqCst)
        == 1));
    ignored.rules_changed();
    assert!(wait_until(Duration::from_secs(2), || calls
        .load(Ordering::SeqCst)
        == 2));
    sleep(ms(50));
    assert_eq!(ignored.paths().as_ref(), &["dist".to_owned()]);
    ignored.rules_changed();
    assert!(wait_until(Duration::from_secs(2), || ignored.paths().as_ref()
        == &["dist".to_owned(), "out".to_owned()]));
}

#[test]
fn watch_ignored_treats_every_folder_as_new_once_when_the_top_level_cannot_be_listed() {
    let reads = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&reads);
    let ignored = IgnoredFolders::new(IgnoredFoldersOptions {
        working_dir: PathBuf::from("/repo"),
        load: Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(vec!["dist".to_owned()])
        }),
        reload_delay: ms(100),
        list_entries: Some(Arc::new(|_| Err(std::io::Error::other("EACCES")))),
    });
    ignored.start();
    assert!(wait_until(Duration::from_secs(2), || reads
        .load(Ordering::SeqCst)
        == 1));
    ignored.note_batch(&strs(&["src/a.ts"]));
    assert!(wait_until(Duration::from_secs(2), || reads
        .load(Ordering::SeqCst)
        == 2));
    // Like `$SRC`: each read replaces the known set with the (empty) listing, so a later batch for `src` asks for
    // another read. The cost is one read per batch for as long as the folder cannot be listed, never a missed one.
    ignored.note_batch(&strs(&["src/b.ts"]));
    assert!(wait_until(Duration::from_secs(2), || reads
        .load(Ordering::SeqCst)
        == 3));
    assert_eq!(ignored.paths().as_ref(), &["dist".to_owned()]);
}

#[test]
fn watch_ignored_runs_one_read_at_a_time_and_reads_again_when_asked_meanwhile() {
    let running = Arc::new(AtomicUsize::new(0));
    let max_running = Arc::new(AtomicUsize::new(0));
    let reads = Arc::new(AtomicUsize::new(0));
    let (r, m, c) = (Arc::clone(&running), Arc::clone(&max_running), Arc::clone(&reads));
    let ignored = IgnoredFolders::new(IgnoredFoldersOptions {
        working_dir: PathBuf::from("/repo"),
        load: Arc::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
            let now = r.fetch_add(1, Ordering::SeqCst) + 1;
            m.fetch_max(now, Ordering::SeqCst);
            sleep(ms(300));
            r.fetch_sub(1, Ordering::SeqCst);
            Ok(vec![])
        }),
        reload_delay: ms(50),
        list_entries: Some(Arc::new(|_| Ok(vec![]))),
    });
    ignored.start();
    sleep(ms(10));
    ignored.rules_changed();
    // The trigger fires while the first read is still running.
    assert!(wait_until(Duration::from_secs(3), || reads
        .load(Ordering::SeqCst)
        == 2));
    sleep(ms(500));
    assert_eq!(max_running.load(Ordering::SeqCst), 1);
    assert_eq!(reads.load(Ordering::SeqCst), 2);
}

#[test]
fn watch_ignored_does_nothing_after_stop() {
    let f = ignored_fixture(vec![vec![], vec!["dist"]], entries_of(&["src"]));
    f.ignored.start();
    assert!(wait_until(Duration::from_secs(2), || f.reads() == 1));
    f.ignored.note_batch(&strs(&["dist/a.js"]));
    f.ignored.stop();
    sleep(ms(400));
    assert_eq!(f.reads(), 1);
    f.ignored.rules_changed();
    sleep(ms(400));
    assert_eq!(f.reads(), 1);
}
