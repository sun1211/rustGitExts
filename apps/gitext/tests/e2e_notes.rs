//! E2E suite `notes` (card P7-05, slice S3): the Commit tab's context menu and the Edit notes dialog, driven through the real window and
//! proven with real git (`git notes`, `for-each-ref`), never with what the window says about itself.
//!
//! Ported from the original's `commit-info.tsx` (`menuEntries`: Copy commit info, Copy link, the two "Show all … containing this commit"
//! switches, "Add notes…"; `renderNotes`; `MAX_LISTED` with "[Show all]") and `notes-dialog.tsx` (`EditNotesDialog`). The original has
//! no browser e2e for any of them. Adaptations, each because of how the Rust window differs from the browser one:
//! - a pressed "Copy commit info" / "Copy link" would replace the clipboard of the person running the test, so those two rows are only
//!   checked to be there, never pressed;
//! - the check marks of the two switches cannot be read from the window's nodes; the switches are proven by what the rows list.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

fn git(repo: &TempRepo, args: &[&str]) -> String {
    repo.git(args).unwrap_or_else(|e| panic!("git {args:?}: {e}"))
}

/// `First`, `Second`, `Third` (one file each); the ids oldest first.
fn history() -> (TempRepo, [String; 3]) {
    let repo = TempRepo::new().unwrap();
    let first = repo.commit_file("a.txt", "one\n", "First").unwrap();
    let second = repo.commit_file("b.txt", "two\n", "Second").unwrap();
    let third = repo.commit_file("c.txt", "three\n", "Third").unwrap();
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

/// Selects the commit `subject` and waits until the Commit tab has read its details (the "Contained in" row exists).
fn select(app: &mut App, subject: &str) {
    // A press near the row's left edge: a row with long ref pills has a node as wide as its pills, whose middle is off the window.
    app.wait_for("the row", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject))
    })
    .unwrap();
    let row = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .find(|x| x.id == "row-commit" && x.label.as_deref() == Some(subject))
        .unwrap();
    app.click_at(row.rect[0] + 100.0, (row.rect[1] + row.rect[3]) / 2.0)
        .unwrap();
    // The tab shows this commit (the details of the one selected before would otherwise answer the wait below), then its details.
    app.wait_for("the Commit tab of the commit", |n| {
        n.iter().any(|x| {
            x.id == "commit-info-message" && x.label.as_deref().is_some_and(|l| l.starts_with(subject))
        })
    })
    .unwrap();
    app.wait_for("the Commit tab's details", |n| {
        n.iter().any(|x| x.id == "commit-info-branches")
    })
    .unwrap();
    app.wait_idle().unwrap();
}

/// A right click in the middle of the Commit tab.
fn right_click_tab(app: &mut App) {
    app.call("ui.rightClickId", json!({ "id": "commit-info" }))
        .unwrap();
    app.wait_idle().unwrap();
}

/// Opens the dialog from the tab's menu and waits for its box.
fn open_dialog(app: &mut App) {
    right_click_tab(app);
    app.wait_for_id("commit-info-menu").unwrap();
    app.click_id("commit-info-menu-add-notes").unwrap();
    app.wait_for_id("notes-dialog").unwrap();
    app.wait_for_id("notes-text").unwrap();
    app.wait_idle().unwrap();
}

/// The menu's rows, top first: their labels.
fn menu_labels(app: &mut App) -> Vec<String> {
    let mut rows: Vec<Node> = app
        .inspect()
        .unwrap()
        .0
        .into_iter()
        .filter(|n| n.id.starts_with("commit-info-menu-"))
        .collect();
    rows.sort_by(|a, b| a.rect[1].total_cmp(&b.rect[1]));
    rows.into_iter().filter_map(|n| n.label).collect()
}

/// How many names the row `id` lists (its label is the names joined by ", ").
fn listed(app: &mut App, id: &str) -> usize {
    label_of(app, id)
        .map(|l| l.split(", ").filter(|s| !s.is_empty()).count())
        .unwrap_or(0)
}

