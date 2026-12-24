//! E2E suite `repo_banner` (card P7-01c): the in-progress banner under the toolbar (merge, rebase, cherry-pick, revert, mailbox apply),
//! driven through the real window and proven with real git in a real repository.
//!
//! Ported from the original `history-operations.test.ts` ("resolves a merge conflict with 'theirs' and finishes the merge from the
//! banner", "aborts a merge from the banner after confirmation"), `user-flows.test.ts` cases 6 and 7 (the banner halves). Adaptations,
//! each because of how the Rust window differs from the browser one:
//! - the original starts the merge and the rebase through the Merge and Rebase dialogs; those are later cards (P7-03, P7-01d), so the
//!   operation is started with git itself, as the original's own abort case already does ("Start the conflicting merge with git itself");
//! - the original closes the resolver with Escape and gets a toast; the toast does not exist here, the dialog just closes.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// What the banner says for a merge with conflicts.
const MERGE_CONFLICTS: &str =
    "Merge in progress — there are unresolved merge conflicts. Resolve them before continuing.";
/// What it says for a rebase with conflicts. There is no "(step 1 of 2)": the repository state core reads says step 0 of 0 for a rebase,
/// exactly as the original's does (`module.ts`: `kind: "rebasing", step: 0, total: 0`), and the banner only names a step when it is told
/// one (`getStepText`: `total > 0`). The unit test `the_message_names_the_operation_and_what_to_do` covers the step text.
const REBASE_CONFLICTS: &str =
    "Rebase in progress — there are unresolved merge conflicts. Resolve them before continuing.";
/// What it says once nothing is left to resolve.
const MERGE_READY: &str = "Merge in progress — continue when you are ready, or abort to go back.";

fn git(repo: &TempRepo, args: &[&str]) -> String {
    repo.git(args).unwrap()
}

/// `main` and `left` both changed `c.txt`; nothing is merged yet.
fn diverged() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("c.txt", "base\n", "Base").unwrap();
    git(&repo, &["checkout", "-q", "-b", "left"]);
    repo.commit_file("c.txt", "left\n", "Left side").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    repo.commit_file("c.txt", "main\n", "Main side").unwrap();
    repo
}

/// `git merge left` stopped on `c.txt`, changed on both sides.
fn merging() -> TempRepo {
    let repo = diverged();
    assert!(repo.git(&["merge", "left"]).is_err(), "the merge has to stop");
    repo
}

/// Starts the app on `repo` and waits for the window of the repository (the banner, when there is one, shows with it).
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
    // The window reads the repository's state when it opens it; Refresh makes sure of it.
    app.click_id("toolbar-refresh").unwrap();
    app.wait_idle().unwrap();
    app
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

/// The label of the node `id`, if there is one.
fn label_of(nodes: &[Node], id: &str) -> Option<String> {
    nodes.iter().find(|n| n.id == id).and_then(|n| n.label.clone())
}

/// Whether the node `id` is enabled (a missing node is not).
fn enabled(nodes: &[Node], id: &str) -> bool {
    nodes.iter().any(|n| n.id == id && n.enabled)
}

/// The rectangle of the node `id`: left, top, right, bottom.
fn rect_of(nodes: &[Node], id: &str) -> [f64; 4] {
    nodes.iter().find(|n| n.id == id).unwrap().rect
}

/// Waits until the banner says `text`; when it never does, the failure says what the banner said instead.
fn wait_for_banner(app: &mut App, text: &str) -> Vec<Node> {
    let waited = app.wait_for(&format!("the banner saying \"{text}\""), |n| {
        label_of(n, "repo-state-banner").as_deref() == Some(text)
    });
    match waited {
        Ok(nodes) => nodes,
        Err(why) => {
            let now = app.inspect().unwrap().0;
            panic!("{why}; the banner says {:?}", label_of(&now, "repo-state-banner"));
        }
    }
}

