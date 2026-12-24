//! E2E suite `conflicts` (card P7-01b): the Resolve merge conflicts dialog, opened from the Commit dialog's "Solve merge conflicts"
//! button during a merge, driven through the real window and proven with real git in a real repository.
//!
//! Ported from the original `tools-dialogs.test.ts` ("Resolve merge conflicts: editing by hand" 2 cases, "Commit dialog during a
//! merge"). Adaptations, each because of how the Rust window differs from the browser one:
//! - the original reaches the dialog from the menu bar (`Commands › Solve merge conflicts`) or the banner; the native macOS menu has no
//!   host here and the banner is the next card (P7-01c), so the Commit dialog's button is the way in, which the original also has;
//! - the original's text box is filled with Playwright's `fill`; here the text is selected and typed over, which is what a person does.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// A repository that `git merge topic` leaves with four conflicts, one of each kind the dialog names:
/// `a.txt` changed on both sides, `b.txt` added on both sides, `c.txt` deleted here and changed there, `d.txt` changed here and
/// deleted there. The merge has been started (and stopped) when this returns.
fn conflicted() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "base a\n", "base").unwrap();
    repo.commit_file("c.txt", "base c\n", "base c").unwrap();
    repo.commit_file("d.txt", "base d\n", "base d").unwrap();
    // 1. `topic`: changes a, adds b, changes c, deletes d.
    repo.git(&["checkout", "-q", "-b", "topic"]).unwrap();
    repo.commit_file("a.txt", "topic a\n", "topic a").unwrap();
    repo.commit_file("b.txt", "topic b\n", "topic b").unwrap();
    repo.commit_file("c.txt", "topic c\n", "topic c").unwrap();
    repo.git(&["rm", "-q", "d.txt"]).unwrap();
    repo.git(&["commit", "-q", "-m", "topic drops d"]).unwrap();
    // 2. `main`: changes a, adds b, deletes c, changes d.
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("a.txt", "main a\n", "main a").unwrap();
    repo.commit_file("b.txt", "main b\n", "main b").unwrap();
    repo.git(&["rm", "-q", "c.txt"]).unwrap();
    repo.git(&["commit", "-q", "-m", "main drops c"]).unwrap();
    repo.commit_file("d.txt", "main d\n", "main d").unwrap();
    // 3. The merge stops on the four conflicts (git itself says so: it exits with 1).
    assert!(repo.git(&["merge", "topic"]).is_err(), "the merge has to stop");
    repo
}

/// The unmerged paths git reports, sorted.
fn unmerged(repo: &TempRepo) -> Vec<String> {
    let out = repo.git(&["diff", "--name-only", "--diff-filter=U"]).unwrap();
    out.lines().map(str::to_owned).collect()
}

