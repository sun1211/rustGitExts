//! P3-08 `history-ops`. Ported: `merge-rebase-service.test.ts` (12 cases: merge, abort/continue, rebase family,
//! cherry-pick, revert, bisect ×2, conflicts list, resolve ours/manual/delete, ours never stages when the checkout
//! fails); the fake runner became real git. Written: every abort puts HEAD back, the state rule refuses a new
//! operation during a rebase, a conflict is announced, hostile names.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_contracts::Origin;
use gx_feature_history_ops::{HistoryOpsFeature, HistoryState};
use gx_feature_operations::{OperationsFeature, OperationsState, Outcome};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{CommandError, CommandRequest, SessionId};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

fn kernel() -> TestKernel {
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(HistoryOpsFeature)
        .build()
        .unwrap()
}

/// `main` with `a.txt`, and `side` that changes the same line (a conflict when merged).
fn conflicted() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "base\n", "base").unwrap();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("a.txt", "side\n", "side change").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.commit_file("a.txt", "main\n", "main change").unwrap();
    repo
}

fn open(k: &mut TestKernel, repo: &TempRepo) -> SessionId {
    k.run("workspace.open", json!({ "path": repo.path().to_string_lossy() }))
        .unwrap();
    k.kernel.view().active_session().unwrap()
}

fn on(k: &mut TestKernel, id: SessionId, command: &str, params: Value) -> Result<Value, CommandError> {
    let result = k.kernel.dispatch(
        CommandRequest::new(command, Origin::Ui)
            .on_repo(id)
            .with_params(params),
    );
    k.settle();
    result
}

fn last(k: &TestKernel, id: SessionId) -> gx_feature_operations::Finished {
    k.kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .finished()
        .back()
        .unwrap()
        .clone()
}

fn ops(k: &TestKernel, id: SessionId) -> usize {
    k.kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .finished()
        .len()
}

fn head(repo: &TempRepo) -> String {
    repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned()
}

fn git_dir_has(repo: &TempRepo, name: &str) -> bool {
    repo.path().join(".git").join(name).exists()
}

fn read(repo: &TempRepo, name: &str) -> String {
    std::fs::read_to_string(repo.path().join(name)).unwrap()
}

// -- merge -----------------------------------------------------------------------------------------------------

#[test]
fn a_clean_merge_runs_and_a_conflicted_one_stops_in_the_merging_state() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "base\n", "base").unwrap();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("b.txt", "side\n", "side").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.commit_file("c.txt", "main\n", "main").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "history.merge",
        json!({ "branch": "side", "options": { "allowFastForward": false } }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["rev-list", "--parents", "-n1", "HEAD"])
            .unwrap()
            .split(' ')
            .count(),
        3
    );
}

/// The Merge dialog's "Specify merge message": the typed words become the merge commit's message, as one argument (git cannot read
/// `merge -F -` from stdin, and core writes no temp files), and a fast-forward, which makes no commit, ignores them.
#[test]
fn a_typed_merge_message_becomes_the_merge_commit_s_message() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "base\n", "base").unwrap();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("b.txt", "side\n", "side").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.commit_file("c.txt", "main\n", "main").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let words = "- Bring in side: --not-an-option\n\nSecond paragraph.";
    on(
        &mut k,
        id,
        "history.merge",
        json!({ "branch": "side", "options": { "allowFastForward": false, "message": words } }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["log", "-1", "--format=%B"]).unwrap().trim(),
        words,
        "the merge commit says what was typed, dashes and paragraphs included"
    );
    // A message that is blank is no message: git's own "Merge branch 'side2'" is used.
    repo.git(&["checkout", "-q", "-b", "side2", "HEAD~1"]).unwrap();
    repo.commit_file("d.txt", "side2\n", "side2").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    on(
        &mut k,
        id,
        "history.merge",
        json!({ "branch": "side2", "options": { "allowFastForward": false, "message": "   " } }),
    )
    .unwrap();
    assert_eq!(
        repo.git(&["log", "-1", "--format=%s"]).unwrap(),
        "Merge branch 'side2'",
        "a blank message sends nothing"
    );
}