/// Waits until the banner is gone.
fn wait_for_no_banner(app: &mut App) {
    app.wait_for("the banner gone", |n| absent(n, "repo-state-banner"))
        .unwrap();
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

/// Opens the Merge dialog on `branch` from the left panel's menu, as the original's user-flows case does.
fn open_merge_dialog(app: &mut App, branch: &str) {
    let row = format!("branch:{branch}");
    app.wait_for_id(&row).unwrap();
    app.right_click_id(&row).unwrap();
    app.wait_for_id("left-panel-menu").unwrap();
    app.click_id("left-menu-merge").unwrap();
    app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
        .unwrap();
    app.wait_for_id("merge-dialog").unwrap();
    app.wait_for("the name box holds the branch", |n| {
        label_of(n, "branch-selector-input").as_deref() == Some(branch)
    })
    .unwrap();
}

/// Whether git still has the ref `name` (`CHERRY_PICK_HEAD`, `MERGE_HEAD`, …).
fn has_ref(repo: &TempRepo, name: &str) -> bool {
    repo.git(&["rev-parse", "-q", "--verify", name]).is_ok()
}

/// Case 1 (`RepoStateBannerView`): a merge git stopped on conflicts shows the banner with its words, Resolve… and Abort on, Continue
/// off, no Skip; the body of the window starts right under it; the banner is the window's whole width.
#[test]
fn ban_01_a_merge_with_conflicts_shows_the_banner_and_pushes_the_body_down() {
    let repo = merging();
    let mut app = launch("ban-01", &repo);
    let nodes = wait_for_banner(&mut app, MERGE_CONFLICTS);
    // 1. The buttons, named as the original names them; only Continue waits for the conflicts.
    for (id, label) in [
        ("banner-resolve", "Resolve…"),
        ("banner-continue", "Continue"),
        ("banner-abort", "Abort"),
    ] {
        assert_eq!(label_of(&nodes, id).as_deref(), Some(label), "{id}");
    }
    assert!(enabled(&nodes, "banner-resolve") && enabled(&nodes, "banner-abort"));
    assert!(!enabled(&nodes, "banner-continue"), "conflicts remain");
    assert!(absent(&nodes, "banner-skip"), "a merge cannot be skipped");
    // 2. The banner sits right under the 52 px strip, across the window, 48 px high (26 px buttons + 2 x 10 padding + 2 x 1 border:
    //    a node's rect is [left, top, right, bottom]); the body starts under it.
    assert_eq!(rect_of(&nodes, "repo-state-banner"), [0.0, 52.0, WINDOW.0, 100.0]);
    assert_eq!(rect_of(&nodes, "browse-split-left")[1], 100.0);
    assert!(app.quit().unwrap());
}

/// Case 2 (history-operations "resolves a merge conflict with 'theirs' and finishes the merge from the banner", user-flows 6): Resolve…
/// opens the resolver, choosing theirs settles the file, Continue then comes on and finishes the merge with a merge commit.
#[test]
fn ban_02_resolve_theirs_then_continue_finishes_the_merge() {
    let repo = merging();
    let mut app = launch("ban-02", &repo);
    wait_for_banner(&mut app, MERGE_CONFLICTS);
    // 1. Resolve… opens the resolver over the window.
    app.click_id("banner-resolve").unwrap();
    app.wait_for_id("resolve-conflicts-dialog").unwrap();
    app.wait_for("the row c.txt", |n| !absent(n, "conflict-item:c.txt"))
        .unwrap();
    app.click_id("conflict-theirs").unwrap();
    wait_for_git(&repo, &["diff", "--name-only", "--diff-filter=U"], |out| {
        out.is_empty()
    });
    assert_eq!(git(&repo, &["show", ":c.txt"]), "left");
    // 2. Escape closes the resolver; the banner no longer waits for conflicts, and says so; Continue is on.
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the resolver closed", |n| absent(n, "resolve-conflicts-dialog"))
        .unwrap();
    let nodes = wait_for_banner(&mut app, MERGE_READY);
    assert!(enabled(&nodes, "banner-continue"));
    // 3. Continue finishes the merge: a commit with two parents, and the banner leaves.
    app.click_id("banner-continue").unwrap();
    wait_for_no_banner(&mut app);
    assert_eq!(
        git(&repo, &["rev-list", "--merges", "--count", "HEAD"]).trim(),
        "1"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("c.txt")).unwrap(),
        "left\n"
    );
    assert!(!has_ref(&repo, "MERGE_HEAD"));
    // 4. The body went back up under the strip.
    let nodes = app.inspect().unwrap().0;
    assert_eq!(rect_of(&nodes, "browse-split-left")[1], 52.0);
    assert!(app.quit().unwrap());
}

