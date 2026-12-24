//! E2E suite `rebase` (card P7-01d): the Rebase dialog (resizable panel, options, interactive todo editor), driven through the real
//! window and proven with real git in a real repository.
//!
//! Ported from the original `history-operations.test.ts` ("drops a commit with the interactive rebase todo editor"), `revision-dialogs.test.ts`
//! ("Rebase options": "Show options reveals the interactive switch; turning it on lists the commits with actions and ↑/↓", "an interactive
//! rebase that folds the second commit into the first leaves one commit") and `user-flows.test.ts` cases 7 and 9 (the dialog halves: "a
//! conflicting rebase can be aborted from the banner…", "an interactive rebase drops the middle commit"). Adaptations, each because of how the
//! Rust window differs from the browser one:
//! - the original opens the dialog from the native Commands menu (`chooseMenu(page, "commands", "Rebase")`); that menu has no host here (the
//!   owner's decision), so the dialog is opened from the left panel's branch menu, "Rebase current branch on…", which the original has too;
//! - what the browser tests read from the DOM (a select's options, a check box's state) is read from the named nodes here; the state of a
//!   switch is proven by what git was given: the app runs with `GIT_TRACE`, which makes git write the command line of every command it runs.
#![cfg(feature = "e2e")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::path::{Path, PathBuf};

use gx_e2e_client::{launch_app, temp_dir, App, LaunchOptions, Node};
use gx_test_support::TempRepo;
use serde_json::json;

/// The reference window content size.
const WINDOW: (f64, f64) = (1280.0, 773.0);

fn git(repo: &TempRepo, args: &[&str]) -> String {
    repo.git(args).unwrap()
}

/// `main` has "Base" and "Main moved"; `stack` forks at "Base" and has "Stack one", "Stack two" (with a body) and "Stack three", one file
/// each, so any order of them replays without a conflict. `stack` is checked out.
fn stacked() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("base.txt", "base\n", "Base").unwrap();
    git(&repo, &["checkout", "-q", "-b", "stack"]);
    repo.commit_file("s1.txt", "1\n", "Stack one").unwrap();
    repo.commit_file("s2.txt", "2\n", "Stack two\n\nwith a body")
        .unwrap();
    repo.commit_file("s3.txt", "3\n", "Stack three").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    repo.commit_file("m.txt", "m\n", "Main moved").unwrap();
    git(&repo, &["checkout", "-q", "stack"]);
    repo
}

