//! E2E suite `revision_dialogs` (card P7-03): the revision dialogs — here Checkout revision (P7-03a), the commit chooser (P7-03b),
//! Navigate / Go to commit (P7-03c), Compare (P7-03d), Advanced (P7-03e) and the Advanced filter dialog (P7-03f, from `toolbars.test.ts`; the
//! original opens it from the funnel's menu too, `advanced-filter` being the other skin's button) — driven through the real window and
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
    app.open_picked("dashboard-open").unwrap();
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

/// Right-clicks the row `subject`, opens the grid menu's submenu `opener` (`navigate`, `compare`) and picks its row `row`.
fn submenu(app: &mut App, subject: &str, opener: &str, row: &str) {
    wait_for_row(app, subject);
    app.right_click_id_with_label("row-commit", subject).unwrap();
    app.wait_for_id("grid-menu").unwrap();
    // The submenu is closed until its row is pressed.
    assert!(absent(&app.inspect().unwrap().0, &format!("grid-menu-{row}")));
    app.click_id(&format!("grid-menu-{opener}")).unwrap();
    app.wait_for_id(&format!("grid-menu-{row}")).unwrap();
    app.click_id(&format!("grid-menu-{row}")).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "grid-menu"))
        .unwrap();
}

/// Right-clicks the row `subject`, opens the grid menu's Navigate submenu and picks `row` (`nav-parent`, `nav-child`, `nav-head`,
/// `nav-commit`).
fn navigate(app: &mut App, subject: &str, row: &str) {
    submenu(app, subject, "navigate", row);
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

// ---------------------------------------------------------------------------------------------------------------------------------
// Compare (P7-03d)
// ---------------------------------------------------------------------------------------------------------------------------------

/// Right-clicks the row `subject`, opens the grid menu's Compare submenu and picks `row` (`cmp-selected`, `cmp-branch`, `cmp-current`,
/// `cmp-worktree`).
fn compare(app: &mut App, subject: &str, row: &str) {
    submenu(app, subject, "compare", row);
}

/// `main` has "Base" (x.txt), "Second" (a.txt) and "Third" (b.txt, checked out); `feature` leaves "Base" with "Feature work" (f.txt), so
/// the merge base of `main` and `feature` is "Base". Returns the repository and the ids of Base, Second, Third and Feature work.
fn compare_repo() -> (TempRepo, String, String, String, String) {
    let repo = TempRepo::new().unwrap();
    let base = repo.commit_file("x.txt", "one\n", "Base").unwrap();
    git(&repo, &["checkout", "-q", "-b", "feature"]);
    let feature = repo.commit_file("f.txt", "f\n", "Feature work").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    let second = repo.commit_file("a.txt", "a\n", "Second").unwrap();
    let third = repo.commit_file("b.txt", "b\n", "Third").unwrap();
    (repo, base, second, third, feature)
}

/// The names the Compare dialog's list shows, sorted.
fn compare_files(nodes: &[Node]) -> Vec<String> {
    let mut names: Vec<String> = nodes
        .iter()
        .filter(|n| n.id == "compare-file-row")
        .filter_map(|n| n.label.clone())
        .collect();
    names.sort();
    names
}

/// The files git says differ between two revisions, sorted (`git diff --name-only`).
fn git_files(repo: &TempRepo, from: &str, to: &str) -> Vec<String> {
    let mut names: Vec<String> = git(repo, &["diff", "--name-only", from, to])
        .lines()
        .map(str::to_owned)
        .collect();
    names.sort();
    names
}

/// Waits until the Compare dialog's list shows exactly `want`.
fn wait_for_files(app: &mut App, what: &str, want: &[String]) {
    let want = want.to_vec();
    app.wait_for(what, |n| compare_files(n) == want).unwrap();
}

/// `grid-context-menu.ts` `buildCompareEntries` (`revision-grid.test.ts` "Compare ▸ (one commit) offers to compare to a branch, the current
/// branch or the working directory" and its several-commit counterpart): one commit selected offers the three rows that compare it with
/// something else, two commits offer "Compare selected commits" alone, and that one opens the dialog with the two commits in the order the
/// grid lists them (the newer first, BASE) and the files git says differ between them.
#[test]
fn rv_20_the_compare_rows_follow_the_selection_and_compare_selected_opens_the_dialog() {
    let (repo, _base, second, third, _feature) = compare_repo();
    let mut app = launch("rv20", &repo);
    wait_for_row(&mut app, "Second");
    // 1. One commit: three rows, with the original's words; nothing of the several-commit row.
    app.right_click_id_with_label("row-commit", "Second").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id("grid-menu-compare").unwrap();
    app.wait_for_id("grid-menu-cmp-branch").unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(absent(&nodes, "grid-menu-cmp-selected"));
    for (id, words) in [
        ("grid-menu-cmp-branch", "Compare to branch…"),
        ("grid-menu-cmp-current", "Compare with current branch"),
        ("grid-menu-cmp-worktree", "Compare to working directory"),
    ] {
        assert_eq!(label_of(&mut app, id).as_deref(), Some(words), "{id}");
    }
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "grid-menu"))
        .unwrap();
    // 2. Two commits (the right click above selected Second alone: a click on Third selects it instead, and Command-click adds Second):
    //    only "Compare selected commits" remains.
    app.click_id_with_label("row-commit", "Third").unwrap();
    human_pause();
    app.click_id_with_label_holding("row-commit", "Second", true, false)
        .unwrap();
    app.right_click_id_with_label("row-commit", "Second").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id("grid-menu-compare").unwrap();
    app.wait_for_id("grid-menu-cmp-selected").unwrap();
    let nodes = app.inspect().unwrap().0;
    for id in [
        "grid-menu-cmp-branch",
        "grid-menu-cmp-current",
        "grid-menu-cmp-worktree",
    ] {
        assert!(absent(&nodes, id), "{id} is for one commit only");
    }
    assert_eq!(
        label_of(&mut app, "grid-menu-cmp-selected").as_deref(),
        Some("Compare selected commits")
    );
    app.click_id("grid-menu-cmp-selected").unwrap();
    app.wait_for_id("compare-dialog").unwrap();
    // 3. The boxes hold the two commits, the newer one first; the list is what git says differs from Third to Second.
    assert_eq!(
        label_of(&mut app, "compare-first").as_deref(),
        Some(third.as_str())
    );
    assert_eq!(
        label_of(&mut app, "compare-second").as_deref(),
        Some(second.as_str())
    );
    let want = git_files(&repo, &third, &second);
    assert_eq!(want, ["b.txt"]);
    wait_for_files(&mut app, "the files between Third and Second", &want);
    // 4. The dialog's own words and parts (the title bar is painted, not a node: a real picture shows it).
    assert_eq!(app.labels_of_all("dialog-ok").unwrap(), ["Close"]);
    assert_eq!(
        label_of(&mut app, "compare-merge-base").as_deref(),
        Some("Compare to merge base")
    );
    assert_eq!(label_of(&mut app, "compare-side-base").as_deref(), Some("BASE"));
    assert_eq!(
        label_of(&mut app, "compare-side-compare").as_deref(),
        Some("COMPARE")
    );
    // 5. Escape closes it; nothing of this touched the repository.
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "compare-dialog"))
        .unwrap();
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), third);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
}