/// Case 3 (history-operations "aborts a merge from the banner after confirmation"): Abort asks first, and the buttons wait while the
/// question is open; Cancel leaves the merge as it is; Abort again and yes stops the merge and discards what it did.
#[test]
fn ban_03_abort_asks_first_and_cancel_leaves_the_merge_alone() {
    let repo = merging();
    let mut app = launch("ban-03", &repo);
    wait_for_banner(&mut app, MERGE_CONFLICTS);
    // 1. The question, in the original's words; the pressed button reads "Abort…" and every button is off while it is open.
    app.click_id("banner-abort").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    let nodes = app.inspect().unwrap().0;
    assert_eq!(
        label_of(&nodes, "confirm-question").as_deref(),
        Some("Abort the merge?")
    );
    assert_eq!(
        label_of(&nodes, "confirm-message").as_deref(),
        Some("The merge in progress is stopped and the work done so far in it is discarded.")
    );
    assert_eq!(label_of(&nodes, "banner-abort").as_deref(), Some("Abort…"));
    assert!(!enabled(&nodes, "banner-resolve") && !enabled(&nodes, "banner-abort"));
    // 2. Cancel: nothing happened, and the buttons are back.
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the question closed and Abort back", |n| {
        absent(n, "confirm-dialog")
            && label_of(n, "banner-abort").as_deref() == Some("Abort")
            && enabled(n, "banner-abort")
    })
    .unwrap();
    assert!(has_ref(&repo, "MERGE_HEAD"), "the merge is still in progress");
    // 3. Abort and yes: the merge is stopped, the files are as before it, the banner leaves.
    app.click_id("banner-abort").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    assert_eq!(
        label_of(&app.inspect().unwrap().0, "dialog-ok").as_deref(),
        Some("Abort merge")
    );
    app.click_id("dialog-ok").unwrap();
    wait_for_no_banner(&mut app);
    assert!(!has_ref(&repo, "MERGE_HEAD"));
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("c.txt")).unwrap(),
        "main\n"
    );
    // 4. No operation window was needed: the abort is quiet.
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    assert!(app.quit().unwrap());
}

/// A rebase of `feature` onto `main` that stops on the first of its two commits (`f.txt` changed on both sides). Returns the repository
/// with the tip of `feature` and of `main` from before the rebase.
fn rebasing() -> (TempRepo, String, String) {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("f.txt", "base\n", "Base").unwrap();
    git(&repo, &["checkout", "-q", "-b", "feature"]);
    repo.commit_file("f.txt", "feature\n", "Feature one").unwrap();
    repo.commit_file("g.txt", "g\n", "Feature two").unwrap();
    let tip = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    git(&repo, &["checkout", "-q", "main"]);
    repo.commit_file("f.txt", "main\n", "Main f").unwrap();
    let main = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    git(&repo, &["checkout", "-q", "feature"]);
    assert!(repo.git(&["rebase", "main"]).is_err(), "the rebase has to stop");
    (repo, tip, main)
}

