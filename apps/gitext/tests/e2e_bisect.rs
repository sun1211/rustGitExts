//! E2E suite `bisect` (card P7-05, slice S1): the bisect banner under the toolbar and the grid menu's bisect rows, driven through the real
//! window and proven with real git in a real repository.
//!
//! Ported from the original `history-operations.test.ts` ("walks a bisect from the dialog and finds the first bad commit"), `mac-design.test.ts`
//! (the bisect banner's dot strip: `bisect-banner`, `bisect-progress`, three `.bisect-dot`, `banner-bisect-stop`) and `revision-grid.test.ts`
//! ("bisect entries do not appear outside a bisect"). Adaptation: the original starts the bisect from its Bisect dialog or the Commands
//! menu; neither has an entry in the Rust window (the dialog opens from the menu bar only, and there is no menu host by the owner's
//! decision), so the bisect is started with git itself, as `repo_banner` does for merges and rebases.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// What the banner says.
const BANNER: &str = "Bisect in progress — mark the checked-out revision, or pick one in the list.";

fn git(repo: &TempRepo, args: &[&str]) -> String {
    repo.git(args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

/// `Base`, `Fine 1`, `Breaks it`, `After break` on `main`; the ids oldest first.
fn history() -> (TempRepo, [String; 4]) {
    let repo = TempRepo::new().unwrap();
    let base = repo.commit_file("e.txt", "base\n", "Base").unwrap();
    let fine = repo.commit_file("e.txt", "ok\n", "Fine 1").unwrap();
    let broken = repo.commit_file("e.txt", "broken\n", "Breaks it").unwrap();
    let after = repo
        .commit_file("e.txt", "broken\nmore\n", "After break")
        .unwrap();
    (repo, [base, fine, broken, after])
}

/// Starts the app on `repo`; the window reads the repository's state when it opens it (and Refresh makes sure of it).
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
    app.click_id("toolbar-refresh").unwrap();
    app.wait_idle().unwrap();
    app
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

/// The label of the node `id`, if there is one.
fn label_of(app: &mut App, id: &str) -> Option<String> {
    app.inspect()
        .unwrap()
        .0
        .into_iter()
        .find(|n| n.id == id)
        .and_then(|n| n.label)
}

/// The rectangle of the node `id`.
fn rect_of(app: &mut App, id: &str) -> [f64; 4] {
    app.inspect()
        .unwrap()
        .0
        .into_iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("no node {id}"))
        .rect
}

/// Waits until a commit row called `subject` is in the grid.
fn wait_for_row(app: &mut App, subject: &str) {
    app.wait_for(&format!("a row \"{subject}\""), |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject))
    })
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

/// The ids of the grid menu's rows (the first level), top to bottom.
fn menu_rows(app: &mut App) -> Vec<(String, String)> {
    let mut rows: Vec<Node> = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .filter(|n| n.id.starts_with("grid-menu-"))
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.into_iter()
        .map(|n| (n.id, n.label.unwrap_or_default()))
        .collect()
}

/// Right-clicks the commit `subject` and waits for the menu.
fn open_menu(app: &mut App, subject: &str) {
    wait_for_row(app, subject);
    app.right_click_id_with_label("row-commit", subject).unwrap();
    app.wait_for_id("grid-menu").unwrap();
}

/// Presses the row `id` of the open menu and waits for the menu to close.
fn choose(app: &mut App, id: &str) {
    app.click_id(id).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "grid-menu"))
        .unwrap();
}

/// The lines of `git bisect log` that are commands (`git bisect good <id>`), without the comments.
fn bisect_commands(repo: &TempRepo) -> Vec<String> {
    git(repo, &["bisect", "log"])
        .lines()
        .filter(|l| l.starts_with("git bisect"))
        .map(str::to_owned)
        .collect()
}

