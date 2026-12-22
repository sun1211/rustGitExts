//! E2E suite `revision_dialogs` (card P7-03): the revision dialogs — here Checkout revision (P7-03a), the commit chooser (P7-03b) and
//! Navigate / Go to commit (P7-03c) — driven through the real window and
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
//! - what the browser tests read from the DOM is read from the named nodes here; the state of the Force box is proven by what git did;
//! - the commit chooser (P7-03b: `misc-components` "the commit picker's … button lists the commits, filters them by text and puts the chosen
//!   one in the field", `mac-design` "shows the revision picker as a card with Choose…, which fills the field") is opened from the card's
//!   "Choose…" button of the Create branch and Checkout revision sheets; the original reaches the Create branch sheet from the Commands menu
//!   in the first case, here it is the grid menu's "Create new branch here…" (the second case's own entry).
//! - Navigate / Go to commit (P7-03c): `revision-grid.test.ts` "Navigate ▸ parent, child and current revision move the selection; Go to
//!   commit… opens its dialog" and `tools-dialogs.test.ts` "Go to commit" (OK disabled until typed; tag/branch lists jump at once; an
//!   expression that names nothing is reported and the dialog stays). The original opens the dialog from the Commands menu (`chooseMenuId(page,
//!   "navigate", "go-commit")`); here it is the grid menu's Navigate ▸ "Go to commit…", the original's other entry. The original reads the
//!   selection from the DOM; here it is the hash the lower pane shows for the selected commit. The submenu opens by a click: the harness has
//!   no pointer move, so the 120 ms hover wait is proven by the kit's unit tests only.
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

/// What a person takes between two clicks. egui counts two clicks within 0.3 s of each other as a double click (and three within 0.6 s as a
/// triple), wherever on the window they land; the harness clicks in a few milliseconds, so a click that must stay a single one (or a pair
/// that must stay a double) waits this long after the click before it.
fn human_pause() {
    std::thread::sleep(std::time::Duration::from_millis(700));
}

/// The words of the rows the chooser lists (a row's name is what it shows: `<8-character id> subject — author`).
fn chooser_rows(app: &mut App) -> Vec<String> {
    let (nodes, _, _) = app.inspect().unwrap();
    nodes
        .iter()
        .filter(|n| n.id == "choose-commit-row")
        .filter_map(|n| n.label.clone())
        .collect()
}

/// What the row of `rev` with `subject` shows (`pickers.tsx`: `<code>{shortId}</code> {subject} <span>— {author}</span>`, `shortId` = 8
/// characters); the author is the test repository's.
fn row_words(repo: &TempRepo, rev: &str, subject: &str) -> String {
    let id = git(repo, &["rev-parse", rev]);
    format!("{} {subject} \u{2014} E2E Tester", &id[..8])
}

/// The words of the row that shows `subject` (waits until it is listed).
fn row_of(app: &mut App, subject: &str) -> String {
    let nodes = app
        .wait_for(&format!("the row \"{subject}\""), |n| {
            n.iter().any(|x| {
                x.id == "choose-commit-row" && x.label.as_deref().is_some_and(|l| l.contains(subject))
            })
        })
        .unwrap();
    nodes
        .iter()
        .find(|x| x.id == "choose-commit-row" && x.label.as_deref().is_some_and(|l| l.contains(subject)))
        .and_then(|x| x.label.clone())
        .unwrap()
}

/// Clicks the row that shows `subject`.
fn click_row(app: &mut App, subject: &str) {
    let words = row_of(app, subject);
    app.click_id_with_label("choose-commit-row", &words).unwrap();
}