/// Case 4 (`skipOperation("rebase")`): the banner of a rebase has Skip; Skip drops the commit that
/// conflicted, the rebase goes on to the next one and ends, and the banner leaves.
#[test]
fn ban_04_a_rebase_has_skip_and_it_drops_the_conflicting_commit() {
    let (repo, _, _) = rebasing();
    let mut app = launch("ban-04", &repo);
    let nodes = wait_for_banner(&mut app, REBASE_CONFLICTS);
    assert_eq!(label_of(&nodes, "banner-skip").as_deref(), Some("Skip"));
    assert!(enabled(&nodes, "banner-skip"));
    app.click_id("banner-skip").unwrap();
    wait_for_no_banner(&mut app);
    // The first commit is gone from the branch; the second is on top of main.
    assert_eq!(
        git(&repo, &["log", "--format=%s"]).trim(),
        "Feature two\nMain f\nBase"
    );
    assert!(!repo.path().join(".git/rebase-merge").exists());
    assert!(app.quit().unwrap());
}

/// Case 5 (user-flows 7, the banner half): Abort and yes ends a conflicting rebase and leaves the branch exactly as it was.
#[test]
fn ban_05_abort_leaves_the_rebased_branch_exactly_as_it_was() {
    let (repo, tip, main) = rebasing();
    let mut app = launch("ban-05", &repo);
    wait_for_banner(&mut app, REBASE_CONFLICTS);
    app.click_id("banner-abort").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    assert_eq!(
        label_of(&app.inspect().unwrap().0, "confirm-question").as_deref(),
        Some("Abort the rebase?")
    );
    app.click_id("dialog-ok").unwrap();
    wait_for_no_banner(&mut app);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]).trim(), tip);
    assert_eq!(git(&repo, &["rev-parse", "main"]).trim(), main);
    assert_eq!(
        git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
        "feature"
    );
    assert!(app.quit().unwrap());
}

/// Case 6 (`continueFor("cherry-pick")`): a cherry pick that stopped on a conflict, settled outside the app, has Continue on after the
/// state is read again; Continue makes the commit with the picked commit's message and the banner leaves.
#[test]
fn ban_06_continue_finishes_a_cherry_pick_settled_outside() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("c.txt", "base\n", "Base").unwrap();
    git(&repo, &["checkout", "-q", "-b", "topic"]);
    repo.commit_file("c.txt", "topic\n", "Topic change").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    repo.commit_file("c.txt", "main\n", "Main change").unwrap();
    assert!(repo.git(&["cherry-pick", "topic"]).is_err());
    let mut app = launch("ban-06", &repo);
    let nodes = wait_for_banner(
        &mut app,
        "Cherry-pick in progress — there are unresolved merge conflicts. Resolve them before continuing.",
    );
    assert!(!enabled(&nodes, "banner-continue"));
    assert!(absent(&nodes, "banner-skip"));
    // Settle the file with git itself, then let the window read the state again.
    repo.write("c.txt", "both\n").unwrap();
    git(&repo, &["add", "c.txt"]);
    app.click_id("toolbar-refresh").unwrap();
    wait_for_banner(
        &mut app,
        "Cherry-pick in progress — continue when you are ready, or abort to go back.",
    );
    app.click_id("banner-continue").unwrap();
    wait_for_no_banner(&mut app);
    assert_eq!(git(&repo, &["log", "-1", "--format=%s"]).trim(), "Topic change");
    assert!(!has_ref(&repo, "CHERRY_PICK_HEAD"));
    assert!(app.quit().unwrap());
}

