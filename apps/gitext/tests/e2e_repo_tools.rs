//! P7-07: the repository tools of the menu bar (`repo-tools.test.ts`, `misc-components.test.ts`, `menu-strip.test.ts`, `lower-pane.test.ts`).
#![cfg(feature = "e2e")]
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
        data_dir: Some(temp_dir("repotools").unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

fn choose(app: &mut App, id: &str) {
    app.call("app.menuChoose", json!({ "id": id })).unwrap();
}

fn gone(app: &mut App, id: &str) {
    app.wait_for(&format!("{id} closed"), |n: &[Node]| n.iter().all(|x| x.id != id))
        .unwrap();
}

/// Replaces the text of the box `id`.
fn fill(app: &mut App, id: &str, text: &str) {
    app.wait_for_id(id).unwrap();
    app.click_id(id).unwrap();
    app.call("ui.key", json!({ "key": "A", "cmd": true })).unwrap();
    app.wait_settled().unwrap();
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_settled().unwrap();
}

fn toast(app: &mut App, text: &str) {
    app.wait_for(text, |n: &[Node]| {
        n.iter()
            .any(|x| x.id == "toast" && x.label.as_deref() == Some(text))
    })
    .unwrap();
}

#[test]
fn rt_01_gits_text_files_are_edited_and_saved() {
    let repo = repo("edit-files");
    let mut app = launch(&repo);
    choose(&mut app, "gitignore");
    app.wait_for_id("edit-repo-file-dialog").unwrap();
    fill(&mut app, "repo-file-text", "*.log\nbuild/\n");
    app.click_id("dialog-ok").unwrap();
    gone(&mut app, "edit-repo-file-dialog");
    let read = |file: &str| std::fs::read_to_string(repo.path().join(file)).unwrap();
    assert_eq!(read(".gitignore"), "*.log\nbuild/\n");
    // The other four open too; the config shows what is in the file and an unchanged text cannot be saved.
    for item in ["exclude", "gitattributes", "mailmap", "config"] {
        choose(&mut app, item);
        app.wait_for_id("repo-file-text").unwrap();
        if item == "config" {
            assert_eq!(
                app.label_of("repo-file-text").unwrap().unwrap(),
                read(".git/config")
            );
        }
        app.click_id("dialog-cancel").unwrap();
        gone(&mut app, "edit-repo-file-dialog");
    }
    assert!(!repo.path().join(".mailmap").exists());
    assert!(app.quit().unwrap());
}

#[test]
fn rt_02_add_files_previews_without_staging_then_adds_all_but_the_ignored() {
    let repo = repo("add-files");
    repo.commit_file(".gitignore", "*.log\n", "Ignore logs").unwrap();
    std::fs::write(repo.path().join("new1.txt"), "1\n").unwrap();
    std::fs::write(repo.path().join("debug.log"), "x\n").unwrap();
    let mut app = launch(&repo);
    choose(&mut app, "add-files");
    app.wait_for_id("add-files-dialog").unwrap();
    app.click_id("add-files-show").unwrap();
    app.wait_for_id("add-files-output").unwrap();
    let shown = app.label_of("add-files-output").unwrap().unwrap();
    assert!(
        shown.contains("new1.txt") && !shown.contains("debug.log"),
        "{shown}"
    );
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]).unwrap().trim(), "");
    app.click_id("dialog-ok").unwrap();
    gone(&mut app, "add-files-dialog");
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only"]).unwrap().trim(),
        "new1.txt"
    );
    assert!(app.quit().unwrap());
}

#[test]
fn rt_03_compress_runs_and_the_index_lock_goes_with_a_notice() {
    let repo = repo("maintenance");
    let mut app = launch(&repo);
    choose(&mut app, "gc");
    app.wait_for_id("process-dialog").unwrap();
    app.wait_idle().unwrap();
    app.key("Escape", false, false, false).unwrap();
    gone(&mut app, "process-dialog");
    assert!(repo.git(&["count-objects", "-v"]).unwrap().contains("packs: 1"));
    let lock = repo.path().join(".git/index.lock");
    std::fs::write(&lock, "").unwrap();
    choose(&mut app, "index-lock");
    toast(&mut app, "index.lock deleted");
    assert!(!lock.exists());
    choose(&mut app, "index-lock");
    toast(&mut app, "There is no index.lock file.");
    // Four seconds later both are gone.
    gone(&mut app, "toast");
    assert!(app.quit().unwrap());
}

#[test]
fn rt_04_a_new_file_is_ignored_from_the_file_menu_with_a_live_preview() {
    let repo = repo("ignore");
    repo.commit_file(".gitignore", "*.log", "No line end").unwrap();
    std::fs::write(repo.path().join("new.tmp"), "1\n").unwrap();
    std::fs::write(repo.path().join("other.tmp"), "1\n").unwrap();
    let mut app = launch(&repo);
    app.wait_for_id("row-worktree").unwrap();
    app.click_id("row-worktree").unwrap();
    app.click_id("tab-diff").unwrap();
    app.wait_for_id("diff-file-row").unwrap();
    app.right_click_id("diff-file-row").unwrap();
    app.click_id("diff-file-menu-ignore").unwrap();
    app.wait_for_id("ignore-preview-row").unwrap();
    assert_eq!(
        app.label_of("ignore-pattern").unwrap().as_deref(),
        Some("new.tmp")
    );
    fill(&mut app, "ignore-pattern", "nothing-like-this");
    app.wait_for_id("ignore-preview-empty").unwrap();
    fill(&mut app, "ignore-pattern", "*.tmp");
    app.wait_for("both files in the preview", |n: &[Node]| {
        n.iter().filter(|x| x.id == "ignore-preview-row").count() == 2
    })
    .unwrap();
    app.click_id("dialog-ok").unwrap();
    gone(&mut app, "add-to-gitignore-dialog");
    let text = std::fs::read_to_string(repo.path().join(".gitignore")).unwrap();
    assert_eq!(text, "*.log\n*.tmp\n");
    assert!(app.quit().unwrap());
}

#[test]
fn rt_05_a_repository_is_created_from_inside_another_with_browse() {
    let repo = repo("init-inside");
    let mut app = launch(&repo);
    let folder = temp_dir("init-target").unwrap();
    choose(&mut app, "new");
    app.wait_for_id("init-dialog").unwrap();
    app.fake_pick_folder(&folder).unwrap();
    app.click_id("init-browse").unwrap();
    let wanted = folder.to_string_lossy().into_owned();
    app.wait_for("the picked folder", |n: &[Node]| {
        n.iter()
            .any(|x| x.id == "init-directory" && x.label.as_deref() == Some(wanted.as_str()))
    })
    .unwrap();
    app.click_id("dialog-ok").unwrap();
    gone(&mut app, "init-dialog");
    assert!(folder.join(".git").is_dir());
    assert!(app.quit().unwrap());
}
