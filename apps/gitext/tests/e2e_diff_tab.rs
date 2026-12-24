//! P5-04b: the Diff tab on uncommitted changes (`diff-tab.tsx`, `file-viewer.tsx`): the diff of a changed, a staged and an untracked file, and
//! staging, unstaging and discarding from it. What git holds afterwards is read with git itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

fn launch(repo: &TempRepo) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env: repo.env(),
        args: vec![repo.path().to_string_lossy().into_owned()],
        data_dir: Some(temp_dir("difftab").unwrap()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": 1280.0, "height": 900.0 }))
        .unwrap();
    app.wait_for_id("row-commit").unwrap();
    app.wait_idle().unwrap();
    app
}

/// Twenty numbered lines; `edit` replaces some of them.
fn lines(edit: &[(usize, &str)]) -> String {
    (1..=20)
        .map(|n| match edit.iter().find(|(at, _)| *at == n) {
            Some((_, text)) => format!("{text}\n"),
            None => format!("line {n}\n"),
        })
        .collect()
}

/// `src/a.txt` committed with twenty lines, then lines 2 and 18 changed in the working tree (two hunks).
fn repo_with_two_hunks(name: &str) -> TempRepo {
    let repo = TempRepo::in_folder(name).unwrap();
    std::fs::create_dir_all(repo.path().join("src")).unwrap();
    std::fs::write(repo.path().join("src/a.txt"), lines(&[])).unwrap();
    repo.commit_file("other.txt", "other\n", "First").unwrap();
    std::fs::write(
        repo.path().join("src/a.txt"),
        lines(&[(2, "second"), (18, "eighteenth")]),
    )
    .unwrap();
    repo
}

fn open_file(app: &mut App, row: &str, file: &str) {
    app.wait_for_id(row).unwrap();
    app.click_id(row).unwrap();
    app.click_id("tab-diff").unwrap();
    app.wait_for_id("diff-file-row").unwrap();
    app.click_id_with_label("diff-file-row", file).unwrap();
}