/// True when the node `id` is there with exactly `words` as its label.
fn says(nodes: &[Node], id: &str, words: &str) -> bool {
    nodes
        .iter()
        .any(|n| n.id == id && n.label.as_deref() == Some(words))
}

/// The RGBA at `(x, y)` points of a real picture of the window.
fn pixel_at(app: &mut App, label: &str, x: f64, y: f64) -> [u8; 4] {
    let path = temp_dir(label).unwrap().join("window.png");
    app.screenshot(&path).unwrap();
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = f64::from(picture.width()) / WINDOW.0;
    picture.get_pixel((x * scale) as u32, (y * scale) as u32).0
}

/// `revision-grid.test.ts` "Compare ▸ … `cmp-current` opens `compare-dialog`" and `revision-dialogs.test.ts` "Compare dialog": "Compare with
/// current branch" opens the dialog with the clicked commit as BASE and `HEAD` as COMPARE; each box resolves in its own slot (both cards say
/// their commit at once); the list holds the files git says differ and a click on one shows its diff; "Compare to working directory" opens
/// the very same comparison; BASE and COMPARE are tinted like a removed and an added line (`mac-design.test.ts`: the two colours differ).
#[test]
fn rv_21_compare_with_the_current_branch_resolves_both_boxes_lists_the_files_and_shows_the_diff() {
    let (repo, base, second, third, _feature) = compare_repo();
    let mut app = launch("rv21", &repo);
    compare(&mut app, "Second", "cmp-current");
    app.wait_for_id("compare-dialog").unwrap();
    // 1. BASE is the clicked commit's full id, COMPARE is HEAD; both cards resolve (two lookups that do not replace each other).
    assert_eq!(
        label_of(&mut app, "compare-first").as_deref(),
        Some(second.as_str())
    );
    assert_eq!(label_of(&mut app, "compare-second").as_deref(), Some("HEAD"));
    app.wait_for("both cards name their commit", |n| {
        says(n, "compare-first-summary", "Second") && says(n, "compare-second-summary", "Third")
    })
    .unwrap();
    // 2. The list is what git says differs from Second to HEAD.
    let want = git_files(&repo, &second, "HEAD");
    assert_eq!(want, ["b.txt"]);
    wait_for_files(&mut app, "the files between Second and HEAD", &want);
    // 3. BASE is tinted toward red, COMPARE toward green: the panel's own colour beside the box, blended with each token
    //    (`--c-danger-tint` rgba(209, 36, 47, .10), `--c-success-tint` rgba(26, 127, 55, .12)).
    let nodes = app.inspect().unwrap().0;
    let rect = |id: &str| nodes.iter().find(|n| n.id == id).unwrap().rect;
    let (base_side, compare_side) = (rect("compare-side-base"), rect("compare-side-compare"));
    let outside = pixel_at(&mut app, "rv21-bg", base_side[0] - 5.0, base_side[1] + 8.0);
    let on_base = pixel_at(&mut app, "rv21-base", base_side[2] - 3.0, base_side[1] + 2.0);
    let on_compare = pixel_at(
        &mut app,
        "rv21-compare",
        compare_side[2] - 3.0,
        compare_side[1] + 2.0,
    );
    for (what, got, tint, alpha) in [
        ("BASE", on_base, [209.0, 36.0, 47.0], 0.10),
        ("COMPARE", on_compare, [26.0, 127.0, 55.0], 0.12),
    ] {
        for channel in 0..3 {
            let want = f64::from(outside[channel]) * (1.0 - alpha) + tint[channel] * alpha;
            assert!(
                (f64::from(got[channel]) - want).abs() <= 3.0,
                "{what} is {got:?} on a panel of {outside:?}, the tint makes channel {channel} {want:.1}"
            );
        }
    }
    assert_ne!(on_base, on_compare, "the two sides differ in colour");
    // 4. A click on the file shows its diff: the viewer's node counts the lines git says were added and removed.
    let numstat = git(&repo, &["diff", "--numstat", &second, "HEAD"]);
    let mut counts = numstat.split_whitespace();
    let (added, removed) = (counts.next().unwrap(), counts.next().unwrap());
    app.click_id_with_label("compare-file-row", "b.txt").unwrap();
    let words = format!("Changes of b.txt: +{added} -{removed}");
    app.wait_for("the diff of b.txt", |n| says(n, "compare-patch", &words))
        .unwrap();
    // 5. Close closes it; "Compare to working directory" is the same comparison: BASE the clicked commit, COMPARE HEAD, and the files
    //    git lists.
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "compare-dialog"))
        .unwrap();
    compare(&mut app, "Base", "cmp-worktree");
    app.wait_for_id("compare-dialog").unwrap();
    assert_eq!(
        label_of(&mut app, "compare-first").as_deref(),
        Some(base.as_str())
    );
    assert_eq!(label_of(&mut app, "compare-second").as_deref(), Some("HEAD"));
    let want = git_files(&repo, &base, &third);
    assert_eq!(want, ["a.txt", "b.txt"]);
    wait_for_files(&mut app, "the files between Base and HEAD", &want);
    // Nothing of this touched the repository.
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), third);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
}

