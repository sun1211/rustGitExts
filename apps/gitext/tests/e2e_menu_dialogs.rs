//! P7-02, P7-04, P7-05, P7-06: the dialogs that open from the menu bar only (`repo-tools.test.ts`, `misc-components.test.ts`,
//! `app-dialogs.test.ts`, `tools-dialogs.test.ts`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn repo(name: &str) -> TempRepo {
    let repo = TempRepo::in_folder(name).unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    repo
}

fn launch(repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir("menudlg").unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

fn choose(app: &mut App, id: &str, dialog: &str) {
    app.call("app.menuChoose", json!({ "id": id })).unwrap();
    app.wait_for_id(dialog).unwrap();
}

fn gone(app: &mut App, id: &str) {
    app.wait_for(&format!("{id} closed"), |n: &[Node]| n.iter().all(|x| x.id != id))
        .unwrap();
}

fn fill(app: &mut App, id: &str, text: &str) {
    app.click_id(id).unwrap();
    app.call("ui.key", json!({ "key": "A", "cmd": true })).unwrap();
    app.wait_settled().unwrap();
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_settled().unwrap();
}

/// Waits until a node `id` says `text`.
fn says(app: &mut App, id: &str, text: &str) {
    let found = app.wait_for(&format!("{id}: {text}"), |n: &[Node]| {
        n.iter()
            .any(|x| x.id == id && x.label.as_deref().is_some_and(|l| l.contains(text)))
    });
    if let Err(why) = found {
        panic!("{why}; it says {:?}", app.label_of(id));
    }
}

#[test]
fn md_01_cleanup_previews_asks_and_deletes_only_what_was_chosen() {
    let repo = repo("cleanup");
    repo.commit_file(".gitignore", "*.log\n", "Ignore logs").unwrap();
    let file = |name: &str| repo.path().join(name);
    std::fs::write(file("loose.txt"), "1\n").unwrap();
    std::fs::write(file("debug.log"), "1\n").unwrap();
    std::fs::create_dir(file("junk-dir")).unwrap();
    std::fs::write(file("junk-dir/x.txt"), "1\n").unwrap();
    let mut app = launch(&repo);
    choose(&mut app, "clean", "cleanup-dialog");
    // 1. Without directories the folder is not listed; with them it is.
    app.click_id("cleanup-mode-non-ignored").unwrap();
    app.click_id("cleanup-directories").unwrap();
    app.click_id("cleanup-preview").unwrap();
    says(&mut app, "cleanup-output", "loose.txt");
    let listed = app.label_of("cleanup-output").unwrap().unwrap();
    assert!(
        !listed.contains("junk-dir") && !listed.contains("debug.log"),
        "{listed}"
    );
    app.click_id("cleanup-directories").unwrap();
    app.click_id("cleanup-preview").unwrap();
    says(&mut app, "cleanup-output", "junk-dir");
    // 2. Cleanup asks; Escape answers no and closes the question only.
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    gone(&mut app, "confirm-dialog");
    assert!(app.has_id("cleanup-dialog").unwrap());
    assert!(file("loose.txt").exists() && file("junk-dir").exists());
    // 3. Yes deletes; the ignored and the tracked files stay.
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id_with_label("dialog-ok", "Delete Files").unwrap();
    says(&mut app, "cleanup-output", "Removing loose.txt");
    assert!(!file("loose.txt").exists() && !file("junk-dir").exists());
    assert!(file("debug.log").exists() && file("a.txt").exists());
    app.click_id("dialog-cancel").unwrap();
    gone(&mut app, "cleanup-dialog");
    assert!(app.quit().unwrap());
}

#[test]
fn md_02_sparse_checkout_limits_the_files_and_disable_brings_them_back() {
    let repo = repo("sparse");
    repo.commit_file("keep/x.txt", "x\n", "Keep").unwrap();
    repo.commit_file("drop/y.txt", "y\n", "Drop").unwrap();
    let dropped = repo.path().join("drop/y.txt");
    let mut app = launch(&repo);
    choose(&mut app, "sparse", "sparse-dialog");
    app.click_id("sparse-enable").unwrap();
    app.wait_for_id("sparse-disable").unwrap();
    fill(&mut app, "sparse-rules", "keep");
    app.click_id("dialog-ok").unwrap();
    gone(&mut app, "sparse-dialog");
    assert!(!dropped.exists());
    assert!(repo.path().join("keep/x.txt").exists());
    // Opened again it shows the rule; Disable works in place, and every file is back.
    choose(&mut app, "sparse", "sparse-dialog");
    app.wait_for_id("sparse-disable").unwrap();
    app.click_id("sparse-disable").unwrap();
    app.wait_for_id("sparse-enable").unwrap();
    assert!(dropped.exists());
    app.click_id("dialog-cancel").unwrap();
    gone(&mut app, "sparse-dialog");
    assert!(app.quit().unwrap());
}

#[test]
fn md_03_bisect_starts_and_stops_from_its_dialog() {
    let repo = repo("bisect");
    repo.commit_file("b.txt", "b\n", "Second").unwrap();
    let started = repo.path().join(".git/BISECT_START");
    let mut app = launch(&repo);
    choose(&mut app, "bisect-dialog", "bisect-dialog");
    // Marks are off before a bisect.
    assert!(app.click_id("bisect-bad").unwrap_err().contains("disabled"));
    app.click_id("bisect-start").unwrap();
    app.wait_for_id("bisect-banner").unwrap();
    assert!(started.exists());
    assert!(app.has_id("bisect-dialog").unwrap());
    app.click_id("bisect-stop").unwrap();
    gone(&mut app, "bisect-dialog");
    gone(&mut app, "bisect-banner");
    assert!(!started.exists());
    assert!(app.quit().unwrap());
}

#[test]
fn md_04_reflog_lists_a_reference_and_opens_a_branch_dialog_on_a_row() {
    let repo = repo("reflog");
    repo.commit_file("b.txt", "b\n", "Second").unwrap();
    repo.git(&["branch", "reflog-probe"]).unwrap();
    let mut app = launch(&repo);
    choose(&mut app, "history.reflog", "reflog-dialog");
    says(&mut app, "reflog-row", "commit: Second");
    fill(&mut app, "reflog-ref", "reflog-probe");
    says(&mut app, "reflog-row", "Created from");
    // A reference that does not exist says so in the original's words (`execution.ts`), not as an empty list.
    fill(&mut app, "reflog-ref", "no-such-ref");
    says(&mut app, "reflog-empty", "git reflog exited with code 128");
    fill(&mut app, "reflog-ref", "HEAD");
    says(&mut app, "reflog-row", "commit: Second");
    app.right_click_id("reflog-row").unwrap();
    app.click_id("reflog-menu-branch").unwrap();
    app.wait_for_id("create-branch-dialog").unwrap();
    assert!(!app.has_id("reflog-dialog").unwrap());
    assert!(app.quit().unwrap());
}