/// `misc-components.test.ts` "the commit picker's … button lists the commits, filters them by text and puts the chosen one in the field" and
/// `mac-design.test.ts` "shows the revision picker as a card with Choose…, which fills the field": on the Create branch sheet the card's "Choose…"
/// opens the chooser, which lists the commits of every branch (also one that only another branch has), the filter narrows them by
/// text, a picked row fills the box with the commit's full id and the card follows; the chooser closes and the sheet stays.
#[test]
fn rv_08_choose_lists_every_branch_filters_and_puts_the_pick_in_the_box() {
    let (repo, base) = two_commits();
    git(&repo, &["checkout", "-q", "-b", "side"]);
    repo.commit_file("side.txt", "s", "Only on side").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    let mut app = launch("rv08", &repo);
    grid_menu(&mut app, "Second", "create-branch");
    app.wait_for_id("create-branch-dialog").unwrap();
    app.wait_for("the card of the commit", |n| !absent(n, "commit-summary-meta"))
        .unwrap();
    app.click_id("commit-summary-choose").unwrap();
    app.wait_for_id("choose-commit-dialog").unwrap();
    // 1. Every branch's commits are listed, the one only `side` has among them.
    app.wait_for("the rows", |n| {
        n.iter().filter(|x| x.id == "choose-commit-row").count() == 3
    })
    .unwrap();
    let mut all = chooser_rows(&mut app);
    all.sort();
    let mut expected = vec![
        row_words(&repo, &base, "Base"),
        row_words(&repo, "side", "Only on side"),
        row_words(&repo, "main", "Second"),
    ];
    expected.sort();
    assert_eq!(all, expected, "the id, the subject and the author of every row");
    // 2. The filter narrows by text; OK waits for a row.
    assert!(!enabled(&app.inspect().unwrap().0, "choose-commit-ok"));
    app.type_into("choose-commit-filter", "Base").unwrap();
    app.wait_for("only Base", |n| {
        n.iter().filter(|x| x.id == "choose-commit-row").count() == 1
    })
    .unwrap();
    // 3. A click selects the row and OK picks it: the box holds Base's full id and the card follows.
    human_pause();
    click_row(&mut app, "Base");
    app.wait_for("OK is on", |n| enabled(n, "choose-commit-ok"))
        .unwrap();
    app.click_id("choose-commit-ok").unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert_eq!(
        label_of(&mut app, "branch-start-point").as_deref(),
        Some(base.as_str())
    );
    app.wait_for("the card follows the pick", |n| {
        n.iter()
            .any(|x| x.id == "commit-summary" && x.label.as_deref() == Some("Base"))
    })
    .unwrap();
    // 4. The sheet is still there; Escape closes it (and only it: the chooser is gone).
    assert!(!absent(&app.inspect().unwrap().0, "create-branch-dialog"));
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "create-branch-dialog"))
        .unwrap();
}

/// A double click picks a row at once, Escape closes only the chooser (the sheet under it stays and keeps its box), and the pick of the
/// chooser of the Checkout revision sheet is what Checkout then checks out.
#[test]
fn rv_09_a_double_click_picks_and_escape_closes_only_the_chooser() {
    let (repo, base) = two_commits();
    let mut app = launch("rv09", &repo);
    open_on_row(&mut app, "Second");
    // 1. Escape closes the chooser alone.
    app.click_id("commit-summary-choose").unwrap();
    app.wait_for_id("choose-commit-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert!(!absent(&app.inspect().unwrap().0, "checkout-revision-dialog"));
    // 2. A double click on "Base" picks it; the sheet's Checkout then detaches HEAD there.
    app.click_id("commit-summary-choose").unwrap();
    app.wait_for("the rows", |n| {
        n.iter().filter(|x| x.id == "choose-commit-row").count() == 2
    })
    .unwrap();
    human_pause();
    let words = row_of(&mut app, "Base");
    app.dbl_click_id_with_label("choose-commit-row", &words).unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert_eq!(
        label_of(&mut app, "checkout-revision").as_deref(),
        Some(base.as_str())
    );
    app.wait_for("the card of Base", |n| {
        n.iter()
            .any(|x| x.id == "commit-summary" && x.label.as_deref() == Some("Base"))
    })
    .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "checkout-revision-dialog"))
        .unwrap();
    wait_for_git(&repo, &["branch", "--show-current"], str::is_empty);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), base);
}

/// Opens the chooser from the card's "Choose…", picks the row `subject` (a click, then OK) and waits until the chooser is gone.
fn choose_row(app: &mut App, subject: &str) {
    app.click_id("commit-summary-choose").unwrap();
    row_of(app, subject);
    human_pause();
    click_row(app, subject);
    app.wait_for("OK is on", |n| enabled(n, "choose-commit-ok"))
        .unwrap();
    app.click_id("choose-commit-ok").unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
}

