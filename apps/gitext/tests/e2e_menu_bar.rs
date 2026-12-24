//! The macOS menu bar (decision 2026-12-24). The system menu itself cannot be clicked by the control channel: `app.menu` reads what
//! was installed and `app.menuChoose` sends an item as the system does, so these cases cover everything but the press on the menu.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::{json, Value};

fn launch(label: &str, repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(temp_dir(label).unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("dashboard-open").unwrap();
    app.wait_idle().unwrap();
    app
}

fn find(nodes: &Value, id: &str) -> Option<Value> {
    nodes.as_array()?.iter().find_map(|node| {
        if node["id"] == id && node.get("items").is_none() {
            return Some(node.clone());
        }
        find(&node["items"], id).or_else(|| find(&node["children"], id))
    })
}

fn enabled(app: &mut App, id: &str) -> Option<bool> {
    let menu = app.call("app.menu", json!({})).unwrap();
    find(&menu, id).and_then(|n| n["enabled"].as_bool())
}

fn choose(app: &mut App, id: &str) {
    app.call("app.menuChoose", json!({ "id": id })).unwrap();
    app.wait_idle().unwrap();
}

fn present(app: &mut App, id: &str) {
    app.wait_for_id(id).unwrap();
}

fn close_dialog(app: &mut App, id: &str) {
    app.key("Escape", false, false, false).unwrap();
    app.wait_for(&format!("{id} closed"), |n: &[Node]| n.iter().all(|x| x.id != id))
        .unwrap();
}

#[test]
fn mb_01_the_menu_follows_the_window_and_runs_commands() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb01", &repo);
    // 1. Dashboard: repository commands are greyed out.
    assert_eq!(enabled(&mut app, "open"), Some(true));
    assert_eq!(enabled(&mut app, "refresh"), Some(false));
    assert_eq!(enabled(&mut app, "clone"), Some(true));
    // 2. "Open Repository…" asks the folder picker.
    app.fake_pick_folder(repo.path()).unwrap();
    choose(&mut app, "open");
    present(&mut app, "toolbar-more");
    app.wait_idle().unwrap();
    assert_eq!(enabled(&mut app, "refresh"), Some(true));
    // The original puts no condition on Clone: it opens over a repository too.
    choose(&mut app, "clone");
    present(&mut app, "clone-dialog");
    close_dialog(&mut app, "clone-dialog");
    assert_eq!(enabled(&mut app, "blame"), Some(false));
    // 3. A dialog of the window, by the menu.
    choose(&mut app, "new-branch");
    present(&mut app, "create-branch-dialog");
    // 4. While it is open the menu does nothing.
    choose(&mut app, "new-tag");
    assert!(!app.has_id("create-tag-dialog").unwrap());
    close_dialog(&mut app, "create-branch-dialog");
    choose(&mut app, "new-tag");
    present(&mut app, "create-tag-dialog");
    close_dialog(&mut app, "create-tag-dialog");
    // 5. A toggle is ticked after it was chosen, and the recent list holds this repository.
    choose(&mut app, "first-parent");
    let menu = app.call("app.menu", json!({})).unwrap();
    assert_eq!(find(&menu, "first-parent").unwrap()["checked"], json!(true));
    assert!(find(&menu, "recent-0").is_some());
    // The commit's hash is copied: enabled with one commit selected (the copy itself is the grid menu's own).
    assert_eq!(enabled(&mut app, "copy-hash"), Some(true));
    choose(&mut app, "copy-hash");
    // 6. The command log, then Close Repository (which asks).
    choose(&mut app, "command-log");
    present(&mut app, "command-log-window");
    choose(&mut app, "close");
    present(&mut app, "confirm-dialog");
    close_dialog(&mut app, "confirm-dialog");
    assert!(app.quit().unwrap());
}

#[test]
fn mb_02_quit_closes_the_app() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb02", &repo);
    app.call("app.menuChoose", json!({ "id": "quit" })).unwrap();
    let gone = (0..100).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(100));
        app.call("ui.windows", json!({})).is_err()
    });
    assert!(gone, "the app is still answering");
}

/// A merge that stopped on a conflict: "Resolve Conflicts…" opens the resolver and "Abort Merge" asks before it aborts.
#[test]
fn mb_03_the_operation_in_progress_is_run_from_the_menu() {
    let repo = TempRepo::in_folder("menubar").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("a.txt", "side\n", "Side").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("a.txt", "main\n", "Main").unwrap();
    assert!(repo.git(&["merge", "side"]).is_err(), "the merge must stop");
    let mut app = launch("mb03", &repo);
    app.fake_pick_folder(repo.path()).unwrap();
    choose(&mut app, "open");
    present(&mut app, "banner-abort");
    app.wait_idle().unwrap();
    choose(&mut app, "resolve");
    present(&mut app, "resolve-conflicts-dialog");
    close_dialog(&mut app, "resolve-conflicts-dialog");
    choose(&mut app, "op-abort");
    present(&mut app, "confirm-dialog");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the merge is gone", |n: &[Node]| {
        n.iter().all(|x| x.id != "banner-abort")
    })
    .unwrap();
    assert!(!repo.path().join(".git/MERGE_HEAD").exists());
    assert!(app.quit().unwrap());
}

