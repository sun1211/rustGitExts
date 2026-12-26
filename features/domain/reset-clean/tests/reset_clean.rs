//! P3-08 `reset-clean`. `$SRC` has no unit file for these services (`reset-clean-service.ts` is two pass-throughs),
//! so every case is written from the contract on real git: each reset mode, hard/merge ask first, reset of another
//! branch, clean preview == what clean deletes, clean asks first.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;

use gx_contracts::Origin;
use gx_feature_operations::{OperationsFeature, OperationsState, Outcome};
use gx_feature_reset_clean::{ResetCleanFeature, ResetCleanState};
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
        .feature(ResetCleanFeature)
        .build()
        .unwrap()
}

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "first").unwrap();
    repo.commit_file("a.txt", "two\n", "second").unwrap();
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

fn read(repo: &TempRepo, name: &str) -> String {
    std::fs::read_to_string(repo.path().join(name)).unwrap()
}

fn tip(repo: &TempRepo) -> String {
    repo.git(&["log", "-1", "--format=%s"]).unwrap().trim().to_owned()
}

// -- reset -----------------------------------------------------------------------------------------------------

#[test]
fn soft_keeps_the_index_mixed_keeps_the_tree_and_hard_throws_both_away_after_asking() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // soft: HEAD moves, the change stays staged
    on(
        &mut k,
        id,
        "resetClean.reset",
        json!({ "mode": "soft", "options": { "commit": "HEAD~1" } }),
    )
    .unwrap();
    assert_eq!(tip(&repo), "first");
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only"]).unwrap().trim(),
        "a.txt"
    );
    // mixed: unstaged but still in the tree
    on(&mut k, id, "resetClean.reset", json!({ "mode": "mixed" })).unwrap();
    assert_eq!(repo.git(&["diff", "--cached", "--name-only"]).unwrap().trim(), "");
    assert_eq!(read(&repo, "a.txt"), "two\n");
    // hard: asks first, and nothing happens until yes
    let err = on(&mut k, id, "resetClean.reset", json!({ "mode": "hard" })).unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)), "{err:?}");
    assert_eq!(read(&repo, "a.txt"), "two\n");
    on(
        &mut k,
        id,
        "resetClean.reset",
        json!({ "mode": "hard", "confirmed": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(read(&repo, "a.txt"), "one\n");
}

#[test]
fn merge_mode_asks_first_and_keep_does_not() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = on(&mut k, id, "resetClean.reset", json!({ "mode": "merge" })).unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)));
    repo.write("b.txt", "keep me\n").unwrap();
    on(
        &mut k,
        id,
        "resetClean.reset",
        json!({ "mode": "keep", "options": { "commit": "HEAD~1" } }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(tip(&repo), "first");
    assert_eq!(read(&repo, "b.txt"), "keep me\n");
}

#[test]
fn a_path_reset_unstages_just_that_file() {
    let repo = repo();
    repo.write("a.txt", "edit\n").unwrap();
    repo.write("c.txt", "c\n").unwrap();
    repo.git(&["add", "."]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "resetClean.reset",
        json!({ "mode": "mixed", "options": { "path": "c.txt" } }),
    )
    .unwrap();
    assert_eq!(
        repo.git(&["diff", "--cached", "--name-only"]).unwrap().trim(),
        "a.txt"
    );
    assert_eq!(read(&repo, "c.txt"), "c\n");
}

#[test]
fn a_hard_reset_is_refused_during_a_rebase_merge_or_other_operation() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "base\n", "base").unwrap();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("a.txt", "side\n", "side").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.commit_file("a.txt", "main\n", "main").unwrap();
    assert!(repo.git(&["merge", "side"]).is_err());
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "resetClean.reset",
        json!({ "mode": "hard", "confirmed": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Blocked);
    assert!(repo.path().join(".git/MERGE_HEAD").exists());
}

#[test]
fn resets_another_branch_but_never_the_checked_out_one() {
    let repo = repo();
    repo.git(&["branch", "other", "HEAD"]).unwrap();
    let first = repo.git(&["rev-parse", "HEAD~1"]).unwrap().trim().to_owned();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "resetClean.resetBranch",
        json!({ "branch": "other", "commit": first }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(repo.git(&["rev-parse", "other"]).unwrap().trim(), first);
    let current = repo
        .git(&["symbolic-ref", "--short", "HEAD"])
        .unwrap()
        .trim()
        .to_owned();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    on(
        &mut k,
        id,
        "resetClean.resetBranch",
        json!({ "branch": current, "commit": first }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert_eq!(repo.git(&["rev-parse", "HEAD"]).unwrap().trim(), head);
}

#[test]
fn hostile_names_never_reach_git() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for (command, params) in [
        (
            "resetClean.reset",
            json!({ "mode": "soft", "options": { "commit": "--hard" } }),
        ),
        (
            "resetClean.reset",
            json!({ "mode": "soft", "options": { "path": "" } }),
        ),
        (
            "resetClean.resetBranch",
            json!({ "branch": "-f", "commit": "HEAD" }),
        ),
        ("resetClean.resetBranch", json!({ "branch": "x", "commit": "" })),
    ] {
        let err = on(&mut k, id, command, params).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "resetClean.badName"),
            "{command}: {err:?}"
        );
    }
    assert_eq!(ops(&k, id), 0);
}