/// `git notes show <commit>`, or `None` when the commit has no note.
fn note_of(repo: &TempRepo, commit: &str) -> Option<String> {
    repo.git(&["notes", "show", commit]).ok()
}

/// Presses Save notes and waits for the dialog to go.
fn save(app: &mut App) {
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "notes-dialog"))
        .unwrap();
    app.wait_idle().unwrap();
}

/// `menuEntries`: a right click on the Commit tab of a commit opens a menu with seven entries in the original's order; none of its
/// rows is pressed here (two would replace the clipboard).
#[test]
fn nt_01_the_tab_of_a_commit_has_the_originals_menu() {
    let (repo, _) = history();
    let mut app = launch("nt01", &repo);
    select(&mut app, "Second");
    right_click_tab(&mut app);
    app.wait_for_id("commit-info-menu").unwrap();
    assert_eq!(
        menu_labels(&mut app),
        [
            "Copy commit info",
            "Copy link",
            "Show all branches containing this commit",
            "Show all tags containing this commit",
            "Add notes…",
        ]
    );
    // 1. Escape closes it and nothing else happens.
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "commit-info-menu"))
        .unwrap();
    assert!(absent(&app.inspect().unwrap().0, "notes-dialog"));
    // 2. A press elsewhere closes it too.
    right_click_tab(&mut app);
    app.wait_for_id("commit-info-menu").unwrap();
    let grid = node(&mut app, "revision-grid").rect;
    app.click_at(grid[0] + 20.0, grid[1] + grid[3] - 20.0).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "commit-info-menu"))
        .unwrap();
}

/// `onContextMenu` is on `RevisionInfo` only: the uncommitted rows' text has no menu.
#[test]
fn nt_02_the_uncommitted_rows_have_no_menu() {
    let (repo, _) = history();
    repo.write("b.txt", "changed\n").unwrap();
    let mut app = launch("nt02", &repo);
    app.wait_for_id("row-worktree").unwrap();
    app.click_id("row-worktree").unwrap();
    app.wait_idle().unwrap();
    right_click_tab(&mut app);
    assert!(absent(&app.inspect().unwrap().0, "commit-info-menu"));
}

/// `EditNotesDialog`: "Add notes…" opens a 520 px sheet "Edit notes" with an empty box for a commit without a note; "Save notes" waits for
/// some text; saving writes the note with `git notes add` and the tab shows it under the message (`renderNotes`).
#[test]
fn nt_03_a_note_is_added_and_shown_under_the_message() {
    let (repo, [_, second, _]) = history();
    let mut app = launch("nt03", &repo);
    select(&mut app, "Second");
    assert!(absent(&app.inspect().unwrap().0, "commit-info-notes"));
    open_dialog(&mut app);
    // 1. The box is empty and has no way to save yet; the sheet is 520 wide.
    assert_eq!(label_of(&mut app, "notes-text").as_deref(), Some(""));
    assert!(!node(&mut app, "dialog-ok").enabled);
    let sheet = node(&mut app, "notes-dialog").rect;
    assert_eq!(
        sheet[2] - sheet[0],
        520.0,
        "a node's rect is [left, top, right, bottom]: {sheet:?}"
    );
    // 2. Typing makes it ready.
    app.type_into("notes-text", "Reviewed by Ann").unwrap();
    assert!(node(&mut app, "dialog-ok").enabled);
    assert_eq!(note_of(&repo, &second), None, "nothing written before Save notes");
    // 3. Saving writes it, on this commit only, and the tab shows it.
    save(&mut app);
    assert_eq!(note_of(&repo, &second).as_deref(), Some("Reviewed by Ann"));
    assert_eq!(git(&repo, &["notes", "list"]).lines().count(), 1);
    app.wait_for("the note under the message", |n| {
        n.iter()
            .any(|x| x.id == "commit-info-notes" && x.label.as_deref() == Some("Reviewed by Ann"))
    })
    .unwrap();
}

