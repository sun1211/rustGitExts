//! P3-05 `refs`. Ported from `$SRC` `repository-info-service.test.ts` (details split, detached overview; the
//! `resolveRevision` pair is in `revisions`, P3-04) and the `RefsService` filters (as selectors). Real git.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_contracts::Origin;
use gx_feature_refs::{split_containing, RefsFeature, RefsState};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{CommandError, CommandRequest, SessionId};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::{json, Value};

fn kernel() -> TestKernel {
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(RefsFeature)
        .build()
        .unwrap()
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

fn state(k: &TestKernel, id: SessionId) -> RefsState {
    k.kernel.view().session::<RefsState>(id).unwrap().clone()
}

fn names(refs: Vec<&gx_git_model::GitRef>) -> Vec<String> {
    refs.into_iter().map(|r| r.name.clone()).collect()
}

fn repo_with_refs() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "a", "one").unwrap();
    repo.git(&["tag", "v1"]).unwrap();
    repo.git(&["tag", "-a", "v2", "-m", "annotated"]).unwrap();
    repo.git(&["branch", "feature/x"]).unwrap();
    repo
}

// ---------------------------------------------------------------- ported

#[test]
fn containing_refs_split_into_local_remote_without_head_alias_and_tags() {
    let names: Vec<String> = [
        "refs/heads/main",
        "refs/heads/feature/x",
        "refs/remotes/origin/main",
        "refs/remotes/origin/HEAD",
        "refs/tags/v1",
        "refs/tags/v2",
        "refs/notes/other",
    ]
    .map(String::from)
    .to_vec();
    let (local, remote, tags) = split_containing(&names);
    assert_eq!(local, ["main", "feature/x"]);
    assert_eq!(remote, ["origin/main"]);
    assert_eq!(tags, ["v1", "v2"]);
}

#[test]
fn a_detached_head_is_an_undefined_current_branch_in_the_overview() {
    let repo = repo_with_refs();
    repo.git(&["checkout", "-q", "--detach"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "refs.load", Value::Null).unwrap();
    let overview = state(&k, id).overview().cloned().unwrap();
    assert_eq!(overview.current_branch, None);
    assert!(overview.tracking.iter().all(|t| t.upstream.is_none()));
}

// ---------------------------------------------------------------- written: real git

#[test]
fn load_reads_branches_tags_and_the_current_branch() {
    let repo = repo_with_refs();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "refs.load", Value::Null).unwrap();
    let s = state(&k, id);
    let mut branches = names(s.branches());
    branches.sort();
    assert_eq!(branches, ["feature/x", "main"]);
    // An annotated tag shows twice in `for-each-ref`: itself and its peeled entry; the filter keeps both kinds.
    assert!(names(s.tags()).contains(&"v1".to_owned()));
    assert!(names(s.tags()).contains(&"v2".to_owned()));
    assert!(s.remote_branches().is_empty());
    assert_eq!(s.overview().unwrap().current_branch.as_deref(), Some("main"));
    assert!(s.error().is_none());
}