// -- clean -----------------------------------------------------------------------------------------------------

/// Untracked file, untracked folder with a file, an ignored file, and a tracked file left alone.
fn dirty() -> TempRepo {
    let repo = repo();
    repo.commit_file(".gitignore", "*.log\n", "ignore").unwrap();
    repo.write("new.txt", "n\n").unwrap();
    repo.write("dir/inner.txt", "i\n").unwrap();
    repo.write("debug.log", "ignored\n").unwrap();
    repo.write("with space ☕.txt", "u\n").unwrap();
    repo
}

fn preview(k: &mut TestKernel, id: SessionId, params: Value) -> BTreeSet<String> {
    on(k, id, "resetClean.cleanPreview", params).unwrap();
    k.kernel
        .view()
        .session::<ResetCleanState>(id)
        .unwrap()
        .preview()
        .unwrap()
        .iter()
        .cloned()
        .collect()
}

fn present(repo: &TempRepo) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for entry in ["new.txt", "dir", "debug.log", "with space ☕.txt", "a.txt"] {
        if repo.path().join(entry).exists() {
            found.insert(entry.to_owned());
        }
    }
    found
}

#[test]
fn the_preview_lists_exactly_what_clean_deletes_for_every_mode() {
    for (mode, directories) in [
        ("only-non-ignored", false),
        ("only-non-ignored", true),
        ("only-ignored", false),
        ("all", true),
    ] {
        let repo = dirty();
        let mut k = kernel();
        let id = open(&mut k, &repo);
        let params = json!({ "mode": mode, "directories": directories });
        let before = present(&repo);
        let listed = preview(&mut k, id, params.clone());
        // The preview itself deletes nothing.
        assert_eq!(present(&repo), before, "{mode}: the preview removed something");
        let mut run = params.clone();
        run["confirmed"] = json!(true);
        on(&mut k, id, "resetClean.clean", run).unwrap();
        assert_eq!(last(&k, id).outcome, Outcome::Succeeded, "{mode}");
        let removed: BTreeSet<String> = before.difference(&present(&repo)).cloned().collect();
        // Git prints a folder with a trailing slash; the names it prints are the removed entries.
        let listed_names: BTreeSet<String> = listed
            .iter()
            .map(|p| p.trim_end_matches('/').to_owned())
            .collect();
        assert_eq!(removed, listed_names, "{mode} dirs={directories}");
        assert!(repo.path().join("a.txt").exists(), "a tracked file must never go");
    }
}

#[test]
fn clean_asks_first_and_exclude_and_paths_narrow_it() {
    let repo = dirty();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = on(&mut k, id, "resetClean.clean", json!({})).unwrap_err();
    assert!(matches!(err, CommandError::NeedsConfirm(_)), "{err:?}");
    assert!(repo.path().join("new.txt").exists());
    // `exclude` keeps matching files.
    on(
        &mut k,
        id,
        "resetClean.clean",
        json!({ "exclude": ["new.txt"], "confirmed": true }),
    )
    .unwrap();
    assert!(repo.path().join("new.txt").exists());
    assert!(!repo.path().join("with space ☕.txt").exists());
    // `paths` limits what is looked at.
    repo.write("p1.txt", "1").unwrap();
    repo.write("p2.txt", "2").unwrap();
    let listed = preview(&mut k, id, json!({ "paths": ["p1.txt"] }));
    assert_eq!(listed.into_iter().collect::<Vec<_>>(), ["p1.txt"]);
}

#[test]
fn the_newest_preview_wins_and_a_preview_never_changes_the_repository() {
    let repo = dirty();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let first = preview(&mut k, id, json!({}));
    assert!(first.contains("new.txt"));
    let second = preview(&mut k, id, json!({ "mode": "only-ignored" }));
    assert_eq!(second.into_iter().collect::<Vec<_>>(), ["debug.log"]);
    assert_eq!(ops(&k, id), 0, "a preview is no operation");
}

#[test]
fn only_a_job_may_post_a_preview() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let err = on(
        &mut k,
        id,
        "resetClean.previewLoaded",
        json!({ "seq": 1, "result": { "Ok": ["x"] } }),
    )
    .unwrap_err();
    assert_eq!(err, CommandError::Forbidden);
}

/// Bug: `git clean -- new[1].txt` also deleted `new1.txt`. A `:(literal)` path, as the Reset changes dialog sends it, is accepted and
/// deletes only that file.
#[test]
fn cleaning_a_literal_path_leaves_the_file_its_pattern_would_match() {
    let repo = repo();
    repo.write("new[1].txt", "x").unwrap();
    repo.write("new1.txt", "y").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "resetClean.clean",
        json!({ "mode": "only-non-ignored", "directories": true, "confirmed": true, "paths": [":(literal)new[1].txt"] }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(!repo.path().join("new[1].txt").exists());
    assert_eq!(read(&repo, "new1.txt"), "y");
}