/// Starts the app on the repository, opens its Commit dialog during the merge and presses "Solve merge conflicts"; returns with the
/// resolver open.
fn open_resolver(label: &str, repo: &TempRepo) -> App {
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
    // The window reads the repository's state when it opens it, so the merge git stopped in is known; Refresh makes sure.
    app.click_id("toolbar-refresh").unwrap();
    app.wait_idle().unwrap();
    app.click_id("toolbar-commit").unwrap();
    app.wait_for_id("commit-dialog").unwrap();
    app.wait_for("the Solve merge conflicts button", |n| {
        !absent(n, "commit-solve-conflicts")
    })
    .unwrap();
    app.click_id("commit-solve-conflicts").unwrap();
    app.wait_for_id("resolve-conflicts-dialog").unwrap();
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

/// Waits until the list shows a row for `path`.
fn wait_for_item(app: &mut App, path: &str) {
    let id = format!("conflict-item:{path}");
    app.wait_for(&format!("the row {path}"), |n| !absent(n, &id))
        .unwrap();
}

/// Waits until the line under the list says `sentence`.
fn wait_for_sentence(app: &mut App, sentence: &str) {
    app.wait_for(&format!("the line \"{sentence}\""), |n| {
        label_of(n, "conflict-description").as_deref() == Some(sentence)
    })
    .unwrap();
}

/// The working file `path`.
fn read(repo: &TempRepo, path: &str) -> String {
    std::fs::read_to_string(repo.path().join(path)).unwrap()
}

/// Case 1 (the dialog lists the files and names each kind of conflict; `describeConflict`): the Commit dialog's button opens the
/// resolver with git's four conflicts; the first is chosen and the line under the list says what kind it is; choosing another file
/// changes the line. Git is the witness of what the files are.
#[test]
fn conf_01_the_dialog_lists_the_conflicts_and_names_each_kind() {
    let repo = conflicted();
    assert_eq!(unmerged(&repo), ["a.txt", "b.txt", "c.txt", "d.txt"]);
    let mut app = open_resolver("conf-01", &repo);
    // 1. The four files in git's order, the first one chosen.
    for path in ["a.txt", "b.txt", "c.txt", "d.txt"] {
        wait_for_item(&mut app, path);
    }
    wait_for_sentence(&mut app, "Modified on both sides.");
    // 2. Each file says what happened to it.
    for (path, sentence) in [
        ("b.txt", "Added on both sides."),
        ("c.txt", "Deleted locally, modified remotely."),
        ("d.txt", "Modified locally, deleted remotely."),
        ("a.txt", "Modified on both sides."),
    ] {
        app.click_id(&format!("conflict-item:{path}")).unwrap();
        wait_for_sentence(&mut app, sentence);
    }
    // 3. With a file chosen every button is on, and the "Manual merge" tab is there.
    let nodes = app.inspect().unwrap().0;
    for id in [
        "conflict-ours",
        "conflict-theirs",
        "conflict-manual",
        "conflict-delete",
        "conflict-edit",
        "conflict-mergetool",
        "conflict-rescan",
    ] {
        assert!(enabled(&nodes, id), "{id} is on");
    }
    assert!(!absent(&nodes, "tab-edit"), "the Manual merge tab");
    // 4. Nothing was changed by looking.
    assert_eq!(unmerged(&repo), ["a.txt", "b.txt", "c.txt", "d.txt"]);
    assert!(app.quit().unwrap());
}

/// Case 2 (`Choose local (ours)` and `Choose remote (theirs)`, `tools-dialogs.test.ts`): the file becomes that side's, git no longer
/// lists it as unmerged, the row leaves the list and the next file is chosen.
#[test]
fn conf_02_ours_and_theirs_settle_a_file_with_that_side() {
    let repo = conflicted();
    let mut app = open_resolver("conf-02", &repo);
    wait_for_item(&mut app, "a.txt");
    // 1. a.txt: the local side.
    app.click_id("conflict-ours").unwrap();
    wait_for_git(&repo, &["diff", "--name-only", "--diff-filter=U"], |out| {
        !out.contains("a.txt")
    });
    assert_eq!(read(&repo, "a.txt"), "main a\n");
    app.wait_for("the row a.txt left the list", |n| {
        absent(n, "conflict-item:a.txt")
    })
    .unwrap();
    // 2. b.txt is chosen now (the first of what is left); the remote side.
    wait_for_sentence(&mut app, "Added on both sides.");
    app.click_id("conflict-theirs").unwrap();
    wait_for_git(&repo, &["diff", "--name-only", "--diff-filter=U"], |out| {
        !out.contains("b.txt")
    });
    assert_eq!(read(&repo, "b.txt"), "topic b\n");
    assert_eq!(unmerged(&repo), ["c.txt", "d.txt"]);
    assert!(app.quit().unwrap());
}

/// Case 3 (`Edit manually`, `tools-dialogs.test.ts`): the tab shows the file with git's markers; the text typed over it is written and
/// staged by "Save and mark resolved", and the dialog is back on the list without the file.
#[test]
fn conf_03_edit_manually_saves_and_marks_the_file_resolved() {
    let repo = conflicted();
    let mut app = open_resolver("conf-03", &repo);
    wait_for_item(&mut app, "a.txt");
    // 1. The editor loads the working file, markers and all.
    app.click_id("conflict-edit").unwrap();
    let nodes = app
        .wait_for("the editor with the markers", |n| {
            label_of(n, "conflict-editor").is_some_and(|text| text.contains("<<<<<<<"))
        })
        .unwrap();
    let shown = label_of(&nodes, "conflict-editor").unwrap();
    assert!(shown.contains("main a") && shown.contains("topic a") && shown.contains(">>>>>>>"));
    // 2. Typed over, saved: git has the file resolved and the file holds exactly what was typed.
    app.click_id("conflict-editor").unwrap();
    app.key("A", true, false, false).unwrap();
    app.call("ui.text", json!({ "text": "Both sides" })).unwrap();
    app.wait_settled().unwrap();
    app.click_id("conflict-save").unwrap();
    wait_for_git(&repo, &["diff", "--name-only", "--diff-filter=U"], |out| {
        !out.contains("a.txt")
    });
    assert_eq!(read(&repo, "a.txt"), "Both sides");
    assert_eq!(repo.git(&["show", ":a.txt"]).unwrap(), "Both sides");
    // 3. Back on the list, a.txt is gone from it.
    app.wait_for("the list again without a.txt", |n| {
        absent(n, "conflict-editor") && absent(n, "conflict-item:a.txt") && !absent(n, "conflict-item:b.txt")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// Case 4 ("Back", "Mark as solved"): Back leaves the file as it was (still unmerged); "Mark as solved" takes the file as it is on
/// disk (here: edited by the person in their own editor) and stages exactly that.
#[test]
fn conf_04_back_changes_nothing_and_mark_as_solved_takes_the_file_as_it_is() {
    let repo = conflicted();
    let mut app = open_resolver("conf-04", &repo);
    wait_for_item(&mut app, "a.txt");
    // 1. Edit manually, then Back: nothing was written, nothing staged.
    app.click_id("conflict-edit").unwrap();
    app.wait_for("the editor", |n| !absent(n, "conflict-editor"))
        .unwrap();
    app.click_id("conflict-back").unwrap();
    app.wait_for("the list", |n| absent(n, "conflict-editor"))
        .unwrap();
    assert!(read(&repo, "a.txt").contains("<<<<<<<"));
    assert!(unmerged(&repo).contains(&"a.txt".to_owned()));
    // 2. The person fixes the file elsewhere; "Mark as solved" stages what is there.
    repo.write("a.txt", "fixed elsewhere\n").unwrap();
    app.click_id("conflict-manual").unwrap();
    wait_for_git(&repo, &["diff", "--name-only", "--diff-filter=U"], |out| {
        !out.contains("a.txt")
    });
    assert_eq!(repo.git(&["show", ":a.txt"]).unwrap(), "fixed elsewhere");
    assert!(app.quit().unwrap());
}

/// Case 5 ("Delete file"): the conflict of a file deleted on one side and changed on the other is settled by deleting it: git has no
/// such file any more and does not list it as unmerged.
#[test]
fn conf_05_delete_file_settles_a_delete_modify_conflict() {
    let repo = conflicted();
    let mut app = open_resolver("conf-05", &repo);
    wait_for_item(&mut app, "c.txt");
    app.click_id("conflict-item:c.txt").unwrap();
    wait_for_sentence(&mut app, "Deleted locally, modified remotely.");
    app.click_id("conflict-delete").unwrap();
    wait_for_git(&repo, &["diff", "--name-only", "--diff-filter=U"], |out| {
        !out.contains("c.txt")
    });
    assert!(!repo.path().join("c.txt").exists());
    assert!(!repo.git(&["ls-files"]).unwrap().contains("c.txt"));
    app.wait_for("the row c.txt left the list", |n| {
        absent(n, "conflict-item:c.txt")
    })
    .unwrap();
    assert!(app.quit().unwrap());
}

/// Case 6 (the list follows git; `getConflictsEmptyMessage`): files settled outside with git itself leave the list, and when the last
/// one goes it says "All conflicts are resolved.", the file buttons are off and there is no "Manual merge" tab. "Rescan merge
/// conflicts" is pressed first; this case cannot tell it from core's own re-read when the working tree changes (breaking Rescan left it
/// green), so what Rescan sends is proven by the unit test `each_button_sends_its_command_and_only_when_idle`.
#[test]
fn conf_06_the_list_follows_git_and_an_empty_list_says_all_resolved() {
    let repo = conflicted();
    let mut app = open_resolver("conf-06", &repo);
    wait_for_item(&mut app, "d.txt");
    // 1. Settle everything outside with git.
    for path in ["a.txt", "b.txt", "d.txt"] {
        repo.git(&["checkout", "--ours", path]).unwrap();
        repo.git(&["add", path]).unwrap();
    }
    repo.git(&["rm", "-q", "c.txt"]).unwrap();
    assert!(unmerged(&repo).is_empty());
    // 2. The dialog reads the list again when asked.
    app.click_id("conflict-rescan").unwrap();
    let nodes = app
        .wait_for("all conflicts are resolved", |n| !absent(n, "conflict-empty"))
        .unwrap();
    assert_eq!(
        label_of(&nodes, "conflict-empty").as_deref(),
        Some("All conflicts are resolved.")
    );
    assert!(absent(&nodes, "conflict-item:a.txt"));
    // 3. Nothing is chosen: the file buttons are off, the general ones are on, the line says to select a file.
    assert!(!enabled(&nodes, "conflict-ours"));
    assert!(!enabled(&nodes, "conflict-edit"));
    assert!(enabled(&nodes, "conflict-rescan"));
    assert!(absent(&nodes, "tab-edit"), "no Manual merge tab without a file");
    assert_eq!(
        label_of(&nodes, "conflict-description").as_deref(),
        Some("Select a file.")
    );
    assert!(app.quit().unwrap());
}

/// Case 7 ("Start mergetool"): the person's merge tool (here `cp "$REMOTE" "$MERGED"`, configured in the repository) is run by git on
/// the chosen file; when it ended the list is read again without that file.
#[test]
fn conf_07_start_mergetool_hands_the_file_to_the_configured_tool() {
    let repo = conflicted();
    repo.git(&["config", "merge.tool", "takeremote"]).unwrap();
    repo.git(&["config", "mergetool.takeremote.cmd", "cp \"$REMOTE\" \"$MERGED\""])
        .unwrap();
    repo.git(&["config", "mergetool.takeremote.trustExitCode", "true"])
        .unwrap();
    repo.git(&["config", "mergetool.keepBackup", "false"]).unwrap();
    let mut app = open_resolver("conf-07", &repo);
    wait_for_item(&mut app, "a.txt");
    app.click_id("conflict-mergetool").unwrap();
    wait_for_git(&repo, &["diff", "--name-only", "--diff-filter=U"], |out| {
        !out.contains("a.txt")
    });
    assert_eq!(read(&repo, "a.txt"), "topic a\n");
    app.wait_for("the row a.txt left the list", |n| {
        absent(n, "conflict-item:a.txt")
    })
    .unwrap();
    // The tool was given the chosen file only: the others are exactly as they were.
    assert_eq!(unmerged(&repo), ["b.txt", "c.txt", "d.txt"]);
    assert!(app.quit().unwrap());
}

/// Case 8 (`Dialog`'s Escape and the footer's Close): Escape closes only the resolver, the Commit dialog under it stays open; Close
/// does the same; neither settles anything.
#[test]
fn conf_08_escape_and_close_leave_the_commit_dialog_open_and_settle_nothing() {
    let repo = conflicted();
    let mut app = open_resolver("conf-08", &repo);
    wait_for_item(&mut app, "a.txt");
    // 1. Escape: the resolver is gone, the Commit dialog is not.
    app.key("Escape", false, false, false).unwrap();
    let nodes = app
        .wait_for("the resolver closed", |n| absent(n, "resolve-conflicts-dialog"))
        .unwrap();
    assert!(!absent(&nodes, "commit-dialog"), "the Commit dialog stays");
    // 2. Open it again; Close does the same.
    app.click_id("commit-solve-conflicts").unwrap();
    app.wait_for_id("resolve-conflicts-dialog").unwrap();
    wait_for_item(&mut app, "a.txt");
    app.click_id("dialog-ok").unwrap();
    let nodes = app
        .wait_for("the resolver closed", |n| absent(n, "resolve-conflicts-dialog"))
        .unwrap();
    assert!(!absent(&nodes, "commit-dialog"));
    // 3. Nothing was settled by any of it.
    assert_eq!(unmerged(&repo), ["a.txt", "b.txt", "c.txt", "d.txt"]);
    assert!(app.quit().unwrap());
}
