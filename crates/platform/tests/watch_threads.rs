//! P2-09 thread hygiene: an open repository needs two watcher threads (T2d), and none is left after opening and closing 20.
//!
//! Its own test binary with ONE test, because it counts the threads of the whole process: any test running beside it
//! would add threads of its own and make the count meaningless.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(target_os = "linux")]

use std::fs;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use gx_platform::{resolve_git_dirs, watch_git_dirs, GitDirWatcherOptions};
use tempfile::tempdir;

fn git(cwd: &std::path::Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.email=t@example.com", "-c", "user.name=T"])
        .args(args)
        .current_dir(cwd)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(out.status.success());
}

/// Threads of this process, from `/proc`.
fn thread_count() -> usize {
    fs::read_dir("/proc/self/task").unwrap().count()
}

#[test]
fn watch_no_thread_is_left_after_opening_and_closing_20_repositories() {
    let dir = tempdir().unwrap();
    let path = fs::canonicalize(dir.path()).unwrap();
    git(&path, &["init", "-q", "-b", "main"]);
    fs::write(path.join("a.txt"), "one\n").unwrap();
    git(&path, &["add", "a.txt"]);
    git(&path, &["commit", "-q", "-m", "first"]);
    let open_and_close = || {
        let watcher = watch_git_dirs(
            resolve_git_dirs(&path),
            std::sync::Arc::new(|_| {}),
            GitDirWatcherOptions::default(),
        );
        watcher.wait_ready();
        watcher.stop();
    };
    // Warm up once so lazily created threads are not counted.
    open_and_close();
    sleep(Duration::from_millis(100));
    let before = thread_count();
    // While one is open: the coordinator and one thread of the OS backend, however many folders are watched.
    let open = watch_git_dirs(
        resolve_git_dirs(&path),
        std::sync::Arc::new(|_| {}),
        GitDirWatcherOptions::default(),
    );
    open.wait_ready();
    let with_one_open = thread_count() - before;
    assert!(with_one_open <= 2, "{with_one_open} threads for one repository");
    open.stop();
    for _ in 0..20 {
        open_and_close();
    }
    // `stop` joins the coordinator; notify's own threads end when their handles drop.
    let deadline = Instant::now() + Duration::from_secs(3);
    while thread_count() > before && Instant::now() < deadline {
        sleep(Duration::from_millis(25));
    }
    assert!(thread_count() <= before, "threads {} > {before}", thread_count());
}
