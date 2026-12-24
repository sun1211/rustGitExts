//! E2E suite `reset_clean` (card P7-02): Reset current branch, Reset another branch, Reset changes (and, in a later step of the card,
//! Cleanup), driven through the real window and proven with real git in a real repository.
//!
//! Ported from the original `revision-dialogs.test.ts` ("Reset another branch"), `branches-tags.test.ts` ("resets the current branch to a commit
//! with a chosen mode (soft keeps the index)"), `left-panel.test.ts` ("… Reset current branch to here… open their dialogs with the branch
//! chosen") and `user-flows.test.ts` case 10. Adaptations, each because of how the Rust window differs from the browser one:
//! - the original opens Reset changes from the Commands menu (`chooseMenu(page, "commands", "Reset changes")`) and from the file lists' menu;
//!   neither has a host here (the native macOS menu is the owner's decision, the lower pane's file menu is not built), so the dialog is
//!   opened from the right-click menu of the "Uncommitted changes" row, which the original has too (`buildUncommittedMenu`), and covers
//!   every change in the working tree (the paths variant is proven by unit tests only);
//! - what the browser tests read from the DOM (a select's options) is read from the named nodes here; the state of a radio is proven by what
//!   git did (a mixed reset leaves the file untracked, a soft one leaves it staged, a hard one removes it);
//! - the original's case 10 opens the Reflog dialog (P7-04) and presses a confirmation that its dialog does not ask for (the test accepts
//!   both); here the dropped commit is proven recoverable with git's own reflog.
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
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![],
        data_dir: Some(temp_dir(label).unwrap()),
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

/// The label of the node `id`, if there is one.
fn label_of(nodes: &[Node], id: &str) -> Option<String> {
    nodes.iter().find(|n| n.id == id).and_then(|n| n.label.clone())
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

/// Picks `row` of the menu of the left panel's node `node`.
fn left_menu(app: &mut App, node: &str, row: &str) {
    app.wait_for_id(node).unwrap();
    app.right_click_id(node).unwrap();
    app.wait_for_id("left-panel-menu").unwrap();
    app.click_id(&format!("left-menu-{row}")).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
        .unwrap();
}

/// `main` has "Base", "Add login" and "Zed" (z.txt); `main` is checked out.
fn three_commits() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("base.txt", "base\n", "Base").unwrap();
    repo.commit_file("login.txt", "login\n", "Add login").unwrap();
    repo.commit_file("z.txt", "z\n", "Zed").unwrap();
    repo
}

/// Opens the Reset current branch sheet on the row "Add login" and waits for its card.
fn open_reset_current(app: &mut App) {
    grid_menu(app, "Add login", "reset-current");
    app.wait_for_id("reset-branch-dialog").unwrap();
    app.wait_for("the card of the commit", |n| !absent(n, "commit-summary-meta"))
        .unwrap();
}

/// `revision-dialogs.test.ts` "Reset another branch › moves another branch to the chosen commit without touching the checked-out one": the
/// list holds the other branch and not the checked-out one, Reset waits for a choice, and git has the branch at the commit afterwards while
/// `main` keeps its place and its files. (The original only requires that the other branch is in the list; that the checked-out one is not is
/// the source's `candidates` rule.)
#[test]
fn rc_01_reset_another_moves_the_other_branch_and_leaves_the_checked_out_one() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("base.txt", "base\n", "Base").unwrap();
    let older = repo.commit_file("r1.txt", "1\n", "Reset target").unwrap();
    let newest = repo.commit_file("r2.txt", "2\n", "After target").unwrap();
    git(&repo, &["branch", "to-move"]);
    let mut app = launch("rc01", &repo);
    grid_menu(&mut app, "Reset target", "reset-another");
    app.wait_for_id("reset-another-dialog").unwrap();
    // 1. Nothing is chosen: the select says so and Reset waits.
    app.wait_for("the overview read and the empty choice shown", |n| {
        label_of(n, "reset-another-branch").as_deref() == Some("Select a branch…")
    })
    .unwrap();
    assert!(
        !enabled(&app.inspect().unwrap().0, "dialog-ok"),
        "Reset must wait for a branch"
    );
    // 2. The list: the empty choice and the other branch, not the one that is checked out.
    app.click_id("reset-another-branch").unwrap();
    app.wait_for_id("reset-another-option").unwrap();
    assert_eq!(
        app.labels_of_all("reset-another-option").unwrap(),
        ["Select a branch…", "to-move"]
    );
    app.click_id_with_label("reset-another-option", "to-move")
        .unwrap();
    app.wait_for("the choice made", |n| {
        absent(n, "reset-another-option")
            && label_of(n, "reset-another-branch").as_deref() == Some("to-move")
            && enabled(n, "dialog-ok")
    })
    .unwrap();
    // 3. Reset: the dialog closes and git has the branch at the commit.
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "reset-another-dialog"))
        .unwrap();
    wait_for_git(&repo, &["rev-parse", "to-move"], |out| out == older);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), newest, "main did not move");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "After target");
    assert_eq!(git(&repo, &["status", "--porcelain"]), "", "no file was touched");
}