/// Starts the app on `repo` with git's command lines written to a file (returned), and waits for the window of the repository.
fn launch(label: &str, repo: &TempRepo) -> (App, PathBuf) {
    let trace = temp_dir(&format!("{label}-trace")).unwrap().join("trace.txt");
    let mut env = repo.env();
    env.push(("GIT_TRACE".into(), trace.to_string_lossy().into_owned()));
    let mut app = launch_app(&LaunchOptions {
        binary: env!("CARGO_BIN_EXE_gitext").into(),
        env,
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
    (app, trace)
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

/// The rectangle of the node `id`: left, top, right, bottom.
fn rect_of(nodes: &[Node], id: &str) -> [f64; 4] {
    nodes.iter().find(|n| n.id == id).unwrap().rect
}

/// Opens the Rebase dialog from the menu of the left panel's branch `onto`, and waits until its name box holds it and the table lists
/// `rows` commits (the typed branch is resolved to a commit and the commits are read, both after the dialog opens).
fn open_dialog(app: &mut App, onto: &str, rows: usize) {
    let node = format!("branch:{onto}");
    app.wait_for_id(&node).unwrap();
    app.right_click_id(&node).unwrap();
    app.wait_for_id("left-panel-menu").unwrap();
    app.click_id("left-menu-rebase").unwrap();
    app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
        .unwrap();
    app.wait_for_id("rebase-dialog").unwrap();
    app.wait_for("the name box holding the branch and the commits listed", |n| {
        label_of(n, "branch-selector-input").as_deref() == Some(onto)
            && (0..rows).all(|i| !absent(n, &format!("rebase-row-{i}")))
            && absent(n, &format!("rebase-row-{rows}"))
    })
    .unwrap();
}

/// Picks `action` in the select of row `row` (the select opens a list; a row of it is the choice).
fn choose(app: &mut App, row: usize, action: &str) {
    app.click_id(&format!("rebase-action-{row}")).unwrap();
    app.wait_for_id("rebase-action-option").unwrap();
    app.click_id_with_label("rebase-action-option", action).unwrap();
    app.wait_for("the list closed", |n| absent(n, "rebase-action-option"))
        .unwrap();
}

/// Presses Rebase and sees the operation through: the dialog closes at once, the process window stays up with git's output until it is
/// dismissed. Returns the status line it ended with ("Done", "Failed (exit code 1)").
fn rebase_and_dismiss(app: &mut App) -> String {
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the dialog closed and the process window open", |n| {
        absent(n, "rebase-dialog") && !absent(n, "process-dialog")
    })
    .unwrap();
    app.wait_for("the process ended", |n| !absent(n, "dialog-ok"))
        .unwrap();
    let status = label_of(&app.inspect().unwrap().0, "process-status").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the window closed", |n| absent(n, "process-dialog"))
        .unwrap();
    status
}

/// The full short ids git gives to `rev` (seven characters, as the table shows them).
fn short(repo: &TempRepo, rev: &str) -> String {
    git(repo, &["rev-parse", rev])[..7].to_owned()
}

/// The command line of the `git rebase` that the app ran (the line git's trace wrote for it), without the time and source prefix.
fn rebase_command(trace: &Path) -> String {
    let text = std::fs::read_to_string(trace).unwrap_or_default();
    text.lines()
        .filter_map(|l| l.split_once("trace: built-in: ").map(|(_, rest)| rest.to_owned()))
        .find(|command| command.starts_with("git rebase "))
        .unwrap_or_else(|| panic!("no `git rebase` in the trace:\n{text}"))
}

/// Replaces what the box `id` holds with `text`.
fn retype(app: &mut App, id: &str, text: &str) {
    app.click_id(id).unwrap();
    app.key("A", true, false, false).unwrap();
    app.call("ui.text", json!({ "text": text })).unwrap();
    app.wait_settled().unwrap();
}

/// Case 1 (`revision-dialogs` "Show options reveals the interactive switch; turning it on lists the commits with actions and ↑/↓"; `RebaseDialog`):
/// the panel is 860 x 620 in the middle of the window, names the branch HEAD is on, holds the branch it was opened for, and lists the commits
/// that will be re-applied oldest first as rows of an action, a short id and a subject; before "Interactive rebase" the actions and arrows
/// are off, after it the first row cannot go up and the last cannot go down, and the select offers the six actions.
#[test]
fn reb_01_the_dialog_lists_the_commits_and_the_switch_turns_the_editor_on() {
    let repo = stacked();
    let (mut app, _) = launch("reb-01", &repo);
    open_dialog(&mut app, "main", 3);
    let nodes = app.inspect().unwrap().0;
    // 1. The panel, centred (860 x 620 in 1280 x 773), and the two rows of the form.
    assert_eq!(rect_of(&nodes, "rebase-dialog"), [210.0, 77.0, 1070.0, 697.0]);
    assert_eq!(label_of(&nodes, "rebase-current").as_deref(), Some("stack"));
    // 2. The commits git would re-apply, oldest first, each as "<action> <id> <subject>".
    for (i, (rev, subject)) in [
        ("stack~2", "Stack one"),
        ("stack~1", "Stack two"),
        ("stack", "Stack three"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            label_of(&nodes, &format!("rebase-row-{i}")),
            Some(format!("pick {} {subject}", short(&repo, rev))),
            "row {i}"
        );
    }
    // 3. Not interactive: nothing in the table can be changed (the arrows are off, and the select does not open its list, as the off selects
    //    of the Pull and Push dialogs do not); the options are hidden.
    assert!(!enabled(&nodes, "rebase-up-1") && !enabled(&nodes, "rebase-down-1"));
    // The harness refuses to press a node that reports it is off, so the press lands where a person's click would (the select's middle).
    assert!(
        !enabled(&nodes, "rebase-action-0"),
        "the select should report that it is switched off"
    );
    let [left, top, right, bottom] = rect_of(&nodes, "rebase-action-0");
    app.click_at((left + right) / 2.0, (top + bottom) / 2.0).unwrap();
    app.wait_idle().unwrap();
    assert!(
        absent(&app.inspect().unwrap().0, "rebase-action-option"),
        "the select opened while the rebase is not interactive"
    );
    assert!(absent(&nodes, "rebase-options"));
    assert_eq!(
        label_of(&nodes, "rebase-show-options").as_deref(),
        Some("Show options")
    );
    // 4. Show options: the five switches; Autosquash waits for the interactive switch.
    app.click_id("rebase-show-options").unwrap();
    let nodes = app
        .wait_for("the options", |n| !absent(n, "rebase-options"))
        .unwrap();
    assert_eq!(
        label_of(&nodes, "rebase-show-options").as_deref(),
        Some("Hide options")
    );
    for (id, label) in [
        ("rebase-preserve-merges", "Preserve merges"),
        ("rebase-autosquash", "Autosquash"),
        ("rebase-autostash", "Auto stash"),
        ("rebase-ignore-date", "Ignore date"),
        ("rebase-update-refs", "Update dependent refs"),
    ] {
        assert_eq!(label_of(&nodes, id).as_deref(), Some(label), "{id}");
    }
    assert!(!enabled(&nodes, "rebase-autosquash"));
    // 5. Interactive: the select and the arrows work, except past either end of the list.
    app.click_id("rebase-interactive").unwrap();
    let nodes = app
        .wait_for("the editor on", |n| enabled(n, "rebase-down-0"))
        .unwrap();
    assert!(enabled(&nodes, "rebase-autosquash"));
    assert!(!enabled(&nodes, "rebase-up-0") && enabled(&nodes, "rebase-down-0"));
    assert!(enabled(&nodes, "rebase-up-2") && !enabled(&nodes, "rebase-down-2"));
    // 6. The select offers the six actions, in the original's order.
    app.click_id("rebase-action-0").unwrap();
    app.wait_for_id("rebase-action-option").unwrap();
    assert_eq!(
        app.labels_of_all("rebase-action-option").unwrap(),
        ["pick", "reword", "edit", "squash", "fixup", "drop"]
    );
    app.click_id_with_label("rebase-action-option", "pick").unwrap();
    assert!(app.quit().unwrap());
}

/// Case 2 (`history-operations` "drops a commit with the interactive rebase todo editor", `user-flows` case 9): with the interactive switch on
/// and the middle commit dropped, Rebase closes the dialog at once, the process window stays up until it is dismissed, and git has the stack
/// without the dropped commit, on top of `main`.
#[test]
fn reb_02_a_dropped_commit_is_gone_from_the_rebased_branch() {
    let repo = stacked();
    let (mut app, _) = launch("reb-02", &repo);
    open_dialog(&mut app, "main", 3);
    app.click_id("rebase-interactive").unwrap();
    choose(&mut app, 1, "drop");
    let nodes = app.inspect().unwrap().0;
    assert_eq!(
        label_of(&nodes, "rebase-row-1"),
        Some(format!("drop {} Stack two", short(&repo, "stack~1")))
    );
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    wait_for_git(&repo, &["log", "--format=%s", "main..stack"], |out| {
        out == "Stack three\nStack one"
    });
    assert!(
        repo.path().join("m.txt").exists(),
        "the stack now sits on the moved main"
    );
    assert!(!repo.path().join("s2.txt").exists());
    assert!(app.quit().unwrap());
}

/// Case 3 (`revision-dialogs` "an interactive rebase that folds the second commit into the first leaves one commit"): `fixup` on the second
/// commit folds it into the first, and its file stays.
#[test]
fn reb_03_a_fixup_folds_a_commit_into_the_one_before() {
    let repo = stacked();
    let (mut app, _) = launch("reb-03", &repo);
    open_dialog(&mut app, "main", 3);
    app.click_id("rebase-interactive").unwrap();
    choose(&mut app, 1, "fixup");
    choose(&mut app, 2, "fixup");
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    wait_for_git(&repo, &["rev-list", "--count", "main..stack"], |out| out == "1");
    assert_eq!(git(&repo, &["log", "-1", "--format=%s", "stack"]), "Stack one");
    assert!(repo.path().join("s2.txt").exists() && repo.path().join("s3.txt").exists());
    assert!(app.quit().unwrap());
}

/// Case 4 (`renderSubject`: a reworded commit shows a message box of its own, started with the whole message): `reword` on the middle commit
/// gives it a box; what is typed in it becomes the commit's message; the other commits keep theirs.
#[test]
fn reb_04_a_reworded_commit_gets_the_message_typed_in_its_box() {
    let repo = stacked();
    let (mut app, _) = launch("reb-04", &repo);
    open_dialog(&mut app, "main", 3);
    app.click_id("rebase-interactive").unwrap();
    assert!(
        absent(&app.inspect().unwrap().0, "rebase-message-1"),
        "only a reworded commit has a box"
    );
    choose(&mut app, 1, "reword");
    app.wait_for_id("rebase-message-1").unwrap();
    retype(&mut app, "rebase-message-1", "Stack two, said better");
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    wait_for_git(&repo, &["log", "--format=%s", "main..stack"], |out| {
        out == "Stack three\nStack two, said better\nStack one"
    });
    assert!(app.quit().unwrap());
}

/// Case 5 (`move`, the ↑/↓ buttons): an arrow swaps a commit with its neighbour in the table, and git replays them in the new order.
#[test]
fn reb_05_the_arrows_reorder_the_commits() {
    let repo = stacked();
    let (mut app, _) = launch("reb-05", &repo);
    open_dialog(&mut app, "main", 3);
    app.click_id("rebase-interactive").unwrap();
    app.click_id("rebase-down-0").unwrap();
    let nodes = app
        .wait_for("the first two swapped", |n| {
            label_of(n, "rebase-row-0").is_some_and(|l| l.ends_with("Stack two"))
        })
        .unwrap();
    assert_eq!(
        label_of(&nodes, "rebase-row-1"),
        Some(format!("pick {} Stack one", short(&repo, "stack~2")))
    );
    // The arrows follow the rows: the commit that is first now cannot go up.
    assert!(!enabled(&nodes, "rebase-up-0") && enabled(&nodes, "rebase-up-1"));
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    wait_for_git(&repo, &["log", "--format=%s", "main..stack"], |out| {
        out == "Stack three\nStack one\nStack two"
    });
    assert!(app.quit().unwrap());
}

/// Case 6 (`validateRebaseTodo`, `todoError`): a list git would refuse shows its reason at once; pressing Rebase keeps the dialog and repeats
/// it in the operation's own box (the original shows both), and nothing runs. Fixing the list removes the first box and the stale second one
/// stays until the dialog closes, as in the original; then Rebase goes through.
#[test]
fn reb_06_a_list_git_would_refuse_shows_why_and_nothing_runs() {
    let repo = stacked();
    let before = git(&repo, &["rev-parse", "stack"]);
    let (mut app, _) = launch("reb-06", &repo);
    open_dialog(&mut app, "main", 3);
    app.click_id("rebase-interactive").unwrap();
    // 1. The first kept commit cannot be folded into nothing.
    choose(&mut app, 0, "squash");
    let nodes = app
        .wait_for("the reason", |n| !absent(n, "dialog-error"))
        .unwrap();
    assert_eq!(
        label_of(&nodes, "dialog-error").as_deref(),
        Some("The first commit cannot be \"squash\": there is no earlier commit to combine it with.")
    );
    // 2. Rebase: the dialog stays, the same words appear in the second box, nothing was started.
    app.click_id("dialog-ok").unwrap();
    app.wait_for("both boxes", |n| {
        n.iter().filter(|x| x.id == "dialog-error").count() == 2
    })
    .unwrap();
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    assert_eq!(git(&repo, &["rev-parse", "stack"]), before);
    // 3. All dropped: nothing to rebase.
    choose(&mut app, 0, "drop");
    choose(&mut app, 1, "drop");
    choose(&mut app, 2, "drop");
    let waited = app.wait_for("the other reason", |n| {
        n.iter().any(|x| {
            x.id == "dialog-error"
                && x.label.as_deref() == Some("Every commit is dropped; there is nothing to rebase.")
        })
    });
    if let Err(why) = waited {
        let now = app.inspect().unwrap().0;
        let said: Vec<_> = now
            .iter()
            .filter(|n| n.id == "dialog-error" || n.id.starts_with("rebase-row-"))
            .map(|n| (n.id.clone(), n.label.clone()))
            .collect();
        panic!("{why}; the dialog says {said:?}");
    }
    // 4. Back to a good list: one box is left (the stale one), and Rebase goes through.
    for row in 0..3 {
        choose(&mut app, row, "pick");
    }
    app.wait_for("one box left", |n| {
        n.iter().filter(|x| x.id == "dialog-error").count() == 1
    })
    .unwrap();
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    assert!(app.quit().unwrap());
}

/// Case 7 (`rebase()` options): what the switches say is what git is given. With everything on, git's own command line shows `--ignore-date`,
/// `-i`, `--autosquash`, `--rebase-merges`, `--update-refs` and `--autostash`, then the branch; with nothing on, a plain rebase says
/// `--no-update-refs` (the dialog always states it) and the branch.
#[test]
fn reb_07_the_switches_are_what_git_is_given() {
    // 1. Everything on.
    let repo = stacked();
    let (mut app, trace) = launch("reb-07a", &repo);
    open_dialog(&mut app, "main", 3);
    app.click_id("rebase-show-options").unwrap();
    app.wait_for_id("rebase-options").unwrap();
    app.click_id("rebase-interactive").unwrap();
    app.wait_for("the editor on", |n| enabled(n, "rebase-autosquash"))
        .unwrap();
    for id in [
        "rebase-preserve-merges",
        "rebase-autosquash",
        "rebase-autostash",
        "rebase-ignore-date",
        "rebase-update-refs",
    ] {
        app.click_id(id).unwrap();
    }
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    assert_eq!(
        rebase_command(&trace),
        "git rebase --ignore-date -i --autosquash --rebase-merges --update-refs --autostash main"
    );
    assert!(app.quit().unwrap());
    // 2. Nothing on: a plain rebase.
    let repo = stacked();
    let (mut app, trace) = launch("reb-07b", &repo);
    open_dialog(&mut app, "main", 3);
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    assert_eq!(rebase_command(&trace), "git rebase --no-update-refs main");
    wait_for_git(&repo, &["log", "--format=%s", "main..stack"], |out| {
        out == "Stack three\nStack two\nStack one"
    });
    assert!(app.quit().unwrap());
}

/// Case 8 (the configuration presets the switches: `rebase.autosquash`, `rebase.autostash` and `rebase.updaterefs` are read when the dialog
/// opens, because the flags the dialog always passes would otherwise override them): with the three set to `true` in the repository's
/// configuration, an interactive rebase pressed without touching a switch passes `--autosquash`, `--update-refs` and `--autostash`; set to
/// anything else it passes `--no-autosquash` and `--no-update-refs` and no `--autostash`.
#[test]
fn reb_08_the_configuration_presets_the_switches() {
    // 1. `true`: the three are on.
    let repo = stacked();
    for key in ["rebase.autosquash", "rebase.autostash", "rebase.updaterefs"] {
        git(&repo, &["config", key, "true"]);
    }
    let (mut app, trace) = launch("reb-08a", &repo);
    open_dialog(&mut app, "main", 3);
    // The configuration arrives after the dialog opened; the dialog follows it until a switch is touched.
    app.click_id("rebase-interactive").unwrap();
    app.wait_for("the editor on", |n| enabled(n, "rebase-down-0"))
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    assert_eq!(
        rebase_command(&trace),
        "git rebase -i --autosquash --update-refs --autostash main"
    );
    assert!(app.quit().unwrap());
    // 2. Anything but `true` is off, like git's own reading.
    let repo = stacked();
    for (key, value) in [
        ("rebase.autosquash", "yes"),
        ("rebase.autostash", "false"),
        ("rebase.updaterefs", "1"),
    ] {
        git(&repo, &["config", key, value]);
    }
    let (mut app, trace) = launch("reb-08b", &repo);
    open_dialog(&mut app, "main", 3);
    app.click_id("rebase-interactive").unwrap();
    app.wait_for("the editor on", |n| enabled(n, "rebase-down-0"))
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    assert_eq!(
        rebase_command(&trace),
        "git rebase -i --no-autosquash --no-update-refs main"
    );
    assert!(app.quit().unwrap());
}

/// Case 9 (`user-flows` case 7, the dialog half: "a conflicting rebase can be aborted from the banner and leaves the branch exactly as it
/// was"): a rebase that stops on a conflict ends its process window "Failed"; once that is dismissed the banner is there, and aborting it
/// puts the branch back exactly as it was.
#[test]
fn reb_09_a_conflicting_rebase_leaves_the_banner_and_abort_puts_the_branch_back() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("c.txt", "base\n", "Base").unwrap();
    git(&repo, &["checkout", "-q", "-b", "rebase-me"]);
    repo.commit_file("c.txt", "mine\n", "My change").unwrap();
    git(&repo, &["checkout", "-q", "main"]);
    repo.commit_file("c.txt", "main\n", "Main change").unwrap();
    git(&repo, &["checkout", "-q", "rebase-me"]);
    let tip = git(&repo, &["rev-parse", "HEAD"]);
    let main = git(&repo, &["rev-parse", "main"]);
    let (mut app, _) = launch("reb-09", &repo);
    open_dialog(&mut app, "main", 1);
    // 1. The rebase runs in the process window, which says it failed; the repository is in the middle of a rebase.
    let status = rebase_and_dismiss(&mut app);
    assert!(status.starts_with("Failed (exit code"), "{status}");
    // 2. The banner is behind it, with the conflicts to resolve.
    let nodes = app
        .wait_for("the banner", |n| !absent(n, "repo-state-banner"))
        .unwrap();
    assert_eq!(
        label_of(&nodes, "repo-state-banner").as_deref(),
        Some("Rebase in progress — there are unresolved merge conflicts. Resolve them before continuing.")
    );
    // 3. Abort and yes: the branch is where it was, and so is main.
    app.click_id("banner-abort").unwrap();
    app.wait_for_id("confirm-dialog").unwrap();
    app.click_id("dialog-ok").unwrap();
    app.wait_for("the banner gone", |n| absent(n, "repo-state-banner"))
        .unwrap();
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), tip);
    assert_eq!(git(&repo, &["rev-parse", "main"]), main);
    assert_eq!(git(&repo, &["status", "--porcelain"]), "");
    assert!(app.quit().unwrap());
}

