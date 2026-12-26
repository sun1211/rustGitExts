//! E2E suite `user_flows` (card P6-07b): whole tasks a person does, driven through the real window from start to finish and proven
//! with real git on a real local remote. The feature suites check one control at a time; these check that the pieces work together
//! and leave the repository right.
//!
//! Ported from the original `apps/desktop/e2e/user-flows.test.ts`, case by case:
//! * cases 1-5 (clone, branch, commit and push, amend and force-push, merge, tag, clean up) share one repository and one window, as in the
//!   original, so they are one test with a labelled section per case;
//! * case 8 (stash from the toolbar, then pop) and case 12 (open, close with a question, reopen) are one test each.
//!
//! Case 11 (revert, cherry-pick) is ported (P7-01a). Cases 6, 7, 9 and 10 of the original (conflicts, rebase, interactive rebase, reset) belong
//! to P7-01 / P7-02 and are not ported here. Where the Rust window has another way to the same command than the original's menu bar (there is no menu-bar host), the
//! section says which control it uses: toolbar Refresh for F5, the left panel's rows for the Commands menu.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::Path;

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

/// Starts the app on a fresh data folder at the reference size; `env` is the environment the app and the git it runs get.
fn launch(data_dir: &Path, env: Vec<(String, String)>) -> App {
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
        args: vec![],
        data_dir: Some(data_dir.to_path_buf()),
    })
    .unwrap();
    app.call("ui.resize", json!({ "width": WINDOW.0, "height": WINDOW.1 }))
        .unwrap();
    app.wait_idle().unwrap();
    app
}

/// True when no node has `id`.
fn absent(nodes: &[Node], id: &str) -> bool {
    !nodes.iter().any(|n| n.id == id)
}

/// The label of the one node with `id`; more or fewer is a failure.
fn only_label(app: &mut App, id: &str) -> String {
    let labels = app.labels_of_all(id).unwrap();
    assert_eq!(labels.len(), 1, "{id}: {labels:?}");
    labels[0].clone()
}