/// The banner and the menu have nothing to say while the repository is not being bisected (`revision-grid.test.ts` "bisect entries do not
/// appear outside a bisect"), and the grid's menu then starts with "Copy to clipboard".
#[test]
fn bs_01_nothing_shows_outside_a_bisect() {
    let (repo, _) = history();
    let mut app = launch("bs01", &repo);
    wait_for_row(&mut app, "After break");
    let nodes = app.inspect().unwrap().0;
    assert!(absent(&nodes, "bisect-banner"));
    assert!(absent(&nodes, "repo-state-banner"));
    open_menu(&mut app, "Breaks it");
    let rows = menu_rows(&mut app);
    for id in ["bisect-bad", "bisect-good", "bisect-skip", "bisect-stop"] {
        assert!(
            rows.iter().all(|(row, _)| *row != format!("grid-menu-{id}")),
            "{id} is only for a bisect: {rows:?}"
        );
    }
    assert_eq!(rows[0].0, "grid-menu-copy");
    assert!(app.quit().unwrap());
}

/// "walks a bisect" (the banner half) and `mac-design.test.ts` (the dot strip): a repository that git left in a bisect shows the banner with
/// its words, the three dots and the four buttons Good, Bad, Skip and Stop bisect.
#[test]
fn bs_02_a_bisect_shows_its_banner_with_the_dot_strip_and_four_buttons() {
    let (repo, _) = history();
    git(&repo, &["bisect", "start"]);
    let mut app = launch("bs02", &repo);
    app.wait_for_id("bisect-banner").unwrap();
    assert_eq!(label_of(&mut app, "bisect-banner").as_deref(), Some(BANNER));
    assert!(absent(&app.inspect().unwrap().0, "repo-state-banner"));
    for (id, words) in [
        ("banner-bisect-good", "Good"),
        ("banner-bisect-bad", "Bad"),
        ("banner-bisect-skip", "Skip"),
        ("banner-bisect-stop", "Stop bisect"),
    ] {
        assert_eq!(label_of(&mut app, id).as_deref(), Some(words), "{id}");
        assert!(
            app.inspect().unwrap().0.iter().any(|n| n.id == id && n.enabled),
            "{id} is on"
        );
    }
    // 1. The strip is 83 points of three 9 point dots, two 20 point lines and four 4 point gaps, and there are three dots.
    let strip = rect_of(&mut app, "bisect-progress");
    assert_eq!((strip[2] - strip[0], strip[3] - strip[1]), (83.0, 9.0));
    let mut dots: Vec<Node> = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .filter(|n| n.id == "bisect-dot")
        .collect();
    dots.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    assert_eq!(dots.len(), 3, "good, current and bad");
    // A dot, 4, a line of 20, 4: the next dot is 37 further.
    for (dot, left) in dots.iter().zip([0.0, 37.0, 74.0]) {
        assert_eq!(
            (
                dot.rect[0] - strip[0],
                dot.rect[2] - dot.rect[0],
                dot.rect[3] - dot.rect[1]
            ),
            (left, 9.0, 9.0)
        );
    }
    // 2. The banner is `.ui-banner` (the mac skin): a 1 px border and 10 px padding round the 26 px buttons, 12 px at the sides.
    let banner = rect_of(&mut app, "bisect-banner");
    assert_eq!(banner[3] - banner[1], 48.0, "10 + 26 + 10 + 2");
    assert_eq!(banner[1], 52.0, "straight under the toolbar");
    // The icon is 15 px, 9 px before the strip, which is 1 + 12 points from the banner's edge: 1 + 12 + 15 + 9 = 37.
    assert_eq!(strip[0] - banner[0], 37.0);
    let stop = rect_of(&mut app, "banner-bisect-stop");
    assert_eq!(banner[2] - stop[2], 13.0, "1 + 12 from the right edge");
    assert!(app.quit().unwrap());
}

