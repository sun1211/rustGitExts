//! Port of `native-windows.test.ts` "command log window" (P7-11). The window is drawn inside the main one under test, so it can be
//! driven; `cl_06` keeps the real window and counts them. Not ported: the classic dialog's cases (word wrap, height), which this
//! window does not have.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions};
use gx_test_support::TempRepo;
use serde_json::json;

fn fixture() -> TempRepo {
    let repo = TempRepo::in_folder("cmdlog").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    repo
}

fn launch_with(label: &str, repo: &TempRepo, extra: &[(&str, &str)]) -> App {
    let mut env = repo.env();
    env.extend(extra.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())));
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: vec![],
        data_dir: Some(temp_dir(label).unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-more").unwrap();
    app.wait_idle().unwrap();
    app
}

/// The Command log's key: ⌥⌘L on a Mac, F12 elsewhere (`keymap.ts`).
fn log_key() -> serde_json::Value {
    if cfg!(target_os = "macos") {
        json!({"key": "L", "cmd": true, "alt": true})
    } else {
        json!({"key": "F12"})
    }
}

fn open_log(app: &mut App) {
    app.call("ui.key", log_key()).unwrap();
    app.wait_for_id("command-log-window").unwrap();
}

fn rows(app: &mut App) -> Vec<String> {
    app.labels_of_all("command-log-row").unwrap()
}

#[test]
fn cl_01_to_05_lists_the_commands_with_their_output_and_clears() {
    let repo = fixture();
    repo.git(&[
        "remote",
        "add",
        "secretive",
        "https://someone:hunter2-secret@example.invalid/x.git",
    ])
    .unwrap();
    let mut app = launch_with("cl01", &repo, &[]);
    // 1. Its own window, listing the git commands the app ran.
    open_log(&mut app);
    app.wait_for("git commands listed", |n| {
        n.iter()
            .any(|x| x.id == "command-log-row" && x.label.as_deref().is_some_and(|l| l.contains("  git ")))
    })
    .unwrap();
    // 2. It grows while open, and the chosen command shows its folder, exit code and time.
    app.click_id("toolbar-refresh").unwrap();
    app.wait_idle().unwrap();
    app.wait_for("the output of the newest command", |n| {
        n.iter().any(|x| {
            x.id == "command-log-output"
                && x.label.as_deref().is_some_and(|l| {
                    l.contains(&*repo.path().file_name().unwrap().to_string_lossy())
                        && l.contains("exit code 0 in ")
                })
        })
    })
    .unwrap();
    // 3. `git remote -v` prints the URL: its output shows the host and not the password.
    app.scroll_id("command-log-list", -4000.0).unwrap();
    let remote = rows(&mut app)
        .into_iter()
        .find(|row| row.contains("git remote -v"))
        .expect("git remote -v was logged");
    // The commands run side by side, so its place differs from run to run: the row is brought to the top of the list before it is pressed.
    let (nodes, _, _) = app.inspect().unwrap();
    let top = |id: &str, label: Option<&str>| {
        let node = nodes
            .iter()
            .find(|n| n.id == id && (label.is_none() || n.label.as_deref() == label));
        node.expect("the node").rect[1]
    };
    let down = top("command-log-row", Some(&remote)) - top("command-log-list", None) - 20.0;
    app.scroll_id("command-log-list", down).unwrap();
    app.click_id_with_label("command-log-row", &remote).unwrap();
    app.wait_for("the output of git remote -v", |n| {
        n.iter().any(|x| {
            x.id == "command-log-output" && x.label.as_deref().is_some_and(|l| l.contains("example.invalid"))
        })
    })
    .unwrap();
    assert!(!app
        .label_of("command-log-output")
        .unwrap()
        .unwrap_or_default()
        .contains("hunter2-secret"));
    assert!(rows(&mut app).iter().all(|row| !row.contains("hunter2-secret")));
    // 4. Copy command does not fail.
    app.click_id("command-log-copy").unwrap();
    // 5. Clear empties the list.
    let before = rows(&mut app).len();
    assert!(before > 0);
    app.click_id("command-log-clear").unwrap();
    app.wait_for("the list is empty", |n| {
        n.iter().all(|x| x.id != "command-log-row")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// The More menu's row opens it too, and asking twice leaves one window.
#[test]
fn cl_06_the_system_window_opens_once() {
    let repo = fixture();
    let mut app = launch_with("cl06", &repo, &[("GITEXT_E2E_OS_WINDOWS", "1")]);
    let windows = |app: &mut App| app.call("ui.windows", json!({})).unwrap();
    assert_eq!(windows(&mut app), json!(1));
    app.click_id("toolbar-more").unwrap();
    app.click_id("more-menu-command-log").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(windows(&mut app), json!(2));
    app.call("ui.key", log_key()).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(windows(&mut app), json!(2));
    assert!(app.quit().unwrap());
}