/// `git <args>` in `dir` with the environment the app's git has (no global or system config: nothing of the person's own, and no
/// keychain); returns trimmed stdout and fails the test with git's words when git fails.
fn git_in(dir: &Path, env: &[(String, String)], args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} in {dir:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Runs `git <args>` in `dir` until `ok(stdout)` holds (the app does its work on another thread); fails with the last output after 15 s.
fn wait_for_git(dir: &Path, env: &[(String, String)], args: &[&str], ok: impl Fn(&str) -> bool) {
    let until = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        let out = git_in(dir, env, args);
        if ok(&out) {
            return;
        }
        assert!(
            std::time::Instant::now() < until,
            "git {args:?} in {dir:?} stayed at {out:?}"
        );
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Clicks the box, selects what is in it and types `text` over it.
fn retype(app: &mut App, id: &str, text: &str) {
    app.click_id(id).unwrap();
    app.key("A", true, false, false).unwrap();
    // Typed straight over the selection: another click (`type_into`) keeps it only when it counts as a double click.
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_settled().unwrap();
}

/// Right-clicks the node `id` and waits for the left panel's menu.
fn open_left_menu(app: &mut App, id: &str) {
    app.right_click_id(id).unwrap();
    app.wait_for_id("left-panel-menu").unwrap();
}

/// Picks `row` of the open left-panel menu.
fn pick_left_menu(app: &mut App, row: &str) {
    app.click_id(&format!("left-menu-{row}")).unwrap();
    app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
        .unwrap();
}

/// Waits for a repository to be open (the toolbar's Commit button is there) after the Dashboard's Open picked `repo`.
fn open_repository(app: &mut App, repo: &Path) {
    app.wait_for_id("dashboard").unwrap();
    app.fake_pick_folder(repo).unwrap();
    app.open_picked("dashboard-open").unwrap();
    app.wait_for_id("toolbar-commit").unwrap();
    app.wait_idle().unwrap();
}

/// Waits for the process sheet to end and returns its status line (`Done`, `Failed (exit code N)`); `step` names the step in a failure.
fn process_ends(app: &mut App, step: &str) -> String {
    // 1. The sheet itself first: a `dialog-ok` of another sheet is not its Close button.
    app.wait_for_id("process-dialog")
        .unwrap_or_else(|e| panic!("{step}: no process sheet: {e}"));
    app.wait_for("the process ended", |n| {
        !absent(n, "dialog-ok") && absent(n, "credential-prompt-dialog")
    })
    .unwrap_or_else(|e| panic!("{step}: the process did not end: {e}"));
    let labels = app.labels_of_all("process-status").unwrap();
    assert_eq!(labels.len(), 1, "{step}: process-status {labels:?}");
    labels[0].clone()
}

/// Answers the open question with yes. The Push dialog under a push question has buttons with the same ids (`dialog-ok`), so a press by
/// id would land on it: a force question is answered by its own label ("Force Push"), a plain one by Enter (its default is OK).
fn answer_yes(app: &mut App) {
    if only_label(app, "confirm-question").starts_with("Force-push to") {
        app.click_id_with_label("dialog-ok", "Force Push").unwrap();
    } else {
        app.key("Enter", false, false, false).unwrap();
    }
}

/// A push may ask first (Settings, Confirmations): when the question comes it is answered yes; then the process sheet is waited for.
fn answer_if_asked(app: &mut App) {
    app.wait_for("the question or the process sheet", |n| {
        !absent(n, "confirm-dialog") || !absent(n, "process-dialog")
    })
    .unwrap();
    if app.has_id("confirm-dialog").unwrap() {
        answer_yes(app);
    }
}

/// Waits for the process sheet to end, closes it with its button and returns how it ended.
fn finish_process(app: &mut App, step: &str) -> String {
    let status = process_ends(app, step);
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the process sheet closed", |n| absent(n, "process-dialog"))
        .unwrap();
    status
}

/// Opens the Push dialog from the toolbar and waits until it has drawn.
fn open_push(app: &mut App) {
    app.click_id("toolbar-push").unwrap();
    app.wait_for_id("push-dialog").unwrap();
    app.wait_idle().unwrap();
}

/// Presses Push in the open Push dialog, answers the question when one comes and returns how the process ended.
fn press_push(app: &mut App, step: &str) -> String {
    app.click_id("dialog-ok").unwrap();
    answer_if_asked(app);
    finish_process(app, step)
}

/// Waits until the toolbar's Commit badge reads `count` (no badge at all for 0).
fn wait_for_badge(app: &mut App, count: usize) {
    app.wait_for(&format!("the Commit badge reads {count}"), |n| {
        let badge = n.iter().find(|x| x.id == "toolbar-commit-badge");
        if count == 0 {
            badge.is_none()
        } else {
            badge.is_some_and(|b| b.label.as_deref() == Some(count.to_string().as_str()))
        }
    })
    .unwrap();
}

/// What the original does with F5: the toolbar's Refresh reloads the history and the working tree (the window has no global F5).
fn refresh(app: &mut App) {
    app.click_id("toolbar-refresh").unwrap();
    app.wait_idle().unwrap();
}

/// Opens the Commit dialog and waits for the file `label` to be listed.
fn open_commit_with(app: &mut App, label: &str) {
    app.click_id("toolbar-commit").unwrap();
    app.wait_for_id("commit-dialog").unwrap();
    app.wait_for(&format!("{label} is listed"), |n| {
        n.iter()
            .any(|x| x.id == "commit-row" && x.label.as_deref() == Some(label))
    })
    .unwrap();
    app.wait_idle().unwrap();
}

/// Clicks the file `label` in the Commit dialog and stages it with the toolbar's Stage button.
fn stage_file(app: &mut App, label: &str) {
    app.click_id_with_label("commit-row", label).unwrap();
    app.click_id("toolbar-stage").unwrap();
    app.wait_for("the staged strip counts one", |n| {
        n.iter().any(|x| {
            x.id == "commit-status-strip" && x.label.as_deref().is_some_and(|l| l.contains("Staged: 1"))
        })
    })
    .unwrap();
}

/// Cases 1 to 5 of the original `user-flows.test.ts`: clone from the Dashboard, branch, commit and push, amend and force-push with
/// lease, merge with a merge commit and push, tag and push the tag, then delete the feature branch locally and on the remote. One
/// window and one repository throughout, as in the original; every outcome is read back from git, not from the screen.
#[test]
fn flow_01_to_05_clone_branch_commit_push_merge_tag_and_clean_up() {
    // 0. The remote and the repository it is seeded from: two commits on `main`.
    let data = temp_dir("flow-data").unwrap();
    let parent = temp_dir("flow-parent").unwrap();
    let origin = temp_dir("flow-origin").unwrap().join("origin.git");
    let seed = TempRepo::in_folder("seed").unwrap();
    let env = seed.env();
    seed.git(&["init", "-q", "--bare", "-b", "main", origin.to_str().unwrap()])
        .unwrap();
    seed.commit_file("README.md", "# project\n", "Initial commit")
        .unwrap();
    seed.commit_file("src/app.txt", "v1\n", "Add app").unwrap();
    seed.git(&["remote", "add", "origin", origin.to_str().unwrap()])
        .unwrap();
    seed.git(&["push", "-q", "origin", "main"]).unwrap();
    let clone = parent.join("project");
    let mut app = launch(&data, env.clone());
    let at_clone = |args: &[&str]| git_in(&clone, &env, args);
    let at_origin = |args: &[&str]| git_in(&origin, &env, args);

    // ---- Case 1: clone a remote from the Dashboard and land in the browse window on its history.
    app.wait_for_id("dashboard").unwrap();
    app.click_id("dashboard-clone").unwrap();
    app.wait_for_id("clone-dialog").unwrap();
    app.wait_idle().unwrap();
    retype(&mut app, "clone-from", origin.to_str().unwrap());
    retype(&mut app, "clone-to", parent.to_str().unwrap());
    retype(&mut app, "clone-subdirectory", "project");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the clone dialog closed", |n| absent(n, "clone-dialog"))
        .unwrap();
    assert_eq!(
        finish_process(&mut app, "case 1: the clone"),
        "Done",
        "case 1: the clone"
    );
    app.wait_for("the history of the clone", |n| {
        let subjects: Vec<_> = n
            .iter()
            .filter(|x| x.id == "row-commit")
            .filter_map(|x| x.label.clone())
            .collect();
        subjects == ["Add app", "Initial commit"]
    })
    .unwrap();
    assert_eq!(
        app.label_of("toolbar-branch").unwrap().as_deref(),
        Some("main"),
        "case 1: the branch pill"
    );
    // The repository git made is where the flow said it should be; the identity the commits of the next cases need.
    assert!(clone.join(".git").is_dir(), "case 1: no repository at {clone:?}");
    at_clone(&["config", "user.email", "flow@example.com"]);
    at_clone(&["config", "user.name", "Flow User"]);

    // ---- Case 2: create a feature branch (checked out), commit a change with the Commit dialog and push it ("Commit & push").
    app.click_id("toolbar-branch").unwrap();
    app.wait_for_id("branch-popover").unwrap();
    app.click_id("branch-popover-new").unwrap();
    app.wait_for_id("create-branch-dialog").unwrap();
    app.wait_for("the sheet's fields drew", |n| {
        !absent(n, "branch-name") && !absent(n, "branch-start-point")
    })
    .unwrap();
    app.type_into("branch-name", "feature/login").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "create-branch-dialog"))
        .unwrap();
    wait_for_git(&clone, &env, &["branch", "--show-current"], |out| {
        out == "feature/login"
    });
    std::fs::create_dir_all(clone.join("src")).unwrap();
    std::fs::write(clone.join("src/login.txt"), "login v1\n").unwrap();
    refresh(&mut app);
    wait_for_badge(&mut app, 1);
    open_commit_with(&mut app, "login.txt");
    stage_file(&mut app, "login.txt");
    app.type_into("commit-message", "Add login\n\nFirst version of the login page.")
        .unwrap();
    app.click_id("commit-push-button").unwrap();
    answer_if_asked(&mut app);
    assert_eq!(
        finish_process(&mut app, "case 2: Commit & push"),
        "Done",
        "case 2: Commit & push"
    );
    app.wait_for("the Commit dialog closed", |n| absent(n, "commit-dialog"))
        .unwrap();
    assert_eq!(at_clone(&["log", "-1", "--format=%s"]), "Add login");
    assert_eq!(
        at_clone(&["log", "-1", "--format=%B"]),
        "Add login\n\nFirst version of the login page.",
        "case 2: the whole message, body included"
    );
    assert_eq!(
        at_origin(&["log", "-1", "--format=%s", "feature/login"]),
        "Add login",
        "case 2: the remote has the commit"
    );
    wait_for_badge(&mut app, 0);

    // ---- Case 3: change the file again, amend the commit from the dialog, a plain push is refused, force with lease replaces it.
    std::fs::write(clone.join("src/login.txt"), "login v2\n").unwrap();
    refresh(&mut app);
    wait_for_badge(&mut app, 1);
    open_commit_with(&mut app, "login.txt");
    stage_file(&mut app, "login.txt");
    app.click_id("commit-amend").unwrap();
    // Ticking Amend loads the last commit's message into the box; committing before it arrives would send an empty one.
    app.wait_for("the box holds the last message", |n| {
        n.iter().any(|x| {
            x.id == "commit-message"
                && x.label.as_deref() == Some("Add login\n\nFirst version of the login page.")
        })
    })
    .unwrap();
    app.click_id("commit-button").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    assert_eq!(only_label(&mut app, "confirm-question"), "Amend the last commit?");
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the Commit dialog closed", |n| absent(n, "commit-dialog"))
        .unwrap();
    assert_eq!(at_clone(&["log", "-1", "--format=%s"]), "Add login");
    assert_eq!(at_clone(&["show", "HEAD:src/login.txt"]), "login v2");
    assert_eq!(
        at_clone(&["rev-list", "--count", "HEAD"]),
        "3",
        "case 3: an amend adds no commit (the two seeded ones and Add login)"
    );
    // The amended commit diverges from the remote's: a plain push is refused and the remote keeps the first version.
    open_push(&mut app);
    let refused = press_push(&mut app, "case 3: the plain push");
    assert!(
        refused.starts_with("Failed"),
        "case 3: a plain push after an amend must fail, it said {refused:?}"
    );
    assert_eq!(
        at_origin(&["show", "feature/login:src/login.txt"]),
        "login v1",
        "case 3: the refused push changed the remote"
    );
    // Force with lease replaces it, after the question (a force push is always asked unless the setting is off).
    open_push(&mut app);
    app.click_id("push-show-options").unwrap();
    app.wait_for_id("push-force-lease").unwrap();
    app.click_id("push-force-lease").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    assert!(
        only_label(&mut app, "confirm-question").starts_with("Force-push to"),
        "case 3: the force question"
    );
    answer_yes(&mut app);
    assert_eq!(
        finish_process(&mut app, "case 3: force with lease"),
        "Done",
        "case 3: force with lease"
    );
    assert_eq!(
        at_origin(&["show", "feature/login:src/login.txt"]),
        "login v2",
        "case 3: the remote has the amended version"
    );

    // ---- Case 4: check out main, merge the feature branch with a merge commit (the Merge dialog), push main.
    app.click_id("toolbar-branch").unwrap();
    app.wait_for_id("branch-popover").unwrap();
    app.click_id_with_label("branch-popover-item", "main").unwrap();
    wait_for_git(&clone, &env, &["branch", "--show-current"], |out| out == "main");
    // The feature branch sits in a folder of the left panel that starts folded.
    if !app.has_id("branch:feature/login").unwrap() {
        app.click_id("twisty:folder:branch:feature").unwrap();
    }
    app.wait_for_id("branch:feature/login").unwrap();
    open_left_menu(&mut app, "branch:feature/login");
    pick_left_menu(&mut app, "merge");
    app.wait_for_id("merge-dialog").unwrap();
    app.wait_for("the name box holds the branch", |n| {
        n.iter()
            .any(|x| x.id == "branch-selector-input" && x.label.as_deref() == Some("feature/login"))
    })
    .unwrap();
    // "Always create a new merge commit": without it git would only move main forward.
    app.click_id("merge-no-fast-forward").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the Merge sheet closed", |n| absent(n, "merge-dialog"))
        .unwrap();
    wait_for_git(
        &clone,
        &env,
        &["rev-list", "--merges", "--count", "HEAD"],
        |out| out == "1",
    );
    open_push(&mut app);
    assert_eq!(
        press_push(&mut app, "case 4: push main"),
        "Done",
        "case 4: push main"
    );
    assert!(
        at_origin(&["log", "-1", "--format=%s", "main"]).contains("Merge"),
        "case 4: the remote's main is the merge commit"
    );

    // ---- Case 5: tag the release from the grid, push the tag, then delete the feature branch locally and on the remote.
    let merge_subject = at_clone(&["log", "-1", "--format=%s"]);
    app.right_click_id_with_label("row-commit", &merge_subject)
        .unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id("grid-menu-create-tag").unwrap();
    app.wait_for_id("create-tag-dialog").unwrap();
    app.wait_for("the sheet's fields drew", |n| {
        !absent(n, "tag-name") && !absent(n, "tag-message")
    })
    .unwrap();
    app.type_into("tag-name", "v1.0.0").unwrap();
    assert_eq!(only_label(&mut app, "tag-kind"), "Annotated tag");
    app.type_into("tag-message", "Release 1.0.0").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "create-tag-dialog"))
        .unwrap();
    wait_for_git(&clone, &env, &["tag", "--list", "v1.0.0"], |out| out == "v1.0.0");
    assert_eq!(at_clone(&["cat-file", "-t", "v1.0.0"]), "tag");
    assert_eq!(
        at_clone(&["tag", "-l", "--format=%(contents)", "v1.0.0"]),
        "Release 1.0.0"
    );
    assert_eq!(
        at_origin(&["tag", "--list", "v1.0.0"]),
        "",
        "case 5: the tag is not on the remote before it is pushed"
    );
    // The Push dialog's tags tab sends the one tag.
    open_push(&mut app);
    app.click_id("tab-tags").unwrap();
    app.wait_for_id("push-tag").unwrap();
    app.click_id("push-tag").unwrap();
    app.wait_for_id("push-tag-option").unwrap();
    app.click_id_with_label("push-tag-option", "v1.0.0").unwrap();
    app.wait_for("the list closed", |n| absent(n, "push-tag-option"))
        .unwrap();
    assert_eq!(
        press_push(&mut app, "case 5: push the tag"),
        "Done",
        "case 5: push the tag"
    );
    assert_eq!(at_origin(&["tag", "--list", "v1.0.0"]), "v1.0.0");
    // Delete the merged feature branch locally (the left panel's menu)...
    open_left_menu(&mut app, "branch:feature/login");
    pick_left_menu(&mut app, "delete");
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id_with_label("dialog-ok", "Delete Branch").unwrap();
    app.wait_for("the question closed", |n| absent(n, "confirm-dialog"))
        .unwrap();
    wait_for_git(&clone, &env, &["branch", "--list", "feature/login"], |out| {
        out.is_empty()
    });
    // ... and on the remote (the Delete remote branch sheet; the original calls the bridge, the window has this sheet).
    app.click_id("twisty:remote:origin").unwrap();
    if !app.has_id("remote-branch:origin/feature/login").unwrap() {
        app.click_id("twisty:folder:remote-origin:feature").unwrap();
    }
    app.wait_for_id("remote-branch:origin/feature/login").unwrap();
    open_left_menu(&mut app, "remote-branch:origin/feature/login");
    pick_left_menu(&mut app, "delete");
    app.wait_for_id("delete-remote-branch-dialog").unwrap();
    app.wait_for("the list drew", |n| {
        n.iter().any(|x| x.id.starts_with("multi-branch-choice:"))
    })
    .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| {
        absent(n, "delete-remote-branch-dialog") && absent(n, "confirm-dialog")
    })
    .unwrap();
    wait_for_git(&origin, &env, &["branch", "--list", "feature/login"], |out| {
        out.is_empty()
    });
    assert_eq!(
        at_origin(&["branch", "--list", "main"]),
        "* main",
        "case 5: the remote still has main"
    );
    assert!(app.quit().unwrap());
}