/// `tag-dialogs.tsx` hands `onChoose={setRevision}` to its card as well: on the Create tag sheet the chooser's pick fills "Create from", and the
/// tag git then holds points at the picked commit, not at the row the sheet was opened on.
#[test]
fn rv_10_create_tag_chooser_pick_is_where_the_tag_points() {
    let (repo, base) = two_commits();
    let mut app = launch("rv10", &repo);
    grid_menu(&mut app, "Second", "create-tag");
    app.wait_for_id("create-tag-dialog").unwrap();
    app.wait_for("the card of the commit", |n| !absent(n, "commit-summary-meta"))
        .unwrap();
    choose_row(&mut app, "Base");
    assert_eq!(label_of(&mut app, "tag-revision").as_deref(), Some(base.as_str()));
    app.type_into("tag-name", "picked").unwrap();
    app.type_into("tag-message", "Picked in the chooser").unwrap();
    app.wait_for("Create Tag is on", |n| enabled(n, "dialog-ok"))
        .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "create-tag-dialog"))
        .unwrap();
    wait_for_git(&repo, &["rev-parse", "picked^{commit}"], |out| out == base);
}

/// `rebase-dialogs.tsx` `CherryPickDialog` gives its card `onChoose={setRevision}`: a commit only another branch has is picked in the chooser
/// (it lists every branch), and Cherry pick then applies that commit on the current branch.
#[test]
fn rv_11_cherry_pick_chooser_pick_is_the_commit_that_is_applied() {
    let (repo, _) = two_commits();
    git(&repo, &["checkout", "-q", "-b", "side"]);
    let side = repo.commit_file("side.txt", "s\n", "Only on side").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    let mut app = launch("rv11", &repo);
    grid_menu(&mut app, "Second", "cherry-pick");
    app.wait_for_id("cherry-pick-dialog").unwrap();
    app.wait_for("the card of the commit", |n| !absent(n, "commit-summary-meta"))
        .unwrap();
    choose_row(&mut app, "Only on side");
    assert_eq!(
        label_of(&mut app, "cherry-pick-revision").as_deref(),
        Some(side.as_str())
    );
    app.wait_for("the card follows the pick", |n| {
        n.iter()
            .any(|x| x.id == "commit-summary" && x.label.as_deref() == Some("Only on side"))
    })
    .unwrap();
    app.wait_for("Cherry pick is on", |n| enabled(n, "dialog-ok"))
        .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "cherry-pick-dialog"))
        .unwrap();
    wait_for_git(&repo, &["log", "-1", "--format=%s"], |out| out == "Only on side");
    assert_eq!(git(&repo, &["show", "HEAD:side.txt"]), "s");
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
}

/// The hash the lower pane shows is the selected commit's: waits until it is `id`'s.
fn selected_is(app: &mut App, id: &str, what: &str) {
    let short = id[..10].to_owned();
    app.wait_for(what, |n| {
        n.iter()
            .any(|x| x.id == "commit-info-hash" && x.label.as_deref().is_some_and(|l| l.starts_with(&short)))
    })
    .unwrap();
}

/// Right-clicks the row `subject`, opens the grid menu's Navigate submenu and picks `row` (`nav-parent`, `nav-child`, `nav-head`,
/// `nav-commit`).
fn navigate(app: &mut App, subject: &str, row: &str) {
    wait_for_row(app, subject);
    app.right_click_id_with_label("row-commit", subject).unwrap();
    app.wait_for_id("grid-menu").unwrap();
    // The submenu is closed until its row is pressed.
    assert!(absent(&app.inspect().unwrap().0, &format!("grid-menu-{row}")));
    app.click_id("grid-menu-navigate").unwrap();
    app.wait_for_id(&format!("grid-menu-{row}")).unwrap();
    app.click_id(&format!("grid-menu-{row}")).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "grid-menu"))
        .unwrap();
}

/// `main` has "Base", "Second" and "Third" (newest, checked out). Returns the repository and the three ids.
fn three_commits() -> (TempRepo, String, String, String) {
    let repo = TempRepo::new().unwrap();
    let base = repo.commit_file("x.txt", "one\n", "Base").unwrap();
    let second = repo.commit_file("x.txt", "two\n", "Second").unwrap();
    let third = repo.commit_file("x.txt", "three\n", "Third").unwrap();
    (repo, base, second, third)
}

/// Opens the Go to commit sheet from the grid menu (the row `subject`'s Navigate ▸ "Go to commit…").
fn open_go_to(app: &mut App, subject: &str) {
    navigate(app, subject, "nav-commit");
    app.wait_for_id("go-to-commit-dialog").unwrap();
}

