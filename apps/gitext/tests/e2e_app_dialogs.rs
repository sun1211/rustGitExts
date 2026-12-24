//! `app-dialogs.test.ts`: the cases of "Create new repository" and of "rules every dialog follows" that no other suite has. The others are in
//! `layout` (ui_s12), `open_directory`, `command_log` and `menu_bar` (mb_04).
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn repo(name: &str) -> TempRepo {
    let repo = TempRepo::in_folder(name).unwrap();
    repo.commit_file("a.txt", "a\n", "Seed").unwrap();
    repo
}

/// The app on `args`, waiting for `ready`.
fn launch(repo: &TempRepo, args: Vec<String>, ready: &str) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args,
        data_dir: Some(temp_dir("appdlg").unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id(ready).unwrap();
    app.wait_idle().unwrap();
    app
}

fn over_repository(repo: &TempRepo) -> App {
    let path = repo.path().to_string_lossy().into_owned();
    launch(repo, vec![path], "row-commit")
}

fn choose(app: &mut App, id: &str, dialog: &str) {
    app.call("app.menuChoose", json!({ "id": id })).unwrap();
    app.wait_for_id(dialog).unwrap();
    app.wait_settled().unwrap();
}

fn gone(app: &mut App, id: &str) {
    app.wait_for(&format!("{id} closed"), |n: &[Node]| n.iter().all(|x| x.id != id))
        .unwrap();
}

fn fill(app: &mut App, id: &str, text: &str) {
    app.click_id(id).unwrap();
    app.call("ui.key", json!({ "key": "A", "cmd": true })).unwrap();
    app.key("Backspace", false, false, false).unwrap();
    if !text.is_empty() {
        app.call("ui.text", json!({ "text": text })).unwrap();
    }
    app.wait_settled().unwrap();
}

fn node(app: &mut App, id: &str) -> Node {
    let nodes = app.inspect().unwrap().0;
    let found = nodes.into_iter().find(|n| n.id == id);
    found.unwrap_or_else(|| panic!("no node {id}"))
}

fn label(app: &mut App, id: &str) -> String {
    app.label_of(id).unwrap().unwrap_or_default()
}

#[test]
fn ad_01_the_name_follows_the_location_and_a_bad_name_is_refused() {
    let repo = repo("init-names");
    let mut app = launch(&repo, vec![], "dashboard-open");
    choose(&mut app, "new", "init-dialog");
    // 1. A trailing separator does not blank the detected name.
    fill(&mut app, "init-directory", "/work/drafts/");
    assert_eq!(label(&mut app, "init-name"), "drafts");
    // 2. A name that would nest folders, then no name.
    fill(&mut app, "init-name", "a/b");
    assert!(!node(&mut app, "dialog-ok").enabled);
    assert!(label(&mut app, "init-target").contains("A name can not contain"));
    fill(&mut app, "init-name", "");
    assert!(!node(&mut app, "dialog-ok").enabled);
    assert_eq!(label(&mut app, "init-target"), "Enter a name for the repository.");
    app.key("Escape", false, false, false).unwrap();
    gone(&mut app, "init-dialog");
    // 3. A name typed first stays, and the location becomes its parent.
    choose(&mut app, "new", "init-dialog");
    fill(&mut app, "init-name", "my-app");
    assert!(!node(&mut app, "dialog-ok").enabled);
    fill(&mut app, "init-directory", "/work/drafts");
    assert_eq!(label(&mut app, "init-name"), "my-app");
    assert_eq!(label(&mut app, "init-target"), "/work/drafts/my-app");
    assert!(node(&mut app, "dialog-ok").enabled);
    assert!(app.quit().unwrap());
}

#[test]
fn ad_02_create_over_a_repository_keeps_its_history() {
    let repo = repo("init-existing");
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut app = launch(&repo, vec![], "dashboard-open");
    choose(&mut app, "new", "init-dialog");
    // Browse fills the location; Create opens the repository with its commit.
    app.fake_pick_folder(repo.path()).unwrap();
    app.click_id("init-browse").unwrap();
    app.wait_settled().unwrap();
    assert!(label(&mut app, "init-directory").contains("init-existing"));
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("row-commit").unwrap();
    assert_eq!(repo.git(&["rev-parse", "HEAD"]).unwrap(), head);
    assert!(app.quit().unwrap());
}