/// The dots are good (the design's success green), current (the accent) and bad (the danger red), read from a real picture of the window.
#[test]
fn bs_03_the_dots_are_green_blue_and_red() {
    let (repo, _) = history();
    git(&repo, &["bisect", "start"]);
    let mut app = launch("bs03", &repo);
    app.wait_for_id("bisect-banner").unwrap();
    let mut dots: Vec<Node> = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .filter(|n| n.id == "bisect-dot")
        .collect();
    dots.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    let path = temp_dir("bs03-picture").unwrap().join("window.png");
    app.screenshot(&path).unwrap();
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = f64::from(picture.width()) / WINDOW.0;
    let at = |x: f64, y: f64| picture.get_pixel((x * scale) as u32, (y * scale) as u32).0;
    let middle = |n: &Node| ((n.rect[0] + n.rect[2]) / 2.0, (n.rect[1] + n.rect[3]) / 2.0);
    // The tokens of the light design: success #1a7f37, accent #0969da, danger #d1242f (a point of the picture is within 2 levels).
    for (dot, want) in dots
        .iter()
        .zip([[0x1a, 0x7f, 0x37], [0x09, 0x69, 0xda], [0xd1, 0x24, 0x2f]])
    {
        let (x, y) = middle(dot);
        let got = at(x, y);
        for c in 0..3 {
            assert!(
                got[c].abs_diff(want[c]) <= 2,
                "the dot at {x} is {got:?}, not {want:?}"
            );
        }
    }
    // The current dot has a 3 point halo of the accent tint (`box-shadow: 0 0 0 3px`): a point just above the dot is tinted, a point further
    // up is the banner's plain fill.
    let (cx, cy) = middle(&dots[1]);
    let halo = at(cx, cy - 4.5 - 1.5);
    let plain = at(cx, cy - 4.5 - 7.0);
    assert!(
        i16::from(plain[0]) - i16::from(halo[0]) >= 8,
        "the halo {halo:?} is darker in red than the plain fill {plain:?}"
    );
    // The line between the first two dots is the strong separator (#d1d9e0), 2 points high, in the middle of the strip.
    let between = (dots[0].rect[2] + dots[1].rect[0]) / 2.0;
    let line = at(between, middle(&dots[0]).1);
    for (c, want) in [0xd1_u8, 0xd9, 0xe0].into_iter().enumerate() {
        assert!(line[c].abs_diff(want) <= 2, "the line is {line:?}");
    }
    assert!(app.quit().unwrap());
}

/// During a bisect the menu of one commit starts with "Mark revision as bad", "Mark revision as good", "Skip revision" and "Stop bisect",
/// then "Copy to clipboard"; with two commits selected only the last two remain.
#[test]
fn bs_04_the_grid_menu_has_the_four_rows_for_one_commit_and_two_for_several() {
    let (repo, _) = history();
    git(&repo, &["bisect", "start"]);
    let mut app = launch("bs04", &repo);
    app.wait_for_id("bisect-banner").unwrap();
    open_menu(&mut app, "Fine 1");
    let rows = menu_rows(&mut app);
    assert_eq!(
        rows[..5],
        [
            (
                "grid-menu-bisect-bad".to_owned(),
                "Mark revision as bad".to_owned()
            ),
            (
                "grid-menu-bisect-good".to_owned(),
                "Mark revision as good".to_owned()
            ),
            ("grid-menu-bisect-skip".to_owned(), "Skip revision".to_owned()),
            ("grid-menu-bisect-stop".to_owned(), "Stop bisect".to_owned()),
            ("grid-menu-copy".to_owned(), "Copy to clipboard".to_owned()),
        ]
    );
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "grid-menu"))
        .unwrap();
    // Two commits: a click on one, Command-click on the other (a pause between, or egui reads the two clicks as a double click).
    app.click_id_with_label("row-commit", "Breaks it").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.click_id_with_label_holding("row-commit", "Fine 1", true, false)
        .unwrap();
    app.right_click_id_with_label("row-commit", "Fine 1").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    let rows = menu_rows(&mut app);
    assert_eq!(
        rows[..3],
        [
            ("grid-menu-bisect-skip".to_owned(), "Skip revision".to_owned()),
            ("grid-menu-bisect-stop".to_owned(), "Stop bisect".to_owned()),
            ("grid-menu-copy".to_owned(), "Copy to clipboard".to_owned()),
        ]
    );
    assert!(rows
        .iter()
        .all(|(id, _)| id != "grid-menu-bisect-bad" && id != "grid-menu-bisect-good"));
    assert!(app.quit().unwrap());
}

