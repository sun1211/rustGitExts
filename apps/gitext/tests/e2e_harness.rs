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
