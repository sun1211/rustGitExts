//! P8-04f: "Delete…" on one branch asks about that branch (`commands.tsx` `confirmAndDeleteBranch`; `mac-design.test.ts` "asks before deleting a
//! branch, offers 'don't ask again' only for a merged one, and remembers it").
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;
use std::path::Path;

fn launch(repo: &TempRepo, data: &Path) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(data.to_owned()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 773.0 }))
        .unwrap();
    app.wait_for_id("branch:unmerged").unwrap();
    app.wait_idle().unwrap();
    app
}

fn fixture() -> TempRepo {
    let repo = TempRepo::in_folder("delete-branch").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    for merged in ["merged-a", "merged-b", "merged-c"] {
        repo.git(&["branch", merged]).unwrap();
    }
    repo.git(&["checkout", "-q", "-b", "unmerged"]).unwrap();
    repo.commit_file("b.txt", "b\n", "Only on unmerged").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo
}

fn exists(repo: &TempRepo, branch: &str) -> bool {
    !repo.git(&["branch", "--list", branch]).unwrap().is_empty()
}

fn delete(app: &mut App, branch: &str) {
    app.right_click_id(&format!("branch:{branch}")).unwrap();
    app.click_id("left-menu-delete").unwrap();
}

fn question(app: &mut App, branch: &str) -> String {
    let asked = app.wait_for_id("confirm-question").unwrap().label.unwrap();
    assert_eq!(asked, format!("Delete branch \"{branch}\"?"));
    app.wait_idle().unwrap();
    app.label_of("confirm-message").unwrap().unwrap()
}

fn gone(app: &mut App, id: &str) {
    app.wait_for(&format!("{id} gone"), |n: &[Node]| n.iter().all(|x| x.id != id))
        .unwrap();
}

#[test]
fn db_01_a_merged_branch_is_asked_about_until_the_person_says_not_to() {
    let (repo, data) = (fixture(), temp_dir("delete-branch").unwrap());
    let mut app = launch(&repo, &data);
    // 1. Enter presses Cancel; a tick without a yes is not remembered.
    delete(&mut app, "merged-a");
    assert!(question(&mut app, "merged-a").contains("fully merged into main"));
    app.click_id("confirm-suppress").unwrap();
    app.key("Enter", false, false, false).unwrap();
    gone(&mut app, "confirm-dialog");
    app.wait_idle().unwrap();
    assert!(exists(&repo, "merged-a"));
    // 2. Asked again, ticked and confirmed: deleted.
    delete(&mut app, "merged-a");
    question(&mut app, "merged-a");
    app.click_id("confirm-suppress").unwrap();
    app.click_id("dialog-ok").unwrap();
    gone(&mut app, "branch:merged-a");
    assert!(!exists(&repo, "merged-a"));
    // 3. The next merged one goes without a question, also after a restart.
    delete(&mut app, "merged-b");
    gone(&mut app, "branch:merged-b");
    assert!(!exists(&repo, "merged-b") && !app.has_id("confirm-dialog").unwrap());
    assert!(app.quit().unwrap());
    let mut app = launch(&repo, &data);
    delete(&mut app, "merged-c");
    gone(&mut app, "branch:merged-c");
    assert!(!exists(&repo, "merged-c"));
    // 4. An unmerged one is still asked about, and has no box.
    delete(&mut app, "unmerged");
    assert!(question(&mut app, "unmerged").contains("not merged into main"));
    assert!(!app.has_id("confirm-suppress").unwrap());
    app.click_id("dialog-cancel").unwrap();
    gone(&mut app, "confirm-dialog");
    app.wait_idle().unwrap();
    assert!(exists(&repo, "unmerged"));
    assert!(app.quit().unwrap());
}

#[test]
fn db_02_an_unmerged_branch_is_deleted_only_after_a_yes() {
    let (repo, data) = (fixture(), temp_dir("delete-branch").unwrap());
    let mut app = launch(&repo, &data);
    delete(&mut app, "unmerged");
    question(&mut app, "unmerged");
    assert!(exists(&repo, "unmerged"), "nothing is deleted while it is asked");
    app.click_id("dialog-ok").unwrap();
    gone(&mut app, "branch:unmerged");
    assert!(!exists(&repo, "unmerged"));
    assert!(app.quit().unwrap());
}