#[test]
fn the_overview_lists_remotes_stashes_worktrees_and_tracking() {
    let remote = TempRepo::new().unwrap();
    remote.commit_file("r.txt", "r", "remote one").unwrap();
    let repo = repo_with_refs();
    repo.git(&["remote", "add", "origin", &remote.path().to_string_lossy()])
        .unwrap();
    repo.git(&["fetch", "-q", "origin"]).unwrap();
    repo.write("a.txt", "changed").unwrap();
    repo.git(&["stash", "push", "-q", "-m", "wip"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "refs.load", Value::Null).unwrap();
    let s = state(&k, id);
    let overview = s.overview().unwrap();
    assert_eq!(overview.remotes.len(), 1);
    assert_eq!(overview.remotes[0].name, "origin");
    assert_eq!(overview.stashes.len(), 1);
    assert_eq!(overview.worktrees.len(), 1);
    assert!(overview.tracking.iter().any(|t| t.name == "main"));
    assert!(!s.remote_branches().is_empty());
}

/// Spec (`revision-grid.tsx` `findUserEmail`): the overview carries the effective `user.email`, the last config entry winning,
/// so the grid can tint the commits written by it ("Highlight authored revisions").
#[test]
fn the_overview_carries_the_configured_user_email() {
    let repo = repo_with_refs();
    repo.git(&["config", "user.email", "First@Example.com"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "refs.load", Value::Null).unwrap();
    assert_eq!(
        state(&k, id).overview().unwrap().user_email.as_deref(),
        Some("First@Example.com")
    );
}

#[test]
fn a_new_branch_shows_after_a_watcher_change_on_the_tab_on_screen() {
    let repo = repo_with_refs();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "refs.load", Value::Null).unwrap();
    repo.git(&["branch", "late"]).unwrap();
    on(&mut k, id, "status.repoChanged", json!({ "reason": "watcher" })).unwrap();
    assert!(names(state(&k, id).branches()).contains(&"late".to_owned()));
}

#[test]
fn a_working_tree_change_does_not_read_again_and_nothing_loads_before_asked() {
    let repo = repo_with_refs();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // Nothing asked for refs yet: a history change reads nothing.
    on(&mut k, id, "status.repoChanged", json!({ "reason": "watcher" })).unwrap();
    assert!(state(&k, id).overview().is_none());
    on(&mut k, id, "refs.load", Value::Null).unwrap();
    let before = k.runner.calls().len();
    on(&mut k, id, "status.repoChanged", json!({ "reason": "worktree" })).unwrap();
    on(&mut k, id, "status.repoChanged", json!({ "reason": "config" })).unwrap();
    assert!(k.runner.calls().len() >= before);
    assert!(!k.runner.calls()[before..]
        .iter()
        .any(|argv| argv.iter().any(|a| a == "for-each-ref")));
}

#[test]
fn a_parked_tab_does_not_read_until_it_is_back() {
    let (a, b) = (repo_with_refs(), repo_with_refs());
    let mut k = kernel();
    let first = open(&mut k, &a);
    on(&mut k, first, "refs.load", Value::Null).unwrap();
    open(&mut k, &b);
    a.git(&["branch", "while-away"]).unwrap();
    on(
        &mut k,
        first,
        "status.repoChanged",
        json!({ "reason": "watcher" }),
    )
    .unwrap();
    assert!(!names(state(&k, first).branches()).contains(&"while-away".to_owned()));
}

#[test]
fn only_the_newest_of_overlapping_loads_shows_and_a_failure_keeps_the_panel() {
    let repo = repo_with_refs();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for _ in 0..3 {
        k.kernel
            .dispatch(CommandRequest::new("refs.load", Origin::Ui).on_repo(id))
            .unwrap();
    }
    assert!(k.settle());
    assert_eq!(names(state(&k, id).branches()).len(), 2);
    // Break the repository: the next load fails and the panel keeps its last good content.
    std::fs::remove_dir_all(repo.path().join(".git/refs")).unwrap();
    on(&mut k, id, "refs.load", Value::Null).unwrap();
    let s = state(&k, id);
    assert!(s.error().is_some(), "git cannot read the broken repository");
    assert_eq!(
        names(s.branches()).len(),
        2,
        "the panel keeps its last good content"
    );
    assert!(s.overview().is_some());
}

#[test]
fn commit_details_report_describe_branches_and_tags() {
    let repo = repo_with_refs();
    repo.commit_file("b.txt", "b", "two").unwrap();
    let first = repo.git(&["rev-parse", "HEAD~1"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "refs.commitDetails", json!({ "objectId": first })).unwrap();
    let details = state(&k, id).details().cloned().unwrap();
    assert_eq!(details.object_id, first);
    assert_eq!(details.revision.unwrap().subject, "one");
    assert_eq!(details.describe.as_deref(), Some("v2"));
    let mut local = details.local_branches.clone();
    local.sort();
    assert_eq!(local, ["feature/x", "main"]);
    let mut tags = details.tags.clone();
    tags.sort();
    assert_eq!(tags, ["v1", "v2"]);
    assert!(details.remote_branches.is_empty());
}

// A dialog that wants the commit's note as it is NOW (the Edit notes dialog reads it afresh on every open) cannot tell a fresh answer
// from the one that was already there: the answer carries no number. The state counts the answers it has taken in.
#[test]
fn every_details_answer_taken_in_is_counted_so_a_fresh_read_can_be_told_from_an_old_one() {
    let repo = repo_with_refs();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert_eq!(state(&k, id).details_answers(), 0, "nothing read yet");
    on(&mut k, id, "refs.commitDetails", json!({ "objectId": head })).unwrap();
    assert_eq!(state(&k, id).details_answers(), 1);
    // The same commit asked again is a new answer, even when its content is the same.
    on(&mut k, id, "refs.commitDetails", json!({ "objectId": head })).unwrap();
    assert_eq!(state(&k, id).details_answers(), 2);
    // A request that never reaches git (not an object id) is no answer.
    let _ = on(&mut k, id, "refs.commitDetails", json!({ "objectId": "--all" }));
    assert_eq!(state(&k, id).details_answers(), 2);
}

#[test]
fn commit_details_of_an_unknown_commit_are_empty_and_a_non_id_never_reaches_git() {
    let repo = repo_with_refs();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "refs.commitDetails",
        json!({ "objectId": "f".repeat(40) }),
    )
    .unwrap();
    let details = state(&k, id).details().cloned();
    assert!(details.is_none_or(|d| d.revision.is_none() && d.tags.is_empty() && d.local_branches.is_empty()));
    let before = k.runner.calls().len();
    for bad in ["--all", "", "HEAD", "zz"] {
        let result = on(&mut k, id, "refs.commitDetails", json!({ "objectId": bad }));
        assert!(matches!(result, Err(CommandError::InvalidParams(_))), "{bad:?}");
    }
    assert_eq!(k.runner.calls().len(), before);
}

#[test]
fn a_remote_branch_is_listed_without_its_head_alias() {
    let remote = TempRepo::new().unwrap();
    remote.commit_file("r.txt", "r", "remote one").unwrap();
    // A clone of the remote in a folder of its own (`origin/HEAD` exists there).
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("c");
    let out = std::process::Command::new("git")
        .args([
            "clone",
            "-q",
            &remote.path().to_string_lossy(),
            &target.to_string_lossy(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let mut k = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(RefsFeature)
        .build()
        .unwrap();
    k.run("workspace.open", json!({ "path": target.to_string_lossy() }))
        .unwrap();
    let id = k.kernel.view().active_session().unwrap();
    let head = std::process::Command::new("git")
        .args(["-C", &target.to_string_lossy(), "rev-parse", "HEAD"])
        .output()
        .unwrap();
    let head = String::from_utf8(head.stdout).unwrap().trim().to_owned();
    on(&mut k, id, "refs.commitDetails", json!({ "objectId": head })).unwrap();
    let details = state(&k, id).details().cloned().unwrap();
    assert_eq!(
        details.remote_branches.len(),
        1,
        "origin/HEAD is an alias: {:?}",
        details.remote_branches
    );
    assert!(details.remote_branches[0].starts_with("origin/"));
}

#[test]
fn a_stale_completion_never_replaces_what_the_panel_shows() {
    let repo = repo_with_refs();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "refs.load", Value::Null).unwrap();
    // An answer of an older request (seq 0) arrives late: ignored.
    let stale = json!({ "seq": 0, "refs": [], "overview": null, "error": "old failure" });
    k.kernel
        .dispatch(
            CommandRequest::new("refs.loaded", Origin::Job)
                .on_repo(id)
                .with_params(stale),
        )
        .unwrap();
    let s = state(&k, id);
    assert!(s.error().is_none());
    assert!(!s.branches().is_empty());
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    on(&mut k, id, "refs.commitDetails", json!({ "objectId": head })).unwrap();
    let stale = json!({ "seq": 0, "details": null, "error": "old failure" });
    k.kernel
        .dispatch(
            CommandRequest::new("refs.detailsLoaded", Origin::Job)
                .on_repo(id)
                .with_params(stale),
        )
        .unwrap();
    assert!(state(&k, id).error().is_none());
    // A user cannot post a completion.
    let forged = k.kernel.dispatch(
        CommandRequest::new("refs.loaded", Origin::Ui)
            .on_repo(id)
            .with_params(json!({"seq":1,"refs":[],"overview":null,"error":null})),
    );
    assert_eq!(forged, Err(CommandError::Forbidden));
}

#[test]
fn a_good_load_after_a_failed_one_clears_the_error() {
    let repo = repo_with_refs();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let refs = repo.path().join(".git/refs");
    let away = repo.path().join(".git/refs-away");
    std::fs::rename(&refs, &away).unwrap();
    on(&mut k, id, "refs.load", Value::Null).unwrap();
    assert!(state(&k, id).error().is_some());
    std::fs::rename(&away, &refs).unwrap();
    on(&mut k, id, "refs.load", Value::Null).unwrap();
    assert!(state(&k, id).error().is_none());
}

#[test]
fn describe_sees_lightweight_tags_too() {
    let repo = repo_with_refs();
    repo.commit_file("b.txt", "b", "two").unwrap();
    repo.git(&["tag", "light"]).unwrap();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "refs.commitDetails", json!({ "objectId": head })).unwrap();
    assert_eq!(
        state(&k, id).details().unwrap().describe.as_deref(),
        Some("light")
    );
}

/// P6-04c (`findUnmerged` in `branch-dialogs.tsx`): the names among those asked whose tip HEAD does not reach, read by git, answered in
/// the state with the names that were asked (so the dialog knows the answer is for its own list).
#[test]
fn check_merged_names_the_branches_head_does_not_reach() {
    let repo = repo_with_refs();
    repo.git(&["checkout", "-q", "-b", "topic"]).unwrap();
    repo.commit_file("t.txt", "t", "only on topic").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "refs.checkMerged",
        json!({ "names": ["feature/x", "topic", "main"] }),
    )
    .unwrap();
    let check = state(&k, id).merge_check().cloned().expect("an answer");
    assert_eq!(check.names, ["feature/x", "topic", "main"]);
    assert_eq!(
        check.unmerged,
        ["topic"],
        "feature/x and main are reached by HEAD"
    );
    assert_eq!(check.error, None);
    let first = check.seq;
    // A second question replaces the first, and an unknown name is simply not unmerged.
    on(
        &mut k,
        id,
        "refs.checkMerged",
        json!({ "names": ["no-such-branch"] }),
    )
    .unwrap();
    let check = state(&k, id).merge_check().cloned().unwrap();
    assert!(
        check.seq > first,
        "each answer carries a higher number than the one before"
    );
    assert_eq!(
        (check.names, check.unmerged),
        (vec!["no-such-branch".to_owned()], Vec::<String>::new())
    );
}
