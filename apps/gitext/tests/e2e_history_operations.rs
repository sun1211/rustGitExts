//! E2E suite `history_operations` (card P7-01): cherry pick, revert, merge, rebase and their conflicts, driven through the real window
//! and proven with real git in a real repository.
//!
//! Ported from the original `history-operations.test.ts` and `revision-dialogs.test.ts` ("Cherry pick and Revert"). Adaptations, each
//! because of how the Rust window differs from the browser one:
//! - the original opens Cherry pick from the menu bar (`Commands › Cherry pick`); the native macOS menu has no host here, so the sheet is
//!   opened from the grid's right-click menu ("Cherry pick this commit…") on any row and the revision box is retyped, which is what
//!   the person does with the menu's blank sheet too;
//! - the original's `closeDialog` presses OK; so does `press_ok` here.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// Starts the app on a fresh data folder at the reference size, with the repository's own git environment (nothing of the person's
/// global or system configuration, no keychain).
fn launch(label: &str, repo: &TempRepo) -> App {
    let data = temp_dir(label).unwrap();
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(data),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo.path()).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

/// Whether the node `id` is enabled (a missing node is not).
fn enabled(nodes: &[Node], id: &str) -> bool {
    nodes.iter().any(|n| n.id == id && n.enabled)
}

/// The labels of every node with `id`, in screen order.
fn labels(app: &mut App, id: &str) -> Vec<String> {
    app.labels_of_all(id).unwrap()
}

/// Runs `git <args>` in the repository and returns trimmed stdout.
fn git(repo: &TempRepo, args: &[&str]) -> String {
    repo.git(args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

/// Runs `git <args>` until `ok(stdout)` holds (the app works on another thread); fails with the last output after 15 s.
fn wait_for_git(repo: &TempRepo, args: &[&str], ok: impl Fn(&str) -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let out = repo.git(args).unwrap_or_default();
        if ok(&out) {
            return;
        }
        assert!(
            std::time::Instant::now() < until,
            "git {args:?} stayed at {out:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Waits until the grid shows a commit row called `subject`.
fn wait_for_row(app: &mut App, subject: &str) {
    app.wait_for(&format!("a row \"{subject}\""), |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject))
    })
    .unwrap();
}

/// Right-clicks the row called `subject` and picks `row` of the grid's menu.
fn grid_menu(app: &mut App, subject: &str, row: &str) {
    wait_for_row(app, subject);
    app.right_click_id_with_label("row-commit", subject).unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id(&format!("grid-menu-{row}")).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "grid-menu"))
        .unwrap();
}

/// Opens the Cherry pick sheet on the row `subject` and types `revision` in its box; waits for the card of that commit.
fn open_cherry_pick(app: &mut App, subject: &str, revision: &str) {
    grid_menu(app, subject, "cherry-pick");
    app.wait_for_id("cherry-pick-dialog").unwrap();
    app.wait_for_id("cherry-pick-revision").unwrap();
    // The box holds the clicked commit; the person replaces it.
    app.click_id("cherry-pick-revision").unwrap();
    app.key("A", true, false, false).unwrap();
    // Typed straight over the selection: another click (`type_into`) keeps it only when it counts as a double click.
    app.call("ui.text", json!({ "text": revision })).unwrap();
    app.wait_settled().unwrap();
    app.wait_for("the card of that commit", |n| {
        !absent(n, "commit-summary-meta") && enabled(n, "dialog-ok")
    })
    .unwrap();
}

/// Presses OK and waits for the sheet to go (the operation runs on its own after that).
fn press_ok(app: &mut App, sheet: &str) {
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, sheet)).unwrap();
}

/// A repository whose `main` has "Initial", and a branch `topic` with one more commit "Topic work" (topic.txt); `main` is checked out.
fn repo_with_topic() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("base.txt", "base\n", "Initial").unwrap();
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    repo.commit_file("topic.txt", "topic\n", "Topic work").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    repo
}

/// `history-operations.test.ts` "cherry-picks a commit from another branch through the dialog": the revision typed is a branch name,
/// the card shows that branch's commit, OK closes the sheet and git has the commit on `main`. Nothing is shown for a successful run.
#[test]
fn hist_01_cherry_pick_a_commit_from_another_branch() {
    let repo = repo_with_topic();
    let mut app = launch("hist01", &repo);
    open_cherry_pick(&mut app, "Initial", "topic");
    assert_eq!(
        labels(&mut app, "commit-summary"),
        ["Topic work"],
        "the card is the commit the branch names"
    );
    press_ok(&mut app, "cherry-pick-dialog");
    wait_for_git(&repo, &["log", "-1", "--format=%s"], |s| s == "Topic work");
    assert!(git(&repo, &["ls-files"]).contains("topic.txt"));
    // A run that went well shows nothing (no `showOutput`).
    app.wait_idle().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(400));
    app.wait_idle().unwrap();
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    assert!(app.quit().unwrap());
}

