//! P3-07 `stash`. `$SRC` has no unit file for `stash-service.ts`, so every case is written from the contract on real
//! git: save with options, list, apply keeps the entry, pop removes it, drop asks first, names are checked, the
//! list follows the repository.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_contracts::Origin;
use gx_feature_operations::{OperationsFeature, OperationsState, Outcome};
use gx_feature_stash::{StashFeature, StashState};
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
        .feature(StashFeature)
        .build()
        .unwrap()
}

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "first").unwrap();
    repo.commit_file("b.txt", "bee\n", "second").unwrap();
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

fn messages(k: &TestKernel, id: SessionId) -> Vec<String> {
    k.kernel
        .view()
        .session::<StashState>(id)
        .unwrap()
        .list()
        .iter()
        .map(|s| s.message.clone())
        .collect()
}

fn list_count(repo: &TempRepo) -> usize {
    repo.git(&["stash", "list"]).unwrap().lines().count()
}

fn read(repo: &TempRepo, name: &str) -> String {
    std::fs::read_to_string(repo.path().join(name)).unwrap()
}

#[test]
fn saves_the_dirty_files_and_leaves_a_clean_tree() {
    let repo = repo();
    repo.write("a.txt", "mine\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "stash.save",
        json!({ "message": "work in progress ☕" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(read(&repo, "a.txt"), "one\n");
    assert!(repo
        .git(&["stash", "list"])
        .unwrap()
        .contains("work in progress ☕"));
}

#[test]
fn saving_with_nothing_to_stash_says_so_without_failing() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "stash.save", json!({})).unwrap();
    assert_eq!(list_count(&repo), 0);
    assert!(last(&k, id).stdout.contains("No local changes"));
}

#[test]
fn options_untracked_keep_index_staged_only_and_selected_files() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // untracked
    repo.write("new.txt", "n\n").unwrap();
    on(&mut k, id, "stash.save", json!({ "untracked": true })).unwrap();
    assert!(!repo.path().join("new.txt").exists());
    repo.git(&["stash", "drop"]).unwrap();
    // keep index: the staged change stays staged
    repo.write("a.txt", "staged\n").unwrap();
    repo.git(&["add", "a.txt"]).unwrap();
    on(&mut k, id, "stash.save", json!({ "keepIndex": true })).unwrap();
    assert_eq!(read(&repo, "a.txt"), "staged\n");
    repo.git(&["stash", "drop"]).unwrap();
    repo.git(&["checkout", "--", "."]).unwrap();
    repo.git(&["reset", "-q", "--hard"]).unwrap();
    // selected files: only b.txt goes, a.txt stays
    repo.write("a.txt", "A\n").unwrap();
    repo.write("b.txt", "B\n").unwrap();
    on(&mut k, id, "stash.save", json!({ "selectedFiles": ["b.txt"] })).unwrap();
    assert_eq!(read(&repo, "a.txt"), "A\n");
    assert_eq!(read(&repo, "b.txt"), "bee\n");
}

#[test]
fn a_message_or_file_that_looks_like_an_option_is_data() {
    let repo = repo();
    repo.write("-odd.txt", "x\n").unwrap();
    repo.git(&["add", "--", "-odd.txt"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "stash.save",
        json!({ "message": "--keep-index", "selectedFiles": ["-odd.txt"] }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(repo.git(&["stash", "list"]).unwrap().contains("--keep-index"));
}

#[test]
fn apply_keeps_the_entry_and_pop_removes_it() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    repo.write("a.txt", "one stash\n").unwrap();
    on(&mut k, id, "stash.save", json!({ "message": "s1" })).unwrap();
    repo.write("b.txt", "two stash\n").unwrap();
    on(&mut k, id, "stash.save", json!({ "message": "s2" })).unwrap();
    // The newest is stash@{0}; apply a named older one.
    on(&mut k, id, "stash.apply", json!({ "name": "stash@{1}" })).unwrap();
    assert_eq!(read(&repo, "a.txt"), "one stash\n");
    assert_eq!(list_count(&repo), 2);
    repo.git(&["checkout", "--", "."]).unwrap();
    on(&mut k, id, "stash.pop", json!({})).unwrap();
    assert_eq!(read(&repo, "b.txt"), "two stash\n");
    assert_eq!(list_count(&repo), 1);
}

#[test]
fn a_pop_that_conflicts_keeps_the_entry() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    repo.write("a.txt", "stashed\n").unwrap();
    on(&mut k, id, "stash.save", json!({})).unwrap();
    repo.commit_file("a.txt", "committed\n", "other").unwrap();
    on(&mut k, id, "stash.pop", json!({})).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert_eq!(list_count(&repo), 1);
}

#[test]
fn drop_asks_first_and_then_removes_only_that_entry() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for (n, text) in ["x", "y"].into_iter().enumerate() {
        repo.write("a.txt", &format!("{text}\n")).unwrap();
        on(&mut k, id, "stash.save", json!({ "message": format!("s{n}") })).unwrap();
    }
    let err = on(&mut k, id, "stash.drop", json!({ "name": "stash@{0}" })).unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)), "{err:?}");
    assert_eq!(list_count(&repo), 2);
    on(
        &mut k,
        id,
        "stash.drop",
        json!({ "name": "stash@{0}", "confirmed": true }),
    )
    .unwrap();
    assert_eq!(list_count(&repo), 1);
    assert!(repo.git(&["stash", "list"]).unwrap().contains("s0"));
}

