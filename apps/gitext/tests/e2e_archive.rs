//! E2E suite `archive` (card P7-05, slice S2): the Archive revision dialog, driven through the real window and proven with real git:
//! what is written is compared, byte for byte, with what `git archive` itself writes for the same commit, format and paths.
//!
//! Ported from `tools-dialogs.test.ts` ("Save as… writes a zip of the revision to the chosen file", "the tar format and a path filter
//! produce a tar with just those files", "cancelling the save dialog creates nothing and keeps the window usable") and
//! `revision-grid.test.ts` (the `archive` row: one commit only, opens `archive-dialog`). Adaptations, each because of how the Rust window
//! differs from the browser one:
//! - the original opens the dialog from the Commands menu too; that menu has no host here (owner decision), so it opens from the grid's menu;
//! - the original stubs Electron's save dialog (`stubFileDialogs`); here the app's save-file picker is answered by the e2e build
//!   (`fake_pick_save_file`), as the folder picker is.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::{Path, PathBuf};
use std::process::Command;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

fn git(repo: &TempRepo, args: &[&str]) -> String {
    repo.git(args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

/// `First` (a.txt), `Second` (b.txt added), `Third` (a.txt deleted, c.txt added); the ids oldest first.
fn history() -> (TempRepo, [String; 3]) {
    let repo = TempRepo::new().unwrap();
    let first = repo.commit_file("a.txt", "one\n", "First").unwrap();
    let second = repo.commit_file("b.txt", "two\n", "Second").unwrap();
    git(&repo, &["rm", "-q", "a.txt"]);
    repo.write("c.txt", "three\n").unwrap();
    git(&repo, &["add", "c.txt"]);
    git(&repo, &["commit", "-q", "-m", "Third"]);
    let third = git(&repo, &["rev-parse", "HEAD"]);
    (repo, [first, second, third])
}

/// Starts the app on `repo`.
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

/// The node `id`.
fn node(app: &mut App, id: &str) -> Node {
    app.inspect()
        .unwrap()
        .0
        .into_iter()
        .find(|n| n.id == id)
        .unwrap_or_else(|| panic!("no node {id}"))
}

/// The label of the node `id`.
fn label_of(app: &mut App, id: &str) -> Option<String> {
    node(app, id).label
}

/// A fresh folder for the file to write, and the path of the file in it.
fn target(name: &str) -> PathBuf {
    temp_dir("archive-out").unwrap().join(name)
}

/// Replaces what the box `id` holds (select all, then type).
fn replace_text(app: &mut App, id: &str, text: &str) {
    app.click_id(id).unwrap();
    app.key("A", true, false, false).unwrap();
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_idle().unwrap();
}

/// Opens the dialog from the grid's menu on the row `subject` and waits for the card of that commit.
fn open_on(app: &mut App, subject: &str) {
    app.wait_for("the row", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject))
    })
    .unwrap();
    app.right_click_id_with_label("row-commit", subject).unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id("grid-menu-archive").unwrap();
    app.wait_for_id("archive-dialog").unwrap();
    app.wait_for("the card of the commit", |n| {
        n.iter()
            .any(|x| x.id == "commit-summary" && x.label.as_deref() == Some(subject))
    })
    .unwrap();
}

/// Waits until the card under the box says `subject`.
fn wait_for_card(app: &mut App, subject: &str) {
    app.wait_for(&format!("the card \"{subject}\""), |n| {
        n.iter()
            .any(|x| x.id == "commit-summary" && x.label.as_deref() == Some(subject))
    })
    .unwrap();
}

/// What `git archive` writes for `args` (the repository's own git, with the test's environment).
fn git_archive(repo: &TempRepo, args: &[&str]) -> Vec<u8> {
    let out = Command::new("git")
        .arg("archive")
        .args(args)
        .current_dir(repo.path())
        .envs(repo.env())
        .output()
        .unwrap();
    assert!(out.status.success(), "git archive {args:?}: {:?}", out.stderr);
    out.stdout
}