/// Case 10 (`okDisabled`, `submit`): Rebase is off while nothing usable is typed, a name git would read as an option included; Enter in an
/// empty box says "Choose the branch to rebase onto." and starts nothing; a name that resolves turns Rebase back on.
#[test]
fn reb_10_rebase_needs_a_branch_and_enter_says_so_when_there_is_none() {
    let repo = stacked();
    let before = git(&repo, &["rev-parse", "stack"]);
    let (mut app, _) = launch("reb-10", &repo);
    open_dialog(&mut app, "main", 3);
    assert!(enabled(&app.inspect().unwrap().0, "dialog-ok"));
    // 1. Emptied: off, and no commit list.
    app.click_id("branch-selector-input").unwrap();
    app.key("A", true, false, false).unwrap();
    app.key("Backspace", false, false, false).unwrap();
    let nodes = app
        .wait_for("Rebase off and the list gone", |n| {
            !enabled(n, "dialog-ok") && absent(n, "rebase-row-0")
        })
        .unwrap();
    assert!(absent(&nodes, "dialog-error"));
    // 2. Enter reaches the dialog's submit though the button is off.
    app.key("Enter", false, false, false).unwrap();
    let nodes = app
        .wait_for("the sentence", |n| !absent(n, "dialog-error"))
        .unwrap();
    assert_eq!(
        label_of(&nodes, "dialog-error").as_deref(),
        Some("Choose the branch to rebase onto.")
    );
    assert!(absent(&nodes, "process-dialog"));
    // 3. A name git would take for an option: off.
    retype(&mut app, "branch-selector-input", "-i");
    assert!(!enabled(&app.inspect().unwrap().0, "dialog-ok"));
    // 4. A real branch: on again once the commits are listed.
    retype(&mut app, "branch-selector-input", "main");
    app.wait_for("Rebase on and the list back", |n| {
        enabled(n, "dialog-ok") && !absent(n, "rebase-row-2")
    })
    .unwrap();
    assert_eq!(git(&repo, &["rev-parse", "stack"]), before);
    assert!(app.quit().unwrap());
}