/// `revision-grid.test.ts` "Navigate ▸ parent, child and current revision move the selection; Go to commit… opens its dialog": the parent
/// of "Second" is "Base", the child of "Base" is "Second", the current revision is "Third" (HEAD), and Go to commit… opens its sheet. A
/// commit without a parent stays where it is.
#[test]
fn rv_12_navigate_moves_the_selection_to_the_parent_the_child_and_the_current_revision() {
    let (repo, base, second, third) = three_commits();
    let mut app = launch("rv12", &repo);
    selected_is(&mut app, &third, "HEAD is selected on open");
    navigate(&mut app, "Second", "nav-parent");
    selected_is(&mut app, &base, "the parent of Second is Base");
    navigate(&mut app, "Base", "nav-child");
    selected_is(&mut app, &second, "the child of Base is Second");
    navigate(&mut app, "Second", "nav-head");
    selected_is(&mut app, &third, "the current revision is Third");
    // The root commit has no parent: the selection stays on it.
    navigate(&mut app, "Base", "nav-parent");
    app.wait_idle().unwrap();
    selected_is(&mut app, &base, "Base has no parent, the selection stays");
    // Nothing of this touched the repository.
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), third);
    navigate(&mut app, "Third", "nav-commit");
    app.wait_for_id("go-to-commit-dialog").unwrap();
}

/// `tools-dialogs.test.ts` "OK (Go) is disabled until an expression is typed; a revision expression selects that commit": Go is off until
/// something is typed; `HEAD~1` selects the commit before HEAD, and the repository is untouched.
#[test]
fn rv_13_go_to_commit_is_off_until_typed_then_selects_what_the_expression_names() {
    let (repo, _base, second, third) = three_commits();
    let mut app = launch("rv13", &repo);
    selected_is(&mut app, &third, "HEAD is selected on open");
    open_go_to(&mut app, "Third");
    // The sheet's own words and parts.
    assert_eq!(
        label_of(&mut app, "go-to-commit-dialog").as_deref(),
        Some("Go to commit")
    );
    assert_eq!(app.labels_of_all("dialog-ok").unwrap(), ["Go"]);
    let nodes = app.inspect().unwrap().0;
    assert!(!absent(&nodes, "go-to-expression"));
    assert!(!absent(&nodes, "go-to-tag") && !absent(&nodes, "go-to-branch"));
    assert!(!enabled(&nodes, "dialog-ok"), "Go is off while nothing is typed");
    // Blanks alone do not turn it on.
    app.type_into("go-to-expression", "   ").unwrap();
    app.wait_idle().unwrap();
    assert!(!enabled(&app.inspect().unwrap().0, "dialog-ok"));
    replace_text(&mut app, "go-to-expression", "HEAD~1");
    app.wait_for("Go is on", |n| enabled(n, "dialog-ok")).unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "go-to-commit-dialog"))
        .unwrap();
    selected_is(&mut app, &second, "HEAD~1 is Second");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), third);
}

/// `tools-dialogs.test.ts` "picking a tag or a branch from the lists jumps straight to it": no Go is pressed; the sheet closes and the
/// grid selects the commit of the tag, then of the branch. The lists hold the tags, and the local branches before the remote ones.
#[test]
fn rv_14_a_tag_or_a_branch_picked_from_the_lists_jumps_at_once() {
    let (repo, base, second, third) = three_commits();
    git(&repo, &["tag", "v1", &base]);
    git(&repo, &["branch", "early", &second]);
    let mut app = launch("rv14", &repo);
    selected_is(&mut app, &third, "HEAD is selected on open");
    open_go_to(&mut app, "Third");
    app.click_id("go-to-tag").unwrap();
    app.wait_for_id("go-to-tag-list-option").unwrap();
    // The empty first option, then the tag.
    assert_eq!(app.labels_of_all("go-to-tag-list-option").unwrap(), ["", "v1"]);
    app.click_id_with_label("go-to-tag-list-option", "v1").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "go-to-commit-dialog"))
        .unwrap();
    selected_is(&mut app, &base, "the tag's commit is selected");
    navigate(&mut app, "Base", "nav-head");
    selected_is(&mut app, &third, "back at HEAD");
    open_go_to(&mut app, "Third");
    app.click_id("go-to-branch").unwrap();
    app.wait_for_id("go-to-branch-list-option").unwrap();
    assert_eq!(
        app.labels_of_all("go-to-branch-list-option").unwrap(),
        ["", "early", "main"]
    );
    app.click_id_with_label("go-to-branch-list-option", "early")
        .unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "go-to-commit-dialog"))
        .unwrap();
    selected_is(&mut app, &second, "the branch's commit is selected");
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), third);
}

