//! E2E suite `parity`: photographs the Rust app in the states of the Electron reference pictures
//! (`docs/plan/05-rust-migration/parity/electron-native/`), into `target/parity/rust/<id>.png` + `<id>.json`.
//! `cargo xtask parity` then measures them. This suite takes pictures only; behaviour is asserted by the screen suites.
//!
//! A state whose opener cannot be reached (a widget the screen does not have yet) is NOT photographed: a picture of
//! another state would compare two different screens.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::PathBuf;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::json;

/// The Electron pictures are the window's content area: 1280 x 773 logical pixels.
const WINDOW: (f64, f64) = (1280.0, 773.0);

fn out_dir() -> PathBuf {
    // Why: the workspace `target/` folder, next to where `cargo xtask parity` reads from.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/parity/rust");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn launch(data_dir: &std::path::Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: vec![],
        args: vec![],
        data_dir: Some(data_dir.to_path_buf()),
    })
    .unwrap();
    // 1. The window has the size of the reference pictures; then wait for the new layout to settle.
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_idle().unwrap();
    app
}

/// Photographs the window as state `id`; writes the picture and its sidecar (scale, size).
fn capture(app: &mut App, id: &str) {
    app.wait_settled().unwrap();
    let path = out_dir().join(format!("{id}.png"));
    // 1. The app answers with the display scale it drew at.
    let reply = app.call("ui.screenshot", json!({ "path": path })).unwrap();
    // 2. The sidecar is what the measuring tool reads the scale from.
    std::fs::write(
        out_dir().join(format!("{id}.json")),
        serde_json::to_string_pretty(&json!({
            "scale": reply["scale"],
            "width": reply["width"],
            "height": reply["height"],
        }))
        .unwrap(),
    )
    .unwrap();
}

/// Removes the picture of a state that cannot be reached, so an old picture is never measured as the current one.
fn forget(id: &str) {
    for ext in ["png", "json"] {
        std::fs::remove_file(out_dir().join(format!("{id}.{ext}"))).ok();
    }
}

#[test]
fn photograph_the_reference_states() {
    let data = temp_dir("parity").unwrap();
    let (repo, _remote) = TempRepo::demo().unwrap();
    let mut app = launch(&data);

    // 001: the dashboard with no repositories.
    app.wait_for_id("dashboard").unwrap();
    capture(&mut app, "001-dashboard-empty");

    // 002: the demo repository open, nothing selected.
    app.fake_pick_folder(repo.path()).unwrap();
    app.click_id("dashboard-open").unwrap();
    app.wait_for("the history of the demo repository", |nodes| {
        nodes.iter().any(|n| n.id == "row-commit")
    })
    .unwrap();
    capture(&mut app, "002-browse-no-selection");

    // 003: the second row (the stash's index commit) selected, as in the reference picture.
    let labels = app.labels_of_all("row-commit").unwrap();
    app.click_id_with_label("row-commit", &labels[1]).unwrap();
    capture(&mut app, "003-browse-commit-selected");

    // 004..006: the three lower-pane tabs; a tab the screen does not have yet leaves no picture.
    for (id, tab) in [
        ("004-lower-tab-commit", "tab-commit"),
        ("005-lower-tab-diff", "tab-diff"),
        ("006-lower-tab-file-tree", "tab-tree"),
    ] {
        if app.has_id(tab).unwrap() {
            app.click_id(tab).unwrap();
            capture(&mut app, id);
        } else {
            forget(id);
        }
    }

    // 007: the working tree row selected.
    if app.has_id("row-worktree").unwrap() {
        app.click_id("row-worktree").unwrap();
        capture(&mut app, "007-browse-worktree-row");
    } else {
        forget("007-browse-worktree-row");
    }

    // 009..033 start from the state the reference was in after 008: the first row (the stash) selected, the File tree tab open.
    // The pictures below are the popovers; the other toolbar states (dialogs, menus) are later cards and get no picture.
    if app.has_id("tab-tree").unwrap() {
        app.click_id_with_label("row-commit", &labels[0]).unwrap();
        app.click_id("tab-tree").unwrap();
        for (opener, popover, ids) in [
            (
                "toolbar-repo",
                "repo-popover",
                &["010-toolbar-toolbar-repo", "032-toolbar-toolbar-repo"][..],
            ),
            (
                "toolbar-branch",
                "branch-popover",
                &["011-toolbar-toolbar-branch", "026-toolbar-toolbar-branch"][..],
            ),
            ("toolbar-more", "more-menu", &["025-toolbar-toolbar-more"][..]),
        ] {
            app.click_id(opener).unwrap();
            if app.has_id(popover).unwrap() {
                for id in ids {
                    capture(&mut app, id);
                }
            } else {
                for id in ids {
                    forget(id);
                }
            }
            // Escape closes it; the next opener starts from the closed state.
            app.key("Escape", false, false, false).unwrap();
            app.wait_settled().unwrap();
        }
    }
    assert!(app.quit().unwrap());
}