/// Case 11 (the dialog's way out): Cancel and Escape close it, nothing runs, the branch is as it was; Escape while the select's list is open
/// closes the list and not the dialog.
#[test]
fn reb_11_cancel_and_escape_close_it_and_nothing_runs() {
    let repo = stacked();
    let before = git(&repo, &["rev-parse", "stack"]);
    let (mut app, _) = launch("reb-11", &repo);
    open_dialog(&mut app, "main", 3);
    app.click_id("dialog-cancel").unwrap();
    app.wait_for("closed", |n| absent(n, "rebase-dialog")).unwrap();
    open_dialog(&mut app, "main", 3);
    app.click_id("rebase-interactive").unwrap();
    app.wait_for("the editor on", |n| enabled(n, "rebase-down-0"))
        .unwrap();
    app.click_id("rebase-action-0").unwrap();
    app.wait_for_id("rebase-action-option").unwrap();
    app.key("Escape", false, false, false).unwrap();
    let nodes = app
        .wait_for("only the list closed", |n| absent(n, "rebase-action-option"))
        .unwrap();
    assert!(!absent(&nodes, "rebase-dialog"));
    app.key("Escape", false, false, false).unwrap();
    app.wait_for("closed", |n| absent(n, "rebase-dialog")).unwrap();
    assert!(absent(&app.inspect().unwrap().0, "process-dialog"));
    assert_eq!(git(&repo, &["rev-parse", "stack"]), before);
    assert!(app.quit().unwrap());
}