/// Waits until `path` exists and is not growing, then reads it.
fn written(path: &Path) -> Vec<u8> {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        if let Ok(bytes) = std::fs::read(path) {
            if !bytes.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(200));
                return std::fs::read(path).unwrap();
            }
        }
        assert!(
            std::time::Instant::now() < until,
            "{} was never written",
            path.display()
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// The process window of the archive says "Done" and is closed with its OK button.
fn finish_process(app: &mut App) {
    app.wait_for_id("process-dialog").unwrap();
    app.wait_for("the process ended", |n| {
        n.iter()
            .any(|x| x.id == "process-status" && x.label.as_deref() == Some("Done"))
    })
    .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the process window closed", |n| absent(n, "process-dialog"))
        .unwrap();
}

/// `revision-grid.test.ts` (the `archive` row: for one commit only; "archive" opens `archive-dialog`): the grid's menu has "Archive this
/// commit…" for a right click on one commit, not for two selected; it opens the dialog with that commit's full id in the revision box and
/// its card under it; Cancel and Escape close it.
#[test]
fn ar_01_the_grid_menu_opens_the_dialog_on_one_commit_only() {
    let (repo, [_, second, _]) = history();
    let mut app = launch("ar01", &repo);
    open_on(&mut app, "Second");
    assert_eq!(
        label_of(&mut app, "archive-revision").as_deref(),
        Some(second.as_str())
    );
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "archive-dialog"))
        .unwrap();
    // Escape closes it too.
    open_on(&mut app, "First");
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("closed by Escape", |n| absent(n, "archive-dialog"))
        .unwrap();
    // Two commits selected: no Archive row (`hidden: !isSingle`).
    app.click_id_with_label("row-commit", "Third").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.click_id_with_label_holding("row-commit", "Second", true, false)
        .unwrap();
    app.right_click_id_with_label("row-commit", "Second").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    assert!(absent(&app.inspect().unwrap().0, "grid-menu-archive"));
    assert!(app.quit().unwrap());
}

/// "Save as… writes a zip of the revision to the chosen file": the revision box is changed to "First", Save as… asks the app for a file
/// (suggesting `<folder>-<8 characters of the id>.zip`), the dialog closes, the process window says Done and the file is byte for byte
/// what `git archive --format=zip` writes for "First".
#[test]
fn ar_02_save_as_writes_a_zip_of_the_revision_to_the_chosen_file() {
    let (repo, [first, _, _]) = history();
    let out = target("rev.zip");
    let mut app = launch("ar02", &repo);
    app.fake_pick_save_file(Some(&out)).unwrap();
    open_on(&mut app, "Third");
    replace_text(&mut app, "archive-revision", &first);
    wait_for_card(&mut app, "First");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "archive-dialog"))
        .unwrap();
    finish_process(&mut app);
    let bytes = written(&out);
    assert_eq!(&bytes[..2], b"PK", "a zip starts with PK");
    assert_eq!(bytes, git_archive(&repo, &["--format=zip", &first]));
    let folder = repo.path().file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(
        app.last_save_name().unwrap(),
        Some(format!("{folder}-{}.zip", &first[..8]))
    );
    assert!(app.quit().unwrap());
}

/// "the tar format and a path filter produce a tar with just those files": the box of paths is off until "Archive specific paths only" is
/// ticked; with tar, `b.txt` and "Second" the file is what `git archive --format=tar <second> -- b.txt` writes, and the name suggested ends in `.tar`.
#[test]
fn ar_03_tar_and_a_path_filter_write_a_tar_with_just_those_files() {
    let (repo, [_, second, _]) = history();
    let out = target("rev.tar");
    let mut app = launch("ar03", &repo);
    app.fake_pick_save_file(Some(&out)).unwrap();
    open_on(&mut app, "Third");
    replace_text(&mut app, "archive-revision", &second);
    wait_for_card(&mut app, "Second");
    app.click_id("archive-format-tar").unwrap();
    assert!(!node(&mut app, "archive-paths").enabled, "off until it is ticked");
    app.click_id("archive-use-paths").unwrap();
    app.wait_for("the box is on", |n| {
        n.iter().any(|x| x.id == "archive-paths" && x.enabled)
    })
    .unwrap();
    replace_text(&mut app, "archive-paths", "b.txt");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "archive-dialog"))
        .unwrap();
    finish_process(&mut app);
    let bytes = written(&out);
    assert_eq!(
        bytes,
        git_archive(&repo, &["--format=tar", &second, "--", "b.txt"])
    );
    let listing = String::from_utf8_lossy(&bytes);
    assert!(listing.contains("b.txt") && !listing.contains("a.txt"));
    let folder = repo.path().file_name().unwrap().to_string_lossy().into_owned();
    assert_eq!(
        app.last_save_name().unwrap(),
        Some(format!("{folder}-{}.tar", &second[..8]))
    );
    assert!(app.quit().unwrap());
}