/// `tools-dialogs.test.ts` "an expression that names nothing is reported and the dialog stays": the words of the refusal are under the
/// lists, the selection did not move, and Cancel and Escape close the sheet.
#[test]
fn rv_15_an_expression_that_names_nothing_is_reported_and_the_sheet_stays() {
    let (repo, _base, _second, third) = three_commits();
    let mut app = launch("rv15", &repo);
    selected_is(&mut app, &third, "HEAD is selected on open");
    open_go_to(&mut app, "Third");
    replace_text(&mut app, "go-to-expression", "definitely-not-a-revision");
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("go-to-error").unwrap();
    assert_eq!(
        label_of(&mut app, "go-to-error").as_deref(),
        Some("\"definitely-not-a-revision\" is not a valid revision.")
    );
    assert!(
        !absent(&app.inspect().unwrap().0, "go-to-commit-dialog"),
        "the sheet stays"
    );
    selected_is(&mut app, &third, "the selection did not move");
    // A second try that works takes the words away.
    replace_text(&mut app, "go-to-expression", "HEAD");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "go-to-commit-dialog"))
        .unwrap();
    // Cancel and Escape close it.
    open_go_to(&mut app, "Third");
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("Cancel closed it", |n| absent(n, "go-to-commit-dialog"))
        .unwrap();
    open_go_to(&mut app, "Third");
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("Escape closed it", |n| absent(n, "go-to-commit-dialog"))
        .unwrap();
}

/// The answer to `HEAD` typed twice is the commit HEAD is at each time: after an in-app checkout of an older commit the second `HEAD` is
/// that commit, not the one the first answer named (the sheet takes only an answer that is newer than its own request).
#[test]
fn rv_16_the_same_expression_typed_again_is_answered_again() {
    let (repo, base, _second, third) = three_commits();
    let mut app = launch("rv16", &repo);
    selected_is(&mut app, &third, "HEAD is selected on open");
    open_go_to(&mut app, "Third");
    replace_text(&mut app, "go-to-expression", "HEAD");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "go-to-commit-dialog"))
        .unwrap();
    // Check "Base" out in the app (detached): the grid follows it; then select another row, so the answer must move the selection.
    open_on_row(&mut app, "Base");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the checkout sheet closed", |n| {
        absent(n, "checkout-revision-dialog")
    })
    .unwrap();
    wait_for_git(&repo, &["rev-parse", "HEAD"], |out| out == base);
    selected_is(&mut app, &base, "the grid follows the checkout");
    human_pause();
    app.click_id_with_label("row-commit", "Third").unwrap();
    selected_is(&mut app, &third, "Third is selected by a click");
    open_go_to(&mut app, "Third");
    replace_text(&mut app, "go-to-expression", "HEAD");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "go-to-commit-dialog"))
        .unwrap();
    selected_is(&mut app, &base, "HEAD is Base now, not the first answer's Third");
}

/// Opens the chooser from the Checkout revision sheet that `open_on_row` opened and waits until it lists `rows` commits.
fn open_chooser(app: &mut App, rows: usize) {
    app.click_id("commit-summary-choose").unwrap();
    app.wait_for("the rows", |n| {
        n.iter().filter(|x| x.id == "choose-commit-row").count() == rows
    })
    .unwrap();
}