/// `revision-dialogs.test.ts` "CompareToBranchDialog" (`mac-design.test.ts`: fill `main`, OK opens `compare-dialog`) and "Compare dialog"
/// ("⇄ swaps them; Compare to merge base changes the base"): the sheet's Compare is off while the box is blank or holds only blanks, a name
/// picked from the list fills the box, and Compare opens the dialog with the clicked commit and that branch. Ticking "Compare to merge
/// base" starts the diff at the two commits' merge base, which git names, so the list shrinks to what the branch added; the swap
/// exchanges the boxes and the list follows; unticking gives the plain difference again.
#[test]
fn rv_22_compare_to_a_branch_then_merge_base_and_swap_change_the_list_as_git_says() {
    let (repo, base, _second, third, feature) = compare_repo();
    let mut app = launch("rv22", &repo);
    compare(&mut app, "Third", "cmp-branch");
    app.wait_for_id("compare-branch-dialog").unwrap();
    // 1. The sheet: its words, Compare off while blank, and still off for blanks alone.
    assert_eq!(app.labels_of_all("dialog-ok").unwrap(), ["Compare"]);
    assert!(!enabled(&app.inspect().unwrap().0, "dialog-ok"));
    app.type_into("branch-selector-input", "   ").unwrap();
    app.wait_idle().unwrap();
    assert!(
        !enabled(&app.inspect().unwrap().0, "dialog-ok"),
        "blanks are not a branch"
    );
    // 2. A few letters list the matching names; a pick fills the box and turns Compare on.
    replace_text(&mut app, "branch-selector-input", "feat");
    app.wait_for("the matching name", |n| {
        says(n, "branch-selector-option", "feature")
    })
    .unwrap();
    app.click_id_with_label("branch-selector-option", "feature")
        .unwrap();
    app.wait_for("Compare is on", |n| enabled(n, "dialog-ok"))
        .unwrap();
    assert_eq!(
        label_of(&mut app, "branch-selector-input").as_deref(),
        Some("feature")
    );
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog replaced the sheet", |n| {
        absent(n, "compare-branch-dialog") && !absent(n, "compare-dialog")
    })
    .unwrap();
    // 3. BASE is the commit, COMPARE the branch; the cards name Third and the branch's commit; the list is git's.
    assert_eq!(
        label_of(&mut app, "compare-first").as_deref(),
        Some(third.as_str())
    );
    assert_eq!(label_of(&mut app, "compare-second").as_deref(), Some("feature"));
    app.wait_for("both cards", |n| {
        says(n, "compare-first-summary", "Third") && says(n, "compare-second-summary", "Feature work")
    })
    .unwrap();
    let plain = git_files(&repo, &third, "feature");
    assert_eq!(plain, ["a.txt", "b.txt", "f.txt"]);
    wait_for_files(&mut app, "the plain difference", &plain);
    // 4. Compare to merge base: the base is the commit git names as the merge base, so only what `feature` added is left.
    let merge_base = git(&repo, &["merge-base", &third, "feature"]);
    assert_eq!(merge_base, base);
    app.click_id("compare-merge-base").unwrap();
    let from_merge_base = git_files(&repo, &merge_base, "feature");
    assert_eq!(from_merge_base, ["f.txt"]);
    wait_for_files(&mut app, "the difference from the merge base", &from_merge_base);
    // 5. The swap exchanges the boxes; with the merge base still ticked the list is what main added since it.
    app.click_id("compare-swap").unwrap();
    assert_eq!(label_of(&mut app, "compare-first").as_deref(), Some("feature"));
    assert_eq!(
        label_of(&mut app, "compare-second").as_deref(),
        Some(third.as_str())
    );
    let main_added = git_files(&repo, &merge_base, &third);
    assert_eq!(main_added, ["a.txt", "b.txt"]);
    wait_for_files(&mut app, "what main added since the merge base", &main_added);
    app.wait_for("the cards swapped too", |n| {
        says(n, "compare-first-summary", "Feature work") && says(n, "compare-second-summary", "Third")
    })
    .unwrap();
    // 6. Unticked again, the plain difference between the swapped boxes (feature to Third).
    app.click_id("compare-merge-base").unwrap();
    let swapped = git_files(&repo, "feature", &third);
    wait_for_files(&mut app, "the plain difference, swapped", &swapped);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), third);
    assert_eq!(git(&repo, &["rev-parse", "feature"]), feature);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
}