/// `history-operations.test.ts` "reverts a commit from the grid context menu".
#[test]
fn hist_02_revert_a_commit_from_the_grid_menu() {
    let repo = repo_with_topic();
    git(&repo, &["merge", "--ff-only", "-q", "topic"]);
    let mut app = launch("hist02", &repo);
    grid_menu(&mut app, "Topic work", "revert");
    app.wait_for_id("revert-dialog").unwrap();
    app.wait_for("the card of the commit", |n| {
        !absent(n, "commit-summary-meta") && enabled(n, "dialog-ok")
    })
    .unwrap();
    assert_eq!(labels(&mut app, "commit-summary"), ["Topic work"]);
    press_ok(&mut app, "revert-dialog");
    wait_for_git(&repo, &["log", "-1", "--format=%s"], |s| {
        s.contains("Revert \"Topic work\"")
    });
    assert!(!git(&repo, &["ls-files"]).contains("topic.txt"));
    assert!(app.quit().unwrap());
}

/// `revision-dialogs.test.ts` "Cherry pick with “Automatically create a commit” off stages the change without committing".
#[test]
fn hist_03_cherry_pick_without_a_commit_only_stages_the_change() {
    let repo = repo_with_topic();
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let picked = git(&repo, &["rev-parse", "topic"]);
    let mut app = launch("hist03", &repo);
    open_cherry_pick(&mut app, "Initial", &picked);
    app.click_id("cherry-pick-auto-commit").unwrap();
    press_ok(&mut app, "cherry-pick-dialog");
    wait_for_git(&repo, &["diff", "--cached", "--name-only"], |s| {
        s.contains("topic.txt")
    });
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head, "no commit was made");
    assert!(app.quit().unwrap());
}

/// `revision-dialogs.test.ts` "“Add commit reference to commit message” appends the (cherry picked from commit …) line".
#[test]
fn hist_04_the_reference_box_adds_the_cherry_picked_from_line() {
    let repo = repo_with_topic();
    let picked = git(&repo, &["rev-parse", "topic"]);
    let mut app = launch("hist04", &repo);
    open_cherry_pick(&mut app, "Initial", &picked);
    app.click_id("cherry-pick-reference").unwrap();
    press_ok(&mut app, "cherry-pick-dialog");
    wait_for_git(&repo, &["log", "-1", "--format=%B"], |s| {
        s.contains(&format!("(cherry picked from commit {picked}"))
    });
    assert!(app.quit().unwrap());
}

/// `revision-dialogs.test.ts` "Revert with “Automatically create a commit” off leaves the inverse change staged".
#[test]
fn hist_05_revert_without_a_commit_leaves_the_inverse_change_staged() {
    let repo = repo_with_topic();
    git(&repo, &["merge", "--ff-only", "-q", "topic"]);
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("hist05", &repo);
    grid_menu(&mut app, "Topic work", "revert");
    app.wait_for_id("revert-dialog").unwrap();
    app.wait_for("the card of the commit", |n| enabled(n, "dialog-ok"))
        .unwrap();
    app.click_id("revert-auto-commit").unwrap();
    press_ok(&mut app, "revert-dialog");
    wait_for_git(&repo, &["diff", "--cached", "--name-only"], |s| {
        s.contains("topic.txt")
    });
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head, "no commit was made");
    assert!(app.quit().unwrap());
}

/// A repository with a merge commit "Merge side": `main` has "base", then "main work" (main.txt); `side` has "side work" (side.txt);
/// `main` is checked out and holds the merge of both.
fn repo_with_merge() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("base.txt", "base\n", "Initial").unwrap();
    git(&repo, &["checkout", "-q", "-b", "side"]);
    repo.commit_file("side.txt", "side\n", "side work").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    repo.commit_file("main.txt", "main\n", "main work").unwrap();
    git(&repo, &["merge", "--no-ff", "-q", "-m", "Merge side", "side"]);
    repo
}

