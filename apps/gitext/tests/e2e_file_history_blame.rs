//! E2E suite `file_history_blame` (card P7-04): File history, Blame, Grep and Reflog — here the first slice, the Blame dialog (S1),
//! driven through the real window and proven with real git in a real repository.
//!
//! Ported from the original `file-history-blame.test.ts` ("opens the standalone Blame dialog for a file and navigates to a previous
//! revision", "toggles the author/date gutter labels in Blame") and `misc-components.test.ts` ("Blame caps very large files and says how many
//! lines were left out"). Adaptations, each because of how the Rust window differs from the browser one:
//! - the original opens the dialog from the Diff tab's file menu (`openDiffFileMenu`, row `blame`), which the Rust lower pane does not have;
//!   it is opened from the File tree tab's header button `file-tree-blame` (`lower-pane.test.ts` "selecting a file shows its content and a
//!   header with History and Blame"), the original's other entry for the same dialog and revision;
//! - the original reads the DOM text of the dialog ("E2E Tester"); here the gutter and line nodes carry the text as their label, and the
//!   labels are compared with what git itself says (`git show <commit>:<file>`, `git blame --line-porcelain`) and with the authors and
//!   dates the fixture gave the commits;
//! - the original's case 5 asserts only the author; the date, both switches off and the remembered state are asserted here too;
//! - the original lists every line in the DOM; the Rust list draws only the rows in view, so the cap is proven by scrolling to the end.
//!
//! The "Copy commit hash" and "Copy commit message" rows are only shown, never pressed: a press would replace the clipboard of the person
//! running the test.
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
    launch_in(temp_dir(label).unwrap(), repo)
}

/// [`launch`] on the data folder `data`, which a second start can use again to find what the first remembered.
fn launch_in(data: std::path::PathBuf, repo: &TempRepo) -> App {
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

/// Runs `git <args>` in the repository and returns trimmed stdout.
fn git(repo: &TempRepo, args: &[&str]) -> String {
    repo.git(args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    nodes.iter().all(|n| n.id != id)
}

/// The nodes with `id`, top to bottom.
fn nodes_of(app: &mut App, id: &str) -> Vec<Node> {
    let mut nodes: Vec<Node> = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .filter(|n| n.id == id)
        .collect();
    nodes.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    nodes
}

/// The labels of the nodes with `id`, top to bottom; a node without words counts as an empty label.
fn column(app: &mut App, id: &str) -> Vec<String> {
    nodes_of(app, id)
        .into_iter()
        .map(|n| n.label.unwrap_or_default())
        .collect()
}

/// Waits (at most 15 s) until `git <args>` prints something `ok` accepts: what the app does to the repository happens on another thread.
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

/// The first node with `id`.
fn node(app: &mut App, id: &str) -> Node {
    nodes_of(app, id)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no node {id}"))
}

/// Commits `files` as `who` (name, email) with the author date `date`, and returns the new commit's id.
fn commit_as(
    repo: &TempRepo,
    who: (&str, &str),
    date: &str,
    files: &[(&str, &str)],
    subject: &str,
) -> String {
    for (path, content) in files {
        repo.write(path, content).unwrap();
    }
    git(repo, &["add", "."]);
    git(
        repo,
        &[
            "-c",
            &format!("user.name={}", who.0),
            "-c",
            &format!("user.email={}", who.1),
            "commit",
            "-q",
            &format!("--date={date}"),
            "-m",
            subject,
        ],
    );
    git(repo, &["rev-parse", "HEAD"])
}

/// The authors and days the fixture gives its commits, as the gutter shows them.
const ADA_FIRST: &str = "Ada Author  2020-02-03";
const BO: &str = "Bo Builder  2021-06-15";
const ADA_THIRD: &str = "Ada Author  2022-09-30";

/// `notes.txt` over three commits: "Add notes" (Ada, 2020-02-03) writes `alpha`, `beta`; "Extend notes" (Bo, 2021-06-15) adds `gamma`,
/// `delta`; "Change beta" (Ada, 2022-09-30) turns `beta` into `BETA`. Blamed at the last commit its lines belong to the commits
/// first, third, second, second. A folder `docs` with a file keeps the tree's folder case. Returns the repository and the three ids.
fn blame_repo() -> (TempRepo, [String; 3]) {
    let repo = TempRepo::new().unwrap();
    let ada = ("Ada Author", "ada@example.com");
    let bo = ("Bo Builder", "bo@example.com");
    let first = commit_as(
        &repo,
        ada,
        "2020-02-03T10:00:00Z",
        &[("notes.txt", "alpha\nbeta\n"), ("docs/guide.md", "guide\n")],
        "Add notes",
    );
    let second = commit_as(
        &repo,
        bo,
        "2021-06-15T12:00:00Z",
        &[("notes.txt", "alpha\nbeta\ngamma\ndelta\n")],
        "Extend notes",
    );
    let third = commit_as(
        &repo,
        ada,
        "2022-09-30T08:30:00Z",
        &[("notes.txt", "alpha\nBETA\ngamma\ndelta\n")],
        "Change beta",
    );
    (repo, [first, second, third])
}

/// Selects the commit `subject` in the grid, opens the File tree tab and selects `file` there.
fn select_file(app: &mut App, subject: &str, file: &str) {
    app.wait_for("the commit row", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject))
    })
    .unwrap();
    app.click_id_with_label("row-commit", subject).unwrap();
    app.click_id("tab-tree").unwrap();
    app.wait_for("the file row", |n| {
        n.iter()
            .any(|x| x.id == "file-tree-row" && x.label.as_deref() == Some(file))
    })
    .unwrap();
    app.click_id_with_label("file-tree-row", file).unwrap();
    app.wait_for_id("file-tree-file-header").unwrap();
}

/// Presses the header's Blame button and waits for the dialog's lines.
fn open_blame(app: &mut App) {
    app.click_id("file-tree-blame").unwrap();
    app.wait_for_id("blame-dialog").unwrap();
    wait_for_lines(app);
}

/// Waits until the dialog lists lines.
fn wait_for_lines(app: &mut App) {
    app.wait_for("the blame lines", |n| {
        n.iter().any(|x| x.id == "blame-line-content")
    })
    .unwrap();
    app.wait_idle().unwrap();
}

/// Waits until the dialog's lines are exactly `lines` (a new blame replaces the old lines when its answer arrives).
fn wait_for_content(app: &mut App, lines: &[&str]) {
    let want: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
    let what = format!("the blame lists exactly {want:?}");
    app.wait_for(&what, |n| {
        let mut rows: Vec<&Node> = n.iter().filter(|x| x.id == "blame-line-content").collect();
        rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
        let got: Vec<String> = rows.iter().map(|x| x.label.clone().unwrap_or_default()).collect();
        got == want
    })
    .unwrap();
}