/// Case 12 (`autoStash`): git refuses to rebase over a changed tracked file; with "Auto stash" on it stashes the change, rebases and brings it
/// back, with nothing left in the stash.
#[test]
fn reb_12_auto_stash_carries_a_local_change_over_the_rebase() {
    // 1. Without it git refuses and the branch is untouched.
    let repo = stacked();
    let before = git(&repo, &["rev-parse", "stack"]);
    repo.write("s1.txt", "changed\n").unwrap();
    let (mut app, _) = launch("reb-12a", &repo);
    open_dialog(&mut app, "main", 3);
    let status = rebase_and_dismiss(&mut app);
    assert!(status.starts_with("Failed (exit code"), "{status}");
    assert_eq!(git(&repo, &["rev-parse", "stack"]), before);
    assert!(app.quit().unwrap());
    // 2. With it the rebase goes through and the change is back.
    let repo = stacked();
    repo.write("s1.txt", "changed\n").unwrap();
    let (mut app, _) = launch("reb-12b", &repo);
    open_dialog(&mut app, "main", 3);
    app.click_id("rebase-show-options").unwrap();
    app.wait_for_id("rebase-autostash").unwrap();
    app.click_id("rebase-autostash").unwrap();
    assert_eq!(rebase_and_dismiss(&mut app), "Done");
    wait_for_git(&repo, &["log", "--format=%s", "main..stack"], |out| {
        out == "Stack three\nStack two\nStack one"
    });
    assert_eq!(
        std::fs::read_to_string(repo.path().join("s1.txt")).unwrap(),
        "changed\n"
    );
    assert_eq!(git(&repo, &["stash", "list"]), "");
    assert!(app.quit().unwrap());
}