/// Case 7 (`abortFor("revert")`): a revert that stopped on a conflict says so; Abort and yes leaves the branch and the files as they were.
#[test]
fn ban_07_abort_ends_a_conflicting_revert() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("c.txt", "base\n", "Base").unwrap();
    repo.commit_file("c.txt", "one\n", "One").unwrap();
    repo.commit_file("c.txt", "two\n", "Two").unwrap();
    let tip = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    assert!(repo.git(&["revert", "--no-edit", "HEAD~1"]).is_err());
    let mut app = launch("ban-07", &repo);
    wait_for_banner(
        &mut app,
        "Revert in progress — there are unresolved merge conflicts. Resolve them before continuing.",
    );
    app.click_id("banner-abort").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    assert_eq!(
        label_of(&app.inspect().unwrap().0, "confirm-question").as_deref(),
        Some("Abort the revert?")
    );
    app.click_id("dialog-ok").unwrap();
    wait_for_no_banner(&mut app);
    assert!(!has_ref(&repo, "REVERT_HEAD"));
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]).trim(), tip);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert!(app.quit().unwrap());
}

/// Case 8 (`skipOperation("am")`): a mailbox apply that stopped (a patch that does not apply) names itself and has Skip; Skip drops the
/// patch, ends the apply and leaves the branch as it was.
#[test]
fn ban_08_skip_drops_the_patch_a_mailbox_apply_stopped_on() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "base\n", "Base").unwrap();
    git(&repo, &["checkout", "-q", "-b", "other"]);
    repo.commit_file("a.txt", "other\n", "Other change").unwrap();
    let patch = git(&repo, &["format-patch", "-1", "--stdout"]);
    git(&repo, &["checkout", "-q", "main"]);
    repo.commit_file("a.txt", "main\n", "Main change").unwrap();
    let tip = git(&repo, &["rev-parse", "HEAD"]).trim().to_owned();
    let file = temp_dir("ban-08-patch").unwrap().join("one.patch");
    std::fs::write(&file, patch).unwrap();
    assert!(repo.git(&["am", file.to_str().unwrap()]).is_err());
    let mut app = launch("ban-08", &repo);
    let nodes = app
        .wait_for("the mailbox banner", |n| {
            label_of(n, "repo-state-banner").is_some_and(|l| l.starts_with("Applying patches (git am) — "))
        })
        .unwrap();
    assert_eq!(label_of(&nodes, "banner-skip").as_deref(), Some("Skip"));
    app.click_id("banner-skip").unwrap();
    wait_for_no_banner(&mut app);
    assert!(!repo.path().join(".git/rebase-apply").exists());
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]).trim(), tip);
    assert!(app.quit().unwrap());
}

/// Case 9 (`run` → `reportFailure`): a Continue git refuses (a `pre-commit` hook that rejects the commit) opens the process window with git's
/// words, the merge is still in progress, and the buttons come back once the window is closed.
#[test]
fn ban_09_a_continue_git_refuses_shows_the_failure_and_frees_the_buttons() {
    let repo = merging();
    // Settle the file with git, and have the commit refused by a hook (`git commit --no-edit`, which core runs to conclude a merge,
    // runs `pre-commit` and `commit-msg` but not `pre-merge-commit`: checked by hand on git 2.47).
    repo.write("c.txt", "both\n").unwrap();
    git(&repo, &["add", "c.txt"]);
    let hook = repo.path().join(".git/hooks/pre-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(&hook, "#!/bin/sh\necho \"hook says no\" >&2\nexit 1\n").unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut app = launch("ban-09", &repo);
    wait_for_banner(&mut app, MERGE_READY);
    app.click_id("banner-continue").unwrap();
    // 1. The failure opens the process window; the label of the button says it was working.
    app.wait_for_id("process-dialog").unwrap();
    app.wait_for("the process ended", |n| !absent(n, "dialog-ok"))
        .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the window closed", |n| absent(n, "process-dialog"))
        .unwrap();
    // 2. The merge is still in progress and the buttons are back on.
    let nodes = wait_for_banner(&mut app, MERGE_READY);
    assert!(has_ref(&repo, "MERGE_HEAD"));
    assert!(enabled(&nodes, "banner-continue") && enabled(&nodes, "banner-abort"));
    assert_eq!(label_of(&nodes, "banner-continue").as_deref(), Some("Continue"));
    assert!(app.quit().unwrap());
}

/// Case 10 (`getTone`, `getDetail`): a merge with nothing left to resolve is the information tone: Continue is on from the start and the
/// words say it is up to the person; Continue makes the merge commit.
#[test]
fn ban_10_a_merge_without_conflicts_can_be_continued_at_once() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "a\n", "Base").unwrap();
    git(&repo, &["checkout", "-q", "-b", "side"]);
    repo.commit_file("b.txt", "b\n", "Side change").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    repo.commit_file("c.txt", "c\n", "Main change").unwrap();
    // `--no-commit` leaves a clean merge waiting for its commit.
    git(&repo, &["merge", "--no-commit", "--no-ff", "side"]);
    let mut app = launch("ban-10", &repo);
    let nodes = wait_for_banner(&mut app, MERGE_READY);
    assert!(enabled(&nodes, "banner-continue"));
    app.click_id("banner-continue").unwrap();
    wait_for_no_banner(&mut app);
    assert_eq!(
        git(&repo, &["rev-list", "--merges", "--count", "HEAD"]).trim(),
        "1"
    );
    assert!(app.quit().unwrap());
}