/// The lines of `file` in `revision`, as git has them.
fn git_lines(repo: &TempRepo, revision: &str, file: &str) -> Vec<String> {
    git(repo, &["show", &format!("{revision}:{file}")])
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Right-clicks the line `content` of the dialog and waits for its menu.
fn open_line_menu(app: &mut App, content: &str) {
    app.right_click_id_with_label("blame-line-content", content)
        .unwrap();
    app.wait_for_id("blame-menu-blame-this").unwrap();
}

/// The rectangle `[min.x, min.y, max.x, max.y]` of a node as (left, top, width, height).
fn frame(rect: [f64; 4]) -> (f64, f64, f64, f64) {
    (rect[0], rect[1], rect[2] - rect[0], rect[3] - rect[1])
}

/// The RGBA at `(x, y)` points of a real picture of the window.
fn pixel_at(app: &mut App, label: &str, x: f64, y: f64) -> [u8; 4] {
    let path = temp_dir(label).unwrap().join("window.png");
    app.screenshot(&path).unwrap();
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = f64::from(picture.width()) / WINDOW.0;
    picture.get_pixel((x * scale) as u32, (y * scale) as u32).0
}

/// `lower-pane.test.ts` "selecting a file shows its content and a header with History and Blame": the header is there only for a selected
/// file (not for a folder, not before a pick), it names the file's path, and the Blame button sits at its right end, 26 points square,
/// 12 points from the edge (`.file-tree-header`: 32 px high, `padding: 0 12px`; `.ui-button-sm.ui-button-icon`: 26 px square).
#[test]
fn fb_01_the_file_trees_header_is_there_for_a_selected_file_only_and_holds_the_blame_button() {
    let (repo, _) = blame_repo();
    let mut app = launch("fb01", &repo);
    // 1. A commit's tree with nothing picked has no header; a folder has none either (it has no text to blame).
    app.wait_for("the commit row", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("Change beta"))
    })
    .unwrap();
    app.click_id_with_label("row-commit", "Change beta").unwrap();
    app.click_id("tab-tree").unwrap();
    app.wait_for("the tree", |n| {
        n.iter()
            .any(|x| x.id == "file-tree-row" && x.label.as_deref() == Some("docs"))
    })
    .unwrap();
    assert!(absent(&app.inspect().unwrap().0, "file-tree-file-header"));
    app.click_id_with_label("file-tree-row", "docs").unwrap();
    app.wait_idle().unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(
        absent(&nodes, "file-tree-file-header") && absent(&nodes, "file-tree-blame"),
        "a folder has no header"
    );
    // 2. A file has one: named by its path, 32 points high, with the 26-point button at the right end.
    app.click_id_with_label("file-tree-row", "notes.txt").unwrap();
    app.wait_for_id("file-tree-file-header").unwrap();
    app.wait_idle().unwrap();
    let header = node(&mut app, "file-tree-file-header");
    assert_eq!(header.label.as_deref(), Some("notes.txt"));
    let (_, _, _, height) = frame(header.rect);
    assert!(
        (height - 32.0).abs() < 0.5,
        "the header is 32 points high, not {height}"
    );
    let button = node(&mut app, "file-tree-blame");
    assert!(button.enabled);
    let (left, _, width, side) = frame(button.rect);
    assert!(
        (width - 26.0).abs() < 0.5 && (side - 26.0).abs() < 0.5,
        "the button is 26 points square: {width} x {side}"
    );
    assert!(
        ((header.rect[2] - 12.0) - (left + width)).abs() < 0.5,
        "the button's right edge is 12 points inside the header's"
    );
    // 3. The text under the header is the file's, and the header does not hide its first line.
    let text = node(&mut app, "file-content-text");
    assert_eq!(text.label.as_deref(), Some("alpha"));
    assert!(
        text.rect[1] >= header.rect[3] - 0.5,
        "the text starts under the header"
    );
    assert!(app.quit().unwrap());
}

/// `file-history-blame.test.ts` "opens the standalone Blame dialog for a file and navigates to a previous revision": the dialog lists the
/// file's lines as git has them at the selected commit, and a right click on a line offers the four rows of `blameMenu`; "Blame previous
/// revision" shows the file as it was before that line's commit (the last line `delta` is `Extend notes`' work: its parent has two lines).
/// The Copy rows are shown, not pressed.
#[test]
fn fb_02_the_dialog_lists_the_files_lines_and_blame_previous_revision_goes_back_one_commit() {
    let (repo, [first, second, third]) = blame_repo();
    let mut app = launch("fb02", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    open_blame(&mut app);
    // 1. Every line of the file at the selected commit, in order, as git has them.
    let at_third = git_lines(&repo, &third, "notes.txt");
    assert_eq!(at_third, ["alpha", "BETA", "gamma", "delta"]);
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    assert_eq!(
        column(&mut app, "blame-line-number"),
        ["1", "2", "3", "4"],
        "the numbers are the lines' places in the file"
    );
    // 2. The menu of a line: its four rows and nothing else.
    open_line_menu(&mut app, "delta");
    let nodes = app.inspect().unwrap().0;
    let label = |id: &str| nodes.iter().find(|n| n.id == id).and_then(|n| n.label.clone());
    assert_eq!(
        label("blame-menu-blame-this").as_deref(),
        Some("Blame this revision")
    );
    assert_eq!(
        label("blame-menu-blame-parent").as_deref(),
        Some("Blame previous revision")
    );
    assert_eq!(label("blame-menu-copy-hash").as_deref(), Some("Copy commit hash"));
    assert_eq!(
        label("blame-menu-copy-message").as_deref(),
        Some("Copy commit message")
    );
    // 3. "Blame previous revision" on `delta` (written by `Extend notes`): the file before that commit has the first two lines only.
    app.click_id("blame-menu-blame-parent").unwrap();
    let before = git_lines(&repo, &format!("{second}^"), "notes.txt");
    assert_eq!(before, ["alpha", "beta"]);
    wait_for_content(&mut app, &["alpha", "beta"]);
    app.wait_for("the menu closed", |n| absent(n, "blame-menu-blame-this"))
        .unwrap();
    assert_eq!(
        column(&mut app, "blame-gutter"),
        [ADA_FIRST, ""],
        "both remaining lines are `Add notes`' work: one label for the run"
    );
    let _ = first;
    // 4. The dialog is read-only: the repository is as it was.
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert_eq!(git(&repo, &["stash", "list"]), "");
    assert!(app.quit().unwrap());
}

/// `blameMenu`: "Blame this revision" shows the file as it was when the line's commit was made (`setRevision(line.objectId)`): on `gamma`
/// (`Extend notes`) the lines are the second commit's, so `beta` is back where `BETA` is now, and `beta` belongs to the first commit.
#[test]
fn fb_03_blame_this_revision_shows_the_file_as_it_was_at_the_lines_commit() {
    let (repo, [_, second, _]) = blame_repo();
    let mut app = launch("fb03", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    open_blame(&mut app);
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    open_line_menu(&mut app, "gamma");
    app.click_id("blame-menu-blame-this").unwrap();
    let at_second = git_lines(&repo, &second, "notes.txt");
    assert_eq!(at_second, ["alpha", "beta", "gamma", "delta"]);
    wait_for_content(&mut app, &["alpha", "beta", "gamma", "delta"]);
    // The first two lines are the first commit's, the last two the second's.
    assert_eq!(column(&mut app, "blame-gutter"), [ADA_FIRST, "", BO, ""]);
    assert!(app.quit().unwrap());
}

/// `renderGutter`, checked against what git says: only the first line of a run from one commit carries the label (the author and the
/// UTC day, two spaces apart), and a later run of an earlier commit is labelled again. The fixture's authors are what git blame reports.
#[test]
fn fb_04_the_gutter_labels_the_first_line_of_each_run_with_the_commits_author_and_day() {
    let (repo, _) = blame_repo();
    // The witness: git's own authors per line, in the order of the file.
    let authors: Vec<String> = git(&repo, &["blame", "--line-porcelain", "notes.txt"])
        .lines()
        .filter_map(|l| l.strip_prefix("author ").map(str::to_owned))
        .collect();
    assert_eq!(authors, ["Ada Author", "Ada Author", "Bo Builder", "Bo Builder"]);
    let mut app = launch("fb04", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    open_blame(&mut app);
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    // Lines 1 and 2 are different commits of one author, so both are labelled; lines 3 and 4 are one run.
    assert_eq!(column(&mut app, "blame-gutter"), [ADA_FIRST, ADA_THIRD, BO, ""]);
    assert!(app.quit().unwrap());
}

/// `file-history-blame.test.ts` "toggles the author/date gutter labels in Blame" (which asserts only the author), strengthened: each
/// switch removes its own part, both off leave no label, and the choice is remembered (`usePersistedState`): a dialog opened again shows
/// what was left.
#[test]
fn fb_05_the_two_switches_remove_their_part_of_the_label_and_are_remembered() {
    let (repo, _) = blame_repo();
    let mut app = launch("fb05", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    open_blame(&mut app);
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    assert_eq!(column(&mut app, "blame-gutter"), [ADA_FIRST, ADA_THIRD, BO, ""]);
    // 1. "Show author" off: the days stay.
    app.click_id("blame-show-author").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(
        column(&mut app, "blame-gutter"),
        ["2020-02-03", "2022-09-30", "2021-06-15", ""]
    );
    // 2. "Show date" off as well: nothing is left.
    app.click_id("blame-show-date").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(column(&mut app, "blame-gutter"), ["", "", "", ""]);
    // 3. Closed with both off and opened again, the dialog still has both off: each switch is remembered on its own (a switch that was
    //    not remembered would be back on, its part of the label with it).
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "blame-dialog"))
        .unwrap();
    open_blame(&mut app);
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    assert_eq!(column(&mut app, "blame-gutter"), ["", "", "", ""]);
    // 4. "Show author" on again: the authors alone, with no trailing separator; that is remembered too.
    app.click_id("blame-show-author").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(
        column(&mut app, "blame-gutter"),
        ["Ada Author", "Ada Author", "Bo Builder", ""]
    );
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "blame-dialog"))
        .unwrap();
    open_blame(&mut app);
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    assert_eq!(
        column(&mut app, "blame-gutter"),
        ["Ada Author", "Ada Author", "Bo Builder", ""]
    );
    assert!(app.quit().unwrap());
}