/// Waits until git's own answer is `want`.
fn until(app: &mut App, what: &str, mut ok: impl FnMut() -> bool) {
    for _ in 0..100 {
        if ok() {
            return;
        }
        app.wait_settled().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("never: {what}");
}

fn gone(app: &mut App, id: &str) {
    app.wait_for(&format!("{id} gone"), |n: &[Node]| n.iter().all(|x| x.id != id))
        .unwrap();
}

fn staged(repo: &TempRepo) -> String {
    repo.git(&["diff", "--cached", "-U0"]).unwrap()
}

fn on_disk(repo: &TempRepo) -> String {
    std::fs::read_to_string(repo.path().join("src/a.txt")).unwrap()
}

/// Spec `fetchDiff` case "worktree", `getHunkApplier`, `renderApplyBar`: the working tree's diff has a "Stage hunk" per hunk and a box per
/// changed line; a hunk's button stages that hunk only, the bar the ticked lines only.
#[test]
fn dt_01_a_hunk_and_single_lines_are_staged_from_the_diff_tab() {
    let repo = repo_with_two_hunks("stagehunk");
    let mut app = launch(&repo);
    open_file(&mut app, "row-worktree", "src/a.txt");
    app.wait_for_id("diff-hunk-apply-1").unwrap();
    // 1. The header names the file and its status.
    assert_eq!(
        app.label_of("file-viewer-header").unwrap().as_deref(),
        Some("src/a.txt Modified")
    );
    assert_eq!(
        app.label_of("diff-hunk-apply-0").unwrap().as_deref(),
        Some("Stage hunk")
    );
    // 2. The second hunk goes to the index, the first stays; the file on disk does not change.
    app.click_id("diff-hunk-apply-1").unwrap();
    until(&mut app, "the second hunk is staged", || {
        staged(&repo).contains("+eighteenth")
    });
    assert!(!staged(&repo).contains("+second"));
    assert_eq!(on_disk(&repo), lines(&[(2, "second"), (18, "eighteenth")]));
    // 3. The file is now in the index too, so the list starts over with no file chosen (`[source, statusSignature]`). Chosen again, one
    //    hunk is left. Its added line alone is ticked and staged.
    gone(&mut app, "file-viewer-header");
    app.click_id_with_label("diff-file-row", "src/a.txt").unwrap();
    app.wait_for_id("diff-hunk-apply-0").unwrap();
    gone(&mut app, "diff-hunk-apply-1");
    let nodes = app.inspect().unwrap().0;
    let boxes: Vec<String> = nodes
        .iter()
        .filter(|n| n.id.starts_with("diff-line-checkbox-0-"))
        .map(|n| n.id.clone())
        .collect();
    assert_eq!(boxes.len(), 2, "one removed and one added line: {boxes:?}");
    app.click_id(&boxes[1]).unwrap();
    app.wait_for_id("diff-apply-bar").unwrap();
    assert_eq!(
        app.label_of("diff-apply-bar").unwrap().as_deref(),
        Some("1 selected line")
    );
    app.click_id("diff-apply-lines").unwrap();
    until(&mut app, "the added line is staged", || {
        staged(&repo).contains("+second")
    });
    assert!(!staged(&repo).contains("-line 2\n"), "{}", staged(&repo));
    assert!(app.quit().unwrap());
}

/// Spec `discardPatch`: "Discard hunk" asks first; no keeps the change, yes takes this hunk out of the working tree and leaves the other.
#[test]
fn dt_02_discard_hunk_asks_and_takes_only_that_hunk() {
    let repo = repo_with_two_hunks("discardhunk");
    let both = lines(&[(2, "second"), (18, "eighteenth")]);
    let mut app = launch(&repo);
    open_file(&mut app, "row-worktree", "src/a.txt");
    app.wait_for_id("diff-hunk-discard-1").unwrap();
    // 1. Escape is no, Enter is not a yes either (a destructive question).
    for key in ["Escape", "Enter"] {
        app.click_id("diff-hunk-discard-1").unwrap();
        app.wait_for_id("confirm-dialog").unwrap();
        app.key(key, false, false, false).unwrap();
        gone(&mut app, "confirm-dialog");
        app.wait_idle().unwrap();
        assert_eq!(on_disk(&repo), both, "after {key}");
    }
    // 2. Yes: the second hunk is gone from the file, the first is still there, nothing is staged.
    app.click_id("diff-hunk-discard-1").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id_with_label("dialog-ok", "Discard Hunk").unwrap();
    until(&mut app, "the hunk is discarded", || on_disk(&repo) != both);
    assert_eq!(on_disk(&repo), lines(&[(2, "second")]));
    assert_eq!(staged(&repo), "");
    // The file is still a changed file, so it stays chosen and its diff is read again: one hunk.
    gone(&mut app, "diff-hunk-apply-1");
    assert!(app.has_id("diff-hunk-apply-0").unwrap());
    assert!(app.quit().unwrap());
}

/// Spec `getBulkAction`, `toggleSelectedFile`, `getViewerMode`: the header's box stages the file, "Stage all" every file of the list; on
/// the staged row the same controls unstage, and there is no Discard.
#[test]
fn dt_03_whole_files_are_staged_and_unstaged_from_the_diff_tab() {
    let repo = repo_with_two_hunks("stagefile");
    std::fs::write(repo.path().join("new.txt"), "fresh\n").unwrap();
    let mut app = launch(&repo);
    // 1. An untracked file shows its whole text as added; the header's box stages it.
    open_file(&mut app, "row-worktree", "new.txt");
    app.wait_for_id("diff-line-checkbox-0-0").unwrap();
    assert_eq!(
        app.label_of("file-viewer-header").unwrap().as_deref(),
        Some("new.txt Untracked")
    );
    app.click_id("diff-file-toggle").unwrap();
    until(&mut app, "new.txt is staged", || staged(&repo).contains("+fresh"));
    assert!(!staged(&repo).contains("eighteenth"));
    // 2. "Stage all" takes the rest.
    app.wait_for_id("toolbar-bulk-action").unwrap();
    assert_eq!(
        app.label_of("toolbar-bulk-action").unwrap().as_deref(),
        Some("Stage all")
    );
    app.click_id("toolbar-bulk-action").unwrap();
    until(&mut app, "everything is staged", || {
        staged(&repo).contains("+eighteenth")
    });
    // 3. The staged row: unstage one hunk, no Discard there, then everything.
    open_file(&mut app, "row-index", "src/a.txt");
    app.wait_for_id("diff-hunk-apply-1").unwrap();
    assert_eq!(
        app.label_of("diff-hunk-apply-1").unwrap().as_deref(),
        Some("Unstage hunk")
    );
    assert!(!app.has_id("diff-hunk-discard-1").unwrap());
    app.click_id("diff-hunk-apply-1").unwrap();
    until(&mut app, "the hunk is unstaged", || {
        !staged(&repo).contains("eighteenth")
    });
    assert!(staged(&repo).contains("+second"));
    app.wait_for("the button", |n| {
        n.iter()
            .any(|x| x.id == "toolbar-bulk-action" && x.label.as_deref() == Some("Unstage all"))
    })
    .unwrap();
    app.click_id("toolbar-bulk-action").unwrap();
    until(&mut app, "nothing is staged", || staged(&repo).is_empty());
    assert_eq!(on_disk(&repo), lines(&[(2, "second"), (18, "eighteenth")]));
    assert!(app.quit().unwrap());
}

/// Spec `getViewerMode` "readonly": a commit's diff can only be read.
#[test]
fn dt_04_a_commits_diff_has_no_staging_controls() {
    let repo = repo_with_two_hunks("readonly");
    repo.git(&["commit", "-q", "-am", "Change"]).unwrap();
    let mut app = launch(&repo);
    app.click_id_with_label("row-commit", "Change").unwrap();
    app.click_id("tab-diff").unwrap();
    app.wait_for_id("diff-file-row").unwrap();
    app.click_id("diff-file-row").unwrap();
    app.wait_for_id("diff-hunk-1").unwrap();
    assert_eq!(
        app.label_of("file-viewer-header").unwrap().as_deref(),
        Some("src/a.txt Modified")
    );
    let nodes = app.inspect().unwrap().0;
    for id in [
        "diff-hunk-apply",
        "diff-hunk-discard",
        "diff-line-checkbox",
        "diff-file-toggle",
        "toolbar-bulk-action",
    ] {
        assert!(nodes.iter().all(|n| !n.id.starts_with(id)), "{id} is there");
    }
    assert!(app.quit().unwrap());
}

/// Spec `buildFileMenu` (`lower-pane.test.ts`): Assume unchanged and Skip worktree set git's flags, Stop tracking takes the file out of the
/// index and leaves it on disk.
#[test]
fn dt_05_the_file_menu_sets_gits_flags_and_stops_tracking() {
    let repo = repo_with_two_hunks("fileflags");
    let mut app = launch(&repo);
    let edited = on_disk(&repo);
    let flag = || repo.git(&["ls-files", "-v", "src/a.txt"]).unwrap();
    let pick = |app: &mut App, row: &str| {
        app.wait_for_id("row-worktree").unwrap();
        app.click_id("row-worktree").unwrap();
        app.click_id("tab-diff").unwrap();
        app.right_click_id_with_label("diff-file-row", "src/a.txt")
            .unwrap();
        app.click_id(row).unwrap();
    };
    for (row, letter, undo) in [
        ("diff-file-menu-assume", "h ", "--no-assume-unchanged"),
        ("diff-file-menu-skip", "S ", "--no-skip-worktree"),
    ] {
        // 1. The flag is set and the change leaves the window.
        pick(&mut app, row);
        until(&mut app, row, || flag().starts_with(letter));
        gone(&mut app, "row-worktree");
        // 2. Without the flag it is back.
        repo.git(&["update-index", undo, "src/a.txt"]).unwrap();
        app.key("F5", false, false, false).unwrap();
    }
    pick(&mut app, "diff-file-menu-stop-tracking");
    until(&mut app, "the file left the index", || flag().is_empty());
    assert_eq!(on_disk(&repo), edited, "the file and its change stay on disk");
    assert!(app.quit().unwrap());
}

/// `lower-pane.test.ts` "the artificial rows summarise their file count": the Commit tab on the uncommitted and the staged row.
#[test]
fn dt_06_the_uncommitted_rows_say_how_many_files_changed() {
    let repo = repo_with_two_hunks("filecount");
    repo.write("wip.txt", "1\n").unwrap();
    repo.write("staged.txt", "2\n").unwrap();
    repo.git(&["add", "staged.txt"]).unwrap();
    let mut app = launch(&repo);
    for (row, words) in [
        ("row-worktree", "2 changed files."),
        ("row-index", "1 changed file."),
    ] {
        app.wait_for_id(row).unwrap();
        app.click_id(row).unwrap();
        app.wait_for(words, |n| {
            n.iter().any(|x| {
                x.id == "commit-info-uncommitted" && x.label.as_deref().is_some_and(|l| l.starts_with(words))
            })
        })
        .unwrap();
    }
    assert!(app.quit().unwrap());
}

fn top_of(app: &mut App, id: &str) -> Option<f64> {
    let (nodes, _, _) = app.inspect().unwrap();
    nodes.iter().find(|n| n.id == id).map(|n| n.rect[1].round())
}

/// `.diff-hunk-header { position: sticky; top: 0 }` inside its `.diff-hunk-group`: the header stays at the top while its hunk's lines
/// scroll, and the end of the hunk takes it away.
#[test]
fn dt_07_a_hunks_header_stays_while_its_lines_scroll() {
    let repo = TempRepo::in_folder("gitext-e2e-dt-sticky").unwrap();
    let text = |mark: &str| -> String {
        (1..=400)
            .map(|n| {
                let changed = (100..200).contains(&n) || n > 300;
                format!("line {n}{}\n", if changed { mark } else { "" })
            })
            .collect()
    };
    repo.commit_file("a.txt", &text(""), "First").unwrap();
    repo.commit_file("a.txt", &text(" changed"), "Second").unwrap();
    let mut app = launch(&repo);
    open_file(&mut app, "row-commit", "a.txt");
    app.wait_for_id("diff-hunk-0").unwrap();
    let top = top_of(&mut app, "diff-hunk-0").unwrap();
    // 1. Far inside the first hunk its header is where it was.
    app.scroll_id("diff-hunk-0", 1500.0).unwrap();
    app.wait_settled().unwrap();
    assert_eq!(top_of(&mut app, "diff-hunk-0"), Some(top));
    assert_eq!(top_of(&mut app, "diff-hunk-1"), None);
    // 2. In the second hunk only that one's header is there, in the same place.
    app.scroll_id("diff-hunk-0", 3500.0).unwrap();
    gone(&mut app, "diff-hunk-0");
    app.wait_settled().unwrap();
    assert_eq!(top_of(&mut app, "diff-hunk-1"), Some(top));
    assert!(app.quit().unwrap());
}

/// `LoadError` of the viewer: git's reason and Retry, which reads the same file again.
#[test]
fn dt_08_a_diff_that_cannot_be_read_offers_to_try_again() {
    let repo = TempRepo::in_folder("gitext-e2e-dt-retry").unwrap();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    repo.commit_file("a.txt", "two\n", "Second").unwrap();
    // The new text is damaged on disk: git cannot make the diff, neither with the parent nor with the empty tree.
    let blob = repo.git(&["rev-parse", "HEAD:a.txt"]).unwrap();
    let blob = blob.trim();
    let object = repo.path().join(".git/objects").join(&blob[..2]).join(&blob[2..]);
    let away = repo.path().join(".git/away");
    std::fs::rename(&object, &away).unwrap();
    std::fs::write(&object, "damaged").unwrap();
    let mut app = launch(&repo);
    open_file(&mut app, "row-commit", "a.txt");
    app.wait_for_id("load-error-retry").unwrap();
    assert_eq!(
        app.label_of("load-error").unwrap().as_deref(),
        Some("git diff exited with code 128")
    );
    // Whole again, Retry shows it.
    std::fs::rename(&away, &object).unwrap();
    app.click_id("load-error-retry").unwrap();
    app.wait_for_id("diff-hunk-0").unwrap();
    gone(&mut app, "load-error");
    assert!(app.quit().unwrap());
}