/// Case 8 of the original: work in progress is stashed (untracked file included) and the tree is clean; popping the latest stash
/// brings the edit and the untracked file back and empties the stash list. The original presses the menu commands `stash.save` and
/// `stash.pop`; the window's own rows for them are the stash section's menu ("Stash changes") and the stash's menu ("Pop").
#[test]
fn flow_08_stash_work_in_progress_and_pop_it_back() {
    let data = temp_dir("flow-stash-data").unwrap();
    let repo = TempRepo::in_folder("gitext-e2e-flow-stash").unwrap();
    let env = repo.env();
    repo.commit_file("f1.txt", "1\n", "Add f1").unwrap();
    repo.commit_file("f3.txt", "3\n", "Add f3").unwrap();
    let at = |args: &[&str]| git_in(repo.path(), &env, args);
    let mut app = launch(&data, env.clone());
    open_repository(&mut app, repo.path());
    // 1. Two changes: an edit to a tracked file and a new file git does not know.
    repo.write("f3.txt", "3\nwip\n").unwrap();
    repo.write("new.txt", "untracked\n").unwrap();
    refresh(&mut app);
    wait_for_badge(&mut app, 2);
    // 2. "Stash changes" of the stash section: the stash exists, the tree is clean.
    app.wait_for_id("root:stashes").unwrap();
    open_left_menu(&mut app, "root:stashes");
    pick_left_menu(&mut app, "stash");
    wait_for_git(repo.path(), &env, &["stash", "list"], |out| {
        out.contains("stash@{0}")
    });
    wait_for_git(repo.path(), &env, &["status", "--porcelain"], |out| {
        out.is_empty()
    });
    // 3. Pop the latest stash: the list is empty again and both changes are back.
    app.wait_for_id("stash:stash@{0}").unwrap();
    open_left_menu(&mut app, "stash:stash@{0}");
    pick_left_menu(&mut app, "pop");
    wait_for_git(repo.path(), &env, &["stash", "list"], |out| out.is_empty());
    assert!(
        std::fs::read_to_string(repo.path().join("f3.txt"))
            .unwrap()
            .contains("wip"),
        "case 8: the edit came back"
    );
    assert!(
        repo.path().join("new.txt").exists(),
        "case 8: the untracked file came back"
    );
    assert_eq!(
        at(&["diff", "--name-only"]),
        "f3.txt",
        "case 8: the edit, not staged"
    );
    assert_eq!(
        at(&["ls-files", "--others", "--exclude-standard"]),
        "new.txt",
        "case 8: the untracked file"
    );
    assert!(app.quit().unwrap());
}

