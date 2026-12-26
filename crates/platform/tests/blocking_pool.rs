//! T2b: the thread pool the D-Bus library brings in (`blocking`) sleeps for good once it has nothing to do.
//!
//! Its own test binary with ONE test, because it looks at the threads of the whole process.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(target_os = "linux")]

use std::time::{Duration, Instant};

/// The pool's threads of this process, by the name it gives them.
fn pool_threads() -> usize {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .flatten()
        .filter(|t| std::fs::read_to_string(t.path().join("comm")).is_ok_and(|n| n.starts_with("blocking-")))
        .count()
}

#[test]
fn the_pools_last_thread_leaves_when_there_is_nothing_to_do() {
    // 1. A job starts a thread.
    let (done, finished) = std::sync::mpsc::channel();
    blocking::unblock(move || done.send(pool_threads()).unwrap()).detach();
    assert!(finished.recv().unwrap() >= 1);
    // 2. Version 1.7.0 keeps it for ever and wakes it twice a second; 1.6 lets it go after half a second.
    let deadline = Instant::now() + Duration::from_secs(5);
    while pool_threads() > 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(pool_threads(), 0, "a thread stays and wakes up every 500 ms");
}