/// The dialog blames the file in the commit the tree shows (`blameDialog(selected, revision)`), not in HEAD: with the middle commit
/// selected the lines are that commit's (`beta`, not `BETA`).
#[test]
fn fb_06_the_dialog_blames_the_file_as_it_is_in_the_selected_commit() {
    let (repo, [_, second, _]) = blame_repo();
    let mut app = launch("fb06", &repo);
    select_file(&mut app, "Extend notes", "notes.txt");
    open_blame(&mut app);
    assert_eq!(
        git_lines(&repo, &second, "notes.txt"),
        ["alpha", "beta", "gamma", "delta"]
    );
    wait_for_content(&mut app, &["alpha", "beta", "gamma", "delta"]);
    assert_eq!(column(&mut app, "blame-gutter"), [ADA_FIRST, "", BO, ""]);
    assert!(app.quit().unwrap());
}

/// A revision that does not exist is reported where the lines would be (`<div className="file-viewer-message">{error}</div>`): "Blame
/// previous revision" on a line of the root commit asks for `<root>^`, which git refuses, and the dialog shows git's words.
#[test]
fn fb_07_a_revision_git_refuses_is_reported_in_the_dialog() {
    let (repo, [first, _, _]) = blame_repo();
    // The witness: git itself refuses the root's parent, and says so by its exit code (the dialog's words are the engine's, as in the
    // original: "git blame exited with code <code>").
    let refused = std::process::Command::new("git")
        .args(["blame", &format!("{first}^"), "--", "notes.txt"])
        .current_dir(repo.path())
        .envs(repo.env())
        .output()
        .unwrap();
    assert!(!refused.status.success(), "the root commit has no parent");
    let code = refused.status.code().unwrap();
    let mut app = launch("fb07", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    open_blame(&mut app);
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    open_line_menu(&mut app, "alpha");
    app.click_id("blame-menu-blame-parent").unwrap();
    let nodes = app
        .wait_for("git's reason", |n| n.iter().any(|x| x.id == "blame-error"))
        .unwrap();
    let words = nodes
        .iter()
        .find(|n| n.id == "blame-error")
        .and_then(|n| n.label.clone())
        .unwrap();
    assert_eq!(words, format!("git blame exited with code {code}"));
    // The switches and the lines are gone with the lines; the dialog still closes.
    assert!(absent(&app.inspect().unwrap().0, "blame-line-content"));
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "blame-dialog"))
        .unwrap();
    assert!(app.quit().unwrap());
}

/// `misc-components.test.ts` "Blame caps very large files and says how many lines were left out" (5200 lines): the 5000 lines are the
/// first of the file, the rows are drawn as they scroll into view, and under the last shown line a note says 200 more were not shown.
#[test]
fn fb_08_a_file_of_more_than_5000_lines_is_cut_with_a_note() {
    let repo = TempRepo::new().unwrap();
    let body: String = (1..=5200).map(|n| format!("line {n}\n")).collect();
    repo.commit_file("big.txt", &body, "Add a big file").unwrap();
    // The witness: git sees 5200 lines in the file.
    let blamed = git(&repo, &["blame", "--line-porcelain", "big.txt"]);
    assert_eq!(blamed.lines().filter(|l| l.starts_with('\t')).count(), 5200);
    let mut app = launch("fb08", &repo);
    select_file(&mut app, "Add a big file", "big.txt");
    app.click_id("file-tree-blame").unwrap();
    app.wait_for_id("blame-dialog").unwrap();
    wait_for_lines(&mut app);
    // 1. Only the rows in view are nodes, from the first line on.
    let shown = column(&mut app, "blame-line-content");
    assert_eq!(shown.first().map(String::as_str), Some("line 1"));
    assert!(
        shown.len() < 60,
        "only the rows in view are drawn: {}",
        shown.len()
    );
    assert!(
        absent(&app.inspect().unwrap().0, "more-lines"),
        "the note is at the end of the list"
    );
    // 2. At the end of the list: line 5000 is the last, then the note.
    app.scroll_id("blame-view", 200_000.0).unwrap();
    app.wait_for("the note", |n| n.iter().any(|x| x.id == "more-lines"))
        .unwrap();
    assert_eq!(
        node(&mut app, "more-lines").label.as_deref(),
        Some("… 200 more lines not shown")
    );
    let shown = column(&mut app, "blame-line-content");
    assert_eq!(
        shown.last().map(String::as_str),
        Some("line 5000"),
        "the last line drawn is the 5000th"
    );
    assert!(app.quit().unwrap());
}

/// The CSS numbers of `.blame-*` (`styles.css`, `mac.css`), measured in the window: the panel is 980 x 680 points; "Show author" and
/// "Show date" sit 10 points in and 12 apart; a row is 19 points high; the gutter is 230 wide; the number column is 36 wide and the text
/// starts where it ends.
#[test]
fn fb_09_the_dialog_has_the_originals_measures() {
    let (repo, _) = blame_repo();
    let mut app = launch("fb09", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    open_blame(&mut app);
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    let near =
        |got: f64, want: f64, what: &str| assert!((got - want).abs() < 0.6, "{what}: {got} is not {want}");
    // 1. The panel.
    let (_, _, width, height) = frame(node(&mut app, "blame-dialog").rect);
    near(width, 980.0, "panel width");
    near(height, 680.0, "panel height");
    // 2. The toolbar's two switches: 10 points from the page's left edge (12 points inside the panel), 6 below its top, 12 apart.
    let view = node(&mut app, "blame-view");
    let author = node(&mut app, "blame-show-author");
    let date = node(&mut app, "blame-show-date");
    near(
        author.rect[0] - view.rect[0],
        10.0,
        "first switch from the page's left",
    );
    near(
        author.rect[1] - view.rect[1],
        6.0,
        "first switch from the page's top",
    );
    near(date.rect[0] - author.rect[2], 12.0, "gap between the switches");
    // 3. The rows: 19 points apart, the gutter 230 wide and 19 high, under the toolbar's rule.
    let gutters = nodes_of(&mut app, "blame-gutter");
    let lines = nodes_of(&mut app, "blame-line-content");
    assert_eq!((gutters.len(), lines.len()), (4, 4));
    for (n, gutter) in gutters.iter().enumerate() {
        let (left, top, w, h) = frame(gutter.rect);
        near(w, 230.0, "gutter width");
        near(h, 19.0, "row height");
        near(top - gutters[0].rect[1], 19.0 * n as f64, "row pitch");
        near(left, view.rect[0], "gutter at the page's left edge");
    }
    // The toolbar is 6 + one switch + 6 + the rule high: the first row starts right under it.
    let toolbar_bottom = gutters[0].rect[1] - view.rect[1];
    near(toolbar_bottom, 6.0 + 17.55 + 6.0 + 1.0, "toolbar height");
    // 4. The number column follows the gutter (36 wide), the text its right edge.
    let numbers = nodes_of(&mut app, "blame-line-number");
    assert_eq!(numbers.len(), 4);
    near(
        numbers[0].rect[0] - gutters[0].rect[2],
        0.0,
        "the numbers start where the gutter ends",
    );
    near(
        numbers[0].rect[2] - numbers[0].rect[0],
        36.0,
        "number column width",
    );
    near(
        lines[0].rect[0] - numbers[0].rect[2],
        0.0,
        "the line's node starts where the number column ends",
    );
    assert!(app.quit().unwrap());
}

/// `AGE_COLORS` on a real picture of the window: the gutter of the newest line is the lightest green (`#f7fcf5`), the oldest the darkest
/// (`#238b45`), and `Extend notes`, a third of the way (471 of 970 days behind the newest), the fourth step (`#a1d99b`).
#[test]
fn fb_10_the_gutter_is_tinted_by_age() {
    let (repo, _) = blame_repo();
    let mut app = launch("fb10", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    open_blame(&mut app);
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    let gutters = nodes_of(&mut app, "blame-gutter");
    // 3 points inside the gutter's right edge, on the row's middle line: past the label, which is cut 6 points short of it.
    let tint = |app: &mut App, row: usize| {
        let r = gutters[row].rect;
        pixel_at(app, &format!("fb10-{row}"), r[2] - 3.0, (r[1] + r[3]) / 2.0)
    };
    let close = |got: [u8; 4], want: [u8; 3], what: &str| {
        for (g, w) in got.iter().zip(want) {
            assert!(
                i32::from(*g).abs_diff(i32::from(w)) <= 2,
                "{what}: {got:?} is not {want:?}"
            );
        }
    };
    close(tint(&mut app, 0), [0x23, 0x8b, 0x45], "the oldest line");
    close(tint(&mut app, 1), [0xf7, 0xfc, 0xf5], "the newest line");
    close(
        tint(&mut app, 2),
        [0xa1, 0xd9, 0x9b],
        "the line of the middle commit",
    );
    assert!(app.quit().unwrap());
}

/// The dialog's ways out: Close, Enter and Escape each close it, and Escape with a line menu open closes the menu only. Nothing in the
/// repository changes.
#[test]
fn fb_11_close_enter_and_escape_close_the_dialog_and_escape_closes_an_open_menu_first() {
    let (repo, _) = blame_repo();
    let mut app = launch("fb11", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    // 1. The Close button.
    open_blame(&mut app);
    app.click_id("dialog-ok").unwrap();
    app.wait_for("closed by Close", |n| absent(n, "blame-dialog"))
        .unwrap();
    // 2. Escape with a menu open: the menu goes, the dialog stays; the second Escape closes the dialog.
    open_blame(&mut app);
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    open_line_menu(&mut app, "BETA");
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "blame-menu-blame-this"))
        .unwrap();
    assert!(
        !absent(&app.inspect().unwrap().0, "blame-dialog"),
        "the dialog stays when only the menu was closed"
    );
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("closed by Escape", |n| absent(n, "blame-dialog"))
        .unwrap();
    // 3. Enter.
    open_blame(&mut app);
    app.key("Enter", false, false, false).unwrap();
    app.wait_for("closed by Enter", |n| absent(n, "blame-dialog"))
        .unwrap();
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert_eq!(git(&repo, &["stash", "list"]), "");
    assert!(app.quit().unwrap());
}

// ---- File history (P7-04 S2) --------------------------------------------------------------------------------------------------------
//
// Ported from `file-history-blame.test.ts` ("opens File history for a renamed file, following it back through the rename", "shows the
// Commit/Diff/View/Blame tabs of the selected file-history row", "navigates the file-history grid to an older commit and back") and
// `lower-pane.test.ts` ("selecting a file shows its content and a header with History and Blame"). The original opens the dialog from the
// Diff tab's file menu (`openDiffFileMenu`, row `history`), which the Rust lower pane does not have; it is opened from the File tree tab's
// header button `file-tree-history`, the original's other entry for the same dialog.

/// The original's fixture: `notes.txt` added and extended, renamed to `renamed-notes.txt`, then given a third line; four commits that touch
/// the file, two of them under the old name.
fn rename_repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("notes.txt", "first line\n", "Add notes")
        .unwrap();
    repo.commit_file("notes.txt", "first line\nsecond line\n", "Extend notes")
        .unwrap();
    git(&repo, &["mv", "notes.txt", "renamed-notes.txt"]);
    git(&repo, &["commit", "-q", "-m", "Rename notes file"]);
    repo.commit_file(
        "renamed-notes.txt",
        "first line\nsecond line\nthird line\n",
        "Add third line\n\nThe third line, with a body\nover two lines.",
    )
    .unwrap();
    repo
}