/// `ListBox` (`list-box.tsx`) and `pickers.tsx`: `selectedId` is plain state, so a selection the filter hides stays, OK stays on and picks
/// it; with the list focused ArrowDown / ArrowUp move the selection one row and Enter picks it.
#[test]
fn rv_17_a_hidden_selection_stays_and_the_arrow_keys_and_enter_work_on_the_list() {
    let (repo, base) = two_commits();
    let second = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("rv17", &repo);
    open_on_row(&mut app, "Second");
    // 1. Select "Base", then type a filter that hides it: OK is still on and picks Base.
    open_chooser(&mut app, 2);
    human_pause();
    click_row(&mut app, "Base");
    app.wait_for("OK is on", |n| enabled(n, "choose-commit-ok"))
        .unwrap();
    app.type_into("choose-commit-filter", "Second").unwrap();
    app.wait_for("only Second", |n| {
        n.iter().filter(|x| x.id == "choose-commit-row").count() == 1
    })
    .unwrap();
    assert!(
        enabled(&app.inspect().unwrap().0, "choose-commit-ok"),
        "the hidden selection keeps OK on"
    );
    app.click_id("choose-commit-ok").unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert_eq!(
        label_of(&mut app, "checkout-revision").as_deref(),
        Some(base.as_str())
    );
    // 2. A click on "Second" gives the list the keyboard: ArrowDown selects the row below ("Base"), Enter picks it.
    open_chooser(&mut app, 2);
    human_pause();
    click_row(&mut app, "Second");
    app.key("ArrowDown", false, false, false).unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert_eq!(
        label_of(&mut app, "checkout-revision").as_deref(),
        Some(base.as_str())
    );
    // 3. ArrowUp from "Base" selects "Second"; the sheet below the chooser did not take the Enter (HEAD is where it was).
    open_chooser(&mut app, 2);
    human_pause();
    click_row(&mut app, "Base");
    app.key("ArrowUp", false, false, false).unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert_eq!(
        label_of(&mut app, "checkout-revision").as_deref(),
        Some(second.as_str())
    );
    assert!(
        !absent(&app.inspect().unwrap().0, "checkout-revision-dialog"),
        "the sheet stays"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), second);
}

/// The chooser's own buttons and words: Enter with nothing selected does nothing (the sheet below does not take it), Cancel and the
/// title bar's close control close only the chooser, the empty list says "No commits match the filter.", and the panel is 760 × 480.
#[test]
fn rv_18_enter_without_a_selection_cancel_and_the_close_control_touch_only_the_chooser() {
    let (repo, _base) = two_commits();
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("rv18", &repo);
    open_on_row(&mut app, "Second");
    open_chooser(&mut app, 2);
    // 1. The panel's size (`width={760} height={480}`).
    let panel = app.wait_for_id("choose-commit-dialog").unwrap();
    assert_eq!(
        (
            (panel.rect[2] - panel.rect[0]).round(),
            (panel.rect[3] - panel.rect[1]).round()
        ),
        (760.0, 480.0)
    );
    // 2. Enter with nothing selected: the chooser stays, the sheet under it did not run Checkout.
    app.key("Enter", false, false, false).unwrap();
    app.wait_idle().unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(!absent(&nodes, "choose-commit-dialog") && !absent(&nodes, "checkout-revision-dialog"));
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&repo, &["branch", "--show-current"]), "main");
    // 3. A filter that matches nothing says so, and OK stays off.
    app.type_into("choose-commit-filter", "zzz-no-such-commit")
        .unwrap();
    app.wait_for("the empty words", |n| !absent(n, "choose-commit-empty"))
        .unwrap();
    assert_eq!(
        label_of(&mut app, "choose-commit-empty").as_deref(),
        Some("No commits match the filter.")
    );
    assert!(!enabled(&app.inspect().unwrap().0, "choose-commit-ok"));
    // 4. Cancel closes only the chooser.
    app.click_id("choose-commit-cancel").unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert!(!absent(&app.inspect().unwrap().0, "checkout-revision-dialog"));
    // 5. The round close control of the chooser's title bar closes only the chooser (the sheet has one too: the one inside the chooser).
    open_chooser(&mut app, 2);
    let nodes = app.inspect().unwrap().0;
    let panel = nodes
        .iter()
        .find(|n| n.id == "choose-commit-dialog")
        .unwrap()
        .rect;
    let close = nodes
        .iter()
        .filter(|n| n.id == "dialog-close")
        .find(|n| {
            n.rect[0] >= panel[0] && n.rect[2] <= panel[2] && n.rect[1] >= panel[1] && n.rect[3] <= panel[3]
        })
        .expect("the chooser's close control")
        .rect;
    app.click_at((close[0] + close[2]) / 2.0, (close[1] + close[3]) / 2.0)
        .unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert!(!absent(&app.inspect().unwrap().0, "checkout-revision-dialog"));
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), head);
    // 6. The card with nothing in the box is 44 px high beside the 26 px button (`.commit-summary-card`: the taller of its one line of text
    //    and the button, plus 8 + 8 of padding and 1 + 1 of border); with a commit in it, it is 49.7.
    let card = |app: &mut App| -> f64 {
        let r = app
            .inspect()
            .unwrap()
            .0
            .into_iter()
            .find(|n| n.id == "commit-summary")
            .unwrap()
            .rect;
        r[3] - r[1]
    };
    assert!(
        (card(&mut app) - 49.7).abs() < 0.5,
        "a commit card is {}",
        card(&mut app)
    );
    app.click_id("checkout-revision").unwrap();
    app.key("A", true, false, false).unwrap();
    app.key("Backspace", false, false, false).unwrap();
    app.wait_for("the empty card", |n| absent(n, "commit-summary-meta"))
        .unwrap();
    assert!(
        (card(&mut app) - 44.0).abs() < 0.5,
        "an empty card is {}",
        card(&mut app)
    );
}