/// "cancelling the save dialog creates nothing and keeps the window usable": nothing is written, no process window opens, the dialog stays
/// with Save as… on again, and a second press with a path then writes the file.
#[test]
fn ar_04_a_cancelled_save_dialog_changes_nothing_and_the_next_press_works() {
    let (repo, [first, _, _]) = history();
    let out = target("later.zip");
    let mut app = launch("ar04", &repo);
    app.fake_pick_save_file(None).unwrap();
    open_on(&mut app, "First");
    app.click_id("dialog-ok").unwrap();
    // The picker was asked (the name it was asked to suggest is recorded) and the dialog is as it was.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while app.last_save_name().unwrap().is_none() {
        assert!(std::time::Instant::now() < until, "the picker was never asked");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    app.wait_for("Save as… is on again", |n| {
        n.iter().any(|x| x.id == "dialog-ok" && x.enabled)
    })
    .unwrap();
    let nodes = app.inspect().unwrap().0;
    assert!(!absent(&nodes, "archive-dialog"));
    assert!(absent(&nodes, "process-dialog"));
    assert!(absent(&nodes, "dialog-error"), "a cancel is not an error");
    assert!(!out.exists());
    // The next press, answered with a path, writes the file.
    app.fake_pick_save_file(Some(&out)).unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "archive-dialog"))
        .unwrap();
    finish_process(&mut app);
    assert_eq!(written(&out), git_archive(&repo, &["--format=zip", &first]));
    assert!(app.quit().unwrap());
}

/// "No revision selected.": a box that names no commit stops the press before the picker is asked; the words show in the red box and go
/// when the next press starts.
#[test]
fn ar_05_a_revision_that_names_no_commit_says_so_and_asks_for_no_file() {
    let (repo, _) = history();
    let mut app = launch("ar05", &repo);
    open_on(&mut app, "Third");
    replace_text(&mut app, "archive-revision", "no-such-branch");
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("dialog-error").unwrap();
    assert_eq!(
        label_of(&mut app, "dialog-error").as_deref(),
        Some("No revision selected.")
    );
    assert_eq!(app.last_save_name().unwrap(), None, "no file was asked for");
    assert!(node(&mut app, "dialog-ok").enabled);
    // A blank box says the same.
    replace_text(&mut app, "archive-revision", "");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the message again", |n| {
        n.iter()
            .any(|x| x.id == "dialog-error" && x.label.as_deref() == Some("No revision selected."))
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// "Take the files that have changed from the revision above to this one and archive only those": the file is asked for first, then the
/// other box is looked up ("Choose the revision to compare with." when it is empty); with "First" in it the archive holds the files that
/// changed between First and Third without the deleted `a.txt`: what `git archive third -- b.txt c.txt` writes.
#[test]
fn ar_06_the_changed_files_between_two_revisions_are_archived_without_the_deleted_ones() {
    let (repo, [first, _, third]) = history();
    let out = target("changed.zip");
    let mut app = launch("ar06", &repo);
    app.fake_pick_save_file(Some(&out)).unwrap();
    open_on(&mut app, "Third");
    app.click_id("archive-use-diff").unwrap();
    // 1. The box is empty: the picker is asked first (the original's order), then the message; nothing is written.
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("dialog-error").unwrap();
    assert_eq!(
        label_of(&mut app, "dialog-error").as_deref(),
        Some("Choose the revision to compare with.")
    );
    assert!(
        app.last_save_name().unwrap().is_some(),
        "the file was asked for first"
    );
    assert!(!out.exists());
    // 2. With the other revision typed the press goes through.
    replace_text(&mut app, "archive-diff-revision", &first);
    app.fake_pick_save_file(Some(&out)).unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "archive-dialog"))
        .unwrap();
    finish_process(&mut app);
    let bytes = written(&out);
    assert_eq!(
        bytes,
        git_archive(&repo, &["--format=zip", &third, "--", "b.txt", "c.txt"])
    );
    assert!(app.quit().unwrap());
}

/// Enter in the revision box is a press of Save as… (the form's submit); Enter in the box of paths is a new line, and the typed lines (blank
/// ones dropped) are the paths: on "Second" the lines `b.txt`, an empty one and one of spaces give the tar `git archive` writes for `b.txt`
/// alone (an empty path left in would make git archive everything).
#[test]
fn ar_07_enter_submits_from_the_revision_box_and_is_a_new_line_in_the_paths_box() {
    let (repo, [_, second, _]) = history();
    let out = target("lines.tar");
    let mut app = launch("ar07", &repo);
    app.fake_pick_save_file(Some(&out)).unwrap();
    open_on(&mut app, "Third");
    replace_text(&mut app, "archive-revision", &second);
    wait_for_card(&mut app, "Second");
    app.click_id("archive-format-tar").unwrap();
    app.click_id("archive-use-paths").unwrap();
    // 1. A path, an empty line and a line of spaces: Enter did not submit.
    app.click_id("archive-paths").unwrap();
    app.call("ui.text", json!({ "text": "b.txt" })).unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.call("ui.text", json!({ "text": "   " })).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(
        label_of(&mut app, "archive-paths").as_deref(),
        Some("b.txt\n\n   ")
    );
    assert!(!absent(&app.inspect().unwrap().0, "archive-dialog"));
    assert_eq!(app.last_save_name().unwrap(), None);
    // 2. Enter in the revision box presses Save as….
    app.click_id("archive-revision").unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "archive-dialog"))
        .unwrap();
    finish_process(&mut app);
    assert_eq!(
        written(&out),
        git_archive(&repo, &["--format=tar", &second, "--", "b.txt"])
    );
    assert!(app.quit().unwrap());
}