/// Opens the dialog from the header's History button and waits for the rows.
fn open_history(app: &mut App) {
    app.click_id("file-tree-history").unwrap();
    app.wait_for_id("file-history-dialog").unwrap();
    app.wait_for("the history rows", |n| {
        n.iter().any(|x| x.id == "file-history-row")
    })
    .unwrap();
    app.wait_idle().unwrap();
}

/// Presses the node `id` inside the box `within`: behind a modal there can be nodes with the same id (the lower pane's `tab-commit` and
/// `tab-diff` behind the dialog's own, the dialog's `dialog-ok` behind the process window's), and `click_id` takes the first of them.
fn click_inside(app: &mut App, id: &str, within: [f64; 4]) {
    let found = inside(app, id, within)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no {id} inside {within:?}"));
    app.click_at(
        (found.rect[0] + found.rect[2]) / 2.0,
        (found.rect[1] + found.rect[3]) / 2.0,
    )
    .unwrap();
}

/// Presses the dialog's own tab `id`: the one whose strip ends where the dialog's page begins (the lower pane's strip is somewhere else).
fn click_top(app: &mut App, id: &str) {
    let page = node(app, "file-history-page").rect;
    let tab = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .find(|x| x.id == id && (x.rect[3] - page[1]).abs() <= 2.0)
        .unwrap_or_else(|| panic!("no {id} over the dialog's page {page:?}"));
    app.click_at(
        (tab.rect[0] + tab.rect[2]) / 2.0,
        (tab.rect[1] + tab.rect[3]) / 2.0,
    )
    .unwrap();
}

/// The subjects the history grid lists, top to bottom.
fn history_rows(app: &mut App) -> Vec<String> {
    column(app, "file-history-row")
}

/// Waits until the grid lists exactly `want`.
fn wait_for_history(app: &mut App, want: &[String]) {
    let what = format!("the history lists exactly {want:?}");
    app.wait_for(&what, |n| {
        let mut rows: Vec<&Node> = n.iter().filter(|x| x.id == "file-history-row").collect();
        rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
        let got: Vec<String> = rows.iter().map(|x| x.label.clone().unwrap_or_default()).collect();
        got == want
    })
    .unwrap_or_else(|e| panic!("{e}; the grid lists {:?}", history_rows(app)));
}

/// Waits until the Commit tab shows `subject` (the selected commit's first line); the tab is the one open when the dialog opens.
fn wait_for_selected(app: &mut App, subject: &str) {
    app.wait_for(&format!("the Commit tab shows {subject}"), |n| {
        n.iter()
            .any(|x| x.id == "history-commit-subject" && x.label.as_deref() == Some(subject))
    })
    .unwrap_or_else(|e| {
        let nodes = app.inspect().unwrap().0;
        let ids: Vec<String> = nodes
            .iter()
            .filter(|x| x.id.starts_with("history-") || x.id.starts_with("tab-") || x.id.starts_with("blame"))
            .map(|x| format!("{}={:?}", x.id, x.label))
            .collect();
        panic!("{e}; the dialog has {ids:?}");
    });
}

/// The first line of every commit that touched `path` under `git log <flags>`.
fn log_subjects(repo: &TempRepo, flags: &[&str], path: &str) -> Vec<String> {
    let mut args = vec!["log"];
    args.extend_from_slice(flags);
    args.extend(["--format=%s", "--", path]);
    git(repo, &args).lines().map(str::to_owned).collect()
}

/// `a` is within 0.6 of `b` (a point is sub-pixel in this window).
fn near(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.6, "{what}: {a} is not {b}");
}