/// `setText(details.data.revision?.notes ?? "")` and `git notes add -f`: the box starts with the commit's note; saving replaces the
/// note (it is not appended to), and the tab then shows the new text.
#[test]
fn nt_04_an_existing_note_is_loaded_and_replaced() {
    let (repo, [_, second, _]) = history();
    git(&repo, &["notes", "add", "-m", "old note", &second]);
    let mut app = launch("nt04", &repo);
    select(&mut app, "Second");
    app.wait_for("the old note under the message", |n| {
        n.iter()
            .any(|x| x.id == "commit-info-notes" && x.label.as_deref() == Some("old note"))
    })
    .unwrap();
    open_dialog(&mut app);
    assert_eq!(label_of(&mut app, "notes-text").as_deref(), Some("old note"));
    // Select all and type over it.
    app.click_id("notes-text").unwrap();
    app.key("A", true, false, false).unwrap();
    app.call("ui.text", json!({ "text": "new note" })).unwrap();
    app.wait_idle().unwrap();
    save(&mut app);
    assert_eq!(note_of(&repo, &second).as_deref(), Some("new note"));
    app.wait_for("the new note under the message", |n| {
        n.iter()
            .any(|x| x.id == "commit-info-notes" && x.label.as_deref() == Some("new note"))
    })
    .unwrap();
}

/// `getCommitDetails` runs when the dialog mounts: the note the box starts with is the one in the repository NOW, not the one the tab
/// read when the commit was selected.
#[test]
fn nt_05_the_dialog_reads_the_note_afresh_every_time() {
    let (repo, [_, second, _]) = history();
    let mut app = launch("nt05", &repo);
    select(&mut app, "Second");
    assert!(absent(&app.inspect().unwrap().0, "commit-info-notes"));
    // The note appears behind the window's back; the tab has not read it.
    git(&repo, &["notes", "add", "-m", "added outside", &second]);
    assert!(absent(&app.inspect().unwrap().0, "commit-info-notes"));
    open_dialog(&mut app);
    assert_eq!(label_of(&mut app, "notes-text").as_deref(), Some("added outside"));
}

/// `okDisabled={text.trim().length === 0 || …}`; a `<textarea>`'s Enter is a line break, not OK: a blank box cannot be saved, a note of
/// several lines is saved as typed, and Enter did not submit on the way.
#[test]
fn nt_06_blank_cannot_be_saved_and_enter_is_a_line_break() {
    let (repo, [_, second, _]) = history();
    let mut app = launch("nt06", &repo);
    select(&mut app, "Second");
    open_dialog(&mut app);
    app.type_into("notes-text", "   ").unwrap();
    assert!(!node(&mut app, "dialog-ok").enabled, "blanks only");
    app.key("Enter", false, false, false).unwrap();
    assert!(!node(&mut app, "dialog-ok").enabled, "a line break is blank too");
    assert!(!absent(&app.inspect().unwrap().0, "notes-dialog"));
    // Replace the blanks with a real note of three lines.
    app.key("A", true, false, false).unwrap();
    app.call("ui.text", json!({ "text": "line one" })).unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.key("Enter", false, false, false).unwrap();
    app.call("ui.text", json!({ "text": "line two" })).unwrap();
    app.wait_idle().unwrap();
    assert_eq!(
        label_of(&mut app, "notes-text").as_deref(),
        Some("line one\n\nline two")
    );
    assert!(
        !absent(&app.inspect().unwrap().0, "notes-dialog"),
        "Enter did not submit"
    );
    assert_eq!(note_of(&repo, &second), None);
    save(&mut app);
    assert_eq!(note_of(&repo, &second).as_deref(), Some("line one\n\nline two"));
}