/// `pickers.tsx` `CommitSummary` (`onChoose={setSecond}`) and `split-container.tsx` (`minFirst={160}`, `usePersistedState("compare.listWidth",
/// 300)`): the card's "Choose…" under COMPARE opens the chooser over the dialog, Escape closes only the chooser, a pick fills only
/// COMPARE's box and the list follows; the splitter moves the list's width, a drag far to the left stops at 160, and the width is
/// what the dialog opens with the next time.
#[test]
fn rv_23_choose_fills_one_box_and_the_splitter_keeps_its_limits_and_its_width() {
    let (repo, base, second, _third, _feature) = compare_repo();
    let mut app = launch("rv23", &repo);
    compare(&mut app, "Second", "cmp-current");
    app.wait_for_id("compare-dialog").unwrap();
    app.wait_for("COMPARE's card", |n| says(n, "compare-second-summary", "Third"))
        .unwrap();
    // 1. Choose… under COMPARE opens the chooser; Escape closes it and leaves the dialog with both boxes as they were.
    app.click_id("compare-second-choose").unwrap();
    app.wait_for_id("choose-commit-dialog").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert!(!absent(&app.inspect().unwrap().0, "compare-dialog"));
    assert_eq!(label_of(&mut app, "compare-second").as_deref(), Some("HEAD"));
    // 2. A pick fills COMPARE's box with the full id; BASE keeps its text; the list is what git says between Second and Base.
    human_pause();
    app.click_id("compare-second-choose").unwrap();
    app.wait_for_id("choose-commit-dialog").unwrap();
    human_pause();
    click_row(&mut app, "Base");
    app.wait_for("OK is on", |n| enabled(n, "choose-commit-ok"))
        .unwrap();
    app.click_id("choose-commit-ok").unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert_eq!(
        label_of(&mut app, "compare-second").as_deref(),
        Some(base.as_str())
    );
    assert_eq!(
        label_of(&mut app, "compare-first").as_deref(),
        Some(second.as_str())
    );
    app.wait_for("the card follows", |n| says(n, "compare-second-summary", "Base"))
        .unwrap();
    wait_for_files(
        &mut app,
        "the files between Second and Base",
        &git_files(&repo, &second, &base),
    );
    // 3. The list starts 300 wide; a drag of 60 to the right widens it by the original's arithmetic (the pointer sits in the middle of
    //    the 5 px splitter: 300.5 + 60 - 2.5 = 358); a drag far to the left stops at the 160 px minimum.
    let width = |app: &mut App| {
        let r = app
            .inspect()
            .unwrap()
            .0
            .into_iter()
            .find(|n| n.id == "compare-files")
            .unwrap()
            .rect;
        r[2] - r[0]
    };
    assert!(
        (width(&mut app) - 300.0).abs() < 0.5,
        "the list starts at {}",
        width(&mut app)
    );
    app.drag_id("compare-split", 60.0, 0.0).unwrap();
    app.wait_idle().unwrap();
    assert!(
        (width(&mut app) - 358.0).abs() < 1.5,
        "after the drag the list is {}",
        width(&mut app)
    );
    app.drag_id("compare-split", -600.0, 0.0).unwrap();
    app.wait_idle().unwrap();
    assert!(
        (width(&mut app) - 160.0).abs() < 0.5,
        "the list keeps 160 px, it is {}",
        width(&mut app)
    );
    // 4. Closed and opened again, the dialog starts at the width it was left at.
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "compare-dialog"))
        .unwrap();
    compare(&mut app, "Second", "cmp-current");
    app.wait_for_id("compare-dialog").unwrap();
    app.wait_idle().unwrap();
    assert!(
        (width(&mut app) - 160.0).abs() < 0.5,
        "reopened at {}",
        width(&mut app)
    );
    // 5. Enter closes the dialog too (`onSubmit={props.onClose}`).
    app.key("Enter", false, false, false).unwrap();
    app.wait_for("Enter closed the dialog", |n| absent(n, "compare-dialog"))
        .unwrap();
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Advanced (P7-03e)
// ---------------------------------------------------------------------------------------------------------------------------------

/// Stages a new file `name` in the repository.
fn stage_new_file(repo: &TempRepo, name: &str) {
    std::fs::write(repo.path().join(name), "staged\n").unwrap();
    git(repo, &["add", name]);
}

/// `revision-grid.test.ts` "Advanced ▸ Create a fixup / squash / amend commit records `fixup!`, `squash!` and `amend!` commits": with a file
/// staged, each of the three rows of Advanced records a commit on top of HEAD whose subject is the clicked commit's subject behind
/// `fixup! `, `squash! ` or `amend! `, takes the staged file into it and leaves nothing staged; the clicked commit itself is untouched.
#[test]
fn rv_24_advanced_records_fixup_squash_and_amend_commits_of_the_clicked_commit() {
    let (repo, _base, second, third) = three_commits();
    let mut app = launch("rv24", &repo);
    wait_for_row(&mut app, "Second");
    let mut head = third;
    for (row, prefix, file) in [
        ("fixup", "fixup! ", "fix.txt"),
        ("squash", "squash! ", "squash.txt"),
        ("amend", "amend! ", "amend.txt"),
    ] {
        stage_new_file(&repo, file);
        submenu(&mut app, "Second", "advanced", row);
        wait_for_git(&repo, &["log", "-1", "--format=%s"], |s| {
            s == format!("{prefix}Second")
        });
        // The new commit sits on the old HEAD, holds the staged file, and nothing is staged any more.
        assert_eq!(
            git(&repo, &["rev-parse", "HEAD~1"]),
            head,
            "{row}: on top of the old HEAD"
        );
        assert_eq!(
            git(&repo, &["show", "--name-only", "--format=", "HEAD"]),
            file,
            "{row}: the staged file is in it"
        );
        assert_eq!(
            git(&repo, &["diff", "--cached", "--name-only"]),
            "",
            "{row}: nothing is left staged"
        );
        head = git(&repo, &["rev-parse", "HEAD"]);
        // The commit it is about is where it was.
        assert_eq!(git(&repo, &["log", "-1", "--format=%s", &second]), "Second");
    }
}

