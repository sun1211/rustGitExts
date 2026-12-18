//! P3-10 safety-policy suite: one test per safety policy of ARCHITECTURE section 12, each with real git and through the
//! kernel (so the rule is the one the UI cannot bypass). `$SRC` has no file for these; they are written from the policy
//! table. Each test states the policy, then proves BOTH halves: the dangerous path is stopped / asked about, and the
//! safe path still works. Red-check: removing the named guard in the owning feature turns the test red (recorded in
//! the P3-10 result note).
//!
//! 1. Push that rewrites remote history: force-with-lease works and git refuses it when the remote moved; plain force
//!    only after confirmation.
//! 2. Checkout with local changes: the chosen action; auto-stash is always followed by a pop, and a conflicting pop
//!    keeps the stash.
//! 3. Delete branch: current branch refused; unmerged needs force.
//! 4. Reset hard / clean / drop stash / discard: confirmation first; clean shows a preview that equals what it deletes.
//! 5. A merge/rebase in progress gates other operations; abort restores HEAD.
//! 6. Hooks run by default; `--no-verify` only by explicit choice.
//! 7. Line staging: `apply --check` first; on failure nothing changes.
//! 8. Argv: option-looking refs, remotes and URLs are rejected before any git process starts.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use gx_contracts::Origin;
use gx_feature_branches::BranchesFeature;
use gx_feature_commit::CommitFeature;
use gx_feature_history_ops::HistoryOpsFeature;
use gx_feature_operations::{OperationsFeature, OperationsState, Outcome};
use gx_feature_remote::RemoteFeature;
use gx_feature_reset_clean::{ResetCleanFeature, ResetCleanState};
use gx_feature_stash::StashFeature;
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{CommandError, CommandRequest, SessionId};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

fn kernel() -> TestKernel {
    let runner: Arc<dyn gx_contracts::GitRunner> = Arc::new(gx_platform::StdGitRunner::new(
        "git",
        "git version test",
        Vec::new(),
    ));
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(BranchesFeature)
        .feature(CommitFeature)
        .feature(StashFeature)
        .feature(ResetCleanFeature)
        .feature(HistoryOpsFeature)
        .feature(RemoteFeature)
        .git(runner)
        .build()
        .unwrap()
}

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "first").unwrap();
    repo
}

fn branch(repo: &TempRepo) -> String {
    repo.git(&["symbolic-ref", "--short", "HEAD"]).unwrap()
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

fn finished(k: &TestKernel, id: SessionId) -> usize {
    k.kernel
        .view()
        .session::<OperationsState>(id)
        .unwrap()
        .finished()
        .len()
}

fn needs_confirm(r: Result<Value, CommandError>) -> bool {
    matches!(r, Err(CommandError::NeedsConfirm(_)))
}

// 1 ------------------------------------------------------------------------------------------------------------

#[test]
fn policy_1_a_push_that_rewrites_remote_history_uses_a_lease_and_plain_force_needs_confirmation() {
    let repo = repo();
    let bare = repo.path().parent().unwrap().join("origin.git");
    std::process::Command::new("git")
        .args(["init", "-q", "--bare"])
        .arg(&bare)
        .output()
        .unwrap();
    let gitdir = bare.to_string_lossy().into_owned();
    repo.git(&["remote", "add", "origin", &gitdir]).unwrap();
    repo.git(&["push", "-q", "-u", "origin", &branch(&repo)]).unwrap();
    let b = branch(&repo);
    // The bare repository's HEAD names the branch, so the other clone starts from it.
    repo.git(&[
        "--git-dir",
        &gitdir,
        "symbolic-ref",
        "HEAD",
        &format!("refs/heads/{b}"),
    ])
    .unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let remote_head = |r: &TempRepo| r.git(&["--git-dir", &gitdir, "rev-parse", &b]).unwrap();
    // Someone else's commit lands on the remote.
    let other = repo.path().parent().unwrap().join("other");
    let git_in = |dir: &std::path::Path, args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(dir)
            .envs(repo.env())
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
    };
    git_in(
        repo.path().parent().unwrap(),
        &["clone", "-q", &gitdir, &other.to_string_lossy()],
    );
    std::fs::write(other.join("theirs.txt"), "t").unwrap();
    git_in(&other, &["add", "."]);
    git_in(&other, &["commit", "-q", "-m", "theirs"]);
    git_in(&other, &["push", "-q", "origin", "HEAD"]);
    let theirs = remote_head(&repo);
    // We rewrite our own history without having fetched it.
    repo.git(&["commit", "-q", "--amend", "-m", "mine"]).unwrap();
    let push = |force: &str, confirmed: bool| json!({ "remote": "origin", "fromBranch": b, "force": force, "confirmed": confirmed });
    // (a) the lease refuses: their commit survives.
    on(&mut k, id, "remote.push", push("force-with-lease", false)).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert_eq!(remote_head(&repo), theirs);
    // (b) a plain force asks first and runs nothing until it is confirmed.
    let ops = finished(&k, id);
    assert!(needs_confirm(on(&mut k, id, "remote.push", push("force", false))));
    assert_eq!(finished(&k, id), ops);
    assert_eq!(remote_head(&repo), theirs);
    // (c) confirmed, it overwrites.
    on(&mut k, id, "remote.push", push("force", true)).unwrap();
    assert_eq!(remote_head(&repo), repo.git(&["rev-parse", "HEAD"]).unwrap());
}