#[test]
fn mb_04_about_and_changelog_open_with_and_without_a_repository() {
    let repo = TempRepo::in_folder("about").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb04", &repo);
    let git = repo.git(&["--version"]).unwrap();
    let version = git.split_whitespace().nth(2).unwrap().to_owned();
    // 1. Over the Dashboard: the version and git's, then OK closes it.
    choose(&mut app, "about");
    present(&mut app, "about-dialog");
    app.wait_for("git's version", |n| {
        n.iter()
            .any(|x| x.id == "about-git" && x.label.as_deref().is_some_and(|l| l.contains(&version)))
    })
    .unwrap();
    assert_eq!(
        app.label_of("about-version").unwrap().as_deref(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    app.click_id("dialog-ok").unwrap();
    app.wait_for("About closed", |n| n.iter().all(|x| x.id != "about-dialog"))
        .unwrap();
    // 2. Over a repository: the changelog's seven lines, closed by Escape.
    app.fake_pick_folder(repo.path()).unwrap();
    choose(&mut app, "open");
    present(&mut app, "toolbar-more");
    app.wait_idle().unwrap();
    choose(&mut app, "changelog");
    present(&mut app, "changelog-dialog");
    let lines = app.inspect().unwrap().0;
    assert!(lines.iter().filter(|x| x.id == "changelog-item").count() > 3);
    close_dialog(&mut app, "changelog-dialog");
    // 3. This build has no update feed, so the menu has no "Check for Updates…" (the original's rule).
    assert_eq!(enabled(&mut app, "updates"), None);
    app.quit().unwrap();
}

/// Whether a row `id` names the folder `path`.
fn listed(app: &mut App, id: &str, path: &str) -> bool {
    let nodes = app.inspect().unwrap().0;
    nodes
        .iter()
        .any(|x| x.id == id && x.label.as_deref().is_some_and(|l| l.contains(path)))
}

#[test]
fn mb_05_the_recent_repositories_settings_pin_unpin_and_forget() {
    let repo = TempRepo::in_folder("recent-settings").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    let mut app = launch("mb05", &repo);
    // 1. It opens over the Dashboard too; with nothing chosen the buttons are off.
    choose(&mut app, "configure");
    present(&mut app, "recent-settings-dialog");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("closed", |n| n.iter().all(|x| x.id != "recent-settings-dialog"))
        .unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    choose(&mut app, "open");
    present(&mut app, "toolbar-more");
    app.wait_idle().unwrap();
    choose(&mut app, "configure");
    present(&mut app, "recent-row");
    for id in ["recent-anchor", "recent-unanchor", "recent-remove"] {
        assert!(app.click_id(id).unwrap_err().contains("disabled"), "{id}");
    }
    // 2. Pinned it is a top repository, unpinned a recent one again, removed it is in neither list.
    let name = "recent-settings";
    app.click_id("recent-row").unwrap();
    app.click_id("recent-anchor").unwrap();
    present(&mut app, "recent-top-row");
    assert!(listed(&mut app, "recent-top-row", name) && !listed(&mut app, "recent-row", name));
    app.click_id("recent-unanchor").unwrap();
    present(&mut app, "recent-row");
    assert!(!app.has_id("recent-top-row").unwrap());
    // 3. An option is kept: it is still set when the dialog opens again.
    app.click_id("recent-max-top").unwrap();
    app.call("ui.key", json!({ "key": "A", "cmd": true })).unwrap();
    app.call("ui.text", json!({ "text": "7" })).unwrap();
    app.wait_settled().unwrap();
    app.click_id("recent-row").unwrap();
    app.click_id("recent-remove").unwrap();
    app.wait_for("forgotten", |n| n.iter().all(|x| x.id != "recent-row"))
        .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("closed", |n| n.iter().all(|x| x.id != "recent-settings-dialog"))
        .unwrap();
    choose(&mut app, "configure");
    present(&mut app, "recent-settings-dialog");
    assert_eq!(app.label_of("recent-max-top").unwrap().as_deref(), Some("7"));
    app.click_id("dialog-ok").unwrap();
    assert!(app.quit().unwrap());
}