/// `branches-tags.test.ts` "resets the current branch to a commit with a chosen mode (soft keeps the index)": Soft leaves the undone
/// commit's file staged.
#[test]
fn rc_02_soft_reset_keeps_the_undone_changes_staged() {
    let repo = three_commits();
    let before = git(&repo, &["rev-parse", "main~1"]);
    let mut app = launch("rc02", &repo);
    open_reset_current(&mut app);
    app.click_id("reset-mode-soft").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "reset-branch-dialog"))
        .unwrap();
    wait_for_git(&repo, &["rev-parse", "HEAD"], |out| out == before);
    assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "z.txt");
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "Add login");
}

/// The sheet starts on Mixed (`useState<ResetMode>("mixed")`): pressing Reset at once leaves the file in the working tree, not staged.
#[test]
fn rc_03_the_sheet_starts_on_mixed() {
    let repo = three_commits();
    let before = git(&repo, &["rev-parse", "main~1"]);
    let mut app = launch("rc03", &repo);
    open_reset_current(&mut app);
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "reset-branch-dialog"))
        .unwrap();
    wait_for_git(&repo, &["rev-parse", "HEAD"], |out| out == before);
    assert_eq!(git(&repo, &["diff", "--cached", "--name-only"]), "");
    assert_eq!(git(&repo, &["status", "--porcelain"]), "?? z.txt");
}

/// Hard throws the undone commit's file and every uncommitted change away; the original asks nothing more (the red button is the warning).
#[test]
fn rc_04_hard_reset_discards_the_work_and_the_reflog_still_holds_the_old_tip() {
    let repo = three_commits();
    let old_tip = git(&repo, &["rev-parse", "HEAD"]);
    let before = git(&repo, &["rev-parse", "main~1"]);
    // A tracked file with an uncommitted change that the hard reset must also throw away.
    repo.write("login.txt", "edited\n").unwrap();
    let mut app = launch("rc04", &repo);
    open_reset_current(&mut app);
    app.click_id("reset-mode-hard").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "reset-branch-dialog"))
        .unwrap();
    wait_for_git(&repo, &["rev-parse", "HEAD"], |out| out == before);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "", "nothing left over");
    assert!(
        !repo.path().join("z.txt").exists(),
        "the undone commit's file is gone"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("login.txt")).unwrap(),
        "login\n",
        "the uncommitted edit was thrown away"
    );
    // The dropped commit is not lost: git's reflog has the old tip and the object is still there (user-flows case 10, strong).
    assert_eq!(git(&repo, &["rev-parse", "HEAD@{1}"]), old_tip);
    assert_eq!(git(&repo, &["cat-file", "-t", &old_tip]), "commit");
}

/// Escape and Cancel close the sheet without touching the repository.
#[test]
fn rc_05_cancel_and_escape_change_nothing() {
    let repo = three_commits();
    let tip = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("rc05", &repo);
    open_reset_current(&mut app);
    app.click_id("reset-mode-hard").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "reset-branch-dialog"))
        .unwrap();
    open_reset_current(&mut app);
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "reset-branch-dialog"))
        .unwrap();
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), tip);
    assert!(repo.path().join("z.txt").exists());
}

/// `left-panel.test.ts` "… Reset current branch to here… open their dialogs with the branch chosen": the row is on another local branch's menu,
/// and the sheet resets the current branch to that branch. The current branch's own menu has no such row.
#[test]
fn rc_06_the_left_panels_branch_menu_resets_the_current_branch_to_that_branch() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("base.txt", "base\n", "Base").unwrap();
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    let topic = repo.commit_file("t.txt", "t\n", "Topic work").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    repo.commit_file("m.txt", "m\n", "Main moved").unwrap();
    let mut app = launch("rc06", &repo);
    // 1. The current branch's menu has no Reset row.
    app.wait_for_id("branch:main").unwrap();
    app.right_click_id("branch:main").unwrap();
    app.wait_for_id("left-panel-menu").unwrap();
    assert!(absent(&app.inspect().unwrap().0, "left-menu-reset"));
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
        .unwrap();
    // 2. Another branch's menu has it; the sheet resets `main` to `topic` (mixed: `m.txt` stays as an untracked file).
    left_menu(&mut app, "branch:topic", "reset");
    app.wait_for_id("reset-branch-dialog").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "reset-branch-dialog"))
        .unwrap();
    wait_for_git(&repo, &["rev-parse", "main"], |out| out == topic);
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
}