/// Case 12 of the original: a repository is opened from the folder picker, its tab closes to the Dashboard after a question, and the
/// Dashboard's recent list opens it again on the same history. Cancel on the question keeps the repository open.
/// Case 11 of the original ("reverts a commit from the grid and cherry-picks another onto a new branch"): one file per commit; the last
/// commit is reverted from the grid's menu, a branch is made two commits back, and the reverted commit is cherry-picked onto it through
/// the Cherry pick sheet. The original opens that sheet from the menu bar (`Commands › Cherry pick`); there is no menu-bar host, so it
/// is opened from the grid's menu on a row and the revision is retyped.
#[test]
fn flow_11_revert_from_the_grid_then_cherry_pick_onto_a_new_branch() {
    let data = temp_dir("flow-revert-data").unwrap();
    let repo = TempRepo::in_folder("gitext-e2e-flow-history").unwrap();
    let env = repo.env();
    repo.commit_file("f1.txt", "1\n", "Commit one").unwrap();
    repo.commit_file("f2.txt", "2\n", "Commit two").unwrap();
    repo.commit_file("f3.txt", "3\n", "Commit three").unwrap();
    let at = |args: &[&str]| git_in(repo.path(), &env, args);
    let three = at(&["rev-parse", "HEAD"]);
    let mut app = launch(&data, env.clone());
    open_repository(&mut app, repo.path());
    let ok_is_on = |n: &[Node]| n.iter().any(|x| x.id == "dialog-ok" && x.enabled);
    // 1. Revert "Commit three" from the grid's menu and press OK: the latest commit is the revert and f3.txt is gone.
    app.wait_for("the grid shows Commit three", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("Commit three"))
    })
    .unwrap();
    app.right_click_id_with_label("row-commit", "Commit three")
        .unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id("grid-menu-revert").unwrap();
    app.wait_for_id("revert-dialog").unwrap();
    app.wait_for("the card of the commit", ok_is_on).unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "revert-dialog"))
        .unwrap();
    wait_for_git(repo.path(), &env, &["log", "-1", "--format=%s"], |s| {
        s.contains("Revert")
    });
    assert!(
        !at(&["ls-files"]).contains("f3.txt"),
        "case 11: the revert removed f3.txt"
    );
    // 2. A branch two commits back (outside, as the original does), then the grid is refreshed.
    at(&["checkout", "-q", "-b", "pick-target", "HEAD~2"]);
    refresh(&mut app);
    // 3. Cherry pick "Commit three" by its id onto it.
    app.wait_for("the grid shows Commit one", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("Commit one"))
    })
    .unwrap();
    app.right_click_id_with_label("row-commit", "Commit one").unwrap();
    app.wait_for_id("grid-menu").unwrap();
    app.click_id("grid-menu-cherry-pick").unwrap();
    app.wait_for_id("cherry-pick-dialog").unwrap();
    retype(&mut app, "cherry-pick-revision", &three);
    app.wait_for("the card of Commit three", |n| {
        ok_is_on(n) && !absent(n, "commit-summary-meta")
    })
    .unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the sheet closed", |n| absent(n, "cherry-pick-dialog"))
        .unwrap();
    wait_for_git(repo.path(), &env, &["log", "-1", "--format=%s"], |s| {
        s == "Commit three"
    });
    assert_eq!(
        at(&["rev-parse", "--abbrev-ref", "HEAD"]),
        "pick-target",
        "case 11: the pick landed on the new branch"
    );
    assert!(app.quit().unwrap());
}