/// The reading of the filter in the real window (`matchesRevision`: subject, author in any case, the start of the id) and what a row looks
/// like (`.ui-list-item`: 30 px high; the selected one is the accent's tint, `--c-selection-tint` = rgba(9, 105, 218, .13) over the list's
/// white, not the solid accent).
#[test]
fn rv_19_the_filter_reads_author_and_id_and_a_row_is_30_px_with_a_tinted_selection() {
    let (repo, base) = two_commits();
    git(
        &repo,
        &[
            "commit",
            "-q",
            "--allow-empty",
            "--author=Zed Zimmer <zed@example.com>",
            "-m",
            "By Zed",
        ],
    );
    let mut app = launch("rv19", &repo);
    open_on_row(&mut app, "Second");
    open_chooser(&mut app, 3);
    // 1. By author, in any case.
    app.type_into("choose-commit-filter", "ZIMMER").unwrap();
    app.wait_for("only the commit by Zed", |n| {
        n.iter().filter(|x| x.id == "choose-commit-row").count() == 1
    })
    .unwrap();
    let rows = chooser_rows(&mut app);
    assert!(rows[0].contains("By Zed \u{2014} Zed Zimmer"), "{rows:?}");
    // 2. By the start of the id (typed in capitals), not by its middle.
    replace_text(&mut app, "choose-commit-filter", &base[..6].to_uppercase());
    app.wait_for("only Base", |n| {
        n.iter().filter(|x| x.id == "choose-commit-row").count() == 1
    })
    .unwrap();
    assert_eq!(chooser_rows(&mut app), [row_words(&repo, &base, "Base")]);
    replace_text(&mut app, "choose-commit-filter", &base[2..8]);
    app.wait_for("no commit", |n| !absent(n, "choose-commit-empty"))
        .unwrap();
    // 3. A row is 30 px high, and the selected one is painted with the tint.
    replace_text(&mut app, "choose-commit-filter", "Base");
    app.wait_for("only Base", |n| {
        n.iter().filter(|x| x.id == "choose-commit-row").count() == 1
    })
    .unwrap();
    human_pause();
    click_row(&mut app, "Base");
    app.wait_for("OK is on", |n| enabled(n, "choose-commit-ok"))
        .unwrap();
    let row = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .find(|n| n.id == "choose-commit-row")
        .unwrap()
        .rect;
    assert!(
        (row[3] - row[1] - 30.0).abs() < 0.5,
        "row height {}",
        row[3] - row[1]
    );
    let path = temp_dir("rv19-shot").unwrap().join("window.png");
    app.screenshot(&path).unwrap();
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = f64::from(picture.width()) / WINDOW.0;
    // 3 points inside the row's left edge, on its middle line: the row's own background (the text starts 10 points in).
    let at = picture.get_pixel(
        ((row[0] + 3.0) * scale) as u32,
        (((row[1] + row[3]) / 2.0) * scale) as u32,
    );
    // 255 * (1 - .13) + (9, 105, 218) * .13 = (223.0, 235.5, 250.2)
    for (got, want) in [(at[0], 223.0), (at[1], 235.5), (at[2], 250.2)] {
        assert!(
            (f64::from(got) - want).abs() <= 3.0,
            "the selected row is {at:?}, the tint is (223, 235, 250)"
        );
    }
}