/// Case 13 (`repo-objects-tree.tsx` `buildNodeMenu`: the Rebase row sits after Merge on a local branch other than the one HEAD is on): the
/// current branch's menu has no such row, another local branch's has it under its name, a remote branch's and a tag's have none; the row
/// opens the dialog with the branch the menu was opened for in the name box.
#[test]
fn reb_13_the_menu_offers_rebase_for_another_local_branch_only() {
    let (repo, _remote) = TempRepo::demo().unwrap();
    let (mut app, _) = launch("reb-13", &repo);
    let open_menu = |app: &mut App, id: &str| {
        app.wait_for_id(id).unwrap();
        app.right_click_id(id).unwrap();
        app.wait_for_id("left-panel-menu").unwrap();
    };
    let close_menu = |app: &mut App| {
        app.key("Escape", false, false, false).unwrap();
        app.wait_for("the menu closed", |n| absent(n, "left-panel-menu"))
            .unwrap();
    };
    // 1. The branch HEAD is on: Merge is not offered either, nor is Rebase.
    open_menu(&mut app, "branch:main");
    assert!(absent(&app.inspect().unwrap().0, "left-menu-rebase"));
    close_menu(&mut app);
    // 2. Another local branch (in the tree's `feature` folder): the row, in the original's words and right after Merge.
    app.wait_for_id("twisty:folder:branch:feature").unwrap();
    app.click_id("twisty:folder:branch:feature").unwrap();
    open_menu(&mut app, "branch:feature/login");
    let nodes = app.inspect().unwrap().0;
    assert_eq!(
        label_of(&nodes, "left-menu-rebase").as_deref(),
        Some("Rebase current branch on…")
    );
    let top = |id: &str| rect_of(&nodes, id)[1];
    assert!(
        top("left-menu-merge") < top("left-menu-rebase"),
        "Rebase comes after Merge"
    );
    close_menu(&mut app);
    // 3. A remote branch has no Rebase row (it has Merge).
    app.click_id("twisty:remote:origin").unwrap();
    open_menu(&mut app, "remote-branch:origin/main");
    let nodes = app.inspect().unwrap().0;
    assert!(absent(&nodes, "left-menu-rebase") && !absent(&nodes, "left-menu-merge"));
    close_menu(&mut app);
    // 4. The row opens the dialog for the branch it was opened on.
    open_menu(&mut app, "branch:feature/login");
    app.click_id("left-menu-rebase").unwrap();
    app.wait_for_id("rebase-dialog").unwrap();
    assert_eq!(
        label_of(&app.inspect().unwrap().0, "rebase-current").as_deref(),
        Some("main")
    );
    app.wait_for("the name box holds the branch", |n| {
        label_of(n, "branch-selector-input").as_deref() == Some("feature/login")
    })
    .unwrap();
    app.click_id("dialog-cancel").unwrap();
    assert!(app.quit().unwrap());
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