#[test]
fn flow_12_open_close_with_a_question_and_reopen_from_the_recent_list() {
    let data = temp_dir("flow-reopen-data").unwrap();
    let repo = TempRepo::in_folder("gitext-e2e-flow-reopen").unwrap();
    repo.commit_file("x.txt", "x\n", "Reopen me").unwrap();
    let mut app = launch(&data, repo.env());
    // 1. Open from the picker (the harness answers the OS folder dialog): the history shows.
    open_repository(&mut app, repo.path());
    app.wait_for("the history", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("Reopen me"))
    })
    .unwrap();
    // 2. The tab's close button asks first, in the original's words, with a red "Close Repo"; Cancel keeps the repository open.
    app.click_id("repo-tab-close").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    assert_eq!(
        only_label(&mut app, "confirm-question"),
        "Close \"gitext-e2e-flow-reopen\"?"
    );
    assert_eq!(
        only_label(&mut app, "confirm-message"),
        "Its tab closes; nothing on disk changes, and you can reopen it from Recent Repositories."
    );
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("the question closed", |n| absent(n, "confirm-dialog"))
        .unwrap();
    assert!(
        app.has_id("toolbar-commit").unwrap() && !app.has_id("dashboard").unwrap(),
        "case 12: Cancel closed the repository"
    );
    // 3. Closing for real: the Dashboard shows.
    app.click_id("repo-tab-close").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for_id("dashboard").unwrap();
    // 4. The recent list names it; pressing the row opens it on the same history.
    let recent = app.labels_of_all("dashboard-repo").unwrap();
    let row = recent
        .iter()
        .find(|label| label.contains("gitext-e2e-flow-reopen"))
        .unwrap_or_else(|| panic!("case 12: the recent list has no row for it: {recent:?}"))
        .clone();
    app.click_id_with_label("dashboard-repo", &row).unwrap();
    app.wait_for("the history again", |n| {
        n.iter()
            .any(|x| x.id == "row-commit" && x.label.as_deref() == Some("Reopen me"))
    })
    .unwrap();
    assert!(app.quit().unwrap());
}