/// The card's "Choose…" opens the commit chooser; a double click on a row puts that commit's full id in the box and the card follows; the
/// dialog stays open.
#[test]
fn ar_08_choose_puts_the_pick_in_the_box() {
    let (repo, [first, _, _]) = history();
    let mut app = launch("ar08", &repo);
    open_on(&mut app, "Third");
    app.click_id("commit-summary-choose").unwrap();
    app.wait_for_id("choose-commit-dialog").unwrap();
    app.wait_for("the rows", |n| {
        n.iter().filter(|x| x.id == "choose-commit-row").count() == 3
    })
    .unwrap();
    let words = app.labels_of_all("choose-commit-row").unwrap();
    // The arrows walk the list from the row pressed (`ListBox`): down to "First", which OK then picks.
    let second_row = words.iter().find(|w| w.contains("Second")).unwrap().clone();
    app.click_id_with_label("choose-commit-row", &second_row).unwrap();
    app.key("ArrowDown", false, false, false).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.click_id("choose-commit-ok").unwrap();
    app.wait_for("the chooser closed", |n| absent(n, "choose-commit-dialog"))
        .unwrap();
    assert_eq!(
        label_of(&mut app, "archive-revision").as_deref(),
        Some(first.as_str())
    );
    wait_for_card(&mut app, "First");
    assert!(!absent(&app.inspect().unwrap().0, "archive-dialog"));
    assert!(app.quit().unwrap());
}

/// The numbers of the dialog's CSS (`OperationDialog width={640} height={600} resizable`, the panel presentation: 12 px of padding, a `<p>`
/// with 4 px margins, a 24 px box, the card, `.ui-groupbox` with its legend, check boxes with 3 px margins, a 3-row text area, the radios):
/// the panel is 640 × 600 and each part sits where block flow puts it.
#[test]
fn ar_09_the_dialog_is_laid_out_by_the_css_numbers() {
    let (repo, _) = history();
    let mut app = launch("ar09", &repo);
    open_on(&mut app, "Third");
    let panel = node(&mut app, "archive-dialog").rect;
    assert_eq!((panel[2] - panel[0], panel[3] - panel[1]), (640.0, 600.0));
    let revision = node(&mut app, "archive-revision").rect;
    let card = node(&mut app, "commit-summary").rect;
    let use_paths = node(&mut app, "archive-use-paths").rect;
    let paths = node(&mut app, "archive-paths").rect;
    let use_diff = node(&mut app, "archive-use-diff").rect;
    let diff = node(&mut app, "archive-diff-revision").rect;
    let zip = node(&mut app, "archive-format-zip").rect;
    let tar = node(&mut app, "archive-format-tar").rect;
    let close = |a: f64, b: f64| (a - b).abs() < 0.6;
    // 1. The boxes are 602 wide (the panel less 2 × (1 + 12 + 6) of border and padding) and 24 high; the card follows the first at once.
    assert!(close(revision[2] - revision[0], 602.0), "{revision:?}");
    assert!(close(revision[3] - revision[1], 24.0));
    assert!(close(card[1], revision[3]), "the card under the box");
    assert!(close(diff[2] - diff[0], 602.0) && close(diff[3] - diff[1], 24.0));
    assert!(close(paths[2] - paths[0], 602.0));
    // 2. The text area is three 18.2 px lines, 5 px of padding and the border: 66.6; a check box's row is 17.55 under 3 px margins and
    //    its 15 px box is centred in it (1.275 from the row's top).
    let centre = (17.55 - 15.0) / 2.0;
    assert!(close(paths[3] - paths[1], 66.6), "{paths:?}");
    assert!(
        close(paths[1] - use_paths[1], 17.55 + 3.0 - centre),
        "{paths:?} {use_paths:?}"
    );
    assert!(close(use_diff[1] - paths[3], 3.0 + centre));
    assert!(close(diff[1] - use_diff[1], 17.55 + 3.0 - centre));
    // 3. The second group starts under the second box: its head (10 + 1 + 8 + 17.55 + 6 = 42.55) and the radios, side by side.
    assert!(close(zip[1] - diff[3], 42.55 + centre), "{zip:?} {diff:?}");
    assert!(close(zip[1], tar[1]) && tar[0] > zip[2]);
    assert!(close(tar[0] - zip[2], 14.0), "14 px between the radios");
    assert!(app.quit().unwrap());
}
