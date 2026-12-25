//! RES-C2: the window draws only when something changed (invariant I12). Every look at the counter wakes the window for a frame or two, so
//! a test compares two equally long series of looks: one that rests for a moment and one that rests for seconds.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::json;

fn frames(app: &mut App) -> u64 {
    app.call("app.metrics", json!({})).unwrap()["frames"]
        .as_u64()
        .unwrap()
}

/// Frames drawn while nobody touches the app for `rest`, the looks themselves included.
fn drawn_in(app: &mut App, rest: Duration) -> u64 {
    let before = frames(app);
    std::thread::sleep(rest);
    frames(app) - before
}

fn launch(repo: &TempRepo, args: Vec<String>, name: &str) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args,
        data_dir: Some(temp_dir(name).unwrap()),
    })
    .unwrap();
    // The same width on every display: on a narrow one the window starts smaller and the toolbar's last buttons are cut.
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_settled().unwrap();
    app
}

fn a_repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "x\n", "One").unwrap();
    repo
}

/// The commit graph of a repository is looked at once, 5 s after it opened or 10 s after its last change: one frame each, not idle yet.
const COMMIT_GRAPH_LOOKED_AT: Duration = Duration::from_secs(13);

fn assert_still(app: &mut App, what: &str) {
    // What was started last (a tooltip) is over after a moment.
    std::thread::sleep(Duration::from_secs(3));
    let looks = drawn_in(app, Duration::from_millis(300));
    let idle = drawn_in(app, Duration::from_secs(5));
    assert_eq!(
        idle.saturating_sub(looks),
        0,
        "{what}: {idle} frames in 5 s, {looks} in 0.3 s"
    );
}

#[test]
fn an_idle_window_draws_no_frame_in_5_seconds() {
    let repo = a_repo();
    let mut app = launch(&repo, Vec::new(), "repaint-idle");
    assert_still(&mut app, "the Dashboard");
    app.call("ui.drop", json!({ "path": repo.path() })).unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_settled().unwrap();
    std::thread::sleep(COMMIT_GRAPH_LOOKED_AT);
    assert_still(&mut app, "a repository");
    // A dialog that waits for the person is as still as the window behind it.
    app.click_id("toolbar-settings").unwrap();
    app.wait_for_id("settings-dialog").unwrap();
    app.wait_settled().unwrap();
    assert_still(&mut app, "Settings");
    assert!(app.quit().unwrap());
}

/// A repository whose remote answers after four seconds, and then fails.
fn with_a_slow_remote() -> TempRepo {
    let repo = a_repo();
    repo.git(&["remote", "add", "origin", "ssh://nobody@localhost/none.git"])
        .unwrap();
    repo.git(&["config", "core.sshCommand", "sleep 4; false"])
        .unwrap();
    repo
}

/// Frames per second over two seconds, starting half a second after `begin`; without the frames that the two looks at the counter cost,
/// which are counted first, while nothing runs.
fn rate_after(app: &mut App, begin: impl FnOnce(&mut App)) -> f64 {
    std::thread::sleep(Duration::from_secs(1));
    let looks = drawn_in(app, Duration::from_millis(300));
    begin(app);
    std::thread::sleep(Duration::from_millis(500));
    let started = Instant::now();
    let drawn = drawn_in(app, Duration::from_secs(2));
    eprintln!("{drawn} frames, {looks} of them for the looks");
    drawn.saturating_sub(looks) as f64 / started.elapsed().as_secs_f64()
}

#[test]
fn a_running_job_draws_at_most_12_frames_per_second_while_it_waits() {
    let repo = with_a_slow_remote();
    let mut app = launch(
        &repo,
        vec![repo.path().to_string_lossy().into_owned()],
        "repaint-job",
    );
    app.wait_for_id("row-commit").unwrap();
    app.wait_settled().unwrap();
    let session = app.call("state.inspect", json!({})).unwrap()["current"].clone();
    // Started without a button, so no spinner shows.
    let rate = rate_after(&mut app, |app| {
        app.call(
            "engine.execute",
            json!({ "id": "remote.fetch", "params": { "remote": "origin" }, "repo": session }),
        )
        .unwrap();
    });
    let running = app.call("app.metrics", json!({})).unwrap()["git_processes_running"].clone();
    assert!(
        running.as_u64() > Some(0),
        "the fetch has to run while it is measured"
    );
    assert!(rate <= 12.0, "{rate} frames per second");
    assert!(app.quit().unwrap());
}

#[test]
fn a_spinner_draws_at_most_22_frames_per_second_and_stops_with_its_job() {
    let repo = with_a_slow_remote();
    let mut app = launch(
        &repo,
        vec![repo.path().to_string_lossy().into_owned()],
        "repaint-spinner",
    );
    app.wait_for_id("row-commit").unwrap();
    app.wait_settled().unwrap();
    let rate = rate_after(&mut app, |app| {
        app.call("ui.clickId", json!({ "id": "toolbar-refresh" }))
            .unwrap();
    });
    let running = app.call("app.metrics", json!({})).unwrap()["git_processes_running"].clone();
    assert!(
        running.as_u64() > Some(0),
        "the fetch has to run while it is measured"
    );
    // It turns (more than a waiting job alone draws) but not with every picture of the display.
    assert!((14.0..=22.0).contains(&rate), "{rate} frames per second");
    app.wait_settled().unwrap();
    assert!(app.quit().unwrap());
}