#[test]
fn ad_03_a_dialog_starts_in_its_field_enter_submits_and_a_failure_keeps_it() {
    let repo = repo("rules");
    let mut app = over_repository(&repo);
    // 1. Typed without a click: the field has the keyboard. Enter creates the branch.
    choose(&mut app, "new-branch", "create-branch-dialog");
    assert!(node(&mut app, "branch-name").focused);
    assert!(!node(&mut app, "dialog-ok").enabled);
    app.call("ui.text", json!({ "text": "via-enter" })).unwrap();
    app.wait_for("Create is on", |n| {
        n.iter().any(|x| x.id == "dialog-ok" && x.enabled)
    })
    .unwrap();
    app.key("Enter", false, false, false).unwrap();
    gone(&mut app, "create-branch-dialog");
    app.wait_idle().unwrap();
    assert!(repo
        .git(&["branch", "--list", "via-enter"])
        .unwrap()
        .contains("via-enter"));
    // 2. The same name again: git's words, and what was typed is still there.
    choose(&mut app, "new-branch", "create-branch-dialog");
    fill(&mut app, "branch-name", "via-enter");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("git's refusal", |n| {
        n.iter().any(|x| {
            x.id == "dialog-error" && x.label.as_deref().is_some_and(|l| l.contains("already exists"))
        })
    })
    .unwrap();
    assert_eq!(label(&mut app, "branch-name"), "via-enter");
    // 3. The window behind takes no clicks while it is open.
    let _ = app.click_id("toolbar-commit");
    app.wait_settled().unwrap();
    assert!(!app.has_id("commit-dialog").unwrap());
    assert!(app.has_id("create-branch-dialog").unwrap());
    assert!(app.quit().unwrap());
}

#[test]
fn ad_04_escape_closes_the_top_dialog_and_enter_never_confirms_a_destructive_question() {
    let repo = repo("stacked");
    let junk = repo.path().join("junk.txt");
    std::fs::write(&junk, "j\n").unwrap();
    let mut app = over_repository(&repo);
    // 1. Escape on the question leaves the Cleanup dialog and the file.
    choose(&mut app, "clean", "cleanup-dialog");
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    gone(&mut app, "confirm-dialog");
    assert!(app.has_id("cleanup-dialog").unwrap() && junk.exists());
    // 2. Enter on the question is Cancel: the file is still there.
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.wait_settled().unwrap();
    app.key("Enter", false, false, false).unwrap();
    gone(&mut app, "confirm-dialog");
    app.wait_idle().unwrap();
    assert!(junk.exists(), "Enter deleted the file");
    app.key("Escape", false, false, false).unwrap();
    gone(&mut app, "cleanup-dialog");
    // 3. The same for closing the repository.
    choose(&mut app, "close", "confirm-dialog");
    app.key("Enter", false, false, false).unwrap();
    gone(&mut app, "confirm-dialog");
    assert!(app.has_id("row-commit").unwrap());
    assert!(app.quit().unwrap());
}

/// `misc-components.test.ts` "Checkout after create": without the tick the branch is made and the current one stays, with it the new one is
/// current.
#[test]
fn ad_05_checkout_after_create_decides_whether_the_branch_becomes_current() {
    let repo = repo("checkoutafter");
    let mut app = over_repository(&repo);
    let start = repo.git(&["branch", "--show-current"]).unwrap();
    for (name, tick, current) in [("stay-here", false, start.trim()), ("go-there", true, "go-there")] {
        choose(&mut app, "new-branch", "create-branch-dialog");
        fill(&mut app, "branch-name", name);
        // The box is ticked when the dialog opens.
        if !tick {
            app.click_id("branch-checkout").unwrap();
        }
        app.click_id("dialog-ok").unwrap();
        gone(&mut app, "create-branch-dialog");
        app.wait_idle().unwrap();
        assert!(repo.git(&["branch", "--list", name]).unwrap().contains(name));
        assert_eq!(repo.git(&["branch", "--show-current"]).unwrap().trim(), current);
    }
    assert!(app.quit().unwrap());
}
