//! E2E suite `revision_dialogs` (card P7-03): the revision dialogs — here Checkout revision (P7-03a) — driven through the real window and
//! proven with real git in a real repository.
//!
//! Ported from the original `revision-dialogs.test.ts` ("Checkout revision and checkout branch": the detached-HEAD warning, "checks a commit
//! out detached; Force throws away local changes that would block it", "an unknown revision is reported inline and nothing changes"),
//! `branches-tags.test.ts` ("checks out a revision (detached HEAD) and warns in the branch button"), `left-panel.test.ts` ("a tag offers
//! Checkout (detached HEAD)…") and `head-jump-on-checkout.test.ts` case 1. Adaptations, each because of how the Rust window differs from the
//! browser one:
//! - the original opens the dialog from the Commands menu (`chooseMenu(page, "commands", "Checkout revision")`, `openDialog("checkout-revision", …)`)
//!   and from a hotkey; neither has a host here (the native macOS menu is the owner's decision), so the dialog is opened from the grid menu's
//!   "Checkout this commit…" and from the tag menu's "Checkout (detached HEAD)…", which the original has too, and the text is replaced by the
//!   test (select all, then type) where the original's `fill` replaces it;
//! - what the browser tests read from the DOM is read from the named nodes here; the state of the Force box is proven by what git did.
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
    app.click_id("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    nodes.iter().all(|n| n.id != id)
}

/// True when the node `id` exists and is enabled.
fn enabled(nodes: &[Node], id: &str) -> bool {
    nodes.iter().any(|n| n.id == id && n.enabled)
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

/// Replaces what the box `id` holds (select all, then type), as the original's `fill` does.
fn replace_text(app: &mut App, id: &str, text: &str) {
    app.click_id(id).unwrap();
    app.key("A", true, false, false).unwrap();
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_idle().unwrap();
}

/// Opens the sheet on the row `subject` through the grid menu and waits for the card of the commit that fills the box.
fn open_on_row(app: &mut App, subject: &str) {
    grid_menu(app, subject, "checkout-commit");
    app.wait_for_id("checkout-revision-dialog").unwrap();
    app.wait_for("the card of the commit", |n| {
        !absent(n, "commit-summary-meta") && enabled(n, "dialog-ok")
    })
    .unwrap();
}

/// `main` has "Base" (x.txt = one) and "Second" (x.txt = two); `main` is checked out. Returns the repository and the id of "Base".
fn two_commits() -> (TempRepo, String) {
    let repo = TempRepo::new().unwrap();
    let base = repo.commit_file("x.txt", "one\n", "Base").unwrap();
    repo.commit_file("x.txt", "two\n", "Second").unwrap();
    (repo, base)
}

/// The label of node `id`.
fn label_of(app: &mut App, id: &str) -> Option<String> {
    app.label_of(id).unwrap()
}

/// `revision-dialogs.test.ts` "shows a detached-HEAD warning for anything that is not a branch tip, and none for a branch name": the box
/// opens on the clicked commit's id and the warning shows; the name of a local branch takes it away; a tag, `HEAD~1` and a remote-style
/// name bring it back.
#[test]
fn rv_01_the_detached_head_warning_shows_for_anything_but_a_local_branch_name() {
    let (repo, _) = two_commits();
    git(&repo, &["tag", "v1", "HEAD~1"]);
    let mut app = launch("rv01", &repo);
    open_on_row(&mut app, "Base");
    app.wait_for("the warning for a commit id", |n| {
        !absent(n, "checkout-detached-warning")
    })
    .unwrap();
    assert_eq!(
        label_of(&mut app, "checkout-detached-warning").as_deref(),
        Some("This isn't a branch tip \u{2014} checking it out leaves HEAD detached.")
    );
    replace_text(&mut app, "checkout-revision", "main");
    app.wait_for("no warning for a branch name", |n| {
        absent(n, "checkout-detached-warning")
    })
    .unwrap();
    replace_text(&mut app, "checkout-revision", "v1");
    app.wait_for("the warning for a tag", |n| {
        !absent(n, "checkout-detached-warning")
    })
    .unwrap();
    replace_text(&mut app, "checkout-revision", "main");
    app.wait_for("no warning again", |n| absent(n, "checkout-detached-warning"))
        .unwrap();
    replace_text(&mut app, "checkout-revision", "HEAD~1");
    app.wait_for("the warning for HEAD~1", |n| {
        !absent(n, "checkout-detached-warning")
    })
    .unwrap();
}

/// "checks a commit out detached; Force throws away local changes that would block it": with a local change that the checkout would
/// overwrite and Force off, git refuses, its words stay in the red box, the sheet stays open and nothing moves; with Force on, HEAD is
/// detached at the commit and the working tree is clean. (The original only proves the second half.)
#[test]
fn rv_02_force_throws_away_the_local_changes_that_block_the_checkout() {
    let (repo, base) = two_commits();
    repo.write("x.txt", "dirty\n").unwrap();
    let mut app = launch("rv02", &repo);
    open_on_row(&mut app, "Base");
    // 1. Force off: git refuses, the sheet stays with git's words, nothing moved.
    app.click_id("dialog-ok").unwrap();
    app.wait_for("git's words in the red box", |n| !absent(n, "dialog-error"))
        .unwrap();
    let words = label_of(&mut app, "dialog-error").unwrap_or_default();
    assert!(
        words.contains("x.txt"),
        "git names the file that blocks the checkout: {words:?}"
    );
    assert!(!absent(&app.inspect().unwrap().0, "checkout-revision-dialog"));
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("x.txt")).unwrap(),
        "dirty\n"
    );
    // 2. Force on: HEAD is at the commit with no branch, and the change is gone.
    app.click_id("checkout-force").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "checkout-revision-dialog"))
        .unwrap();
    wait_for_git(&repo, &["branch", "--show-current"], str::is_empty);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("x.txt")).unwrap(),
        "one\n"
    );
}

