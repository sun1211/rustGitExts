//! Port of `idle-release.test.ts` case 2. Case 1 (a paused `git log` stops, scrolling reads on) is `lh_03` of `e2e_long_history.rs`.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[cfg(target_os = "macos")]
use std::io::Write as _;
use std::time::Duration;
#[cfg(target_os = "macos")]
use std::time::Instant;

use gx_e2e_client::{launch_app, temp_dir, LaunchOptions, Node};
use gx_test_support::TempRepo;

#[test]
fn ir_02_after_a_release_a_terminal_commit_still_shows_and_a_smart_search_still_answers() {
    let repo = TempRepo::in_folder("idle").unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    let mut env = repo.env();
    env.push(("GITEXT_IDLE_RELEASE_MS".to_owned(), "1000".to_owned()));
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir("idle").unwrap()),
    })
    .unwrap();
    app.wait_for_id("row-commit").unwrap();
    // Past the delay for the streams (1 s) and for the search index (3 s).
    std::thread::sleep(Duration::from_secs(5));
    repo.commit_file("a.txt", "idle release\n", "After the idle release")
        .unwrap();
    app.wait_for("the terminal's commit", |n: &[Node]| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("After the idle release"))
    })
    .unwrap();
    std::thread::sleep(Duration::from_secs(5));
    app.click_id("toolbar-smart").unwrap();
    app.click_id("toolbar-search").unwrap();
    app.call("ui.text", serde_json::json!({ "text": "idle release" }))
        .unwrap();
    app.wait_for("the search's hit", |n: &[Node]| {
        n.iter().any(|x| {
            x.id.starts_with("search-hit")
                && x.label
                    .as_deref()
                    .is_some_and(|l| l.contains("After the idle release"))
        })
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

#[cfg(target_os = "macos")]
/// `count` commits without files in one line, "Commit 1" the oldest.
#[cfg(target_os = "macos")]
fn long_history(count: usize) -> TempRepo {
    let repo = TempRepo::in_folder("closed-history").unwrap();
    let mut script = String::new();
    for n in 1..=count {
        let (time, subject) = (1_700_000_000 + n, format!("Commit {n}"));
        let length = subject.len();
        script += &format!(
            "commit refs/heads/main\ncommitter T <t@example.com> {time} +0000\ndata {length}\n{subject}\n\n"
        );
    }
    let mut git = std::process::Command::new("git")
        .args(["fast-import", "--quiet", "--force"])
        .current_dir(repo.path())
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    git.stdin.as_mut().unwrap().write_all(script.as_bytes()).unwrap();
    assert!(git.wait().unwrap().success());
    repo
}

#[cfg(target_os = "macos")]
/// What the system charges the process for, in MB (`footprint -p`).
#[cfg(target_os = "macos")]
fn footprint_mb(pid: u32) -> f64 {
    let out = std::process::Command::new("footprint")
        .args(["-p", &pid.to_string(), "-f", "bytes"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text.lines().find(|l| l.contains("phys_footprint:")).unwrap();
    let bytes: String = line.chars().filter(char::is_ascii_digit).collect();
    bytes.parse::<f64>().unwrap() / f64::from(1 << 20)
}

// RES-L4: a closed repository gives its memory back within a minute (T1e: at most 10 MB over the Dashboard).
#[test]
#[cfg(target_os = "macos")]
fn closing_a_100k_session_returns_the_footprint_near_the_dashboard() {
    let repo = long_history(100_000);
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: Vec::new(),
        data_dir: Some(temp_dir("closed").unwrap()),
    })
    .unwrap();
    // 1. The Dashboard at rest.
    app.wait_settled().unwrap();
    std::thread::sleep(Duration::from_secs(3));
    let start = footprint_mb(app.pid());
    // 2. The repository with its first page.
    let path = repo.path().to_string_lossy().into_owned();
    app.engine_execute("workspace.open", serde_json::json!({ "path": path }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_settled().unwrap();
    let open = footprint_mb(app.pid());
    // 3. Closed.
    let session = app.call("state.inspect", serde_json::json!({})).unwrap()["current"].clone();
    let close = serde_json::json!({ "id": "workspace.close", "params": null, "repo": session });
    app.call("engine.execute", close).unwrap();
    app.wait_settled().unwrap();
    let metrics = app.call("app.metrics", serde_json::json!({})).unwrap();
    assert_eq!(
        (&metrics["sessions_open"], &metrics["watchers_running"]),
        (&serde_json::json!(0), &serde_json::json!(0))
    );
    // The system takes the pages back by and by.
    let limit = Instant::now() + Duration::from_secs(60);
    let mut closed = footprint_mb(app.pid());
    while closed > start + 10.0 && Instant::now() < limit {
        std::thread::sleep(Duration::from_secs(2));
        closed = footprint_mb(app.pid());
    }
    println!("start {start:.0} MB, open {open:.0} MB, closed {closed:.0} MB");
    assert!(
        closed <= start + 10.0,
        "start {start:.0} MB, closed {closed:.0} MB"
    );
    // 4. And the window rests again (RES-X3): five seconds draw no more than a short moment, the frames of the looks themselves.
    let mut frames_in = |rest: Duration| {
        let mut frames = || {
            let metrics = app.call("app.metrics", serde_json::json!({})).unwrap();
            metrics["frames"].as_u64().unwrap()
        };
        let before = frames();
        std::thread::sleep(rest);
        frames() - before
    };
    let looks = frames_in(Duration::from_millis(300));
    assert!(looks <= 2, "{looks} frames for two looks");
    assert_eq!(frames_in(Duration::from_secs(5)), looks, "frames drawn at rest");
    assert!(app.quit().unwrap());
}