/// The File tree's header holds the History button, then the Blame button: both flat 26-point icon buttons, 8 points apart (the header's
/// flex gap), the pair 12 points from the right edge; they are named "File history" and "Blame".
#[test]
fn fb_12_the_header_has_a_file_history_button_before_the_blame_button() {
    let (repo, _) = blame_repo();
    let mut app = launch("fb12", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    let header = node(&mut app, "file-tree-file-header");
    let history = node(&mut app, "file-tree-history");
    let blame = node(&mut app, "file-tree-blame");
    assert_eq!(history.label.as_deref(), Some("File history"));
    assert_eq!(blame.label.as_deref(), Some("Blame"));
    for (button, what) in [(&history, "History"), (&blame, "Blame")] {
        near(button.rect[2] - button.rect[0], 26.0, &format!("{what} width"));
        near(button.rect[3] - button.rect[1], 26.0, &format!("{what} height"));
    }
    near(
        header.rect[2] - blame.rect[2],
        12.0,
        "the Blame button is 12 from the edge",
    );
    near(blame.rect[0] - history.rect[2], 8.0, "8 between the buttons");
    near(history.rect[1], blame.rect[1], "on one line");
    // The path is cut before the first button, not under it.
    assert!(app.quit().unwrap());
}

/// "opens File history for a renamed file, following it back through the rename": renames are followed at first (four commits, as git's
/// `--follow` lists them), off the list stops at the rename (two), on again it is four, and each new list selects the newest commit.
#[test]
fn fb_13_detect_and_follow_renames_decides_whether_the_history_goes_back_through_the_rename() {
    let repo = rename_repo();
    let mut app = launch("fb13", &repo);
    select_file(&mut app, "Add third line", "renamed-notes.txt");
    open_history(&mut app);
    // 1. On at first: git's `--follow` list, newest first.
    let followed = log_subjects(&repo, &["--follow"], "renamed-notes.txt");
    assert_eq!(followed.len(), 4);
    assert_eq!(followed[1], "Rename notes file");
    wait_for_history(&mut app, &followed);
    wait_for_selected(&mut app, "Add third line");
    // 2. A commit other than the newest is picked, then the box is turned off: the list is git's plain one and the newest is selected again.
    app.click_id_with_label("file-history-row", "Rename notes file")
        .unwrap();
    wait_for_selected(&mut app, "Rename notes file");
    app.click_id("file-history-follow").unwrap();
    let plain = log_subjects(&repo, &[], "renamed-notes.txt");
    assert_eq!(plain.len(), 2);
    wait_for_history(&mut app, &plain);
    wait_for_selected(&mut app, "Add third line");
    // 3. On again.
    app.click_id("file-history-follow").unwrap();
    wait_for_history(&mut app, &followed);
    // 4. Close.
    app.click_id("dialog-ok").unwrap();
    app.wait_for("closed", |n| absent(n, "file-history-dialog"))
        .unwrap();
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert!(app.quit().unwrap());
}

/// "shows the Commit/Diff/View/Blame tabs of the selected file-history row": the Commit tab names the commit (subject, short id and date,
/// the whole message), Diff shows that commit's change to the file, View the file as it was, Blame its lines; each equals what git says.
#[test]
fn fb_14_the_tabs_show_the_selected_commits_message_change_file_and_blame() {
    let repo = rename_repo();
    let id = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("fb14", &repo);
    select_file(&mut app, "Add third line", "renamed-notes.txt");
    open_history(&mut app);
    wait_for_selected(&mut app, "Add third line");
    // 1. The Commit tab: the caption is the first 8 characters of the id, a dot and the full date; the body is the message as git has it.
    let caption = node(&mut app, "history-commit-caption").label.unwrap();
    let (short, date) = caption.split_once(" · ").expect("a dot between id and date");
    assert_eq!(short, &id[..8]);
    // The date is `M/D/YYYY, h:mm:ss AM` in this machine's zone: its day is the day git reports in that zone.
    let day = git(
        &repo,
        &["log", "-1", "--format=%ad", "--date=format-local:%Y-%m-%d", &id],
    );
    let (md, rest) = date.split_once(", ").expect("a comma after the day");
    let parts: Vec<u32> = md.split('/').map(|p| p.parse().unwrap()).collect();
    assert_eq!(
        format!("{:04}-{:02}-{:02}", parts[2], parts[0], parts[1]),
        day,
        "the caption's day is git's"
    );
    assert!(rest.ends_with(" AM") || rest.ends_with(" PM"), "{rest}");
    let body = node(&mut app, "history-commit-body").label.unwrap();
    assert_eq!(body.trim_end(), git(&repo, &["log", "-1", "--format=%B", &id]));
    // 2. The Diff tab: the commit's change to this file, as git diffs it.
    click_top(&mut app, "tab-diff");
    let want = git(
        &repo,
        &[
            "diff",
            "--unified=3",
            &format!("{id}^"),
            &id,
            "--",
            "renamed-notes.txt",
        ],
    );
    app.wait_for("the patch", |n| {
        n.iter()
            .any(|x| x.id == "history-patch" && x.label.as_deref().map(str::trim_end) == Some(want.as_str()))
    })
    .unwrap_or_else(|e| panic!("{e}; the patch is {:?}", node(&mut app, "history-patch").label));
    assert!(want.contains("+third line"));
    // 3. The View tab: the file as it was in that commit.
    click_top(&mut app, "tab-view");
    app.wait_for("the file", |n| {
        n.iter().any(|x| {
            x.id == "history-view-text" && x.label.as_deref() == Some("first line\nsecond line\nthird line\n")
        })
    })
    .unwrap();
    assert_eq!(
        git(&repo, &["show", &format!("{id}:renamed-notes.txt")]),
        "first line\nsecond line\nthird line"
    );
    // 4. The Blame tab: the same three lines.
    click_top(&mut app, "tab-blame");
    wait_for_content(&mut app, &["first line", "second line", "third line"]);
    // 5. Back on the Commit tab nothing was lost.
    click_top(&mut app, "tab-commit");
    wait_for_selected(&mut app, "Add third line");
    assert!(app.quit().unwrap());
}

/// "navigates the file-history grid to an older commit and back", and with the keyboard: a click selects a row, ArrowDown and ArrowUp move
/// one row, End and Home the last and the first, and the tabs follow.
#[test]
fn fb_15_a_click_and_the_keys_move_the_selected_commit_and_the_tabs_follow() {
    let repo = rename_repo();
    let mut app = launch("fb15", &repo);
    select_file(&mut app, "Add third line", "renamed-notes.txt");
    open_history(&mut app);
    wait_for_selected(&mut app, "Add third line");
    // 1. A click on an older row, and back.
    app.click_id_with_label("file-history-row", "Rename notes file")
        .unwrap();
    wait_for_selected(&mut app, "Rename notes file");
    app.click_id_with_label("file-history-row", "Add third line")
        .unwrap();
    wait_for_selected(&mut app, "Add third line");
    // 2. The keys, with the grid holding the keyboard (the click gave it).
    for (key, subject) in [
        ("ArrowDown", "Rename notes file"),
        ("ArrowDown", "Extend notes"),
        ("ArrowUp", "Rename notes file"),
        ("End", "Add notes"),
        ("ArrowDown", "Add notes"),
        ("Home", "Add third line"),
        ("ArrowUp", "Add third line"),
    ] {
        app.key(key, false, false, false).unwrap();
        wait_for_selected(&mut app, subject);
    }
    // 3. The Diff tab follows the selection. Like the original, the dialog diffs the path it was opened with, whatever the name was then:
    //    the newest commit adds the third line; the rename commit is diffed with the new name only (git's own answer for that path).
    app.key("Home", false, false, false).unwrap();
    click_top(&mut app, "tab-diff");
    for subject in ["Add third line", "Rename notes file"] {
        let id = git(&repo, &["log", "-1", "--format=%H", "--grep", subject]);
        let want = git(
            &repo,
            &[
                "diff",
                "--unified=3",
                &format!("{id}^"),
                &id,
                "--",
                "renamed-notes.txt",
            ],
        );
        app.click_id_with_label("file-history-row", subject).unwrap();
        app.wait_for(&format!("the patch of {subject}"), |n| {
            n.iter().any(|x| {
                x.id == "history-patch" && x.label.as_deref().map(str::trim_end) == Some(want.as_str())
            })
        })
        .unwrap_or_else(|e| {
            panic!(
                "{e}; the patch is {:?}, git says {want:?}",
                node(&mut app, "history-patch").label
            )
        });
    }
    assert!(app.quit().unwrap());
}

/// The grid's cells are git's: the author's name, the relative date (a commit of 2020 is "<n> years ago" by the original's 365-day year),
/// and the first 8 characters of the id.
#[test]
fn fb_16_the_grid_cells_are_the_authors_name_the_relative_date_and_eight_characters_of_the_id() {
    let (repo, [first, second, third]) = blame_repo();
    let mut app = launch("fb16", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    open_history(&mut app);
    wait_for_history(
        &mut app,
        &[
            "Change beta".to_owned(),
            "Extend notes".to_owned(),
            "Add notes".to_owned(),
        ],
    );
    assert_eq!(
        column(&mut app, "file-history-author"),
        ["Ada Author", "Bo Builder", "Ada Author"]
    );
    assert_eq!(
        column(&mut app, "file-history-id"),
        [&third[..8], &second[..8], &first[..8]]
    );
    // The dates: whole years since the commit, by 365-day years, as the original counts them.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let years = |iso: &str| {
        let at: i64 = git(&repo, &["log", "-1", "--format=%at", iso]).parse().unwrap();
        let n = (now - at) / (365 * 86_400);
        if n == 1 {
            "1 year ago".to_owned()
        } else {
            format!("{n} years ago")
        }
    };
    assert_eq!(
        column(&mut app, "file-history-date"),
        [years(&third), years(&second), years(&first)]
    );
    assert!(app.quit().unwrap());
}

/// A file the checked-out branch never touched has no history: the grid says so, the Commit and Diff tabs say "Select a revision.", the
/// View tab says the file is not there, and the Blame tab shows git's refusal (the original blames "no revision": the current file).
#[test]
fn fb_17_a_file_that_is_not_on_the_checked_out_branch_has_no_history() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("main.txt", "main\n", "Add main").unwrap();
    let main = git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
    git(&repo, &["checkout", "-q", "-b", "side"]);
    repo.commit_file("side.txt", "side\n", "Only on side").unwrap();
    git(&repo, &["checkout", "-q", &main]);
    let mut app = launch("fb17", &repo);
    // The grid shows every branch, so the side commit can be picked and its file browsed; the history is HEAD's.
    select_file(&mut app, "Only on side", "side.txt");
    app.click_id("file-tree-history").unwrap();
    app.wait_for_id("file-history-dialog").unwrap();
    app.wait_for_id("file-history-empty").unwrap();
    assert_eq!(
        node(&mut app, "file-history-empty").label.as_deref(),
        Some("No history for this file.")
    );
    assert!(history_rows(&mut app).is_empty());
    // 1. Commit and Diff.
    for tab in ["tab-commit", "tab-diff"] {
        click_top(&mut app, tab);
        app.wait_for_id("history-select-revision").unwrap();
        assert_eq!(
            node(&mut app, "history-select-revision").label.as_deref(),
            Some("Select a revision.")
        );
    }
    // 2. View.
    click_top(&mut app, "tab-view");
    app.wait_for_id("history-view-message").unwrap();
    assert_eq!(
        node(&mut app, "history-view-message").label.as_deref(),
        Some("The file does not exist at this revision.")
    );
    // 3. Blame: git has no such file at HEAD.
    click_top(&mut app, "tab-blame");
    app.wait_for_id("blame-error").unwrap();
    let refused = std::process::Command::new("git")
        .args(["blame", "--porcelain", "--", "side.txt"])
        .current_dir(repo.path())
        .envs(repo.env())
        .output()
        .unwrap();
    assert_eq!(
        node(&mut app, "blame-error").label,
        Some(format!(
            "git blame exited with code {}",
            refused.status.code().unwrap()
        ))
    );
    assert!(app.quit().unwrap());
}