/// `revision-grid.test.ts` "Advanced ▸ Rebase current branch on this commit… opens the rebase dialog": the row opens the Rebase panel with
/// the clicked commit's full id in the branch box; Escape closes it and nothing moved.
#[test]
fn rv_25_advanced_rebase_on_this_commit_opens_the_rebase_panel_with_the_commit_typed() {
    let (repo, base, _second, third) = three_commits();
    let mut app = launch("rv25", &repo);
    submenu(&mut app, "Base", "advanced", "rebase-onto");
    app.wait_for_id("rebase-dialog").unwrap();
    app.wait_for("the commit is typed", |n| says(n, "branch-selector-input", &base))
        .unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the panel closed", |n| absent(n, "rebase-dialog"))
        .unwrap();
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), third);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
}

/// The commit subjects the grid lists, top to bottom.
fn subjects_of(nodes: &[Node]) -> Vec<String> {
    let mut rows: Vec<&Node> = nodes.iter().filter(|n| n.id == "row-commit").collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.iter().filter_map(|n| n.label.clone()).collect()
}

/// Waits until the grid lists exactly the commits in `want`, in any order (the failure names what was awaited).
fn wait_for_subjects(app: &mut App, want: &[&str]) {
    let mut want: Vec<String> = want.iter().map(|s| (*s).to_owned()).collect();
    want.sort();
    app.wait_for(&format!("the grid lists exactly {want:?}"), |n| {
        let mut got = subjects_of(n);
        got.sort();
        got == want
    })
    .unwrap();
}

/// Empties the box `id` (select all, then Backspace: an empty text event inserts nothing, so `replace_text` with "" would leave the text
/// where it is) and checks that it is empty.
fn clear_box(app: &mut App, id: &str) {
    app.click_id(id).unwrap();
    app.key("A", true, false, false).unwrap();
    app.key("Backspace", false, false, false).unwrap();
    app.wait_for(&format!("{id} is empty"), |n| says(n, id, ""))
        .unwrap();
}

/// Waits until the grid lists nothing and then makes sure it stays that way: a grid that is still being read lists nothing too, so the
/// first look alone would also pass while the rows are on their way. Git on this repository answers in milliseconds.
fn wait_for_an_empty_grid(app: &mut App) {
    wait_for_subjects(app, &[]);
    std::thread::sleep(std::time::Duration::from_millis(2000));
    let (nodes, _, _) = app.inspect().unwrap();
    assert_eq!(
        subjects_of(&nodes),
        Vec::<String>::new(),
        "the grid is empty and stays empty"
    );
}

/// Every commit of `filter_repo`, as the grid lists them with no filter set.
const EVERYTHING: [&str; 6] = [
    "Merge feature",
    "Written by other",
    "Feature work",
    "Add b",
    "First",
    "Only on lonely",
];

/// The history `toolbars.test.ts` builds for its filter cases: "First" and "Add b" (b.txt holds `bee`) on main, a branch `feature` with
/// "Feature work" (feat.txt), "Written by other" by and committed by Filter Author, "Merge feature" (a merge commit), and a branch `lonely`
/// with "Only on lonely". main is checked out.
fn filter_repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    repo.commit_file("b.txt", "bee\n", "Add b").unwrap();
    git(&repo, &["checkout", "-q", "-b", "feature"]);
    repo.commit_file("feat.txt", "f\n", "Feature work").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    git(
        &repo,
        &[
            "-c",
            "user.name=Filter Author",
            "-c",
            "user.email=filter@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "--author=Filter Author <filter@example.com>",
            "-m",
            "Written by other",
        ],
    );
    git(
        &repo,
        &["merge", "-q", "--no-ff", "feature", "-m", "Merge feature"],
    );
    git(&repo, &["checkout", "-q", "-b", "lonely"]);
    repo.commit_file("lonely.txt", "l\n", "Only on lonely").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    repo
}

/// Presses the funnel button and chooses `row` (`reset-path`, `reset-all` or `advanced`) of its menu.
fn filter_menu(app: &mut App, row: &str) {
    app.click_id("toolbar-filter-options").unwrap();
    app.wait_for_id(&format!("filter-menu-{row}")).unwrap();
    app.click_id(&format!("filter-menu-{row}")).unwrap();
    app.wait_for("the menu closed", |n| absent(n, &format!("filter-menu-{row}")))
        .unwrap();
}

/// Opens the Advanced filter dialog from the funnel's menu.
fn open_filter(app: &mut App) {
    filter_menu(app, "advanced");
    app.wait_for_id("revision-filter-dialog").unwrap();
}

/// Presses OK and waits for the dialog to close.
fn apply_filter(app: &mut App) {
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "revision-filter-dialog"))
        .unwrap();
}