/// `buildRevisionContextMenu`: on a detached HEAD there is no branch to reset, so "Reset current branch to here…" is not offered, while
/// "Reset another branch to here…" still is.
#[test]
fn rc_07_a_detached_head_has_no_reset_current_row() {
    let repo = three_commits();
    git(&repo, &["checkout", "-q", "--detach"]);
    let mut app = launch("rc07", &repo);
    wait_for_row(&mut app, "Add login");
    app.right_click_id_with_label("row-commit", "Add login").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    let (nodes, _, _) = app.inspect().unwrap();
    assert!(absent(&nodes, "grid-menu-reset-current"));
    assert!(!absent(&nodes, "grid-menu-reset-another"));
}

/// git's refusal stays in the sheet: a branch that is checked out in another worktree cannot be moved, the red box says so, the sheet stays
/// open with the choice kept, and nothing moved.
#[test]
fn rc_08_git_refusing_shows_its_words_and_keeps_the_sheet() {
    let repo = three_commits();
    let wt = temp_dir("rc08-wt").unwrap().join("linked");
    git(
        &repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "wt-branch",
            &wt.to_string_lossy(),
            "main~2",
        ],
    );
    let held = git(&repo, &["rev-parse", "wt-branch"]);
    let mut app = launch("rc08", &repo);
    grid_menu(&mut app, "Add login", "reset-another");
    app.wait_for_id("reset-another-dialog").unwrap();
    app.wait_for("the overview read", |n| {
        label_of(n, "reset-another-branch").as_deref() == Some("Select a branch…")
    })
    .unwrap();
    app.click_id("reset-another-branch").unwrap();
    app.wait_for_id("reset-another-option").unwrap();
    app.click_id_with_label("reset-another-option", "wt-branch")
        .unwrap();
    app.wait_for("the choice made", |n| enabled(n, "dialog-ok"))
        .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("git's words in the red box", |n| !absent(n, "dialog-error"))
        .unwrap();
    let words = label_of(&app.inspect().unwrap().0, "dialog-error").unwrap();
    assert!(words.contains("wt-branch"), "{words}");
    assert!(
        !absent(&app.inspect().unwrap().0, "reset-another-dialog"),
        "the sheet stays open"
    );
    assert_eq!(
        git(&repo, &["rev-parse", "wt-branch"]),
        held,
        "the branch did not move"
    );
}

/// Opens the Reset changes sheet from the menu of the "Uncommitted changes" row and waits until it has read the working tree (the box and
/// Reset are drawn for what it found).
fn open_reset_changes(app: &mut App) {
    app.wait_for_id("row-worktree").unwrap();
    app.right_click_id("row-worktree").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id("grid-menu-reset-changes").unwrap();
    app.wait_for("the sheet drawn", |n| !absent(n, "reset-changes-dialog"))
        .unwrap();
    app.wait_for("the read of the working tree answered", |n| {
        absent(n, "reset-changes-loading") && enabled(n, "dialog-ok")
    })
    .unwrap();
}

/// A repository with `a.txt` and `b.txt` committed.
fn two_files() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "a\n", "Add a").unwrap();
    repo.commit_file("b.txt", "b\n", "Add b").unwrap();
    repo
}

/// `branches-tags.test.ts` "discards changes only after the reset dialog is confirmed, optionally deleting new files": with a modified
/// file and a new one the box is the person's; Cancel changes nothing; ticking it and pressing Reset leaves the working tree clean. A
/// change that is staged goes too (the reset is `git reset --hard`, not a checkout of the files).
#[test]
fn rc_09_reset_changes_discards_everything_after_the_question_and_the_box_deletes_new_files() {
    let repo = two_files();
    repo.write("a.txt", "changed\n").unwrap();
    repo.write("b.txt", "staged\n").unwrap();
    git(&repo, &["add", "b.txt"]);
    repo.write("brand-new.txt", "new\n").unwrap();
    let mut app = launch("rc09", &repo);
    open_reset_changes(&mut app);
    // 1. Both kinds of file exist, so the box is the person's choice.
    assert!(enabled(&app.inspect().unwrap().0, "reset-delete-new"));
    // 2. Cancel changes nothing.
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "reset-changes-dialog"))
        .unwrap();
    // (The helper trims the output, which drops the leading space of the first line's ` M`.)
    assert_eq!(
        git(&repo, &["status", "--porcelain"]),
        "M a.txt\nM  b.txt\n?? brand-new.txt"
    );
    // 3. Ticking the box and pressing Reset throws every change away, the staged one and the new file too.
    open_reset_changes(&mut app);
    app.click_id("reset-delete-new").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "reset-changes-dialog"))
        .unwrap();
    wait_for_git(&repo, &["status", "--porcelain"], str::is_empty);
    assert_eq!(std::fs::read_to_string(repo.path().join("a.txt")).unwrap(), "a\n");
    assert_eq!(std::fs::read_to_string(repo.path().join("b.txt")).unwrap(), "b\n");
    assert!(!repo.path().join("brand-new.txt").exists());
}