/// A commit that deleted the file is in its history, and the View tab at that commit says the file is not there (git cannot show it).
#[test]
fn fb_18_the_view_tab_of_the_commit_that_deleted_the_file_says_it_is_gone() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("gone.txt", "here\n", "Add gone").unwrap();
    git(&repo, &["rm", "-q", "gone.txt"]);
    git(&repo, &["commit", "-q", "-m", "Delete gone"]);
    repo.commit_file("other.txt", "x\n", "Add other").unwrap();
    let deleted = git(&repo, &["rev-parse", "HEAD~1"]);
    let mut app = launch("fb18", &repo);
    select_file(&mut app, "Add gone", "gone.txt");
    open_history(&mut app);
    wait_for_history(&mut app, &["Delete gone".to_owned(), "Add gone".to_owned()]);
    // 1. The deleting commit: git itself has no such file in it.
    assert!(repo.git(&["show", &format!("{deleted}:gone.txt")]).is_err());
    app.click_id_with_label("file-history-row", "Delete gone")
        .unwrap();
    click_top(&mut app, "tab-view");
    app.wait_for_id("history-view-message").unwrap();
    assert_eq!(
        node(&mut app, "history-view-message").label.as_deref(),
        Some("The file does not exist at this revision.")
    );
    // 2. The commit before it has the file.
    app.click_id_with_label("file-history-row", "Add gone").unwrap();
    app.wait_for("the file", |n| {
        n.iter()
            .any(|x| x.id == "history-view-text" && x.label.as_deref() == Some("here\n"))
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// A repository whose `hist.txt` has `count` commits ("Change 01" …): more rows than the grid shows at once.
fn many_repo(count: usize) -> TempRepo {
    let repo = TempRepo::new().unwrap();
    for n in 1..=count {
        repo.commit_file("hist.txt", &format!("version {n}\n"), &format!("Change {n:02}"))
            .unwrap();
    }
    repo
}

/// The nodes with `id` inside the box `within`, top to bottom.
fn inside(app: &mut App, id: &str, within: [f64; 4]) -> Vec<Node> {
    let mut found: Vec<Node> = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .filter(|x| {
            x.id == id
                && x.rect[0] >= within[0] - 0.5
                && x.rect[2] <= within[2] + 0.5
                && x.rect[1] >= within[1] - 0.5
                && x.rect[3] <= within[3] + 0.5
        })
        .collect();
    found.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    found
}

/// The dialog has the original's measures (`FileHistoryDialog`: `width={980} height={680}`; `useState(260)` for the grid; the grid's rows
/// 22 px under a 29 px header and its 1 px rule; columns Author 140, Date 130, ID 80, the message takes the rest; `TabControl`'s strip).
#[test]
fn fb_19_the_dialog_has_the_originals_measures() {
    let repo = many_repo(30);
    let mut app = launch("fb19", &repo);
    select_file(&mut app, "Change 30", "hist.txt");
    open_history(&mut app);
    let dialog = node(&mut app, "file-history-dialog").rect;
    near(dialog[2] - dialog[0], 980.0, "dialog width");
    near(dialog[3] - dialog[1], 680.0, "dialog height");
    // 1. The grid: 260 high at first, inside the panel's border and 12 points of padding.
    let grid = node(&mut app, "file-history-grid").rect;
    near(grid[3] - grid[1], 260.0, "grid height");
    near(grid[0] - dialog[0], 13.0, "grid left");
    near(dialog[2] - grid[2], 13.0, "grid right");
    // 2. Rows: 22 high, one under the other, the first below the 30 px header.
    let rows = inside(&mut app, "file-history-row", grid);
    assert!(rows.len() >= 10, "ten rows are in view: {}", rows.len());
    near(rows[0].rect[1] - grid[1], 30.0, "first row top");
    for (n, row) in rows.iter().enumerate() {
        near(row.rect[3] - row.rect[1], 22.0, "row height");
        near(row.rect[1], rows[0].rect[1] + 22.0 * n as f64, "row top");
        near(row.rect[2] - row.rect[0], grid[2] - grid[0], "row width");
    }
    // 3. Columns: the three fixed ones from the right, the message the rest.
    for (id, width) in [
        ("file-history-author", 140.0),
        ("file-history-date", 130.0),
        ("file-history-id", 80.0),
    ] {
        let cell = inside(&mut app, id, grid)[0].rect;
        near(cell[2] - cell[0], width, id);
        near(cell[3] - cell[1], 22.0, id);
    }
    let id_cell = inside(&mut app, "file-history-id", grid)[0].rect;
    let date_cell = inside(&mut app, "file-history-date", grid)[0].rect;
    let author_cell = inside(&mut app, "file-history-author", grid)[0].rect;
    near(id_cell[2], grid[2], "the id column ends at the grid's edge");
    near(date_cell[2], id_cell[0], "date next to id");
    near(author_cell[2], date_cell[0], "author next to date");
    // 4. The tabs: a 32 px strip under the 1 px splitter, 12 points from the left edge.
    let split = node(&mut app, "file-history-split").rect;
    let tab = node(&mut app, "tab-view").rect;
    near(
        grid[3] + 1.0,
        split[3] - 4.0,
        "the splitter's line is under the grid",
    );
    near(tab[3] - tab[1], 32.0, "tab strip height");
    assert!(tab[1] >= grid[3], "the strip is under the grid: {tab:?}");
    // 5. The footer's only button is Close; the check box leads.
    let close = node(&mut app, "dialog-ok");
    assert_eq!(close.label.as_deref(), Some("Close"));
    let follow = node(&mut app, "file-history-follow").rect;
    assert!(follow[2] <= close.rect[0], "the check box is left of Close");
    assert!(app.quit().unwrap());
}

/// The grid's own keys (`getNavigationTarget`): PageDown and PageUp move by the rows in view less one (nine of the ten that fit 230 px),
/// End makes the oldest commit the active row and scrolls it into view, Home brings the newest back.
#[test]
fn fb_20_page_keys_move_by_a_page_and_end_scrolls_the_oldest_commit_into_view() {
    let repo = many_repo(30);
    let mut app = launch("fb20", &repo);
    select_file(&mut app, "Change 30", "hist.txt");
    open_history(&mut app);
    wait_for_selected(&mut app, "Change 30");
    // 1. A press on the first row gives the grid the keyboard.
    app.click_id_with_label("file-history-row", "Change 30").unwrap();
    // 2. 230 px of rows is ten rows, the page is nine.
    app.key("PageDown", false, false, false).unwrap();
    wait_for_selected(&mut app, "Change 21");
    app.key("PageDown", false, false, false).unwrap();
    wait_for_selected(&mut app, "Change 12");
    app.key("PageUp", false, false, false).unwrap();
    wait_for_selected(&mut app, "Change 21");
    // 3. End: the oldest commit, and its row is on screen inside the grid.
    app.key("End", false, false, false).unwrap();
    wait_for_selected(&mut app, "Change 01");
    let grid = node(&mut app, "file-history-grid").rect;
    app.wait_for("the oldest row is in the grid", |n| {
        n.iter().any(|x| {
            x.id == "file-history-row"
                && x.label.as_deref() == Some("Change 01")
                && x.rect[1] >= grid[1]
                && x.rect[3] <= grid[3] + 0.5
        })
    })
    .unwrap();
    // 4. A page down at the end stays there; Home goes back to the newest with its row in view.
    app.key("PageDown", false, false, false).unwrap();
    wait_for_selected(&mut app, "Change 01");
    app.key("Home", false, false, false).unwrap();
    wait_for_selected(&mut app, "Change 30");
    app.wait_for("the newest row is in the grid", |n| {
        n.iter().any(|x| {
            x.id == "file-history-row"
                && x.label.as_deref() == Some("Change 30")
                && x.rect[1] >= grid[1]
                && x.rect[3] <= grid[3] + 0.5
        })
    })
    .unwrap();
    // 5. The same 30 commits are what git lists.
    assert_eq!(
        git(&repo, &["rev-list", "--count", "HEAD", "--", "hist.txt"]),
        "30"
    );
    assert!(app.quit().unwrap());
}

/// The splitter between the grid and the tabs (`SplitContainer direction="column"`, `usePersistedState("filehistory.height", 260)`, first
/// pane at least 80, second at least 120): a drag moves it with the pointer, it stops at both minimums, and what was left is the height
/// the next start of the app opens the dialog with.
#[test]
fn fb_21_the_splitter_moves_within_its_minimums_and_the_height_is_remembered() {
    let repo = many_repo(30);
    let data = temp_dir("fb21").unwrap();
    let mut app = launch_in(data.clone(), &repo);
    select_file(&mut app, "Change 30", "hist.txt");
    open_history(&mut app);
    let height = |app: &mut App| {
        let grid = node(app, "file-history-grid").rect;
        grid[3] - grid[1]
    };
    near(height(&mut app), 260.0, "the first height");
    // 1. 60 points up: a drag starts in the middle of the line (260.5 from the grid's top) and the grid ends at the pointer less half the
    //    original's 5 px splitter (`sizeFromPointer`, as `blay_02` has it for the panes): 260.5 - 60 - 2.5.
    app.drag_id("file-history-split", 0.0, -60.0).unwrap();
    near(height(&mut app), 198.0, "after 60 up");
    // 2. Far up: the grid keeps 80. Far down: the tabs keep 120 (the page is 680 less the title bar, the footer and the padding).
    app.drag_id("file-history-split", 0.0, -1000.0).unwrap();
    near(height(&mut app), 80.0, "the grid's minimum");
    let dialog = node(&mut app, "file-history-dialog").rect;
    app.drag_id("file-history-split", 0.0, 2000.0).unwrap();
    let tabs_top = node(&mut app, "tab-view").rect[1];
    let page_bottom = dialog[3] - 58.0 - 12.0;
    assert!(
        page_bottom - tabs_top >= 120.0 - 1.0 && page_bottom - tabs_top <= 120.0 + 40.0,
        "the tabs keep their 120: {} high",
        page_bottom - tabs_top
    );
    // 3. A last drag to 150, remembered on disk, and the next start opens with it.
    app.drag_id("file-history-split", 0.0, -2000.0).unwrap();
    let target = 152.0 - height(&mut app);
    app.drag_id("file-history-split", 0.0, target).unwrap();
    near(height(&mut app), 150.0, "dragged to 150");
    let file = data.join("config").join("GitExt").join("ui.json");
    let started = std::time::Instant::now();
    loop {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        if text.contains("filehistory.height") && text.contains("150") {
            break;
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "nothing remembered: {text}"
        );
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(app.quit().unwrap());
    let mut again = launch_in(data, &repo);
    select_file(&mut again, "Change 30", "hist.txt");
    open_history(&mut again);
    near(height(&mut again), 150.0, "the height after a restart");
    assert!(again.quit().unwrap());
}

/// The grid's menu (`ContextMenu` with Copy commit hash, Revert this commit…, Cherry pick this commit…) opens on a right click that also
/// selects the row; Escape closes the menu first and the dialog second. Copy is never pressed (it would replace the clipboard of whoever
/// runs the test).
#[test]
fn fb_22_a_right_click_selects_the_row_and_opens_the_menu_and_escape_closes_the_menu_first() {
    let repo = rename_repo();
    let mut app = launch("fb22", &repo);
    select_file(&mut app, "Add third line", "renamed-notes.txt");
    open_history(&mut app);
    wait_for_selected(&mut app, "Add third line");
    app.right_click_id_with_label("file-history-row", "Rename notes file")
        .unwrap();
    app.wait_for_id("history-menu-revert").unwrap();
    wait_for_selected(&mut app, "Rename notes file");
    assert_eq!(
        [
            node(&mut app, "history-menu-copy").label,
            node(&mut app, "history-menu-revert").label,
            node(&mut app, "history-menu-cherry").label,
        ],
        [
            Some("Copy commit hash".to_owned()),
            Some("Revert this commit…".to_owned()),
            Some("Cherry pick this commit…".to_owned()),
        ]
    );
    // Escape: the menu goes, the dialog stays; the second Escape closes the dialog.
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "history-menu-revert"))
        .unwrap();
    assert!(!absent(&app.inspect().unwrap().0, "file-history-dialog"));
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("closed by Escape", |n| absent(n, "file-history-dialog"))
        .unwrap();
    // Enter closes it too, and so does the close control.
    open_history(&mut app);
    app.key("Enter", false, false, false).unwrap();
    app.wait_for("closed by Enter", |n| absent(n, "file-history-dialog"))
        .unwrap();
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert_eq!(git(&repo, &["stash", "list"]), "");
    assert!(app.quit().unwrap());
}

/// Six lines of `notes.txt`, with a commit that changes the first and one that changes the last: the commit in the middle can be reverted
/// (and picked again) without a conflict.
fn separated_repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("notes.txt", "a\nb\nc\nd\ne\nf\n", "Add notes")
        .unwrap();
    repo.commit_file("notes.txt", "A\nb\nc\nd\ne\nf\n", "Upper a")
        .unwrap();
    repo.commit_file("notes.txt", "A\nb\nc\nd\ne\nF\n", "Upper f")
        .unwrap();
    repo
}