/// The day `offset` days from today, as `YYYY-MM-DD` (UTC): the original computes "tomorrow" in the test too, so the case does not rot.
fn day_text(offset: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    // Howard Hinnant's civil_from_days.
    let z = now.div_euclid(86_400) + offset + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// `toolbars.test.ts` "Advanced filter… filters by author, message, limit and hides merges; Reset revision filters clears it all": each
/// field narrows the history as git would, Reset revision filters brings every commit back and empties the typed filter text, and the
/// dialog starts with the first box holding the keyboard.
#[test]
fn rv_26_advanced_filter_narrows_by_author_message_limit_and_merges_and_reset_clears_it() {
    let repo = filter_repo();
    let mut app = launch("rv26", &repo);
    wait_for_subjects(&mut app, &EVERYTHING);
    // The filter field's own text is emptied by OK, as `textFilter: ""` does.
    app.click_id("toolbar-search").unwrap();
    app.call("ui.text", json!({ "text": "typed" })).unwrap();
    app.wait_for("the text is in the field", |n| says(n, "toolbar-search", "typed"))
        .unwrap();
    // Author: only the commit Filter Author wrote.
    open_filter(&mut app);
    app.wait_for("the first box has the keyboard", |n| {
        n.iter().any(|x| x.id == "filter-since" && x.focused)
    })
    .unwrap();
    replace_text(&mut app, "filter-author", "Filter Author");
    apply_filter(&mut app);
    wait_for_subjects(&mut app, &["Written by other"]);
    assert_eq!(
        label_of(&mut app, "toolbar-search").unwrap_or_default(),
        "",
        "OK empties the typed text"
    );
    // Reset revision filters: every commit is back, and what git answers for the same question agrees.
    filter_menu(&mut app, "reset-all");
    wait_for_subjects(&mut app, &EVERYTHING);
    // Message: git's --grep is case sensitive, so only "Feature work" matches "Feature" ("Merge feature" does not).
    open_filter(&mut app);
    replace_text(&mut app, "filter-message", "Feature");
    apply_filter(&mut app);
    wait_for_subjects(&mut app, &["Feature work"]);
    filter_menu(&mut app, "reset-all");
    wait_for_subjects(&mut app, &EVERYTHING);
    // Limit: the page is two commits long.
    open_filter(&mut app);
    replace_text(&mut app, "filter-limit", "2");
    apply_filter(&mut app);
    app.wait_for("two commits", |n| subjects_of(n).len() == 2)
        .unwrap();
    filter_menu(&mut app, "reset-all");
    wait_for_subjects(&mut app, &EVERYTHING);
    // Hide merge commits: the merge goes, everything else stays.
    open_filter(&mut app);
    app.click_id("filter-hide-merges").unwrap();
    apply_filter(&mut app);
    let without_merge: Vec<&str> = EVERYTHING
        .iter()
        .copied()
        .filter(|s| *s != "Merge feature")
        .collect();
    wait_for_subjects(&mut app, &without_merge);
    // Reset brings it back and switches the field's text off too.
    app.click_id("toolbar-search").unwrap();
    app.call("ui.text", json!({ "text": "again" })).unwrap();
    filter_menu(&mut app, "reset-all");
    wait_for_subjects(&mut app, &EVERYTHING);
    assert_eq!(label_of(&mut app, "toolbar-search").unwrap_or_default(), "");
}

/// `toolbars.test.ts` "Advanced filter… also filters by diff, path, committer, dates and a branch list; Cancel changes nothing": the other
/// fields, Reset path filter (only the path), a day window that holds the commit and one that does not, and Cancel.
#[test]
fn rv_27_advanced_filter_narrows_by_diff_path_committer_dates_and_branches_and_cancel_changes_nothing() {
    let repo = filter_repo();
    let mut app = launch("rv27", &repo);
    wait_for_subjects(&mut app, &EVERYTHING);
    // Diff contains: only "Add b" added `bee`.
    open_filter(&mut app);
    replace_text(&mut app, "filter-diff", "bee");
    apply_filter(&mut app);
    wait_for_subjects(&mut app, &["Add b"]);
    filter_menu(&mut app, "reset-all");
    wait_for_subjects(&mut app, &EVERYTHING);
    // Path (with merges hidden too): what git lists for the path, which has no "Add b"; Reset path filter brings the other commits back
    // and nothing else changes, so the merge stays hidden.
    open_filter(&mut app);
    replace_text(&mut app, "filter-path", "feat.txt");
    app.click_id("filter-hide-merges").unwrap();
    apply_filter(&mut app);
    let for_path = git(
        &repo,
        &["log", "--all", "--no-merges", "--format=%s", "--", "feat.txt"],
    );
    let for_path: Vec<&str> = for_path.lines().collect();
    assert!(
        !for_path.contains(&"Add b"),
        "the fixture: git has no 'Add b' for that path"
    );
    wait_for_subjects(&mut app, &for_path);
    filter_menu(&mut app, "reset-path");
    let without_merge: Vec<&str> = EVERYTHING
        .iter()
        .copied()
        .filter(|s| *s != "Merge feature")
        .collect();
    wait_for_subjects(&mut app, &without_merge);
    filter_menu(&mut app, "reset-all");
    wait_for_subjects(&mut app, &EVERYTHING);
    // Committer and a window of days around today: only the commit Filter Author committed.
    open_filter(&mut app);
    replace_text(&mut app, "filter-committer", "Filter Author");
    replace_text(&mut app, "filter-since", "2000-01-01");
    replace_text(&mut app, "filter-until", &day_text(1));
    apply_filter(&mut app);
    wait_for_subjects(&mut app, &["Written by other"]);
    // The dialog opens on what the filter holds.
    open_filter(&mut app);
    assert_eq!(
        label_of(&mut app, "filter-committer").as_deref(),
        Some("Filter Author")
    );
    assert_eq!(label_of(&mut app, "filter-since").as_deref(), Some("2000-01-01"));
    assert_eq!(label_of(&mut app, "filter-until"), Some(day_text(1)));
    // A window that ended in 2000 holds nothing, and one that starts tomorrow holds nothing either.
    clear_box(&mut app, "filter-since");
    replace_text(&mut app, "filter-until", "2000-01-02");
    apply_filter(&mut app);
    wait_for_an_empty_grid(&mut app);
    open_filter(&mut app);
    clear_box(&mut app, "filter-until");
    replace_text(&mut app, "filter-since", &day_text(1));
    apply_filter(&mut app);
    wait_for_an_empty_grid(&mut app);
    filter_menu(&mut app, "reset-all");
    wait_for_subjects(&mut app, &EVERYTHING);
    // Branches: the history of `feature` only, as git lists it.
    open_filter(&mut app);
    replace_text(&mut app, "filter-branches", "feature");
    apply_filter(&mut app);
    let of_feature = git(&repo, &["log", "--format=%s", "feature"]);
    let of_feature: Vec<&str> = of_feature.lines().collect();
    wait_for_subjects(&mut app, &of_feature);
    filter_menu(&mut app, "reset-all");
    wait_for_subjects(&mut app, &EVERYTHING);
    // Cancel: a typed author is dropped, the grid is as it was, and the dialog opens empty again.
    open_filter(&mut app);
    replace_text(&mut app, "filter-author", "Filter Author");
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "revision-filter-dialog"))
        .unwrap();
    wait_for_subjects(&mut app, &EVERYTHING);
    open_filter(&mut app);
    assert_eq!(label_of(&mut app, "filter-author").unwrap_or_default(), "");
}

