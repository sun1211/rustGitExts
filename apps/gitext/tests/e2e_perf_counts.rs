//! Port of `perf-counts.test.ts`: how many git processes an event costs, counted from the app's own command log.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::{json, Value};

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// `git -c k=v status --x` → `status`.
fn subcommand(command: &str) -> String {
    let mut tokens = command.split(' ').skip(1);
    while let Some(token) = tokens.next() {
        if token == "-c" {
            tokens.next();
        } else if !token.starts_with('-') {
            return token.to_owned();
        }
    }
    "?".to_owned()
}

/// The commands logged so far.
fn log(app: &mut App) -> Vec<String> {
    let entries = app.call("app.commandLog", json!({})).unwrap();
    entries
        .as_array()
        .unwrap()
        .iter()
        .map(|entry: &Value| entry["command"].as_str().unwrap().to_owned())
        .collect()
}

/// Waits until nothing has run for 1.5 s; how many commands had run then.
fn until_quiet(app: &mut App) -> usize {
    let (mut last, mut since) = (log(app).len(), Instant::now());
    while since.elapsed() < Duration::from_millis(1500) {
        sleep(100);
        let now = log(app).len();
        if now != last {
            (last, since) = (now, Instant::now());
        }
    }
    last
}

fn ran_since(app: &mut App, mark: usize) -> Vec<String> {
    log(app)[mark..].iter().map(|c| subcommand(c)).collect()
}

#[test]
fn pc_01_to_03_a_save_and_a_focus_cost_one_status_and_a_merge_adds_only_its_state() {
    let repo = TempRepo::in_folder("perfcounts").unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    repo.commit_file("b.txt", "two\n", "Second").unwrap();
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir("perfcounts").unwrap()),
    })
    .unwrap();
    app.wait_for_id("root:stashes").unwrap();
    // The commit-graph check runs a few seconds after the first page and is not what an event costs.
    sleep(8000);

    // 1. One saved file on a clean repository.
    let mark = until_quiet(&mut app);
    std::fs::write(repo.path().join("a.txt"), "one, edited in an editor\n").unwrap();
    sleep(2500);
    assert_eq!(ran_since(&mut app, mark), ["status"], "a save");

    // 2. Three focuses with nothing changed: the check is throttled to one per 5 s.
    sleep(5200);
    let mark = until_quiet(&mut app);
    for _ in 0..3 {
        app.call("ui.focus", json!({ "focused": false })).unwrap();
        sleep(100);
        app.call("ui.focus", json!({ "focused": true })).unwrap();
        sleep(300);
    }
    sleep(1500);
    assert_eq!(ran_since(&mut app, mark), ["status"], "three focuses");

    // 3. A save during a conflicted merge that was started in a terminal.
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("c.txt", "side\n", "Side change").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("c.txt", "main\n", "Main change").unwrap();
    assert!(repo.git(&["merge", "side"]).is_err(), "the merge must conflict");
    sleep(3000);
    let mark = until_quiet(&mut app);
    std::fs::write(repo.path().join("a.txt"), "edited during the merge\n").unwrap();
    sleep(2500);
    let ran = ran_since(&mut app, mark);
    assert!(ran.iter().any(|c| c == "status"), "{ran:?}");
    assert!(ran.iter().any(|c| c == "cat-file"), "{ran:?}");
    let extra = [
        "for-each-ref",
        "remote",
        "stash",
        "submodule",
        "worktree",
        "config",
        "rev-parse",
    ];
    assert!(!ran.iter().any(|c| extra.contains(&c.as_str())), "{ran:?}");
    assert!(app.quit().unwrap());
}