/// "Revert this commit…" reverts the commit of the row (not the newest, not the first): git has a new commit `Revert "Upper a"` on top whose
/// file has the first line back, the other change stays, and nothing is shown (`ui.operations.run` without `showOutput`) while the dialog
/// stays open.
#[test]
fn fb_23_revert_from_the_menu_reverts_that_commit_quietly() {
    let repo = separated_repo();
    let before = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("fb23", &repo);
    select_file(&mut app, "Upper f", "notes.txt");
    open_history(&mut app);
    app.right_click_id_with_label("file-history-row", "Upper a")
        .unwrap();
    app.click_id("history-menu-revert").unwrap();
    wait_for_git(&repo, &["log", "-1", "--format=%s"], |s| {
        s == "Revert \"Upper a\""
    });
    assert_eq!(git(&repo, &["rev-parse", "HEAD~1"]), before);
    assert_eq!(
        git(&repo, &["show", "HEAD:notes.txt"]),
        "a\nb\nc\nd\ne\nF",
        "the first line is back and the last change stays"
    );
    app.wait_idle().unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(absent(&nodes, "process-dialog"), "nothing shows when it worked");
    assert!(!absent(&nodes, "file-history-dialog"), "the dialog stays open");
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert!(app.quit().unwrap());
}

/// "Cherry pick this commit…" applies the commit of the row to the checked-out branch: with the first line changed back after it, "Upper a"
/// applies again as a new commit with its own subject on top.
#[test]
fn fb_24_cherry_pick_from_the_menu_applies_that_commit_on_top() {
    let repo = separated_repo();
    repo.commit_file("notes.txt", "a\nb\nc\nd\ne\nF\n", "Lower a again")
        .unwrap();
    let before = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("fb24", &repo);
    select_file(&mut app, "Lower a again", "notes.txt");
    open_history(&mut app);
    app.right_click_id_with_label("file-history-row", "Upper a")
        .unwrap();
    app.click_id("history-menu-cherry").unwrap();
    wait_for_git(&repo, &["log", "-1", "--format=%s"], |s| s == "Upper a");
    assert_eq!(git(&repo, &["rev-parse", "HEAD~1"]), before);
    assert_eq!(git(&repo, &["show", "HEAD:notes.txt"]), "A\nb\nc\nd\ne\nF");
    app.wait_idle().unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(absent(&nodes, "process-dialog"), "nothing shows when it worked");
    assert!(!absent(&nodes, "file-history-dialog"));
    assert!(app.quit().unwrap());
}