/// `toolbars.test.ts` "the 'current branch only' option in the advanced filter matches the scope menu": ticking it hides a side branch's
/// own commits; the dialog then opens with it ticked, and unticking it brings them back.
#[test]
fn rv_28_current_branch_only_hides_the_side_branch_and_unticking_it_brings_it_back() {
    let repo = filter_repo();
    let mut app = launch("rv28", &repo);
    wait_for_subjects(&mut app, &EVERYTHING);
    open_filter(&mut app);
    app.click_id("filter-current-only").unwrap();
    apply_filter(&mut app);
    let without_lonely: Vec<&str> = EVERYTHING
        .iter()
        .copied()
        .filter(|s| *s != "Only on lonely")
        .collect();
    wait_for_subjects(&mut app, &without_lonely);
    // It starts ticked: one press unticks it (a box that started empty would be ticked by the same press, and the grid would not change).
    open_filter(&mut app);
    app.click_id("filter-current-only").unwrap();
    apply_filter(&mut app);
    wait_for_subjects(&mut app, &EVERYTHING);
}

/// The dialog's layout from its CSS (`.ui-dialog-sheet`: a 24 px box under an 11 px caption 4 px above it, 12 px between the blocks, the
/// body 418 px wide inside a 460 px sheet): the nine boxes and the four check boxes are where the CSS puts them.
#[test]
fn rv_29_the_dialog_lays_out_nine_boxes_and_four_check_boxes_as_the_css_does() {
    let repo = filter_repo();
    let mut app = launch("rv29", &repo);
    open_filter(&mut app);
    let (nodes, _, _) = app.inspect().unwrap();
    let rect = |id: &str| nodes.iter().find(|n| n.id == id).unwrap().rect;
    let sheet = rect("revision-filter-dialog");
    let sheet_width = sheet[2] - sheet[0];
    assert!(
        (sheet_width - 460.0).abs() < 0.6,
        "the sheet is 460 px wide, it is {sheet_width}"
    );
    let boxes = [
        "filter-since",
        "filter-until",
        "filter-author",
        "filter-committer",
        "filter-message",
        "filter-diff",
        "filter-limit",
        "filter-path",
        "filter-branches",
    ];
    for id in boxes {
        let r = rect(id);
        let (width, height) = (r[2] - r[0], r[3] - r[1]);
        assert!((width - 418.0).abs() < 0.6, "{id} is 418 px wide, it is {width}");
        assert!((height - 24.0).abs() < 0.6, "{id} is 24 px high, it is {height}");
        assert!(
            (r[0] - (sheet[0] + 21.0)).abs() < 0.6,
            "{id} starts 21 px inside the sheet (border and padding)"
        );
    }
    // A caption (14.85) + 4 + a box (24), then the 12 px gap between blocks.
    for pair in boxes.windows(2) {
        let pitch = rect(pair[1])[1] - rect(pair[0])[1];
        assert!(
            (pitch - 54.85).abs() < 0.6,
            "{} to {} is 54.85 px, it is {pitch}",
            pair[0],
            pair[1]
        );
    }
    // The check boxes follow, a 17.55 px line and 12 px apart.
    let checks = [
        "filter-reflog",
        "filter-current-only",
        "filter-first-parent",
        "filter-hide-merges",
    ];
    for pair in checks.windows(2) {
        let pitch = rect(pair[1])[1] - rect(pair[0])[1];
        assert!(
            (pitch - 29.55).abs() < 0.6,
            "{} to {} is 29.55 px, it is {pitch}",
            pair[0],
            pair[1]
        );
    }
    let gap = rect(checks[0])[1] - rect("filter-branches")[3];
    assert!(
        (gap - 12.0).abs() < 0.6,
        "the first check box is 12 px under the last box, it is {gap}"
    );
    // The dialog fits the window.
    assert!(
        sheet[1] >= 0.0 && sheet[3] <= WINDOW.1,
        "the sheet {sheet:?} is inside the window"
    );
}

/// What the open Copy to clipboard submenu lists: the id and the label of each row, top to bottom.
fn copy_rows(nodes: &[Node]) -> Vec<(String, String)> {
    let mut rows: Vec<&Node> = nodes
        .iter()
        .filter(|n| n.id.starts_with("grid-menu-copy-"))
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.iter()
        .map(|n| (n.id.clone(), n.label.clone().unwrap_or_default()))
        .collect()
}