/// Case 11 (history-operations "A conflicting merge exits non-zero; the app must surface it as an in-progress merge, not a failure",
/// user-flows 6; `useDialogOperation`): a merge started from the Merge dialog that stops on conflicts closes the dialog with no red box,
/// and the banner is there without anyone refreshing the window.
#[test]
fn ban_11_a_merge_that_stops_on_conflicts_hands_over_to_the_banner() {
    let repo = diverged();
    let mut app = launch("ban-11", &repo);
    assert!(absent(&app.inspect().unwrap().0, "repo-state-banner"));
    open_merge_dialog(&mut app, "left");
    app.click_id("dialog-ok").unwrap();
    // 1. The dialog closes (it is not a failed dialog) and never showed git's words.
    let seen_error = std::cell::Cell::new(false);
    app.wait_for("the Merge dialog closed", |n| {
        seen_error.set(seen_error.get() || !absent(n, "dialog-error"));
        absent(n, "merge-dialog")
    })
    .unwrap();
    assert!(
        !seen_error.get(),
        "the merge stopping on conflicts is no error box"
    );
    // 2. The banner takes over; git is in the middle of the merge.
    wait_for_banner(&mut app, MERGE_CONFLICTS);
    assert!(has_ref(&repo, "MERGE_HEAD"));
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    assert!(app.quit().unwrap());
}

/// Case 12 (`useDialogOperation`: any other refusal is `setError`): a merge git refuses without starting it (local changes would be
/// overwritten) stays in the dialog with git's words in the red box, no banner, and Merge can be pressed again.
#[test]
fn ban_12_a_merge_git_refuses_stays_in_the_dialog_with_its_words() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("c.txt", "base\n", "Base").unwrap();
    git(&repo, &["checkout", "-q", "-b", "left"]);
    repo.commit_file("c.txt", "left\n", "Left side").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    // An uncommitted change to the file the merge would bring: git refuses before it starts.
    repo.write("c.txt", "dirty\n").unwrap();
    let mut app = launch("ban-12", &repo);
    open_merge_dialog(&mut app, "left");
    app.click_id("dialog-ok").unwrap();
    let nodes = app
        .wait_for("git's words in the red box", |n| !absent(n, "dialog-error"))
        .unwrap();
    let words = label_of(&nodes, "dialog-error").unwrap();
    assert!(
        words.contains("would be overwritten by merge"),
        "git's own words: {words:?}"
    );
    // The dialog stays, the merge never started, Merge is on again.
    assert!(!absent(&nodes, "merge-dialog"));
    assert!(!has_ref(&repo, "MERGE_HEAD"));
    app.wait_for("Merge on again", |n| enabled(n, "dialog-ok"))
        .unwrap();
    assert!(absent(&app.inspect().unwrap().0, "repo-state-banner"));
    assert!(app.quit().unwrap());
}
