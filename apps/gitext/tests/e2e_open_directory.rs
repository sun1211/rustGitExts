//! The "Open local repository" dialog on the real app (P7-07). Ported from the original `app-dialogs.test.ts` "Open repository (folder
//! browser)" and `native-dashboard.test.ts` "Open … open their dialogs"; the witness is the window that opens and the dialog's own box.

#![cfg(feature = "e2e")]
// Tests may panic with a message: that is how a failing case is reported.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn repo(label: &str, subject: &str) -> TempRepo {
    let repo = TempRepo::in_folder(label).unwrap();
    repo.commit_file("a.txt", "a\n", subject).unwrap();
    repo
}

fn launch(repo: &TempRepo, data: &std::path::Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(data.to_path_buf()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("dashboard").unwrap();
    app
}

fn open_dialog(app: &mut App, opener: &str) {
    app.click_id(opener).unwrap();
    app.wait_for_id("open-directory-dialog").unwrap();
    app.wait_idle().unwrap();
}

fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

fn text_of(app: &mut App) -> String {
    app.label_of("open-directory").unwrap().unwrap_or_default()
}

fn enabled(app: &mut App, id: &str) -> bool {
    let (nodes, _, _) = app.inspect().unwrap();
    nodes.iter().any(|n| n.id == id && n.enabled)
}

fn type_path(app: &mut App, path: &str) {
    app.call("ui.text", json!({ "text": path })).unwrap();
    app.wait_settled().unwrap();
}

/// "OK is disabled while empty; typing enables it; Go up removes the last path segment."
#[test]
fn od_01_open_waits_for_text_and_go_up_removes_a_segment() {
    let repo = repo("od01", "First");
    let mut app = launch(&repo, &temp_dir("od01-data").unwrap());
    open_dialog(&mut app, "dashboard-open");
    assert!(!enabled(&mut app, "dialog-ok"));
    type_path(&mut app, "/tmp/one/two");
    assert!(enabled(&mut app, "dialog-ok"));
    app.click_id("open-directory-up").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(text_of(&mut app), "/tmp/one");
    app.click_id("open-directory-up").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(text_of(&mut app), "/tmp");
    // Cancel closes it and opens nothing.
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("closed", |n| absent(n, "open-directory-dialog"))
        .unwrap();
    assert!(app.has_id("dashboard").unwrap());
    assert!(app.quit().unwrap());
}

/// "opening a folder that is not a repository … shows an alert and stays where it was" — a folder with no repository below it either.
#[test]
fn od_02_a_folder_that_is_no_repository_is_refused_in_words() {
    let repo = repo("od02", "First");
    let mut app = launch(&repo, &temp_dir("od02-data").unwrap());
    let plain: PathBuf = temp_dir("od02-plain").unwrap();
    open_dialog(&mut app, "dashboard-open");
    type_path(&mut app, plain.to_str().unwrap());
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("alert-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the alert closed", |n| absent(n, "alert-dialog"))
        .unwrap();
    assert!(app.has_id("dashboard").unwrap() && !app.has_id("toolbar-commit").unwrap());
    assert!(app.quit().unwrap());
}

/// "Browse… fills the field from the folder picker" and "Enter in the field opens the repository"; "suggests the recent repositories".
#[test]
fn od_03_browse_enter_and_the_recent_suggestion() {
    let repo = repo("od03", "Opened with Enter");
    let mut app = launch(&repo, &temp_dir("od03-data").unwrap());
    let path = repo.path().to_str().unwrap().to_owned();
    // 1. Browse… fills the box; Enter opens.
    app.fake_pick_folder(repo.path()).unwrap();
    open_dialog(&mut app, "dashboard-open");
    app.click_id("open-directory-browse").unwrap();
    app.wait_for("the box is filled", |n| {
        n.iter()
            .any(|x| x.id == "open-directory" && x.label.as_deref() == Some(path.as_str()))
    })
    .unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    assert!(!app.has_id("open-directory-dialog").unwrap());
    // 2. From the repository, "Open another repo…" opens the same dialog, and offers the recent one.
    open_dialog(&mut app, "repo-tab-add");
    app.wait_for("the suggestion", |n| {
        n.iter()
            .any(|x| x.id == "open-directory-suggestion-0" && x.label.as_deref() == Some(path.as_str()))
    })
    .unwrap();
    app.click_id("open-directory-suggestion-0").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(text_of(&mut app), path);
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("closed", |n| absent(n, "open-directory-dialog"))
        .unwrap();
    assert!(app.has_id("toolbar-commit").unwrap());
    assert!(app.quit().unwrap());
}

/// ⌘O is the system folder picker, as the original's `repo.open` on macOS: the folder answered opens, with no dialog of the app's.
/// Elsewhere Ctrl+O opens this dialog (`hotkeys-defaults.test.ts` "Control+o opens open-directory-dialog").
#[test]
fn od_04_cmd_o_opens_the_folder_the_system_picker_answers() {
    let first = repo("od04-first", "One");
    let second = repo("od04-second", "Two");
    let mut app = launch(&first, &temp_dir("od04-data").unwrap());
    app.fake_pick_folder(first.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    app.fake_pick_folder(second.path()).unwrap();
    app.call("ui.key", json!({ "key": "O", "cmd": true })).unwrap();
    app.wait_settled().unwrap();
    app.wait_idle().unwrap();
    if cfg!(target_os = "macos") {
        assert!(!app.has_id("open-directory-dialog").unwrap());
    } else {
        app.pick_in_open_dialog().unwrap();
    }
    app.wait_for("the second repository", |n| {
        n.iter()
            .any(|x| x.id == "toolbar-repo" && x.label.as_deref().is_some_and(|l| l.contains("od04-second")))
    })
    .unwrap();
    assert!(app.quit().unwrap());
}