/// "an unknown revision is reported inline and nothing changes": the card says so, Checkout says "Select 1 revision to checkout." in the red
/// box, the sheet stays and HEAD is where it was.
#[test]
fn rv_03_an_unknown_revision_is_reported_inline_and_nothing_changes() {
    let (repo, _) = two_commits();
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("rv03", &repo);
    open_on_row(&mut app, "Base");
    replace_text(&mut app, "checkout-revision", "no-such-revision");
    app.wait_for("the card says it is not a revision", |n| {
        n.iter()
            .any(|x| x.id == "commit-summary" && x.label.as_deref() == Some("Not a valid revision."))
            && enabled(n, "dialog-ok")
    })
    .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the red box", |n| !absent(n, "dialog-error"))
        .unwrap();
    assert_eq!(
        label_of(&mut app, "dialog-error").as_deref(),
        Some("Select 1 revision to checkout.")
    );
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
}

/// "checks out a revision (detached HEAD) and warns in the branch button": `main~1` typed in the box is resolved and checked out, the
/// toolbar's branch pill says there is no branch, and after `git checkout main` outside the app it reads `main` again.
#[test]
fn rv_04_a_typed_revision_is_checked_out_detached_and_the_branch_button_says_so() {
    let (repo, base) = two_commits();
    let mut app = launch("rv04", &repo);
    open_on_row(&mut app, "Second");
    replace_text(&mut app, "checkout-revision", "main~1");
    // (The card ends with the short id, 8 characters as `shortId` in the original.)
    app.wait_for("the card of main~1", |n| {
        n.iter().any(|x| {
            x.id == "commit-summary-meta" && x.label.as_deref().is_some_and(|l| l.ends_with(&base[..8]))
        }) && enabled(n, "dialog-ok")
    })
    .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "checkout-revision-dialog"))
        .unwrap();
    wait_for_git(&repo, &["branch", "--show-current"], str::is_empty);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base);
    app.wait_for("the branch pill says there is no branch", |n| {
        n.iter()
            .any(|x| x.id == "toolbar-branch" && x.label.as_deref().is_some_and(|l| l.contains("no branch")))
    })
    .unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    app.wait_for("the branch pill reads main again", |n| {
        n.iter()
            .any(|x| x.id == "toolbar-branch" && x.label.as_deref() == Some("main"))
    })
    .unwrap();
}

/// `head-jump-on-checkout.test.ts` case 1: "selects the new HEAD row after an in-app checkout of an older commit": the grid menu's
/// "Checkout this commit…" and the sheet's Checkout move HEAD, and the commit-info pane shows the new HEAD commit.
#[test]
fn rv_05_the_grid_selects_the_new_head_after_an_in_app_checkout_of_an_older_commit() {
    let (repo, base) = two_commits();
    let second = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("rv05", &repo);
    let shows = |app: &mut App, id: &str, what: &str| {
        let short = id[..10].to_owned();
        app.wait_for(what, |n| {
            n.iter().any(|x| {
                x.id == "commit-info-hash" && x.label.as_deref().is_some_and(|l| l.starts_with(&short))
            })
        })
        .unwrap();
    };
    shows(&mut app, &second, "HEAD is selected on open");
    open_on_row(&mut app, "Base");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "checkout-revision-dialog"))
        .unwrap();
    shows(&mut app, &base, "the grid follows the in-app checkout");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base);
}

/// `left-panel.test.ts` "a tag offers Checkout (detached HEAD)…, Create branch…, Delete tag… and Copy": the menu's rows in that order, and
/// "Checkout (detached HEAD)…" opens the sheet with the tag typed; Checkout puts HEAD on the tag's commit.
#[test]
fn rv_06_a_tags_menu_checks_it_out_detached() {
    let (repo, base) = two_commits();
    git(&repo, &["tag", "v1", &base]);
    let mut app = launch("rv06", &repo);
    app.wait_for_id("root:tags").unwrap();
    app.click_id("root:tags").unwrap();
    app.wait_for_id("tag:v1").unwrap();
    app.right_click_id("tag:v1").unwrap();
    app.wait_for_id("left-panel-menu").unwrap();
    assert_eq!(
        app.labels_of_all("left-menu-checkout").unwrap(),
        ["Checkout (detached HEAD)…"]
    );
    app.click_id("left-menu-checkout").unwrap();
    app.wait_for_id("checkout-revision-dialog").unwrap();
    app.wait_for("the card of the tag's commit", |n| {
        !absent(n, "commit-summary-meta") && enabled(n, "dialog-ok")
    })
    .unwrap();
    assert_eq!(label_of(&mut app, "checkout-revision").as_deref(), Some("v1"));
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "checkout-revision-dialog"))
        .unwrap();
    wait_for_git(&repo, &["branch", "--show-current"], str::is_empty);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base);
}

/// Cancel and Escape change nothing.
#[test]
fn rv_07_cancel_and_escape_change_nothing() {
    let (repo, _) = two_commits();
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("rv07", &repo);
    open_on_row(&mut app, "Base");
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("Cancel closed it", |n| absent(n, "checkout-revision-dialog"))
        .unwrap();
    open_on_row(&mut app, "Base");
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("Escape closed it", |n| absent(n, "checkout-revision-dialog"))
        .unwrap();
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
}