/// `revision-grid.test.ts` has no case for it, the spec is `grid-context-menu.ts` `copy`: the grid menu opens with "Copy to clipboard ▸",
/// whose rows are the six texts of the commit and, after a rule, one row per ref on it (the branch and the tag here, not the stash); it is
/// there for several selected commits too. No row is pressed: it would replace the clipboard of the person running the test (what a row
/// copies is proven by unit tests, the press itself is NOT VERIFIED in the window).
#[test]
fn rv_30_copy_to_clipboard_lists_the_six_texts_and_the_refs_of_the_commit() {
    let (repo, _base, second, _third) = three_commits();
    git(&repo, &["tag", "v1", &second]);
    git(&repo, &["branch", "side", &second]);
    let mut app = launch("rv30", &repo);
    wait_for_row(&mut app, "Second");
    // The refs arrive a moment after the rows: open the submenu until the ref rows are in it.
    let mut rows = Vec::new();
    for _ in 0..20 {
        app.right_click_id_with_label("row-commit", "Second").unwrap();
        app.wait_for_id("grid-menu").unwrap();
        // The first row of the menu is the Copy row, and its rows are not listed until it is pressed.
        let (nodes, _, _) = app.inspect().unwrap();
        assert!(absent(&nodes, "grid-menu-copy-hash"), "the submenu starts closed");
        app.click_id("grid-menu-copy").unwrap();
        app.wait_for_id("grid-menu-copy-hash").unwrap();
        rows = copy_rows(&app.inspect().unwrap().0);
        app.key("Escape", false, false, false).unwrap();
        app.wait_for("the menu closed", |n| absent(n, "grid-menu"))
            .unwrap();
        if rows.len() == 8 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let want: Vec<(&str, &str)> = vec![
        ("grid-menu-copy-hash", "Commit hash"),
        ("grid-menu-copy-short", "Short commit hash"),
        ("grid-menu-copy-subject", "Message (first line)"),
        ("grid-menu-copy-message", "Message (full)"),
        ("grid-menu-copy-author", "Author"),
        ("grid-menu-copy-date", "Date"),
        ("grid-menu-copy-ref-refs/heads/side", "side"),
        ("grid-menu-copy-ref-refs/tags/v1", "v1"),
    ];
    let got: Vec<(&str, &str)> = rows.iter().map(|(i, l)| (i.as_str(), l.as_str())).collect();
    assert_eq!(got, want);
    // Several selected commits: the row is there too.
    app.click_id_with_label("row-commit", "Third").unwrap();
    human_pause();
    app.click_id_with_label_holding("row-commit", "Second", true, false)
        .unwrap();
    app.right_click_id_with_label("row-commit", "Second").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    assert!(
        enabled(&app.inspect().unwrap().0, "grid-menu-copy"),
        "Copy to clipboard is offered for two commits"
    );
}

/// `revision-grid.test.ts`: going to a commit older than the loaded page loads as much as it takes; one the filter leaves out says so.
#[test]
fn rv_31_go_to_a_commit_beyond_the_loaded_page() {
    let repo = TempRepo::in_folder("deep").unwrap();
    repo.commit_file("a.txt", "a\n", "Root").unwrap();
    let root = git(&repo, &["rev-parse", "HEAD"]);
    // 1 200 commits on top of the first, written by one git process.
    let branch = git(&repo, &["symbolic-ref", "HEAD"]);
    let mut stream = String::new();
    for n in 1..=1200 {
        let message = format!("Commit {n}");
        let time = 1_800_000_000 + n;
        stream += &format!(
            "commit {branch}\ncommitter T <t@example.com> {time} +0000\ndata {}\n{message}\n",
            message.len()
        );
        if n == 1 {
            stream += &format!("from {root}\n");
        }
        stream.push('\n');
    }
    let file = temp_dir("deep-stream").unwrap().join("stream");
    std::fs::write(&file, stream).unwrap();
    let import = format!("alias.load=!git fast-import --quiet < '{}'", file.display());
    git(&repo, &["-c", &import, "load"]);
    let mut app = launch("rd31", &repo);
    // 1. The first commit is row 1 201: it is loaded, selected and shown.
    let go = |app: &mut App, from: &str, text: &str| {
        open_go_to(app, from);
        app.type_into("go-to-expression", text).unwrap();
        app.wait_for("Go is on", |n| enabled(n, "dialog-ok")).unwrap();
        app.click_id("dialog-ok").unwrap();
    };
    go(&mut app, "Commit 1200", &root);
    app.wait_for("the first commit's row", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("Root"))
    })
    .unwrap();
    // 2. A commit that no branch holds is not in the list: the notice says so.
    let tree = git(&repo, &["rev-parse", "HEAD^{tree}"]);
    let loose = git(&repo, &["commit-tree", &tree, "-m", "Loose"]);
    go(&mut app, "Root", &loose);
    app.wait_for("the notice", |n| {
        n.iter().any(|x| {
            x.id == "toast"
                && x.label.as_deref() == Some("That revision is not in the list with the current filter.")
        })
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// `grid-context-menu.ts` "Select in left panel": the closed folder of the branch opens; a commit without a ref has no such row.
#[test]
fn rv_32_select_in_left_panel_opens_the_folders_of_the_branch() {
    let repo = TempRepo::in_folder("reveal").unwrap();
    repo.commit_file("a.txt", "a\n", "First").unwrap();
    repo.commit_file("a.txt", "b\n", "Second").unwrap();
    git(&repo, &["checkout", "-q", "-b", "team/deep/topic"]);
    repo.commit_file("a.txt", "c\n", "Third").unwrap();
    git(&repo, &["checkout", "-q", "-"]);
    let mut app = launch("rd32", &repo);
    assert!(absent(&app.inspect().unwrap().0, "branch:team/deep/topic"));
    app.right_click_id_with_label("row-commit", "First").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    assert!(absent(&app.inspect().unwrap().0, "grid-menu-select-in-panel"));
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("closed", |n| absent(n, "grid-menu")).unwrap();
    app.right_click_id_with_label("row-commit", "Third").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id("grid-menu-select-in-panel").unwrap();
    app.wait_for_id("branch:team/deep/topic").unwrap();
    assert!(app.quit().unwrap());
}
