//! P3-07 `branches`. Ported: `checkout-service.test.ts` (6: plain checkout, `--force` for reset, stash skipped on a
//! clean tree, stash-checkout-pop on a dirty one, stop after a failed stash, the pop's own failure is the result);
//! written on real git: create (+orphan), rename, delete (current, unmerged, remote), tags, hostile names.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_contracts::Origin;
use gx_feature_branches::BranchesFeature;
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
        .feature(BranchesFeature)
        .build()
        .unwrap()
}

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "first").unwrap();
    repo.git(&["branch", "feature"]).unwrap();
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
    repo.git(&["rev-parse", "--abbrev-ref", "HEAD"])
        .unwrap()
        .trim()
        .to_owned()
}

/// The git calls that change things, in the order they ran (reads the pipeline makes are left out).
fn writes(k: &TestKernel) -> Vec<Vec<String>> {
    k.runner
        .calls()
        .into_iter()
        .filter(|a| {
            matches!(
                a.first().map(String::as_str),
                Some("checkout" | "stash" | "branch" | "tag")
            )
        })
        .collect()
}

fn branches(repo: &TempRepo) -> Vec<String> {
    repo.git(&["branch", "--format=%(refname:short)"])
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

// -- ported from checkout-service.test.ts ----------------------------------------------------------------------

#[test]
fn checkout_branch_issues_a_plain_checkout() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.checkoutBranch",
        json!({ "name": "feature" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(writes(&k), [["checkout", "feature"]]);
    assert_eq!(head(&repo), "feature");
}

#[test]
fn checkout_revision_passes_force_for_the_reset_action() {
    let repo = repo();
    let sha = repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.checkoutRevision",
        json!({ "revision": sha, "localChanges": "reset" }),
    )
    .unwrap();
    assert_eq!(writes(&k), [vec!["checkout".to_owned(), "--force".into(), sha]]);
    assert_eq!(head(&repo), "HEAD");
}

#[test]
fn stash_is_skipped_entirely_when_the_tree_is_clean() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.checkoutRevision",
        json!({ "revision": "feature", "localChanges": "stash" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(writes(&k), [["checkout", "feature"]]);
}

#[test]
fn stashes_checks_out_then_pops_the_stash_back_when_the_tree_is_dirty() {
    let repo = repo();
    repo.write("a.txt", "mine\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.checkoutBranch",
        json!({ "name": "feature", "options": { "localChanges": "stash" } }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        writes(&k),
        [
            vec!["stash", "push"],
            vec!["checkout", "feature"],
            vec!["stash", "pop"]
        ]
    );
    assert_eq!(head(&repo), "feature");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "mine\n"
    );
    assert_eq!(repo.git(&["stash", "list"]).unwrap().trim(), "");
}

#[test]
fn a_failed_checkout_puts_the_stashed_changes_back_instead_of_leaving_them_in_the_stash() {
    let repo = repo();
    let before_head = head(&repo);
    repo.write("a.txt", "mine\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.checkoutBranch",
        json!({ "name": "no-such-branch", "options": { "localChanges": "stash" } }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "mine\n"
    );
    assert_eq!(repo.git(&["stash", "list"]).unwrap().trim(), "");
    assert_eq!(head(&repo), before_head);
}

#[test]
fn the_pop_s_own_failure_is_the_result_and_the_stash_entry_stays() {
    let repo = repo();
    // `feature` changes the same line, so the stashed edit conflicts when it comes back.
    repo.git(&["checkout", "-q", "feature"]).unwrap();
    repo.commit_file("a.txt", "feature\n", "f").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.write("a.txt", "mine\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.checkoutBranch",
        json!({ "name": "feature", "options": { "localChanges": "stash" } }),
    )
    .unwrap();
    let finished = last(&k, id);
    assert_eq!(finished.outcome, Outcome::Failed);
    assert_eq!(head(&repo), "feature");
    // Nothing is lost: the entry is still on the shelf.
    assert_eq!(repo.git(&["stash", "list"]).unwrap().lines().count(), 1);
}

#[test]
fn a_checkout_is_refused_while_a_merge_is_unfinished() {
    let repo = repo();
    repo.git(&["checkout", "-q", "feature"]).unwrap();
    repo.commit_file("a.txt", "side\n", "side").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.commit_file("a.txt", "main\n", "main").unwrap();
    assert!(repo.git(&["merge", "feature"]).is_err());
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.checkoutBranch",
        json!({ "name": "feature" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Blocked);
    assert!(writes(&k).is_empty());
    // Creating AND switching is a checkout too; a plain new branch is not.
    on(
        &mut k,
        id,
        "branches.createBranch",
        json!({ "name": "go", "startPoint": "HEAD", "checkout": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Blocked);
    on(
        &mut k,
        id,
        "branches.createBranch",
        json!({ "name": "stay", "startPoint": "HEAD" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
}

// -- create, rename, delete ------------------------------------------------------------------------------------

#[test]
fn creates_a_branch_with_or_without_switching_and_force_moves_an_existing_one() {
    let repo = repo();
    repo.commit_file("b.txt", "x", "second").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.createBranch",
        json!({ "name": "topic", "startPoint": "HEAD" }),
    )
    .unwrap();
    assert!(branches(&repo).contains(&"topic".to_owned()));
    assert_ne!(head(&repo), "topic");
    on(
        &mut k,
        id,
        "branches.createBranch",
        json!({ "name": "topic", "startPoint": "HEAD" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    on(
        &mut k,
        id,
        "branches.createBranch",
        json!({ "name": "topic", "startPoint": "HEAD~1", "force": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["rev-parse", "topic"]).unwrap(),
        repo.git(&["rev-parse", "HEAD~1"]).unwrap()
    );
    on(
        &mut k,
        id,
        "branches.createBranch",
        json!({ "name": "go", "startPoint": "HEAD", "checkout": true }),
    )
    .unwrap();
    assert_eq!(head(&repo), "go");
}

#[test]
fn creates_an_orphan_branch_with_no_history() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "branches.createOrphan", json!({ "name": "fresh" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        repo.git(&["symbolic-ref", "--short", "HEAD"]).unwrap().trim(),
        "fresh"
    );
    assert!(repo.git(&["rev-parse", "--verify", "-q", "HEAD"]).is_err());
}

#[test]
fn renames_a_branch_and_refuses_a_clash() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.renameBranch",
        json!({ "name": "feature", "newName": "feat" }),
    )
    .unwrap();
    assert!(branches(&repo).contains(&"feat".to_owned()));
    assert!(!branches(&repo).contains(&"feature".to_owned()));
    repo.git(&["branch", "other"]).unwrap();
    on(
        &mut k,
        id,
        "branches.renameBranch",
        json!({ "name": "other", "newName": "feat" }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(branches(&repo).contains(&"other".to_owned()));
}

#[test]
fn deleting_the_current_branch_is_refused_and_an_unmerged_one_needs_force() {
    let repo = repo();
    repo.git(&["checkout", "-q", "-b", "wip"]).unwrap();
    repo.commit_file("w.txt", "x", "wip work").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // The current branch: git refuses even with force.
    let current = head(&repo);
    on(
        &mut k,
        id,
        "branches.deleteBranches",
        json!({ "names": [current.clone()], "force": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(branches(&repo).contains(&current));
    // Unmerged: refused without force (the work stays), allowed with it.
    on(&mut k, id, "branches.deleteBranches", json!({ "names": ["wip"] })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(branches(&repo).contains(&"wip".to_owned()));
    on(
        &mut k,
        id,
        "branches.deleteBranches",
        json!({ "names": ["wip"], "force": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(!branches(&repo).contains(&"wip".to_owned()));
    // A merged branch goes without force.
    on(
        &mut k,
        id,
        "branches.deleteBranches",
        json!({ "names": ["feature"] }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
}

#[test]
fn a_branch_checked_out_in_another_worktree_cannot_be_deleted() {
    let repo = repo();
    let wt = tempfile::tempdir().unwrap();
    repo.git(&[
        "worktree",
        "add",
        "-q",
        &wt.path().join("w").to_string_lossy(),
        "feature",
    ])
    .unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.deleteBranches",
        json!({ "names": ["feature"], "force": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(branches(&repo).contains(&"feature".to_owned()));
}

#[test]
fn deletes_a_remote_tracking_branch_with_the_remotes_flag() {
    let repo = repo();
    repo.git(&["update-ref", "refs/remotes/origin/gone", "HEAD"])
        .unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.deleteBranches",
        json!({ "names": ["origin/gone"], "isRemote": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(repo
        .git(&["rev-parse", "--verify", "-q", "refs/remotes/origin/gone"])
        .is_err());
}

// -- tags ------------------------------------------------------------------------------------------------------

#[test]
fn creates_lightweight_and_annotated_tags_and_deletes_them() {
    let repo = repo();
    let sha = repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "branches.createTag",
        json!({ "name": "v1", "objectId": sha }),
    )
    .unwrap();
    assert_eq!(repo.git(&["cat-file", "-t", "v1"]).unwrap().trim(), "commit");
    on(&mut k, id, "branches.createTag", json!({ "name": "v2", "objectId": sha, "options": { "operation": "annotate" }, "message": "Release ☕\n\ndetails" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(repo.git(&["cat-file", "-t", "v2"]).unwrap().trim(), "tag");
    assert!(repo.git(&["tag", "-n9", "v2"]).unwrap().contains("Release ☕"));
    // An annotated tag without a message never starts git (it would wait for an editor).
    let before = ops(&k, id);
    let err = on(
        &mut k,
        id,
        "branches.createTag",
        json!({ "name": "v3", "objectId": sha, "options": { "operation": "annotate" } }),
    )
    .unwrap_err();
    assert!(matches!(err, CommandError::Failed { ref key, .. } if key == "branches.tagMessage"));
    assert_eq!(ops(&k, id), before);
    on(
        &mut k,
        id,
        "branches.deleteTags",
        json!({ "names": ["v1", "v2"] }),
    )
    .unwrap();
    assert_eq!(repo.git(&["tag"]).unwrap().trim(), "");
}

#[test]
fn a_name_that_looks_like_an_option_never_reaches_git() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for (command, params) in [
        ("branches.checkoutBranch", json!({ "name": "--orphan" })),
        ("branches.checkoutRevision", json!({ "revision": "" })),
        (
            "branches.createBranch",
            json!({ "name": "-f", "startPoint": "HEAD" }),
        ),
        (
            "branches.createBranch",
            json!({ "name": "ok", "startPoint": "--all" }),
        ),
        ("branches.renameBranch", json!({ "name": "a", "newName": "-m" })),
        ("branches.deleteBranches", json!({ "names": [] })),
        ("branches.deleteBranches", json!({ "names": ["-D"] })),
        (
            "branches.createTag",
            json!({ "name": "a\nb", "objectId": "HEAD" }),
        ),
        ("branches.deleteTags", json!({ "names": ["--force"] })),
    ] {
        let err = on(&mut k, id, command, params).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "branches.badName"),
            "{command}: {err:?}"
        );
    }
    assert_eq!(ops(&k, id), 0);
}

/// Bug: a moved or edited submodule made the tree count as dirty, `git stash push` saved nothing, and the pop then took an OLDER stash
/// of the person's and applied it. A checkout with `stash` must leave older stashes alone.
#[test]
fn a_change_that_stash_cannot_save_does_not_pop_an_older_stash() {
    for move_the_commit in [false, true] {
        let repo = repo();
        let sub = TempRepo::new().unwrap();
        sub.commit_file("s.txt", "s\n", "sub").unwrap();
        let url = sub.path().to_string_lossy().into_owned();
        repo.git(&[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &url,
            "sub",
        ])
        .unwrap();
        repo.git(&["commit", "-q", "-m", "add sub"]).unwrap();
        repo.git(&["branch", "-f", "feature"]).unwrap();
        // The older work, parked by the person.
        repo.write("a.txt", "parked\n").unwrap();
        repo.git(&["stash", "push", "-q", "-m", "older"]).unwrap();
        repo.write("sub/s.txt", "edited inside the submodule\n").unwrap();
        if move_the_commit {
            repo.git(&[
                "-C",
                "sub",
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-qam",
                "moved",
            ])
            .unwrap();
        }
        let mut k = kernel();
        let id = open(&mut k, &repo);
        on(
            &mut k,
            id,
            "branches.checkoutBranch",
            json!({ "name": "feature", "options": { "localChanges": "stash" } }),
        )
        .unwrap();
        assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
        assert_eq!(head(&repo), "feature");
        assert_eq!(
            repo.git(&["stash", "list"]).unwrap().lines().count(),
            1,
            "moved={move_the_commit}"
        );
        assert_eq!(
            std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
            "one\n"
        );
    }
}