/// `ParentsList`: a merge commit lists its parents, the first one is selected, and the revert goes against the selected one
/// (`git revert -m <n>`): with the first parent, what `side` brought is undone and `main.txt` stays.
#[test]
fn hist_06_a_merge_lists_its_parents_and_reverts_against_the_first_by_default() {
    let repo = repo_with_merge();
    let mut app = launch("hist06", &repo);
    grid_menu(&mut app, "Merge side", "revert");
    app.wait_for_id("revert-dialog").unwrap();
    app.wait_for("the parents list", |n| {
        !absent(n, "parents-list-item-1") && !absent(n, "parents-list-item-2")
    })
    .unwrap();
    let rows = labels(&mut app, "parents-list-item-1")
        .into_iter()
        .chain(labels(&mut app, "parents-list-item-2"))
        .collect::<Vec<_>>();
    assert!(rows[0].starts_with("1. main work — E2E Tester, "), "{rows:?}");
    assert!(rows[1].starts_with("2. side work — E2E Tester, "), "{rows:?}");
    press_ok(&mut app, "revert-dialog");
    wait_for_git(&repo, &["log", "-1", "--format=%s"], |s| s.starts_with("Revert"));
    let files = git(&repo, &["ls-files"]);
    assert!(
        !files.contains("side.txt"),
        "what side brought is undone: {files}"
    );
    assert!(files.contains("main.txt"), "{files}");
    assert!(app.quit().unwrap());
}

/// The parent that is picked in the list is the mainline: against the second parent what `main` did is undone and `side.txt` stays.
#[test]
fn hist_07_the_parent_that_is_picked_is_the_mainline() {
    let repo = repo_with_merge();
    let mut app = launch("hist07", &repo);
    grid_menu(&mut app, "Merge side", "revert");
    app.wait_for_id("parents-list-item-2").unwrap();
    app.click_id("parents-list-item-2").unwrap();
    app.wait_idle().unwrap();
    press_ok(&mut app, "revert-dialog");
    wait_for_git(&repo, &["log", "-1", "--format=%s"], |s| s.starts_with("Revert"));
    let files = git(&repo, &["ls-files"]);
    assert!(files.contains("side.txt"), "{files}");
    assert!(!files.contains("main.txt"), "what main did is undone: {files}");
    assert!(app.quit().unwrap());
}

/// A commit that is not a merge shows no parents list; Cancel does nothing; a blank revision cannot be cherry-picked.
#[test]
fn hist_08_no_parents_for_an_ordinary_commit_cancel_and_a_blank_box() {
    let repo = repo_with_topic();
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("hist08", &repo);
    open_cherry_pick(&mut app, "Initial", "topic");
    assert!(absent(&app.inspect().unwrap().0, "parents-list"));
    // A blank box: OK is off.
    app.click_id("cherry-pick-revision").unwrap();
    app.key("A", true, false, false).unwrap();
    app.key("Backspace", false, false, false).unwrap();
    app.wait_for("OK is off", |n| !enabled(n, "dialog-ok")).unwrap();
    // Cancel: nothing happened.
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "cherry-pick-dialog"))
        .unwrap();
    app.wait_idle().unwrap();
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    assert!(app.quit().unwrap());
}

/// A cherry pick that stops on a conflict fails, and a failure opens the process window with git's words (the original's `reportFailure`);
/// git itself is left in the middle of the cherry pick.
#[test]
fn hist_09_a_cherry_pick_that_conflicts_shows_the_failure() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("c.txt", "a\n", "Initial").unwrap();
    git(&repo, &["checkout", "-q", "-b", "other"]);
    repo.commit_file("c.txt", "b\n", "Other change").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    repo.commit_file("c.txt", "c\n", "Main change").unwrap();
    let mut app = launch("hist09", &repo);
    open_cherry_pick(&mut app, "Initial", "other");
    press_ok(&mut app, "cherry-pick-dialog");
    app.wait_for_id("process-dialog").unwrap();
    app.wait_for("the process ended", |n| !absent(n, "dialog-ok"))
        .unwrap();
    let status = labels(&mut app, "process-status");
    assert_eq!(status.len(), 1, "{status:?}");
    assert!(status[0].starts_with("Failed (exit code"), "{status:?}");
    assert!(
        repo.git(&["rev-parse", "-q", "--verify", "CHERRY_PICK_HEAD"])
            .is_ok(),
        "git stopped in the middle of the cherry pick"
    );
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the window closed", |n| absent(n, "process-dialog"))
        .unwrap();
    assert!(app.quit().unwrap());
}