// 2 ------------------------------------------------------------------------------------------------------------

#[test]
fn policy_2_checkout_with_local_changes_stashes_and_always_pops_and_a_conflict_keeps_the_stash() {
    let repo = repo();
    let main = branch(&repo);
    repo.git(&["checkout", "-q", "-b", "other"]).unwrap();
    repo.commit_file("b.txt", "other\n", "other").unwrap();
    repo.git(&["checkout", "-q", &main]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // (a) a local change on an unrelated file follows the person to the other branch; the stash is gone again.
    repo.write("a.txt", "mine\n").unwrap();
    on(
        &mut k,
        id,
        "branches.checkoutBranch",
        json!({ "name": "other", "options": { "localChanges": "stash" } }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(branch(&repo), "other");
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "mine\n"
    );
    assert_eq!(repo.git(&["stash", "list"]).unwrap(), "");
    // (b) the pop conflicts: the work is not lost - it stays in the stash and the conflict is visible.
    repo.git(&["checkout", "-q", "--", "a.txt"]).unwrap();
    repo.commit_file("a.txt", "other-side\n", "a on other").unwrap();
    repo.git(&["checkout", "-q", &main]).unwrap();
    repo.write("a.txt", "local-side\n").unwrap();
    on(
        &mut k,
        id,
        "branches.checkoutBranch",
        json!({ "name": "other", "options": { "localChanges": "stash" } }),
    )
    .unwrap();
    assert_eq!(branch(&repo), "other");
    assert_eq!(
        repo.git(&["stash", "list"]).unwrap().lines().count(),
        1,
        "the stash must survive a conflicting pop"
    );
    assert!(repo.git(&["stash", "show", "-p"]).unwrap().contains("local-side"));
    assert!(std::fs::read_to_string(repo.path().join("a.txt"))
        .unwrap()
        .contains("<<<<<<<"));
}

// 3 ------------------------------------------------------------------------------------------------------------

#[test]
fn policy_3_deleting_a_branch_refuses_the_current_one_and_needs_force_for_unmerged_work() {
    let repo = repo();
    let main = branch(&repo);
    repo.git(&["checkout", "-q", "-b", "wip"]).unwrap();
    repo.commit_file("w.txt", "w\n", "unmerged work").unwrap();
    repo.git(&["checkout", "-q", &main]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let has = |name: &str| repo.git(&["branch", "--list", name]).unwrap().contains(name);
    // current branch: refused even with force
    on(
        &mut k,
        id,
        "branches.deleteBranches",
        json!({ "names": [main], "force": true }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(has(&main));
    // unmerged: refused without force, the commit is still reachable
    on(&mut k, id, "branches.deleteBranches", json!({ "names": ["wip"] })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(has("wip"));
    // with force it goes
    on(
        &mut k,
        id,
        "branches.deleteBranches",
        json!({ "names": ["wip"], "force": true }),
    )
    .unwrap();
    assert!(!has("wip"));
}

// 4 ------------------------------------------------------------------------------------------------------------

#[test]
fn policy_4_reset_hard_clean_drop_stash_and_discard_ask_first_and_clean_previews_exactly_what_it_deletes() {
    let repo = repo();
    repo.commit_file("b.txt", "b\n", "second").unwrap();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    repo.write("a.txt", "dirty\n").unwrap();
    repo.write("junk.txt", "j\n").unwrap();
    repo.write("junkdir/x.txt", "x\n").unwrap();
    repo.write("c.txt", "c\n").unwrap();
    repo.git(&["add", "c.txt"]).unwrap();
    repo.git(&["stash", "push", "-q", "-m", "keep"]).unwrap();
    repo.write("a.txt", "dirty again\n").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let ops = finished(&k, id);
    // Each destructive command is refused until confirmed and changes nothing meanwhile.
    assert!(needs_confirm(on(
        &mut k,
        id,
        "resetClean.reset",
        json!({ "mode": "hard", "options": { "commit": "HEAD~1" } })
    )));
    assert!(needs_confirm(on(
        &mut k,
        id,
        "resetClean.clean",
        json!({ "mode": "only-non-ignored", "directories": true })
    )));
    assert!(needs_confirm(on(
        &mut k,
        id,
        "stash.drop",
        json!({ "name": "stash@{0}" })
    )));
    assert!(needs_confirm(on(
        &mut k,
        id,
        "commit.discardChanges",
        json!({ "paths": ["a.txt"] })
    )));
    assert_eq!(finished(&k, id), ops, "nothing ran");
    assert_eq!(repo.git(&["rev-parse", "HEAD"]).unwrap(), head);
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "dirty again\n"
    );
    assert!(repo.path().join("junk.txt").exists() && repo.path().join("junkdir/x.txt").exists());
    assert_eq!(repo.git(&["stash", "list"]).unwrap().lines().count(), 1);
    // The clean preview equals what the confirmed clean deletes.
    let params = json!({ "mode": "only-non-ignored", "directories": true });
    on(&mut k, id, "resetClean.cleanPreview", params.clone()).unwrap();
    let mut shown: Vec<String> = k
        .kernel
        .view()
        .session::<ResetCleanState>(id)
        .unwrap()
        .preview()
        .unwrap()
        .to_vec();
    shown.sort();
    let mut confirmed = params;
    confirmed["confirmed"] = json!(true);
    on(&mut k, id, "resetClean.clean", confirmed).unwrap();
    let mut gone: Vec<&str> = ["junk.txt", "junkdir"]
        .into_iter()
        .filter(|p| !repo.path().join(p).exists())
        .collect();
    gone.sort_unstable();
    assert_eq!(
        shown.iter().map(|s| s.trim_end_matches('/')).collect::<Vec<_>>(),
        gone
    );
    assert!(repo.path().join("a.txt").exists() && repo.path().join("b.txt").exists());
}

// 5 ------------------------------------------------------------------------------------------------------------

#[test]
fn policy_5_an_operation_in_progress_gates_other_commands_and_abort_restores_head() {
    let repo = repo();
    let main = branch(&repo);
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("a.txt", "side\n", "side").unwrap();
    repo.git(&["checkout", "-q", &main]).unwrap();
    repo.commit_file("a.txt", "main\n", "main").unwrap();
    let before = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "history.merge", json!({ "branch": "side" })).unwrap();
    assert!(
        repo.path().join(".git/MERGE_HEAD").exists(),
        "the merge stopped on a conflict"
    );
    // Other operations are refused by the rule, before git runs: a checkout, a second merge, a pull.
    for (command, params) in [
        ("branches.checkoutBranch", json!({ "name": "side" })),
        ("history.merge", json!({ "branch": "side" })),
        ("remote.pull", json!({ "remote": "origin", "strategy": "merge" })),
    ] {
        on(&mut k, id, command, params).unwrap();
        assert_eq!(last(&k, id).outcome, Outcome::Blocked, "{command}");
    }
    assert_eq!(branch(&repo), main);
    // Abort is always offered and puts everything back.
    on(&mut k, id, "history.mergeAbort", json!({})).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Succeeded);
    assert!(!repo.path().join(".git/MERGE_HEAD").exists());
    assert_eq!(repo.git(&["rev-parse", "HEAD"]).unwrap(), before);
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "main\n"
    );
}

// 6 ------------------------------------------------------------------------------------------------------------

#[test]
fn policy_6_hooks_run_by_default_and_no_verify_is_only_an_explicit_choice() {
    let repo = repo();
    let hook = repo.path().join(".git/hooks/pre-commit");
    std::fs::write(&hook, "#!/bin/sh\necho refused-by-hook >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    repo.write("b.txt", "x").unwrap();
    repo.git(&["add", "b.txt"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let count = || repo.git(&["rev-list", "--count", "HEAD"]).unwrap();
    on(&mut k, id, "commit.create", json!({ "message": "m" })).unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert!(last(&k, id).stderr.contains("refused-by-hook"));
    assert_eq!(count(), "1");
    // Not even `noVerify: false` or an unrelated option skips it.
    on(
        &mut k,
        id,
        "commit.create",
        json!({ "message": "m", "noVerify": false, "signOff": true }),
    )
    .unwrap();
    assert_eq!(count(), "1");
    on(
        &mut k,
        id,
        "commit.create",
        json!({ "message": "m", "noVerify": true }),
    )
    .unwrap();
    assert_eq!(count(), "2");
}

// 7 ------------------------------------------------------------------------------------------------------------

#[test]
fn policy_7_line_staging_checks_the_patch_first_and_a_patch_that_does_not_fit_changes_nothing() {
    let repo = repo();
    repo.commit_file("l.txt", "1\n2\n3\n4\n5\n", "lines").unwrap();
    repo.write("l.txt", "ONE\n2\n3\n4\n5\n").unwrap();
    let patch = format!("{}\n", repo.git(&["diff", "-U1", "--", "l.txt"]).unwrap());
    // The index changes after the patch was made: the patch no longer fits.
    repo.write("l.txt", "other\n2\n3\n4\n5\n").unwrap();
    repo.git(&["add", "l.txt"]).unwrap();
    repo.write("l.txt", "ONE\n2\n3\n4\n5\n").unwrap();
    let index_before = repo.git(&["diff", "--cached"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "commit.lines",
        json!({ "action": "stage", "patch": patch }),
    )
    .unwrap();
    assert_eq!(last(&k, id).outcome, Outcome::Failed);
    assert_eq!(
        repo.git(&["diff", "--cached"]).unwrap(),
        index_before,
        "the index is untouched"
    );
    assert_eq!(
        std::fs::read_to_string(repo.path().join("l.txt")).unwrap(),
        "ONE\n2\n3\n4\n5\n"
    );
    // The check came first: the failing run never reached `apply` without `--check`.
    let applies: Vec<Vec<String>> = k
        .runner
        .calls()
        .into_iter()
        .filter(|a| a.first().map(String::as_str) == Some("apply"))
        .collect();
    assert!(
        applies.iter().all(|a| a.contains(&"--check".to_owned())),
        "{applies:?}"
    );
}

// 8 ------------------------------------------------------------------------------------------------------------

#[test]
fn policy_8_option_looking_refs_remotes_and_urls_never_reach_git() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let before = k.runner.calls().len();
    let attacks: [(&str, Value); 12] = [
        ("branches.checkoutBranch", json!({ "name": "--orphan=x" })),
        ("branches.checkoutRevision", json!({ "revision": "--detach" })),
        (
            "branches.createBranch",
            json!({ "name": "-x", "startPoint": "HEAD" }),
        ),
        ("branches.deleteBranches", json!({ "names": ["-D"] })),
        ("history.merge", json!({ "branch": "--abort" })),
        ("history.rebase", json!({ "branchName": "--root" })),
        (
            "remote.fetch",
            json!({ "remote": "--upload-pack=touch /tmp/pwned" }),
        ),
        (
            "remote.push",
            json!({ "remote": "--receive-pack=evil", "fromBranch": "main" }),
        ),
        (
            "remote.add",
            json!({ "name": "-x", "url": "https://example.com/r.git" }),
        ),
        ("remote.add", json!({ "name": "ok", "url": "--upload-pack=evil" })),
        (
            "remote.setUrl",
            json!({ "name": "origin", "url": "-oProxyCommand=evil" }),
        ),
        (
            "remote.clone",
            json!({ "from": "--upload-pack=evil", "to": "/tmp/never-cloned" }),
        ),
    ];
    for (command, params) in attacks {
        let err = on(&mut k, id, command, params.clone()).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { .. }),
            "{command} {params}: {err:?}"
        );
    }
    assert_eq!(
        k.runner.calls().len(),
        before,
        "no git process was started for any of them"
    );
}