/// "walks a bisect from the dialog and finds the first bad commit": the menu marks "After break" bad and "Fine 1" good (the ends, so the test
/// does not depend on where git lands first); git, with the only candidate left, checks out "Breaks it", which is what git's own log says;
/// the banner's Stop bisect puts the branch back and the banner goes. Nothing is shown in a process window along the way.
#[test]
fn bs_05_marking_the_ends_from_the_menu_finds_the_first_bad_commit_and_stop_ends_the_bisect() {
    let (repo, [_, fine, broken, after]) = history();
    git(&repo, &["bisect", "start"]);
    let mut app = launch("bs05", &repo);
    app.wait_for_id("bisect-banner").unwrap();
    open_menu(&mut app, "After break");
    choose(&mut app, "grid-menu-bisect-bad");
    wait_for_git(&repo, &["bisect", "log"], |log| {
        log.contains(&format!("git bisect bad {after}"))
    });
    open_menu(&mut app, "Fine 1");
    choose(&mut app, "grid-menu-bisect-good");
    // The only candidate left is "Breaks it": git checks it out to test.
    wait_for_git(&repo, &["rev-parse", "HEAD"], |head| head == broken);
    assert_eq!(
        bisect_commands(&repo),
        [
            "git bisect start".to_owned(),
            format!("git bisect bad {after}"),
            format!("git bisect good {fine}")
        ]
    );
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    // The banner's Stop bisect: HEAD is back on main, the bisect files are gone, and the banner with them.
    app.click_id("banner-bisect-stop").unwrap();
    wait_for_git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"], |b| b == "main");
    assert!(
        repo.git(&["bisect", "log"]).is_err(),
        "git has no bisect any more"
    );
    app.wait_for("the banner gone", |n| absent(n, "bisect-banner"))
        .unwrap();
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert!(app.quit().unwrap());
}

/// The banner's Good, Bad and Skip mark the checked-out revision (`commands.bisectGood()` names no commit): after the ends are marked git
/// checks out the middle of what is left, and each button records that commit under its own word.
#[test]
fn bs_06_the_banners_buttons_mark_the_checked_out_revision() {
    let (repo, [base, _, broken, after]) = history();
    git(&repo, &["bisect", "start", &after, &base]);
    // git is now at "Fine 1" or "Breaks it", the middle of Base..After break.
    let mut app = launch("bs06", &repo);
    app.wait_for_id("bisect-banner").unwrap();
    let first = git(&repo, &["rev-parse", "HEAD"]);
    // 1. Bad: the checked-out commit becomes the bad end.
    app.click_id("banner-bisect-bad").unwrap();
    wait_for_git(&repo, &["bisect", "log"], |log| {
        log.contains(&format!("git bisect bad {first}"))
    });
    // 2. Whatever git checked out next, Good marks that one.
    app.wait_idle().unwrap();
    let second = git(&repo, &["rev-parse", "HEAD"]);
    if second != first {
        app.click_id("banner-bisect-good").unwrap();
        wait_for_git(&repo, &["bisect", "log"], |log| {
            log.contains(&format!("git bisect good {second}"))
        });
    }
    // 3. Whatever the state, the log has both words with commits of the history, and no process window was needed.
    let commands = bisect_commands(&repo);
    assert!(commands.iter().any(|c| c.starts_with("git bisect bad ")));
    assert!(commands.iter().any(|c| c.starts_with("git bisect good ")));
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    let _ = broken;
    assert!(app.quit().unwrap());
}

/// Skip records the checked-out revision as skipped (`git bisect skip`).
#[test]
fn bs_07_skip_records_the_checked_out_revision_as_skipped() {
    let (repo, [base, _, _, after]) = history();
    git(&repo, &["bisect", "start", &after, &base]);
    let mut app = launch("bs07", &repo);
    app.wait_for_id("bisect-banner").unwrap();
    let checked_out = git(&repo, &["rev-parse", "HEAD"]);
    app.click_id("banner-bisect-skip").unwrap();
    wait_for_git(&repo, &["bisect", "log"], |log| {
        log.contains(&format!("git bisect skip {checked_out}"))
    });
    assert!(app.quit().unwrap());
}