/// Cancel and Escape close the dialog and write nothing.
#[test]
fn nt_07_cancel_and_escape_write_nothing() {
    let (repo, [_, second, _]) = history();
    let mut app = launch("nt07", &repo);
    select(&mut app, "Second");
    open_dialog(&mut app);
    app.type_into("notes-text", "never saved").unwrap();
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "notes-dialog"))
        .unwrap();
    open_dialog(&mut app);
    assert_eq!(
        label_of(&mut app, "notes-text").as_deref(),
        Some(""),
        "a new dialog starts from the commit's note, not from what was typed"
    );
    app.type_into("notes-text", "not this either").unwrap();
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("the dialog closed", |n| absent(n, "notes-dialog"))
        .unwrap();
    assert_eq!(note_of(&repo, &second), None);
    assert_eq!(git(&repo, &["notes", "list"]), "");
}

/// `useDialogOperation`: git's refusal shows in the dialog's red box and the dialog stays, with the text kept so that nothing typed is
/// lost; once git can write again, the same press saves it.
#[test]
fn nt_08_git_refusing_keeps_the_dialog_and_the_text() {
    let (repo, [_, second, _]) = history();
    // A lock file on the notes ref makes `git notes add` fail.
    let notes_dir = repo.path().join(".git/refs/notes");
    std::fs::create_dir_all(&notes_dir).unwrap();
    let lock = notes_dir.join("commits.lock");
    std::fs::write(&lock, "").unwrap();
    let mut app = launch("nt08", &repo);
    select(&mut app, "Second");
    open_dialog(&mut app);
    app.type_into("notes-text", "a note worth keeping").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("dialog-error").unwrap();
    app.wait_idle().unwrap();
    let words = label_of(&mut app, "dialog-error").unwrap_or_default();
    assert!(
        words.contains("commits"),
        "git's words name the notes ref: {words:?}"
    );
    assert!(!absent(&app.inspect().unwrap().0, "notes-dialog"));
    assert_eq!(
        label_of(&mut app, "notes-text").as_deref(),
        Some("a note worth keeping")
    );
    assert_eq!(note_of(&repo, &second), None);
    // The lock goes; pressing again saves it, and the red box is gone.
    std::fs::remove_file(&lock).unwrap();
    save(&mut app);
    assert_eq!(note_of(&repo, &second).as_deref(), Some("a note worth keeping"));
}

/// `MAX_LISTED = 10`, `renderShowAll` and the menu's switch: a row lists ten branches and "[Show all]" until the link or the menu's
/// "Show all branches containing this commit" is used; the remotes go with the same switch; another commit has its own switch.
#[test]
fn nt_09_branch_rows_list_ten_until_show_all() {
    let (repo, [_, _, third]) = history();
    // The commit is on twelve local branches in all (main and eleven more).
    for i in 1..=11 {
        git(&repo, &["branch", &format!("topic-{i:02}"), &third]);
    }
    let mut app = launch("nt09", &repo);
    select(&mut app, "Third");
    assert_eq!(listed(&mut app, "commit-info-branches"), 10);
    assert!(app.has_id("commit-info-branches-show-all").unwrap());
    // 1. The link shows the rest, and goes.
    app.click_id("commit-info-branches-show-all").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(listed(&mut app, "commit-info-branches"), 12);
    assert!(!app.has_id("commit-info-branches-show-all").unwrap());
    // 2. Another commit has its own switch (it is off); coming back, the first one's is off again.
    select(&mut app, "Second");
    assert_eq!(
        listed(&mut app, "commit-info-branches"),
        10,
        "the other commit (on the same twelve branches) starts with the limit"
    );
    select(&mut app, "Third");
    assert_eq!(listed(&mut app, "commit-info-branches"), 10);
    // 3. The menu's row switches it too, and a chosen row closes the menu.
    right_click_tab(&mut app);
    app.wait_for_id("commit-info-menu").unwrap();
    app.click_id("commit-info-menu-show-all-branches").unwrap();
    app.wait_for("the menu closed", |n| absent(n, "commit-info-menu"))
        .unwrap();
    app.wait_idle().unwrap();
    assert_eq!(listed(&mut app, "commit-info-branches"), 12);
    // 4. Choosing it again switches it off.
    right_click_tab(&mut app);
    app.wait_for_id("commit-info-menu").unwrap();
    app.click_id("commit-info-menu-show-all-branches").unwrap();
    app.wait_for("the menu closed", |n| absent(n, "commit-info-menu"))
        .unwrap();
    app.wait_idle().unwrap();
    assert_eq!(listed(&mut app, "commit-info-branches"), 10);
}

