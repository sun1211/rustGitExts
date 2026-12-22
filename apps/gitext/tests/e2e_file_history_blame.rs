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