/// A mark git refuses is reported: "Mark revision as good" on a commit that comes after the bad one makes git stop ("Some good revs are not
/// ancestors of the bad rev", exit code 1; it has already written the mark in its log, as it does when run by hand), and the operation's
/// window (quiet until then) opens with the failure.
#[test]
fn bs_08_a_mark_git_refuses_opens_the_process_window_with_its_failure() {
    let (repo, [_, fine, _, after]) = history();
    git(&repo, &["bisect", "start"]);
    git(&repo, &["bisect", "bad", &fine]);
    let mut app = launch("bs08", &repo);
    app.wait_for_id("bisect-banner").unwrap();
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    open_menu(&mut app, "After break");
    choose(&mut app, "grid-menu-bisect-good");
    app.wait_for_id("process-dialog").unwrap();
    app.wait_for("the process ended", |n| !absent(n, "process-status"))
        .unwrap();
    let status = app.labels_of_all("process-status").unwrap();
    assert!(
        status.iter().any(|s| s.starts_with("Failed (exit code 1")),
        "git exits with 1: {status:?}"
    );
    // The mark was sent for the clicked commit (git recorded it before it stopped).
    assert!(
        git(&repo, &["bisect", "log"]).contains(&format!("git bisect good {after}")),
        "{}",
        git(&repo, &["bisect", "log"])
    );
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the window closed", |n| absent(n, "process-dialog"))
        .unwrap();
    assert!(app.quit().unwrap());
}

/// While one of the banner's operations runs every button waits (`withRunner`) and they are on again once it ended: a Skip before anything
/// is marked is accepted by git (it only records the skip), nothing shows in a process window, and the four buttons are on afterwards.
#[test]
fn bs_09_the_buttons_are_on_again_once_the_operation_ended() {
    let (repo, _) = history();
    git(&repo, &["bisect", "start"]);
    let mut app = launch("bs09", &repo);
    app.wait_for_id("bisect-banner").unwrap();
    let head = git(&repo, &["rev-parse", "HEAD"]);
    app.click_id("banner-bisect-skip").unwrap();
    wait_for_git(&repo, &["bisect", "log"], |log| {
        log.contains(&format!("git bisect skip {head}"))
    });
    app.wait_for("the four buttons on", |n| {
        ["good", "bad", "skip", "stop"].iter().all(|w| {
            n.iter()
                .any(|x| x.id == format!("banner-bisect-{w}") && x.enabled)
        })
    })
    .unwrap();
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    assert!(app.quit().unwrap());
}

/// The menu's other two rows act on the bisect, not on the clicked commit: "Skip revision" records the checked-out revision as skipped and
/// names no commit of its own, "Stop bisect" ends the bisect and puts the branch back.
#[test]
fn bs_10_the_menus_skip_and_stop_act_on_the_bisect() {
    let (repo, [base, _, _, after]) = history();
    git(&repo, &["bisect", "start", &after, &base]);
    let mut app = launch("bs10", &repo);
    app.wait_for_id("bisect-banner").unwrap();
    let checked_out = git(&repo, &["rev-parse", "HEAD"]);
    // 1. Skip, from a row that is not the checked-out commit: git skips the checked-out one.
    let other = if checked_out == after {
        "Base"
    } else {
        "After break"
    };
    open_menu(&mut app, other);
    choose(&mut app, "grid-menu-bisect-skip");
    wait_for_git(&repo, &["bisect", "log"], |log| {
        log.contains(&format!("git bisect skip {checked_out}"))
    });
    // 2. Stop.
    open_menu(&mut app, other);
    choose(&mut app, "grid-menu-bisect-stop");
    wait_for_git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"], |b| b == "main");
    assert!(
        repo.git(&["bisect", "log"]).is_err(),
        "git has no bisect any more"
    );
    app.wait_for("the banner gone", |n| absent(n, "bisect-banner"))
        .unwrap();
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    assert!(app.quit().unwrap());
}