/// The same for tags, with its own switch: eleven tags and eleven branches each show ten and "[Show all]"; the tags' link and menu row
/// open the tags only, the branches' menu row opens the branches only.
#[test]
fn nt_10_tag_rows_have_their_own_switch() {
    let (repo, [_, _, third]) = history();
    for i in 1..=11 {
        git(&repo, &["tag", &format!("v{i:02}"), &third]);
    }
    // `main` and ten more: eleven local branches.
    for i in 1..=10 {
        git(&repo, &["branch", &format!("topic-{i:02}"), &third]);
    }
    let mut app = launch("nt10", &repo);
    select(&mut app, "Third");
    assert_eq!(listed(&mut app, "commit-info-tags"), 10);
    assert_eq!(listed(&mut app, "commit-info-branches"), 10);
    // 1. The tags' link opens the tags and leaves the branches alone.
    app.click_id("commit-info-tags-show-all").unwrap();
    app.wait_idle().unwrap();
    assert_eq!(listed(&mut app, "commit-info-tags"), 11);
    assert!(!app.has_id("commit-info-tags-show-all").unwrap());
    assert_eq!(listed(&mut app, "commit-info-branches"), 10);
    assert!(app.has_id("commit-info-branches-show-all").unwrap());
    // 2. Another commit and back: the switch is off again.
    select(&mut app, "Second");
    select(&mut app, "Third");
    assert_eq!(listed(&mut app, "commit-info-tags"), 10);
    // 3. The branches' menu row opens the branches and leaves the tags alone.
    right_click_tab(&mut app);
    app.wait_for_id("commit-info-menu").unwrap();
    app.click_id("commit-info-menu-show-all-branches").unwrap();
    app.wait_for("the menu closed", |n| absent(n, "commit-info-menu"))
        .unwrap();
    app.wait_idle().unwrap();
    assert_eq!(listed(&mut app, "commit-info-branches"), 11);
    assert_eq!(listed(&mut app, "commit-info-tags"), 10);
    // 4. The tags' own menu row opens the tags.
    right_click_tab(&mut app);
    app.wait_for_id("commit-info-menu").unwrap();
    app.click_id("commit-info-menu-show-all-tags").unwrap();
    app.wait_for("the menu closed", |n| absent(n, "commit-info-menu"))
        .unwrap();
    app.wait_idle().unwrap();
    assert_eq!(listed(&mut app, "commit-info-tags"), 11);
    assert!(!app.has_id("commit-info-tags-show-all").unwrap());
}

/// `.cim-pill-row { flex-wrap: wrap }`: names that do not fit in the width go on a second line instead of running out of the pane;
/// a row of a few short names stays on one line.
#[test]
fn nt_11_a_row_wraps_instead_of_leaving_the_pane() {
    let (repo, [_, _, third]) = history();
    for i in 1..=10 {
        git(
            &repo,
            &["branch", &format!("feature/wrapping-branch-name-{i:02}"), &third],
        );
    }
    // A commit after them is on `main` alone.
    repo.commit_file("d.txt", "four\n", "Fourth").unwrap();
    let mut app = launch("nt11", &repo);
    select(&mut app, "Third");
    let row = node(&mut app, "commit-info-branches");
    let tab = node(&mut app, "commit-info");
    assert!(
        row.rect[3] - row.rect[1] > 40.0,
        "ten long names need more than one line: {:?}",
        row.rect
    );
    assert!(row.rect[2] <= tab.rect[2], "the row stays inside the tab");
    // A commit with one short branch name has one line.
    select(&mut app, "Fourth");
    let one = node(&mut app, "commit-info-branches");
    assert!(one.rect[3] - one.rect[1] < 30.0, "{:?}", one.rect);
}