#[test]
fn a_conflicted_merge_is_announced_and_abort_puts_head_and_files_back() {
    let repo = conflicted();
    let before = head(&repo);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "history.merge", json!({ "branch": "side" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(git_dir_has(&repo, "MERGE_HEAD"));
    // Abort is offered, and it restores the exact pre-merge state.
    on(&mut k, id, "history.mergeAbort", json!({})).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(!git_dir_has(&repo, "MERGE_HEAD"));
    assert_eq!(head(&repo), before);
    assert_eq!(read(&repo, "a.txt"), "main\n");
}

#[test]
fn continue_concludes_a_merge_once_the_conflict_is_resolved() {
    let repo = conflicted();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "history.merge", json!({ "branch": "side" })).unwrap();
    repo.write("a.txt", "both\n").unwrap();
    on(
        &mut k,
        id,
        "history.resolve",
        json!({ "path": "a.txt", "resolution": "manual" }),
    )
    .unwrap();
    on(&mut k, id, "history.mergeContinue", json!({})).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(!git_dir_has(&repo, "MERGE_HEAD"));
    assert_eq!(
        repo.git(&["rev-list", "--parents", "-n1", "HEAD"])
            .unwrap()
            .split(' ')
            .count(),
        3
    );
}

#[test]
fn abort_and_continue_are_refused_when_nothing_is_in_progress() {
    let repo = conflicted();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for command in [
        "history.mergeAbort",
        "history.rebaseAbort",
        "history.cherryPickAbort",
        "history.revertAbort",
        "history.applyMailboxAbort",
        "history.mergeContinue",
        "history.rebaseContinue",
        "history.rebaseSkip",
        "history.applyMailboxSkip",
    ] {
        on(&mut k, id, command, json!({})).unwrap();
        assert_eq!(last(&k, id).outcome, Outcome::Blocked, "{command}");
    }
}

// -- rebase ----------------------------------------------------------------------------------------------------

#[test]
fn rebase_conflicts_then_skip_or_abort_and_a_new_operation_is_refused_meanwhile() {
    let repo = conflicted();
    repo.git(&["checkout", "-q", "side"]).unwrap();
    let before = head(&repo);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let main = repo.git(&["rev-parse", "master"]).unwrap_or_default();
    let target = if main.trim().is_empty() { "main" } else { "master" };
    on(&mut k, id, "history.rebase", json!({ "branchName": target })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(git_dir_has(&repo, "rebase-merge") || git_dir_has(&repo, "rebase-apply"));
    // During the rebase a new merge, checkout or rebase is refused: the state rule, not a UI guess.
    on(&mut k, id, "history.merge", json!({ "branch": "HEAD~1" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Blocked);
    on(&mut k, id, "history.rebase", json!({ "branchName": target })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Blocked);
    // Abort restores the branch exactly.
    on(&mut k, id, "history.rebaseAbort", json!({})).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(head(&repo), before);
    assert!(!git_dir_has(&repo, "rebase-merge"));
}

#[test]
fn rebase_skip_drops_the_conflicting_commit() {
    let repo = conflicted();
    repo.git(&["checkout", "-q", "side"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let target = repo
        .git(&["rev-parse", "--abbrev-ref", "master"])
        .map(|_| "master")
        .unwrap_or("main");
    on(&mut k, id, "history.rebase", json!({ "branchName": target })).unwrap();
    on(&mut k, id, "history.rebaseSkip", json!({})).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(!git_dir_has(&repo, "rebase-merge"));
    assert_eq!(read(&repo, "a.txt"), "main\n");
}

#[test]
fn rebase_needs_from_and_onto_together_and_refuses_hostile_names() {
    let repo = conflicted();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = on(
        &mut k,
        id,
        "history.rebase",
        json!({ "branchName": "side", "onto": "master" }),
    )
    .unwrap_err();
    assert!(
        matches!(err, CommandError::Failed { ref key, .. } if key == "history.badRebase"),
        "{err:?}"
    );
    for (command, params) in [
        ("history.rebase", json!({ "branchName": "--root" })),
        ("history.merge", json!({ "branch": "-s" })),
        ("history.cherryPick", json!({ "objectId": "" })),
        ("history.revert", json!({ "objectId": "--no-edit" })),
        ("history.applyMailbox", json!({ "patchFile": "-" })),
        ("history.bisect", json!({ "action": "good", "revision": "--x" })),
    ] {
        let err = on(&mut k, id, command, params).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "history.badName" || key == "history.badRebase"),
            "{command}: {err:?}"
        );
    }
    assert_eq!(ops(&k, id), 0);
}

/// `feature` has three commits on top of `base` (each its own file) and `main` has moved on by one. Returns the repository (on `feature`)
/// and the three commits' ids, oldest first.
fn stacked() -> (TempRepo, [String; 3]) {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("base.txt", "base\n", "base").unwrap();
    repo.git(&["checkout", "-q", "-b", "feature"]).unwrap();
    let ids = ["first", "second", "third"].map(|name| {
        repo.commit_file(&format!("{name}.txt"), &format!("{name}\n"), name)
            .unwrap();
        head(&repo)
    });
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("main.txt", "main\n", "main moved on").unwrap();
    repo.git(&["checkout", "-q", "feature"]).unwrap();
    (repo, ids)
}

fn todo(entries: &[(&str, &str, &str, Option<&str>)]) -> Value {
    Value::Array(
        entries
            .iter()
            .map(|(action, id, subject, message)| {
                let mut entry = json!({ "action": action, "objectId": id, "subject": subject });
                if let Some(message) = message {
                    entry["message"] = json!(message);
                }
                entry
            })
            .collect(),
    )
}

fn subjects(repo: &TempRepo, range: &str) -> Vec<String> {
    repo.git(&["log", "--format=%s", range])
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// Spec (`rebase()` of the original's main process: the arranged todo and the reword messages go to temp files and git's sequence editor
/// copies the todo into place): dropping a commit and rewording another leaves the branch with the kept commits, the reworded one under
/// its new message, on top of the moved `main`.
#[test]
fn a_todo_arranged_in_the_editor_drops_and_rewords_commits() {
    let (repo, [first, second, third]) = stacked();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "history.rebase",
        json!({
            "branchName": "main",
            "todo": todo(&[
                ("pick", &first, "first", None),
                ("drop", &second, "second", None),
                ("reword", &third, "third", Some("third, said better\n\nwith a body")),
            ]),
        }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded, "{:?}", last(&k, id));
    // Newest first: the reworded commit, then the first; `second` is gone; both sit on `main`.
    assert_eq!(subjects(&repo, "main..HEAD"), ["third, said better", "first"]);
    assert_eq!(
        repo.git(&["log", "-1", "--format=%b"]).unwrap().trim(),
        "with a body"
    );
    assert!(!repo.path().join("second.txt").exists());
    assert!(
        repo.path().join("main.txt").exists(),
        "rebased onto the moved main"
    );
    assert!(!git_dir_has(&repo, "rebase-merge"));
}

/// Spec (`RebaseAction`: pick, reword, edit, squash, fixup, drop; the list may be reordered): a new order and a fixup are what git does.
#[test]
fn a_todo_may_reorder_and_fold_a_commit_into_the_one_before() {
    let (repo, [first, second, third]) = stacked();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "history.rebase",
        json!({
            "branchName": "main",
            "todo": todo(&[
                ("pick", &third, "third", None),
                ("pick", &first, "first", None),
                ("fixup", &second, "second", None),
            ]),
        }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded, "{:?}", last(&k, id));
    assert_eq!(subjects(&repo, "main..HEAD"), ["first", "third"]);
    // The folded commit's file is still in the branch.
    assert!(repo.path().join("second.txt").exists());
}

/// Spec (`validateRebaseTodo`): a todo whose first kept commit is a squash or a fixup, or whose commits are all dropped, is refused
/// before git runs; nothing is started and the branch is untouched.
#[test]
fn a_todo_git_would_refuse_is_refused_before_anything_runs() {
    let (repo, [first, second, _]) = stacked();
    let before = head(&repo);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for entries in [
        todo(&[
            ("squash", &first, "first", None),
            ("pick", &second, "second", None),
        ]),
        todo(&[
            ("drop", &first, "first", None),
            ("fixup", &second, "second", None),
        ]),
        todo(&[("drop", &first, "first", None), ("drop", &second, "second", None)]),
    ] {
        let err = on(
            &mut k,
            id,
            "history.rebase",
            json!({ "branchName": "main", "todo": entries }),
        )
        .unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "history.badTodo"),
            "{err:?}"
        );
    }
    assert_eq!(ops(&k, id), 0);
    assert_eq!(head(&repo), before);
}

/// An object id goes into the todo file, which git reads line by line: one with a line break would add an `exec` line of its own.
/// Only a hexadecimal id is accepted, and nothing is written or run for anything else.
#[test]
fn an_object_id_that_could_add_a_line_to_the_todo_is_refused() {
    let (repo, [first, ..]) = stacked();
    let marker = repo.path().join("pwned.txt");
    let hostile = format!("{first}\nexec touch {}", marker.display());
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = on(
        &mut k,
        id,
        "history.rebase",
        json!({ "branchName": "main", "todo": todo(&[("pick", &hostile, "first", None)]) }),
    )
    .unwrap_err();
    assert!(
        matches!(err, CommandError::Failed { ref key, .. } if key == "history.badTodo"),
        "{err:?}"
    );
    assert_eq!(ops(&k, id), 0);
    assert!(!marker.exists());
}

// -- cherry-pick, revert, mailbox ------------------------------------------------------------------------------

#[test]
fn cherry_pick_applies_a_commit_and_a_conflicting_one_can_be_aborted() {
    let repo = conflicted();
    let side = repo.git(&["rev-parse", "side"]).unwrap().trim().to_owned();
    let before = head(&repo);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "history.cherryPick", json!({ "objectId": side })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(git_dir_has(&repo, "CHERRY_PICK_HEAD"));
    on(&mut k, id, "history.cherryPickAbort", json!({})).unwrap();
    assert!(!git_dir_has(&repo, "CHERRY_PICK_HEAD"));
    assert_eq!(head(&repo), before);
    // A commit that applies cleanly is picked and committed.
    repo.git(&["checkout", "-q", "side"]).unwrap();
    let new = repo.commit_file("z.txt", "z\n", "z").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    on(
        &mut k,
        id,
        "history.cherryPick",
        json!({ "objectId": new.trim() }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(read(&repo, "z.txt"), "z\n");
}

#[test]
fn revert_makes_the_inverse_commit_and_continue_finishes_after_a_conflict() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "one").unwrap();
    let second = repo.commit_file("a.txt", "two\n", "two").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "history.revert", json!({ "objectId": second.trim() })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(read(&repo, "a.txt"), "one\n");
    // Reverting the OLD commit now conflicts with the later change; resolve and continue.
    repo.commit_file("a.txt", "three\n", "three").unwrap();
    let first = repo
        .git(&["rev-list", "--max-parents=0", "HEAD"])
        .unwrap()
        .trim()
        .to_owned();
    on(&mut k, id, "history.revert", json!({ "objectId": first })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(git_dir_has(&repo, "REVERT_HEAD"));
    repo.write("a.txt", "fixed\n").unwrap();
    on(
        &mut k,
        id,
        "history.resolve",
        json!({ "path": "a.txt", "resolution": "manual" }),
    )
    .unwrap();
    on(&mut k, id, "history.revertContinue", json!({})).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(!git_dir_has(&repo, "REVERT_HEAD"));
}

#[test]
fn applies_a_mailbox_patch_file_and_abort_leaves_the_branch_as_it_was() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "base\n", "base").unwrap();
    repo.git(&["checkout", "-q", "-b", "src"]).unwrap();
    repo.commit_file("a.txt", "patched\n", "patch me").unwrap();
    let dir = tempfile::tempdir().unwrap();
    repo.git(&["format-patch", "-1", "-o", &dir.path().to_string_lossy()])
        .unwrap();
    let patch = std::fs::read_dir(dir.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "history.applyMailbox",
        json!({ "patchFile": patch.to_string_lossy() }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(read(&repo, "a.txt"), "patched\n");
    // The same patch again conflicts; abort restores.
    repo.commit_file("a.txt", "diverged\n", "diverge").unwrap();
    let before = head(&repo);
    on(
        &mut k,
        id,
        "history.applyMailbox",
        json!({ "patchFile": patch.to_string_lossy() }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    on(&mut k, id, "history.applyMailboxAbort", json!({})).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(head(&repo), before);
}

// -- bisect ----------------------------------------------------------------------------------------------------

#[test]
fn bisect_walks_to_the_first_bad_commit_and_stop_puts_head_back() {
    let repo = TempRepo::new().unwrap();
    let good = repo.commit_file("f.txt", "0\n", "c0").unwrap();
    for i in 1..8 {
        repo.commit_file("f.txt", &format!("{i}\n"), &format!("c{i}"))
            .unwrap();
    }
    let bad = head(&repo);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "history.bisect", json!({ "action": "start" })).unwrap();
    on(
        &mut k,
        id,
        "history.bisect",
        json!({ "action": "bad", "revision": bad }),
    )
    .unwrap();
    on(
        &mut k,
        id,
        "history.bisect",
        json!({ "action": "good", "revision": good.trim() }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    // Git's wording: newer versions put the term in quotes (2.43: `first bad commit`, 2.56: `first 'bad' commit`).
    let found =
        |text: &str| text.contains("is the first bad commit") || text.contains("is the first 'bad' commit");
    // Test each midpoint: "bad" from c4 on.
    for _ in 0..6 {
        let content = read(&repo, "f.txt");
        let n: u32 = content.trim().parse().unwrap();
        let action = if n >= 4 { "bad" } else { "good" };
        on(&mut k, id, "history.bisect", json!({ "action": action })).unwrap();
        if found(&last(&k, id).stdout) {
            break;
        }
    }
    assert!(found(&last(&k, id).stdout), "{}", last(&k, id).stdout);
    on(&mut k, id, "history.bisect", json!({ "action": "stop" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(head(&repo), bad);
    // Skip works while bisecting and is refused as a start while one runs.
    on(&mut k, id, "history.bisect", json!({ "action": "start" })).unwrap();
    on(&mut k, id, "history.bisect", json!({ "action": "start" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Blocked);
    on(&mut k, id, "history.bisect", json!({ "action": "stop" })).unwrap();
}

// -- conflicts -------------------------------------------------------------------------------------------------

#[test]
fn lists_the_conflicts_and_keeps_the_list_fresh_as_they_are_resolved() {
    let repo = conflicted();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "history.loadConflicts", json!(null)).unwrap();
    assert!(k
        .kernel
        .view()
        .session::<HistoryState>(id)
        .unwrap()
        .conflicts()
        .is_empty());
    on(&mut k, id, "history.merge", json!({ "branch": "side" })).unwrap();
    let conflicts = k
        .kernel
        .view()
        .session::<HistoryState>(id)
        .unwrap()
        .conflicts()
        .to_vec();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].filename.as_str(), "a.txt");
    assert!(conflicts[0].base.is_some() && conflicts[0].local.is_some() && conflicts[0].remote.is_some());
    on(
        &mut k,
        id,
        "history.resolve",
        json!({ "path": "a.txt", "resolution": "ours" }),
    )
    .unwrap();
    assert!(k
        .kernel
        .view()
        .session::<HistoryState>(id)
        .unwrap()
        .conflicts()
        .is_empty());
}

#[test]
fn resolve_ours_theirs_manual_and_delete() {
    for (resolution, expected) in [("ours", "main\n"), ("theirs", "side\n")] {
        let repo = conflicted();
        let mut k = kernel();
        let id = open(&mut k, &repo);
        on(&mut k, id, "history.merge", json!({ "branch": "side" })).unwrap();
        on(
            &mut k,
            id,
            "history.resolve",
            json!({ "path": "a.txt", "resolution": resolution }),
        )
        .unwrap();
        assert_eq!(last(&k, id).outcome, Outcome::Succeeded, "{resolution}");
        assert_eq!(read(&repo, "a.txt"), expected, "{resolution}");
        assert_eq!(
            repo.git(&["ls-files", "-u"]).unwrap().trim(),
            "",
            "{resolution}: still unmerged"
        );
    }
    // delete/modify: `side` deletes the file `main` changed.
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "base\n", "base").unwrap();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.git(&["rm", "-q", "a.txt"]).unwrap();
    repo.git(&["commit", "-q", "-m", "delete"]).unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.commit_file("a.txt", "changed\n", "change").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "history.merge", json!({ "branch": "side" })).unwrap();
    on(
        &mut k,
        id,
        "history.resolve",
        json!({ "path": "a.txt", "resolution": "delete" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(!repo.path().join("a.txt").exists());
}

#[test]
fn resolving_ours_never_stages_when_the_checkout_fails() {
    let repo = conflicted();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "history.merge", json!({ "branch": "side" })).unwrap();
    // A path git does not know: the checkout fails, so nothing may be staged.
    on(
        &mut k,
        id,
        "history.resolve",
        json!({ "path": "nothere.txt", "resolution": "ours" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(!repo
        .git(&["diff", "--cached", "--name-only"])
        .unwrap()
        .contains("nothere"));
    assert!(!repo.git(&["ls-files", "-u"]).unwrap().trim().is_empty());
}

/// `ResolveConflictsDialog` keeps `conflicts` undefined until the first listing arrives, so "All conflicts are resolved." never shows
/// while the list is loading: the state counts the answers it has taken, so a screen can tell "not read yet" from "read, and empty".
#[test]
fn the_state_counts_the_conflict_lists_it_has_taken() {
    let repo = conflicted();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let listings = |k: &TestKernel| k.kernel.view().session::<HistoryState>(id).unwrap().listings();
    // 1. Nothing was asked for: nothing was read.
    assert_eq!(listings(&k), 0);
    // 2. One list asked for and taken (an empty one: no merge yet): one listing.
    on(&mut k, id, "history.loadConflicts", json!(null)).unwrap();
    assert_eq!(listings(&k), 1);
    // 3. Another one: another listing, so a screen that opened at 1 can wait for 2.
    on(&mut k, id, "history.loadConflicts", json!(null)).unwrap();
    assert_eq!(listings(&k), 2);
}

fn conflict_reads(k: &TestKernel) -> usize {
    k.runner
        .calls()
        .iter()
        .filter(|a| {
            a.first().map(String::as_str) == Some("ls-files") && a.iter().any(|x| x == "--stage" || x == "-s")
        })
        .count()
}

#[test]
fn the_conflict_list_is_read_only_after_it_was_asked_for_and_not_for_a_config_change() {
    let repo = conflicted();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // Nobody asked: a repository change reads nothing.
    on(&mut k, id, "status.repoChanged", json!({ "reason": "operation" })).unwrap();
    assert_eq!(conflict_reads(&k), 0);
    on(&mut k, id, "history.loadConflicts", json!(null)).unwrap();
    let asked = conflict_reads(&k);
    assert_eq!(asked, 1);
    // A config edit cannot change conflicts; a saved file can resolve one.
    on(&mut k, id, "status.repoChanged", json!({ "reason": "config" })).unwrap();
    assert_eq!(conflict_reads(&k), asked);
    on(&mut k, id, "status.repoChanged", json!({ "reason": "worktree" })).unwrap();
    assert_eq!(conflict_reads(&k), asked + 1);
}