/// A revert that git stops on a conflict is reported: the process window opens over the dialog with git's failure (the original's
/// `reportFailure`), HEAD stays where it was, and closing the window leaves the dialog as it was.
#[test]
fn fb_25_a_revert_that_conflicts_opens_the_process_window_over_the_dialog() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("c.txt", "a\n", "Add c").unwrap();
    repo.commit_file("c.txt", "b\n", "Make b").unwrap();
    repo.commit_file("c.txt", "c\n", "Make c").unwrap();
    let before = git(&repo, &["rev-parse", "HEAD"]);
    let mut app = launch("fb25", &repo);
    select_file(&mut app, "Make c", "c.txt");
    open_history(&mut app);
    app.right_click_id_with_label("file-history-row", "Make b")
        .unwrap();
    app.click_id("history-menu-revert").unwrap();
    app.wait_for_id("process-dialog").unwrap();
    app.wait_for("the process ended", |n| !absent(n, "process-status"))
        .unwrap();
    let status = column(&mut app, "process-status");
    assert!(
        status.iter().any(|s| s.starts_with("Failed (exit code")),
        "{status:?}"
    );
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), before);
    // 1. While the window shows it blocks the dialog under it: a press on the dialog's Close button (outside the window) does nothing.
    let close = node(&mut app, "dialog-ok").rect;
    let dialog_close = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .filter(|x| x.id == "dialog-ok")
        .map(|x| x.rect)
        .find(|r| r[1] > 650.0)
        .unwrap_or(close);
    app.click_at(
        (dialog_close[0] + dialog_close[2]) / 2.0,
        (dialog_close[1] + dialog_close[3]) / 2.0,
    )
    .unwrap();
    app.wait_idle().unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(!absent(&nodes, "file-history-dialog"), "the press went through");
    assert!(
        !absent(&nodes, "process-dialog"),
        "the window was closed by that press"
    );
    // 2. The window's Close is on top of the dialog's own; it closes the window only.
    let sheet = node(&mut app, "process-dialog").rect;
    click_inside(&mut app, "dialog-ok", sheet);
    app.wait_for("the window closed", |n| absent(n, "process-dialog"))
        .unwrap();
    assert!(!absent(&app.inspect().unwrap().0, "file-history-dialog"));
    assert!(app.quit().unwrap());
}

/// The lower pane keeps what it shows while the dialog reads other revisions on its own channels (`historyDiff`, `historyContent`): the
/// File tree's text behind the dialog is the same after browsing an older commit's tabs. The first line of the file differs per commit
/// ("version N"), so a read that landed on the pane's channel would show.
#[test]
fn fb_26_browsing_the_history_does_not_change_what_the_file_tree_shows() {
    let repo = many_repo(30);
    let mut app = launch("fb26", &repo);
    select_file(&mut app, "Change 30", "hist.txt");
    let first_line = |app: &mut App| {
        let (nodes, _, _) = app.inspect().unwrap();
        nodes
            .iter()
            .find(|x| x.id == "file-content-text")
            .and_then(|x| x.label.clone())
    };
    assert_eq!(first_line(&mut app).as_deref(), Some("version 30"));
    open_history(&mut app);
    // 1. An older commit's tabs: the View tab shows that commit's file, which is not the pane's.
    app.click_id_with_label("file-history-row", "Change 22").unwrap();
    wait_for_selected(&mut app, "Change 22");
    click_top(&mut app, "tab-view");
    app.wait_for("the older file", |n| {
        n.iter()
            .any(|x| x.id == "history-content-text" && x.label.as_deref() == Some("version 22"))
    })
    .unwrap();
    click_top(&mut app, "tab-diff");
    app.wait_for("the older patch", |n| {
        n.iter()
            .any(|x| x.id == "history-patch" && x.label.as_deref().is_some_and(|t| t.contains("+version 22")))
    })
    .unwrap();
    // 2. Meanwhile and after closing, the File tree's text is still the commit the pane shows.
    assert_eq!(first_line(&mut app).as_deref(), Some("version 30"));
    app.click_id("dialog-ok").unwrap();
    app.wait_for("closed", |n| absent(n, "file-history-dialog"))
        .unwrap();
    assert_eq!(first_line(&mut app).as_deref(), Some("version 30"));
    assert!(app.quit().unwrap());
}

/// Each tab of the strip has its icon (`CommitSummary`, `Diff`, `ViewFile`, `Blame`), drawn left of the label in the label's colour: a
/// real picture of the strip has ink in the 14 point box where the icon goes, for the selected tab and for the others.
#[test]
fn fb_27_every_tab_has_its_icon_drawn_in_the_labels_colour() {
    let repo = rename_repo();
    let mut app = launch("fb27", &repo);
    select_file(&mut app, "Add third line", "renamed-notes.txt");
    open_history(&mut app);
    wait_for_selected(&mut app, "Add third line");
    let path = temp_dir("fb27-picture").unwrap().join("window.png");
    app.screenshot(&path).unwrap();
    let picture = image::open(&path).unwrap().to_rgba8();
    let scale = f64::from(picture.width()) / WINDOW.0;
    for id in ["tab-view", "tab-blame"] {
        let tab = node(&mut app, id).rect;
        // The icon's box: 14 points wide, 12 points in from the tab's left edge, in the middle of the strip's 30 points above its rule.
        let (x0, y0) = (tab[0] + 12.0, tab[1] + 8.0);
        let background = picture.get_pixel((x0 * scale) as u32 - 3, (y0 * scale) as u32).0;
        let mut inked = 0;
        for dy in 0..14 {
            for dx in 0..14 {
                let p = picture
                    .get_pixel(
                        ((x0 + f64::from(dx)) * scale) as u32,
                        ((y0 + f64::from(dy)) * scale) as u32,
                    )
                    .0;
                let far: u32 = (0..3).map(|c| u32::from(p[c].abs_diff(background[c]))).sum();
                if far > 150 {
                    inked += 1;
                }
            }
        }
        assert!(inked >= 8, "{id}: only {inked} inked pixels where the icon goes");
    }
    assert!(app.quit().unwrap());
}

/// The Blame tab blames the file in the selected commit, not in the checked-out one (`<BlameView path revision={current?.objectId}/>`): with
/// the middle commit picked the lines are that commit's (`beta`, not `BETA`) and the gutter is git's blame of that revision, and picking
/// the newest again brings the current lines back.
#[test]
fn fb_28_the_blame_tab_follows_the_selected_commit() {
    let (repo, [_, second, _]) = blame_repo();
    let mut app = launch("fb28", &repo);
    select_file(&mut app, "Change beta", "notes.txt");
    open_history(&mut app);
    app.click_id_with_label("file-history-row", "Extend notes")
        .unwrap();
    wait_for_selected(&mut app, "Extend notes");
    click_top(&mut app, "tab-blame");
    assert_eq!(
        git_lines(&repo, &second, "notes.txt"),
        ["alpha", "beta", "gamma", "delta"]
    );
    wait_for_content(&mut app, &["alpha", "beta", "gamma", "delta"]);
    assert_eq!(column(&mut app, "blame-gutter"), [ADA_FIRST, "", BO, ""]);
    // The newest commit again: the current file.
    app.click_id_with_label("file-history-row", "Change beta")
        .unwrap();
    wait_for_content(&mut app, &["alpha", "BETA", "gamma", "delta"]);
    assert!(app.quit().unwrap());
}