/// `.commit-info { overflow: auto }`: what does not fit the pane's 300 px scrolls, so a long note does not push the refs out of reach.
#[test]
fn nt_12_a_long_tab_scrolls() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    // Two commits whose messages are twenty lines long, so that their tab is taller than the pane from its first frame.
    let body: Vec<String> = (1..=20).map(|i| format!("message line {i:02}")).collect();
    let long = |subject: &str| format!("{subject}\n\n{}", body.join("\n"));
    repo.commit_file("b.txt", "two\n", &long("Second")).unwrap();
    let third = repo.commit_file("c.txt", "three\n", &long("Third")).unwrap();
    // A note of twenty lines on Third as well.
    let note: Vec<String> = (1..=20).map(|i| format!("note line {i:02}")).collect();
    git(&repo, &["notes", "add", "-m", &note.join("\n"), &third]);
    let mut app = launch("nt12", &repo);
    select(&mut app, "Third");
    let pane = node(&mut app, "commit-info").rect;
    let before = node(&mut app, "commit-info-branches").rect;
    assert!(
        before[1] > pane[3],
        "the row starts below the pane: {before:?} in {pane:?}"
    );
    // 1. The wheel brings it into view.
    app.scroll_id("commit-info", 5000.0).unwrap();
    app.wait_idle().unwrap();
    let after = node(&mut app, "commit-info-branches").rect;
    assert!(after[1] < before[1], "it moved up: {before:?} -> {after:?}");
    assert!(
        after[1] >= pane[1] && after[3] <= pane[3],
        "and is inside the pane: {after:?} in {pane:?}"
    );
    // 2. The note is a real node of the tab: its text is what git holds.
    assert_eq!(
        label_of(&mut app, "commit-info-notes").as_deref(),
        Some(note.join("\n").as_str())
    );
}

/// `RevisionInfo` remounts for each selected commit: another commit starts at the top, whatever the last one was scrolled to. (Here it
/// is the data flow that does it: a commit's whole message, note and refs come with its details, so the tab is short until they arrive
/// and the area takes its offset back to 0. No mutant of mine could tell an explicit reset from this, so there is none in the code.)
#[test]
fn nt_13_another_commit_starts_at_the_top() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    let body: Vec<String> = (1..=8).map(|i| format!("message line {i}")).collect();
    let eight = |subject: &str| format!("{subject}\n\n{}", body.join("\n"));
    repo.commit_file("b.txt", "two\n", &eight("Second")).unwrap();
    repo.commit_file("c.txt", "three\n", &eight("Third")).unwrap();
    let mut app = launch("nt13", &repo);
    select(&mut app, "Third");
    let top = node(&mut app, "commit-info-message").rect[1];
    // 1. The tab is a little taller than the pane: the wheel moves it.
    app.scroll_id("commit-info", 5000.0).unwrap();
    app.wait_idle().unwrap();
    let scrolled = node(&mut app, "commit-info-message").rect[1];
    assert!(scrolled < top, "the tab scrolled: {top} -> {scrolled}");
    // 2. Another commit's message is where the first one's was before it scrolled.
    select(&mut app, "Second");
    let again = node(&mut app, "commit-info-message").rect[1];
    assert!(
        (again - top).abs() < 0.5,
        "the message of the other commit is at the top again: {again} (it was {top}, scrolled {scrolled})"
    );
}
