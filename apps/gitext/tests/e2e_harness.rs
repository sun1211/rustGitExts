//! E2E suite `harness`: the control channel drives the real app (needs `--features e2e` and a display).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use gx_e2e_client::{launch_app, App, LaunchOptions};
use serde_json::json;

fn launch() -> App {
    launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: vec![("GITEXT_E2E_HARNESS".into(), "1".into())],
        args: vec![],
        data_dir: None,
    })
    .unwrap()
}

#[test]
fn launch_and_quit() {
    let mut app = launch();
    assert!(app.is_running());
    app.wait_settled().unwrap();
    assert!(app.quit().unwrap(), "app exits with status 0");
}

#[test]
fn inspect_finds_a_widget_by_test_id_and_unknown_ids_are_absent() {
    let mut app = launch();
    let node = app.wait_for_id("harness-button").unwrap();
    assert!(node.enabled);
    assert!(
        node.rect[2] > node.rect[0] && node.rect[3] > node.rect[1],
        "has a real rectangle: {node:?}"
    );
    let (nodes, settled, _) = app.inspect().unwrap();
    assert!(settled);
    assert!(nodes.iter().all(|n| n.id != "no-such-widget"));
}

#[test]
fn click_counts_each_click() {
    let mut app = launch();
    assert_eq!(
        app.wait_for_id("harness-clicks").unwrap().label.as_deref(),
        Some("clicks: 0")
    );
    app.click_id("harness-button").unwrap();
    app.click_id("harness-button").unwrap();
    assert_eq!(
        app.label_of("harness-clicks").unwrap().as_deref(),
        Some("clicks: 2")
    );
}

#[test]
fn clicking_an_unknown_id_is_an_error_not_a_hang() {
    let mut app = launch();
    app.wait_settled().unwrap();
    let err = app.call("ui.clickId", json!({ "id": "nope" })).unwrap_err();
    assert!(err.contains("no widget with id nope"), "{err}");
}

#[test]
fn typing_reaches_the_focused_text_field() {
    let mut app = launch();
    app.type_into("harness-input", "hello").unwrap();
    assert_eq!(
        app.label_of("harness-typed").unwrap().as_deref(),
        Some("typed: hello")
    );
}

#[test]
fn key_chord_reaches_the_app() {
    let mut app = launch();
    app.type_into("harness-input", "ab").unwrap();
    // Backspace deletes one character of the focused field
    app.key("Backspace", false, false, false).unwrap();
    assert_eq!(
        app.label_of("harness-typed").unwrap().as_deref(),
        Some("typed: a")
    );
    assert!(app.key("NoSuchKey", false, false, false).is_err());
}

#[test]
fn engine_execute_runs_a_command_with_origin_control() {
    let mut app = launch();
    let commands = app.call("engine.commands", json!({})).unwrap();
    assert!(commands.as_array().unwrap().iter().any(|c| c == "workspace.open"));
    let repo = gx_test_support::TempRepo::new().unwrap();
    repo.commit_file("a.txt", "x", "first").unwrap();
    app.engine_execute("workspace.open", json!({ "path": repo.path().to_string_lossy() }))
        .unwrap();
    app.wait_settled().unwrap();
    assert_eq!(
        app.call("state.inspect", json!({})).unwrap()["sessions"],
        json!(1)
    );
    // an unknown command is reported as an error
    assert!(app.engine_execute("no.such.command", json!({})).is_err());
}

#[test]
fn screenshot_writes_a_png_of_the_window() {
    let mut app = launch();
    app.wait_settled().unwrap();
    let path = app.data_dir.join("shot.png");
    app.screenshot(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert!(bytes.len() > 1000);
}

#[test]
fn fake_folder_picker_answers_in_order_then_cancels() {
    let mut app = launch();
    app.fake_pick_folder(std::path::Path::new("/tmp/one")).unwrap();
    app.fake_pick_folder(std::path::Path::new("/tmp/two")).unwrap();
    app.click_id("harness-pick").unwrap();
    assert_eq!(
        app.label_of("harness-picked").unwrap().as_deref(),
        Some("picked: /tmp/one")
    );
    app.click_id("harness-pick").unwrap();
    assert_eq!(
        app.label_of("harness-picked").unwrap().as_deref(),
        Some("picked: /tmp/two")
    );
    app.click_id("harness-pick").unwrap();
    assert_eq!(
        app.label_of("harness-picked").unwrap().as_deref(),
        Some("picked: (cancelled)")
    );
}

#[test]
fn an_idle_app_draws_no_frames_once_settled() {
    let mut app = launch();
    app.wait_settled().unwrap();
    // each control call wakes the UI for a few frames; between two calls a full second of idle must add none
    let before = app.call("app.metrics", json!({})).unwrap()["frames"]
        .as_u64()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_secs(1));
    let after = app.call("app.metrics", json!({})).unwrap()["frames"]
        .as_u64()
        .unwrap();
    // 1 s of continuous repainting would be 60 frames; the call itself accounts for the small remainder
    assert!(
        after - before <= 4,
        "frames kept running while idle: {before} -> {after}"
    );
}

/// The counters of RES-M3 that say how much is going on; `textures_allocated` and `frame_time_ms_p95` are never zero in a window.
const COUNTERS: [&str; 6] = [
    "git_processes_started",
    "git_processes_running",
    "sessions_open",
    "watchers_running",
    "watcher_fallbacks",
    "grid_rows_loaded",
];

#[test]
fn app_metrics_lists_every_registered_name_at_zero() {
    let mut app = launch();
    app.wait_settled().unwrap();
    let metrics = app.call("app.metrics", json!({})).unwrap();
    for name in COUNTERS {
        assert_eq!(metrics[name], json!(0), "{name} in {metrics}");
    }
    assert!(metrics["textures_allocated"].as_u64().unwrap() > 0, "{metrics}");
    assert!(metrics["frame_time_ms_p95"].as_f64().unwrap() > 0.0, "{metrics}");
}

#[test]
fn opening_the_demo_repo_sets_sessions_open_to_one_and_counts_git_processes() {
    let (repo, _remote) = gx_test_support::TempRepo::demo().unwrap();
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: None,
    })
    .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_settled().unwrap();
    // The Command log counts the same git calls on its own.
    let logged = app.call("app.commandLog", json!({})).unwrap();
    let metrics = app.call("app.metrics", json!({})).unwrap();
    let logged = logged.as_array().unwrap().len();
    assert!(logged > 0);
    assert_eq!(metrics["git_processes_started"], json!(logged), "{metrics}");
    assert_eq!(metrics["git_processes_running"], json!(0));
    assert_eq!(metrics["sessions_open"], json!(1));
    assert_eq!(metrics["watchers_running"], json!(1));
    assert_eq!(metrics["watcher_fallbacks"], json!(0));
    // The six commits; the stash and the row of uncommitted changes are counted when git lists them as rows.
    let rows = metrics["grid_rows_loaded"].as_u64().unwrap();
    assert!((6..=8).contains(&rows), "{metrics}");
}