/// The box starts off: with a modified file and a new one, Reset restores the file and leaves the new one where it is.
#[test]
fn rc_10_the_box_starts_off_so_new_files_stay() {
    let repo = two_files();
    repo.write("a.txt", "changed\n").unwrap();
    repo.write("brand-new.txt", "new\n").unwrap();
    let mut app = launch("rc10", &repo);
    open_reset_changes(&mut app);
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "reset-changes-dialog"))
        .unwrap();
    wait_for_git(&repo, &["status", "--porcelain"], |out| out == "?? brand-new.txt");
    assert_eq!(std::fs::read_to_string(repo.path().join("a.txt")).unwrap(), "a\n");
    assert!(repo.path().join("brand-new.txt").exists());
}

/// Only new files: nothing else can be reset, so the box is on and cannot be turned off, and Reset deletes them (a new directory with its
/// file too).
#[test]
fn rc_11_with_only_new_files_deleting_them_is_not_a_choice() {
    let repo = two_files();
    repo.write("brand-new.txt", "new\n").unwrap();
    repo.write("new-dir/inner.txt", "inner\n").unwrap();
    let mut app = launch("rc11", &repo);
    open_reset_changes(&mut app);
    assert!(
        !enabled(&app.inspect().unwrap().0, "reset-delete-new"),
        "the box is fixed"
    );
    // A press on a fixed box changes nothing: the files still go.
    let _ = app.click_id("reset-delete-new");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "reset-changes-dialog"))
        .unwrap();
    wait_for_git(&repo, &["status", "--porcelain"], str::is_empty);
    assert!(!repo.path().join("brand-new.txt").exists());
    assert!(!repo.path().join("new-dir").exists(), "the directory went too");
}

/// Only tracked files: the box is off and fixed, and Reset restores them.
#[test]
fn rc_12_with_only_tracked_files_the_box_is_fixed_off() {
    let repo = two_files();
    repo.write("a.txt", "changed\n").unwrap();
    let mut app = launch("rc12", &repo);
    open_reset_changes(&mut app);
    assert!(!enabled(&app.inspect().unwrap().0, "reset-delete-new"));
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "reset-changes-dialog"))
        .unwrap();
    wait_for_git(&repo, &["status", "--porcelain"], str::is_empty);
    assert_eq!(std::fs::read_to_string(repo.path().join("a.txt")).unwrap(), "a\n");
}

/// The sheet is the confirmation and Cancel is the focused button: Enter and Escape close it without resetting anything.
#[test]
fn rc_13_enter_and_escape_cancel() {
    let repo = two_files();
    repo.write("a.txt", "changed\n").unwrap();
    let mut app = launch("rc13", &repo);
    open_reset_changes(&mut app);
    app.key("Enter", false, false, false).unwrap();
    app.wait_for("Enter closed the sheet", |n| absent(n, "reset-changes-dialog"))
        .unwrap();
    open_reset_changes(&mut app);
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("Escape closed the sheet", |n| absent(n, "reset-changes-dialog"))
        .unwrap();
    // (Trimmed: ` M a.txt` is a change in the working tree only, still there.)
    assert_eq!(git(&repo, &["status", "--porcelain"]), "M a.txt");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "changed\n"
    );
}

/// `buildUncommittedMenu`: the "Uncommitted changes" row offers "Reset changes…" and "Commit…", the "Staged" row only "Commit…"; "Commit…"
/// opens the Commit dialog.
#[test]
fn rc_14_the_uncommitted_rows_menus() {
    let repo = two_files();
    repo.write("a.txt", "changed\n").unwrap();
    repo.write("b.txt", "staged\n").unwrap();
    git(&repo, &["add", "b.txt"]);
    let mut app = launch("rc14", &repo);
    app.wait_for_id("row-worktree").unwrap();
    app.right_click_id("row-worktree").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    assert_eq!(
        app.labels_of_all("grid-menu-reset-changes").unwrap(),
        ["Reset changes…"]
    );
    assert!(!absent(&app.inspect().unwrap().0, "grid-menu-commit"));
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("closed", |n| absent(n, "grid-menu")).unwrap();
    app.wait_for_id("row-index").unwrap();
    app.right_click_id("row-index").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    assert!(absent(&app.inspect().unwrap().0, "grid-menu-reset-changes"));
    app.click_id("grid-menu-commit").unwrap();
    app.wait_for_id("commit-dialog").unwrap();
}