#[test]
fn a_stash_name_that_is_not_a_stash_never_reaches_git() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for bad in ["--all", "main", "stash@{}", "stash@{x}", "stash@{0} x", ""] {
        for command in ["stash.apply", "stash.pop", "stash.drop"] {
            let err = on(&mut k, id, command, json!({ "name": bad, "confirmed": true })).unwrap_err();
            assert!(
                matches!(err, CommandError::Failed { ref key, .. } if key == "stash.badName"),
                "{command} {bad:?}: {err:?}"
            );
        }
    }
    let ops = k
        .kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .finished()
        .len();
    assert_eq!(ops, 0);
}

#[test]
fn lists_the_stashes_newest_first_and_follows_the_repository() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "stash.load", json!(null)).unwrap();
    assert!(messages(&k, id).is_empty());
    repo.write("a.txt", "1\n").unwrap();
    on(&mut k, id, "stash.save", json!({ "message": "first" })).unwrap();
    // Asked once: a change made through the pipeline refreshes the list by itself.
    assert_eq!(messages(&k, id).len(), 1);
    repo.write("a.txt", "2\n").unwrap();
    on(&mut k, id, "stash.save", json!({ "message": "second" })).unwrap();
    let list = messages(&k, id);
    assert_eq!(list.len(), 2);
    assert!(
        list[0].contains("second") && list[1].contains("first"),
        "{list:?}"
    );
    on(
        &mut k,
        id,
        "stash.drop",
        json!({ "name": "stash@{0}", "confirmed": true }),
    )
    .unwrap();
    assert_eq!(messages(&k, id).len(), 1);
}

#[test]
fn a_list_nobody_asked_for_is_not_read() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    repo.write("a.txt", "1\n").unwrap();
    on(&mut k, id, "stash.save", json!({})).unwrap();
    assert!(!k
        .runner
        .calls()
        .iter()
        .any(|a| a.first().map(String::as_str) == Some("stash")
            && a.get(1).map(String::as_str) == Some("list")));
}

#[test]
fn only_a_job_may_post_a_list() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = on(
        &mut k,
        id,
        "stash.loaded",
        json!({ "seq": 1, "result": { "Ok": [] } }),
    )
    .unwrap_err();
    assert_eq!(err, CommandError::Forbidden);
}

#[test]
fn a_change_that_cannot_touch_the_stash_does_not_read_the_list_again() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "stash.load", json!(null)).unwrap();
    let reads = |k: &TestKernel| {
        k.runner
            .calls()
            .iter()
            .filter(|a| a.first().map(String::as_str) == Some("stash"))
            .count()
    };
    let before = reads(&k);
    // A saved file or a config edit: not a stash change.
    for reason in ["worktree", "config"] {
        on(&mut k, id, "status.repoChanged", json!({ "reason": reason })).unwrap();
    }
    assert_eq!(reads(&k), before);
    on(&mut k, id, "status.repoChanged", json!({ "reason": "watcher" })).unwrap();
    assert_eq!(reads(&k), before + 1);
}

/// Bug: stashing one ticked file read its name as a pattern, so stashing `a[1].txt` also took `a1.txt` away.
#[test]
fn stashing_a_picked_file_takes_only_that_file() {
    let repo = repo();
    repo.commit_file("a[1].txt", "old\n", "picked").unwrap();
    repo.commit_file("a1.txt", "old\n", "other").unwrap();
    repo.write("a[1].txt", "new\n").unwrap();
    repo.write("a1.txt", "new\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "stash.save", json!({ "selectedFiles": ["a[1].txt"] })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(read(&repo, "a[1].txt"), "old\n");
    assert_eq!(read(&repo, "a1.txt"), "new\n");
}

#[test]
fn stashing_a_picked_untracked_file_takes_only_that_file() {
    let repo = repo();
    repo.write("new[1].txt", "picked").unwrap();
    repo.write("new1.txt", "other").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "stash.save",
        json!({ "untracked": true, "selectedFiles": ["new[1].txt"] }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(!repo.path().join("new[1].txt").exists());
    assert_eq!(read(&repo, "new1.txt"), "other");
}
