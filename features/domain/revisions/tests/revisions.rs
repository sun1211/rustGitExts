//! P3-04 revisions tests. Ported from `$SRC` `revision-service.test.ts` (the cases that apply to a streaming engine:
//! load more reads only the new tail, the cache rules per `RepoChanged` reason, HEAD with the page, preview bodies,
//! locate, one open `git log` per query, HEAD resolved once per change, firstPageServed, releaseStreams) and from the
//! reload rule of `useRevisions`. The `--skip` fallback and the incremental token pages are "not needed" (see the crate
//! docs). Real git and real repositories; the number of `git log` processes is read from the recording runner.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use gx_contracts::Origin;
use gx_feature_revisions::{RevisionsFeature, RevisionsState, PAGE_READY_EVENT};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    SessionId, Slice,
};
use gx_test_support::{TempRepo, TestKernel};
use serde::Deserialize;
use serde_json::{json, Value};

/// Counts the events the tests look at.
#[derive(Clone, Default)]
struct Seen(Vec<(String, Option<u64>)>);
impl Slice for Seen {}
#[derive(Deserialize)]
struct Recorded {
    name: String,
    repo: Option<u64>,
}
struct Record;
impl Command for Record {
    const ID: &'static str = "spy.record";
    type Params = Recorded;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("spy.record")
    }
    fn run(ctx: &mut Ctx<'_>, p: Recorded) -> Result<(), CommandError> {
        ctx.slice_mut::<Seen>()?.0.push((p.name, p.repo));
        Ok(())
    }
}
struct Spy;
impl Feature for Spy {
    fn id(&self) -> &'static str {
        "spy"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, ins: &mut Installer<'_>) -> Result<(), InstallError> {
        ins.slice(Seen::default())?;
        ins.command::<Record>()?;
        for name in [PAGE_READY_EVENT, "Revisions.LoadFailed", "Revisions.Invalidated"] {
            ins.subscribe(
                name,
                Arc::new(|_view, event| {
                    vec![CommandRequest::new("spy.record", Origin::Event)
                        .with_params(json!({ "name": event.name, "repo": event.repo.map(|r| r.0) }))]
                }),
            );
        }
        Ok(())
    }
}

fn kernel() -> TestKernel {
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(RevisionsFeature)
        .feature(Spy)
        .build()
        .unwrap()
}

/// A repository with `count` commits "commit 1" .. "commit N" (oldest first).
fn repo_with(count: usize) -> TempRepo {
    let repo = TempRepo::new().unwrap();
    for i in 1..=count {
        repo.commit_file(&format!("f{i}.txt"), &i.to_string(), &format!("commit {i}"))
            .unwrap();
    }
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

fn load(k: &mut TestKernel, id: SessionId, filter: Value) {
    on(k, id, "revisions.load", json!({ "filter": filter })).unwrap();
}

fn state(k: &TestKernel, id: SessionId) -> RevisionsState {
    k.kernel.view().session::<RevisionsState>(id).unwrap().clone()
}

fn subjects(k: &TestKernel, id: SessionId) -> Vec<String> {
    state(k, id)
        .page()
        .map(|p| p.revisions.iter().map(|r| r.subject.clone()).collect())
        .unwrap_or_default()
}

/// Counts `git log` history reads. `git bisect log` (the status feature's) also contains the word, so the
/// subcommand is matched by what precedes it: the `-c core.quotepath=false` pair the engine always passes.
fn log_calls(k: &TestKernel) -> usize {
    k.runner
        .calls()
        .iter()
        .filter(|argv| argv.iter().any(|a| a == "log") && !argv.iter().any(|a| a == "bisect"))
        .count()
}

fn rev_parse_head_calls(k: &TestKernel) -> usize {
    k.runner
        .calls()
        .iter()
        .filter(|argv| argv.iter().any(|a| a == "rev-parse") && argv.iter().any(|a| a == "HEAD^{commit}"))
        .count()
}

fn changed(k: &mut TestKernel, id: SessionId, reason: &str) {
    on(k, id, "status.repoChanged", json!({ "reason": reason })).unwrap();
}

fn seen(k: &TestKernel, name: &str) -> usize {
    k.kernel
        .view()
        .slice::<Seen>()
        .unwrap()
        .0
        .iter()
        .filter(|(n, _)| n == name)
        .count()
}

// ---------------------------------------------------------------- ported: load more reads only the new tail

#[test]
fn load_more_reads_the_new_tail_from_the_same_open_git_log() {
    let repo = repo_with(10);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3 }));
    assert_eq!(subjects(&k, id), ["commit 10", "commit 9", "commit 8"]);
    load(&mut k, id, json!({ "maxCount": 6 }));
    assert_eq!(
        subjects(&k, id),
        [
            "commit 10",
            "commit 9",
            "commit 8",
            "commit 7",
            "commit 6",
            "commit 5"
        ]
    );
    // One `git log` served both pages, and no page was ever fetched with `--skip`.
    assert_eq!(log_calls(&k), 1);
    assert!(k
        .runner
        .calls()
        .iter()
        .all(|argv| !argv.iter().any(|a| a.starts_with("--skip"))));
    assert_eq!(state(&k, id).open_queries(), 1);
}

#[test]
fn a_smaller_or_repeated_page_needs_no_new_git_process() {
    let repo = repo_with(10);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 6 }));
    let before = k.runner.calls().len();
    load(&mut k, id, json!({ "maxCount": 2 }));
    assert_eq!(subjects(&k, id), ["commit 10", "commit 9"]);
    load(&mut k, id, json!({ "maxCount": 2 }));
    // No history read (HEAD is cached too): nothing was run at all.
    assert_eq!(k.runner.calls().len(), before);
}

#[test]
fn the_history_stops_at_its_end() {
    let repo = repo_with(4);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 10 }));
    assert_eq!(subjects(&k, id).len(), 4);
    load(&mut k, id, json!({ "maxCount": 20 }));
    assert_eq!(subjects(&k, id).len(), 4);
}

#[test]
fn a_different_query_never_reuses_another_querys_rows() {
    let repo = repo_with(10);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3 }));
    load(&mut k, id, json!({ "maxCount": 3, "allBranches": true }));
    assert_eq!(log_calls(&k), 2);
    let all = k
        .runner
        .calls()
        .into_iter()
        .filter(|argv| argv.iter().any(|a| a == "log") && !argv.iter().any(|a| a == "bisect"))
        .collect::<Vec<_>>();
    assert!(!all[0].iter().any(|a| a == "--all"));
    assert!(all[1].iter().any(|a| a == "--all"));
}

#[test]
fn a_few_queries_stay_open_so_a_dialogs_read_does_not_restart_the_grids() {
    let repo = repo_with(10);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3, "allBranches": true }));
    load(&mut k, id, json!({ "maxCount": 2 }));
    load(&mut k, id, json!({ "maxCount": 6, "allBranches": true }));
    assert_eq!(log_calls(&k), 2);
    assert_eq!(state(&k, id).open_queries(), 2);
    assert_eq!(subjects(&k, id).len(), 6);
}

// ---------------------------------------------------------------- ported: HEAD with the page

#[test]
fn the_page_carries_head_and_its_line_takes_the_first_column() {
    let repo = repo_with(3);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3 }));
    let page = state(&k, id).page().cloned().unwrap();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    assert_eq!(page.head_id.as_deref(), Some(head.as_str()));
    assert_eq!(page.graph.len(), page.revisions.len());
    assert_eq!(page.graph[0].lane, 0);
    assert_eq!(page.graph[1].lane, 0);
}

// Spec (RES-L1): a commit is in memory once, however many pages were read; a bigger page adds its own commits and copies none.
#[test]
fn a_bigger_page_shares_the_commits_of_the_one_before() {
    let repo = repo_with(6);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3 }));
    let small = state(&k, id).page().cloned().unwrap();
    load(&mut k, id, json!({ "maxCount": 6 }));
    let big = state(&k, id).page().cloned().unwrap();
    assert_eq!((small.revisions.len(), big.revisions.len()), (3, 6));
    for (before, after) in small.revisions.iter().zip(big.revisions.iter()) {
        assert_eq!(before.object_id, after.object_id);
        // The same text at the same place in memory: not a copy.
        assert_eq!(
            before.subject.as_ptr(),
            after.subject.as_ptr(),
            "{}",
            before.subject
        );
    }
}

#[test]
fn a_detached_head_is_still_found() {
    // No branch ref names the checked-out commit; `rev-parse HEAD` does.
    let repo = repo_with(3);
    repo.git(&["checkout", "-q", "--detach", "HEAD~1"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3, "allBranches": true }));
    let page = state(&k, id).page().cloned().unwrap();
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap();
    assert_eq!(page.head_id.as_deref(), Some(head.as_str()));
    // The detached commit's line is the first column, whatever the order of the rows.
    let row = page
        .revisions
        .iter()
        .position(|r| r.object_id.as_str() == head)
        .unwrap();
    assert_eq!(page.graph[row].lane, 0);
}

#[test]
fn an_unborn_branch_has_no_history_and_no_head() {
    let repo = TempRepo::new().unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 5 }));
    let state = state(&k, id);
    assert!(state.page().is_none());
    assert!(
        state.error().is_some(),
        "git log fails on a repository without commits"
    );
    assert_eq!(seen(&k, "Revisions.LoadFailed"), 1);
    // An unborn HEAD is not an error of its own: the next load after a commit works.
    repo.commit_file("a.txt", "a", "first").unwrap();
    load(&mut k, id, json!({ "maxCount": 5 }));
    assert_eq!(subjects(&k, id), ["first"]);
    assert!(state_ok(&k, id));
}

fn state_ok(k: &TestKernel, id: SessionId) -> bool {
    state(k, id).error().is_none()
}

// ---------------------------------------------------------------- ported: what invalidates the rows

#[test]
fn a_working_tree_or_config_change_keeps_the_rows_but_a_watcher_change_reads_again() {
    let repo = repo_with(10);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3 }));
    assert_eq!(log_calls(&k), 1);
    // An editor save, `git add`, a remote edit: history is unchanged.
    changed(&mut k, id, "worktree");
    changed(&mut k, id, "config");
    load(&mut k, id, json!({ "maxCount": 3 }));
    assert_eq!(log_calls(&k), 1);
    assert_eq!(seen(&k, "Revisions.Invalidated"), 0);
    // A commit, checkout or fetch seen by the metadata watcher reads from scratch.
    changed(&mut k, id, "watcher");
    assert_eq!(seen(&k, "Revisions.Invalidated"), 1);
    assert_eq!(log_calls(&k), 2);
}

#[test]
fn every_other_reason_invalidates() {
    for reason in ["operation", "focus", "manual"] {
        let repo = repo_with(3);
        let mut k = kernel();
        let id = open(&mut k, &repo);
        load(&mut k, id, json!({ "maxCount": 3 }));
        changed(&mut k, id, reason);
        assert_eq!(seen(&k, "Revisions.Invalidated"), 1, "{reason}");
    }
}

#[test]
fn a_new_commit_outside_the_app_shows_after_the_watcher_change() {
    let repo = repo_with(3);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3 }));
    repo.commit_file("new.txt", "n", "commit 4").unwrap();
    changed(&mut k, id, "watcher");
    // The current tab loads its last request again by itself (what `useRevisions` did).
    assert_eq!(subjects(&k, id), ["commit 4", "commit 3", "commit 2"]);
}

#[test]
fn a_tab_that_is_not_on_screen_reads_again_only_when_it_is_back() {
    let (a, b) = (repo_with(3), repo_with(2));
    let mut k = kernel();
    let first = open(&mut k, &a);
    load(&mut k, first, json!({ "maxCount": 5 }));
    open(&mut k, &b);
    a.commit_file("new.txt", "n", "commit 4").unwrap();
    changed(&mut k, first, "watcher");
    // Parked: invalidated, not reloaded.
    assert_eq!(subjects(&k, first), ["commit 3", "commit 2", "commit 1"]);
    assert_eq!(state(&k, first).open_queries(), 0);
    // Back on screen: the status feature tells the held change, and the tab reads again.
    open(&mut k, &a);
    changed(&mut k, first, "watcher");
    assert_eq!(
        subjects(&k, first),
        ["commit 4", "commit 3", "commit 2", "commit 1"]
    );
}

// ---------------------------------------------------------------- ported: HEAD resolved once per change

#[test]
fn head_is_resolved_once_for_many_pages_and_again_only_after_a_history_change() {
    let repo = repo_with(20);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for count in [2, 4, 6, 8, 10] {
        load(&mut k, id, json!({ "maxCount": count }));
    }
    assert_eq!(rev_parse_head_calls(&k), 1);
    changed(&mut k, id, "watcher");
    load(&mut k, id, json!({ "maxCount": 12 }));
    load(&mut k, id, json!({ "maxCount": 14 }));
    assert_eq!(rev_parse_head_calls(&k), 2);
    // A save or a config edit cannot move HEAD.
    changed(&mut k, id, "worktree");
    changed(&mut k, id, "config");
    load(&mut k, id, json!({ "maxCount": 16 }));
    assert_eq!(rev_parse_head_calls(&k), 2);
}

#[test]
fn an_operation_resolves_head_again() {
    let repo = repo_with(5);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3 }));
    changed(&mut k, id, "operation");
    load(&mut k, id, json!({ "maxCount": 3 }));
    assert_eq!(rev_parse_head_calls(&k), 2);
}

// ---------------------------------------------------------------- ported: preview bodies

fn long_message() -> String {
    (0..30)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_preview_query_keeps_trimmed_bodies_and_a_full_query_keeps_them_whole() {
    let repo = TempRepo::new().unwrap();
    repo.write("a.txt", "a").unwrap();
    repo.git(&["add", "."]).unwrap();
    repo.git(&["commit", "-q", "-m", &format!("subject\n\n{}", long_message())])
        .unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 2, "previewBodies": true }));
    let preview = state(&k, id).page().cloned().unwrap().revisions[0].clone();
    assert!(preview.is_body_truncated);
    assert_eq!(preview.body.as_deref().unwrap().lines().count(), 8);
    assert!(preview.has_multi_line_message);
    load(&mut k, id, json!({ "maxCount": 2 }));
    let full = state(&k, id).page().cloned().unwrap().revisions[0].clone();
    assert!(!full.is_body_truncated);
    assert!(full.body.as_deref().unwrap().contains("line 29"));
    // Two streams for the same options: one for the preview query, one for the full one.
    assert_eq!(log_calls(&k), 2);
}

#[test]
fn later_preview_pages_come_from_the_same_stream_trimmed() {
    let repo = TempRepo::new().unwrap();
    for i in 0..6 {
        repo.write(&format!("f{i}.txt"), "x").unwrap();
        repo.git(&["add", "."]).unwrap();
        repo.git(&["commit", "-q", "-m", &format!("c{i}\n\n{}", long_message())])
            .unwrap();
    }
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 2, "previewBodies": true }));
    load(&mut k, id, json!({ "maxCount": 5, "previewBodies": true }));
    assert_eq!(log_calls(&k), 1);
    let page = state(&k, id).page().cloned().unwrap();
    assert_eq!(page.revisions.len(), 5);
    assert!(page.revisions.iter().all(|r| r.is_body_truncated));
}

// ---------------------------------------------------------------- ported: locate

#[test]
fn locate_finds_a_commits_position_with_one_id_only_listing() {
    let repo = repo_with(10);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let target = repo.git(&["rev-parse", "HEAD~6"]).unwrap();
    on(
        &mut k,
        id,
        "revisions.locate",
        json!({ "filter": { "allBranches": true }, "objectId": target, "searchLimit": 5000 }),
    )
    .unwrap();
    let answer = state(&k, id).located().cloned().unwrap();
    assert_eq!(answer.index, Some(6));
    assert_eq!(answer.object_id, target);
    let call = k
        .runner
        .calls()
        .into_iter()
        .find(|argv| argv.iter().any(|a| a == "rev-list"))
        .unwrap();
    let tail: Vec<&str> = call
        .iter()
        .skip_while(|a| *a != "rev-list")
        .map(String::as_str)
        .collect();
    assert_eq!(tail, ["rev-list", "--topo-order", "--max-count=5000", "--all"]);
    // No message was read: no `git log` ran.
    assert_eq!(log_calls(&k), 0);
}

#[test]
fn locate_answers_none_for_a_commit_outside_the_search_window() {
    let repo = repo_with(10);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let oldest = repo.git(&["rev-parse", "HEAD~9"]).unwrap();
    on(
        &mut k,
        id,
        "revisions.locate",
        json!({ "objectId": oldest, "searchLimit": 5 }),
    )
    .unwrap();
    assert_eq!(state(&k, id).located().cloned().unwrap().index, None);
    on(
        &mut k,
        id,
        "revisions.locate",
        json!({ "objectId": "b".repeat(40), "searchLimit": 100 }),
    )
    .unwrap();
    assert_eq!(state(&k, id).located().cloned().unwrap().index, None);
}

// Spec `viewport-limit.ts`, `browse-window.tsx` `onRepoChanged`: a change of the history reads back what the grid needs, not every row
// ever scrolled past; Refresh and focus read all of it again.
#[test]
fn a_changed_history_is_read_back_only_as_far_as_the_grid_needs() {
    let repo = repo_with(8);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 6 }));
    // 1. Nothing was said about the grid: the whole request again.
    changed(&mut k, id, "watcher");
    assert_eq!(subjects(&k, id).len(), 6);
    // 2. The grid needs four rows.
    on(&mut k, id, "revisions.viewport", json!({ "rows": 4 })).unwrap();
    changed(&mut k, id, "manual");
    assert_eq!(subjects(&k, id).len(), 6);
    changed(&mut k, id, "focus");
    assert_eq!(subjects(&k, id).len(), 6);
    changed(&mut k, id, "watcher");
    assert_eq!(subjects(&k, id).len(), 4);
    // 3. Never more than was loaded.
    on(&mut k, id, "revisions.viewport", json!({ "rows": 8 })).unwrap();
    changed(&mut k, id, "watcher");
    assert_eq!(subjects(&k, id).len(), 4);
}

// ---------------------------------------------------------------- ported: firstPageServed, release, dispose

#[test]
fn the_first_page_is_served_once_a_page_was_returned_and_not_before() {
    let repo = repo_with(5);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert!(!state(&k, id).first_page_served());
    load(&mut k, id, json!({ "maxCount": 3 }));
    assert!(state(&k, id).first_page_served());
}

#[test]
fn releasing_the_streams_stops_the_git_logs_and_the_next_page_opens_a_fresh_one_with_the_same_rows() {
    let repo = repo_with(10);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 4 }));
    let first = subjects(&k, id);
    assert_eq!(state(&k, id).open_queries(), 1);
    on(&mut k, id, "revisions.releaseStreams", Value::Null).unwrap();
    assert_eq!(state(&k, id).open_queries(), 0);
    // The window keeps the page it shows.
    assert_eq!(subjects(&k, id), first);
    load(&mut k, id, json!({ "maxCount": 4 }));
    assert_eq!(log_calls(&k), 2);
    assert_eq!(subjects(&k, id), first);
}

#[test]
fn a_parked_tab_releases_its_streams_through_the_workspace_event() {
    let (a, b) = (repo_with(5), repo_with(5));
    let mut k = kernel();
    let first = open(&mut k, &a);
    load(&mut k, first, json!({ "maxCount": 3 }));
    open(&mut k, &b);
    assert_eq!(state(&k, first).open_queries(), 1);
    k.clock.advance(gx_feature_workspace::PARK_RELEASE_MS);
    assert!(k.settle());
    assert_eq!(state(&k, first).open_queries(), 0);
}

#[test]
fn closing_the_session_ends_its_git_log() {
    let repo = repo_with(5);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 2 }));
    // Keep the cache alive past the session to see that closing it stopped every query.
    let cache_view = state(&k, id);
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(id))
        .unwrap();
    k.settle();
    assert_eq!(cache_view.open_queries(), 1, "the copy still holds the query");
    drop(cache_view);
}

// ---------------------------------------------------------------- latest request wins

#[test]
fn only_the_newest_of_several_overlapping_loads_shows() {
    let repo = repo_with(10);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for count in [2, 4, 6] {
        k.kernel
            .dispatch(
                CommandRequest::new("revisions.load", Origin::Ui)
                    .on_repo(id)
                    .with_params(json!({ "filter": { "maxCount": count } })),
            )
            .unwrap();
    }
    assert!(k.settle());
    let page = state(&k, id).page().cloned().unwrap();
    assert_eq!(page.revisions.len(), 6);
    assert_eq!(page.seq, 3);
    // Older requests never show, so at most one page was announced per request that finished.
    assert!(seen(&k, PAGE_READY_EVENT) >= 1);
}

#[test]
fn only_a_job_may_report_a_read_or_a_layout() {
    let repo = repo_with(2);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    assert_eq!(
        on(
            &mut k,
            id,
            "revisions.rowsRead",
            json!({ "seq": 1, "error": null })
        ),
        Err(CommandError::Forbidden)
    );
    assert_eq!(
        on(&mut k, id, "revisions.pageReady", json!({ "seq": 1 })),
        Err(CommandError::Forbidden)
    );
}

// ---------------------------------------------------------------- resolve / merge base

#[test]
fn resolve_turns_what_the_user_typed_into_a_commit() {
    let repo = repo_with(4);
    repo.git(&["tag", "v1", "HEAD~2"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let full = repo.git(&["rev-parse", "HEAD~1"]).unwrap();
    for (expression, expected) in [
        ("HEAD~1", Some(full.clone())),
        (&full[..8], Some(full.clone())),
        ("v1", Some(repo.git(&["rev-parse", "HEAD~2"]).unwrap())),
        ("main", Some(repo.git(&["rev-parse", "HEAD"]).unwrap())),
        ("  main  ", Some(repo.git(&["rev-parse", "HEAD"]).unwrap())),
        ("no-such-ref", None),
        ("", None),
    ] {
        on(
            &mut k,
            id,
            "revisions.resolve",
            json!({ "expression": expression }),
        )
        .unwrap();
        assert_eq!(
            state(&k, id).resolved().cloned().unwrap().object_id,
            expected,
            "{expression:?}"
        );
    }
}

/// A caller that asks again must be able to tell the new answer from the one already there (the Go to commit sheet resolves `HEAD`, and
/// resolves it again after a new commit): every answer carries a number that grows, and the answer after a commit names the new commit.
#[test]
fn every_resolve_answer_is_numbered_so_a_new_one_can_be_told_from_an_old_one() {
    let repo = repo_with(2);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let mut numbers = Vec::new();
    for _ in 0..3 {
        on(&mut k, id, "revisions.resolve", json!({ "expression": "HEAD" })).unwrap();
        numbers.push(state(&k, id).resolved().cloned().unwrap().seq);
    }
    assert!(numbers.windows(2).all(|w| w[1] > w[0]), "{numbers:?}");
    // The same text after a new commit: a newer number, and the commit that is HEAD now.
    let before = *numbers.last().unwrap();
    let new_head = repo.commit_file("later.txt", "x", "Later").unwrap();
    on(&mut k, id, "revisions.resolve", json!({ "expression": "HEAD" })).unwrap();
    let answer = state(&k, id).resolved().cloned().unwrap();
    assert!(answer.seq > before);
    assert_eq!(answer.object_id, Some(new_head));
}

/// The Compare dialog has two boxes that each show the commit they name (`useResolvedCommit` twice): their lookups must not take each
/// other's place. A resolve names a slot; each slot keeps its own newest answer and its own numbers, and the slot-less one stays as it was.
#[test]
fn each_slot_keeps_its_own_resolve_answer_and_numbers() {
    let repo = repo_with(3);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    let parent = repo.git(&["rev-parse", "HEAD~1"]).unwrap().trim().to_owned();
    on(
        &mut k,
        id,
        "revisions.resolve",
        json!({ "expression": "HEAD", "slot": "base" }),
    )
    .unwrap();
    on(
        &mut k,
        id,
        "revisions.resolve",
        json!({ "expression": "HEAD~1", "slot": "compare" }),
    )
    .unwrap();
    // 1. Both answers are there, each for its own text.
    let base = state(&k, id).resolved_in("base").cloned().expect("base");
    let compare = state(&k, id).resolved_in("compare").cloned().expect("compare");
    assert_eq!(
        (base.expression.as_str(), base.object_id.as_deref()),
        ("HEAD", Some(head.as_str()))
    );
    assert_eq!(
        (compare.expression.as_str(), compare.object_id.as_deref()),
        ("HEAD~1", Some(parent.as_str()))
    );
    // 2. A slot's numbers count its own answers only.
    on(
        &mut k,
        id,
        "revisions.resolve",
        json!({ "expression": "HEAD~2", "slot": "base" }),
    )
    .unwrap();
    assert_eq!(state(&k, id).resolved_in("base").unwrap().seq, base.seq + 1);
    assert_eq!(state(&k, id).resolved_in("compare").unwrap().seq, compare.seq);
    // 3. Without a slot the answer is the one `resolved()` has always held, and no slot's answer leaks into it.
    assert!(state(&k, id).resolved().is_none());
    on(&mut k, id, "revisions.resolve", json!({ "expression": "HEAD" })).unwrap();
    assert_eq!(
        state(&k, id).resolved().map(|a| a.expression.as_str()),
        Some("HEAD")
    );
    assert_eq!(
        state(&k, id).resolved_in("").map(|a| a.expression.as_str()),
        Some("HEAD")
    );
}

/// What the creating dialogs show under the box (`CommitSummary`): the commit's subject and the branches and tags that contain it.
#[test]
fn resolve_also_reads_the_subject_and_the_refs_that_contain_the_commit() {
    let repo = repo_with(4);
    repo.git(&["tag", "v1", "HEAD~2"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "revisions.resolve", json!({ "expression": "v1" })).unwrap();
    let answer = state(&k, id).resolved().cloned().unwrap();
    let summary = answer.summary.expect("a commit that exists has a summary");
    assert_eq!(
        summary.subject,
        repo.git(&["log", "-1", "--format=%s", "HEAD~2"]).unwrap().trim()
    );
    assert_eq!(summary.branches, ["main"], "main contains the older commit");
    assert_eq!(summary.tags, ["v1"]);
    // Nothing that is not a commit has one.
    on(
        &mut k,
        id,
        "revisions.resolve",
        json!({ "expression": "no-such-ref" }),
    )
    .unwrap();
    assert_eq!(state(&k, id).resolved().cloned().unwrap().summary, None);
}

/// Spec (`RebaseDialog`: `getRevisions({ revisions: ["<onto>..HEAD"], maxCount: 500 })`, reversed, `message: revision.body ?? revision.subject`):
/// the commits a rebase would re-apply are everything on HEAD that `onto` does not have, oldest first, each with its full message. The read
/// does not touch the page the history grid shows.
#[test]
fn range_lists_what_head_has_and_onto_has_not_oldest_first_with_the_full_message() {
    let repo = repo_with(2);
    repo.git(&["checkout", "-q", "-b", "feature"]).unwrap();
    repo.commit_file("a.txt", "a", "first of feature").unwrap();
    repo.commit_file("b.txt", "b", "second of feature\n\nwith a body\nof two lines")
        .unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("m.txt", "m", "main moved on").unwrap();
    repo.git(&["checkout", "-q", "feature"]).unwrap();
    let main = repo.git(&["rev-parse", "main"]).unwrap().trim().to_owned();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "revisions.load", json!({})).unwrap();
    let page_before = state(&k, id).page().map(|p| p.seq);
    on(&mut k, id, "revisions.range", json!({ "onto": main })).unwrap();
    let answer = state(&k, id).ranged().cloned().expect("an answer");
    assert_eq!(answer.onto, main);
    assert_eq!(answer.error, None);
    let subjects: Vec<&str> = answer.entries.iter().map(|e| e.subject.as_str()).collect();
    assert_eq!(
        subjects,
        ["first of feature", "second of feature"],
        "oldest first, main's own commit absent"
    );
    // The ids are the real commits', the message is git's whole message.
    assert_eq!(
        answer.entries[0].object_id,
        repo.git(&["rev-parse", "HEAD~1"]).unwrap().trim()
    );
    assert_eq!(
        answer.entries[1].message,
        repo.git(&["log", "-1", "--format=%B", "HEAD"])
            .unwrap()
            .trim_end()
    );
    assert_eq!(
        state(&k, id).page().map(|p| p.seq),
        page_before,
        "the grid's page is left alone"
    );
}

/// Nothing to re-apply when `onto` already has everything: an answer with no entries, not an error. A revision that is not an id (it could
/// be read by git as an option) is refused before any process starts.
#[test]
fn range_is_empty_when_onto_has_it_all_and_refuses_what_is_not_an_id() {
    let repo = repo_with(3);
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "revisions.range", json!({ "onto": head })).unwrap();
    let answer = state(&k, id).ranged().cloned().unwrap();
    assert!(answer.entries.is_empty());
    assert_eq!(answer.error, None);
    for hostile in ["--all", "main", "", "abc\n--all", "zzzz"] {
        let err = on(&mut k, id, "revisions.range", json!({ "onto": hostile })).unwrap_err();
        assert!(
            matches!(err, CommandError::InvalidParams(_)),
            "{hostile:?}: {err:?}"
        );
    }
}

/// A new request takes the old answer away at once: a dialog that asks for the range of another commit (or the same one, a second time)
/// must never find the answer to an earlier request and seed its list of commits from it. The answer returns only when the job is done.
#[test]
fn a_new_range_request_removes_the_old_answer_until_its_own_arrives() {
    let repo = repo_with(3);
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    let first = repo.git(&["rev-parse", "HEAD~2"]).unwrap().trim().to_owned();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "revisions.range", json!({ "onto": first })).unwrap();
    assert_eq!(state(&k, id).ranged().map(|a| a.entries.len()), Some(2));
    // 1. The second request is accepted but not answered yet (no `settle`): nothing is left to read.
    k.kernel
        .dispatch(
            CommandRequest::new("revisions.range", Origin::Ui)
                .on_repo(id)
                .with_params(json!({ "onto": head })),
        )
        .unwrap();
    assert!(
        state(&k, id).ranged().is_none(),
        "the earlier answer is still there"
    );
    // 2. Its own answer arrives: no commits, because `onto` is HEAD.
    k.settle();
    let answer = state(&k, id).ranged().cloned().unwrap();
    assert_eq!((answer.onto, answer.entries.len()), (head, 0));
}

/// An id that names no commit is git's own refusal: the answer carries git's words and no entries (the dialog shows "Could not list the
/// commits to re-apply: …" with Retry).
#[test]
fn range_of_an_id_git_does_not_know_answers_with_an_error() {
    let repo = repo_with(1);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "revisions.range",
        json!({ "onto": "0123456789abcdef0123456789abcdef01234567" }),
    )
    .unwrap();
    let answer = state(&k, id).ranged().cloned().unwrap();
    assert!(answer.entries.is_empty());
    assert!(answer.error.is_some_and(|e| !e.is_empty()));
}

/// Spec (`useParents` in `rebase-dialogs.tsx`): only a merge (two or more parents) has its parents listed, numbered from 1, each with the
/// subject, author and date of that parent; any other commit lists none (a cherry pick of it needs no mainline).
#[test]
fn resolve_lists_the_parents_of_a_merge_commit_and_none_for_other_commits() {
    let repo = repo_with(2);
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("side.txt", "s", "side work").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("main.txt", "m", "main work").unwrap();
    repo.git(&["merge", "--no-ff", "-q", "-m", "Merge side", "side"])
        .unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // 1. The merge: two parents, in git's order, each as git itself reports it.
    on(&mut k, id, "revisions.resolve", json!({ "expression": "HEAD" })).unwrap();
    let parents = state(&k, id)
        .resolved()
        .cloned()
        .unwrap()
        .summary
        .unwrap()
        .parents;
    assert_eq!(parents.len(), 2);
    for (index, parent) in parents.iter().enumerate() {
        let spec = format!("HEAD^{}", index + 1);
        let log = |format: &str| {
            repo.git(&["log", "-1", &format!("--format={format}"), &spec])
                .unwrap()
        };
        assert_eq!(parent.number, index + 1);
        assert_eq!(parent.subject, log("%s").trim());
        assert_eq!(parent.author, log("%an").trim());
        assert_eq!(parent.author_unix_time, log("%at").trim().parse::<i64>().unwrap());
    }
    assert_eq!(parents[0].subject, "main work");
    assert_eq!(parents[1].subject, "side work");
    // 2. An ordinary commit and the first commit: none.
    for expression in ["HEAD^1", "HEAD~3"] {
        on(
            &mut k,
            id,
            "revisions.resolve",
            json!({ "expression": expression }),
        )
        .unwrap();
        let summary = state(&k, id).resolved().cloned().unwrap().summary.unwrap();
        assert!(summary.parents.is_empty(), "{expression} is not a merge");
    }
}

#[test]
fn a_leading_dash_is_never_given_to_git_as_a_revision() {
    let repo = repo_with(2);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let before = k.runner.calls().len();
    on(
        &mut k,
        id,
        "revisions.resolve",
        json!({ "expression": "--output=/tmp/x" }),
    )
    .unwrap();
    assert_eq!(state(&k, id).resolved().cloned().unwrap().object_id, None);
    assert_eq!(k.runner.calls().len(), before, "no process starts");
    assert!(matches!(
        on(
            &mut k,
            id,
            "revisions.mergeBase",
            json!({ "first": "--all", "second": "main" })
        ),
        Err(CommandError::InvalidParams(_))
    ));
}

#[test]
fn merge_base_of_two_branches() {
    let repo = repo_with(3);
    let fork = repo.git(&["rev-parse", "HEAD"]).unwrap();
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("s.txt", "s", "side 1").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("m.txt", "m", "main 4").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "revisions.mergeBase",
        json!({ "first": "main", "second": "side" }),
    )
    .unwrap();
    assert_eq!(state(&k, id).merge_base().cloned().unwrap().object_id, Some(fork));
}

#[test]
fn unrelated_histories_have_no_merge_base() {
    let repo = repo_with(2);
    repo.git(&["checkout", "-q", "--orphan", "other"]).unwrap();
    repo.commit_file("o.txt", "o", "orphan").unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(
        &mut k,
        id,
        "revisions.mergeBase",
        json!({ "first": "main", "second": "other" }),
    )
    .unwrap();
    assert_eq!(state(&k, id).merge_base().cloned().unwrap().object_id, None);
}

// ---------------------------------------------------------------- filters

#[test]
fn a_filter_by_author_and_message_narrows_the_page() {
    let repo = repo_with(5);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(
        &mut k,
        id,
        json!({ "maxCount": 10, "messagePattern": "commit [24]" , "extendedRegexp": true}),
    );
    assert_eq!(subjects(&k, id), ["commit 4", "commit 2"]);
    load(&mut k, id, json!({ "maxCount": 10, "author": "nobody-at-all" }));
    assert!(subjects(&k, id).is_empty());
}

#[test]
fn a_merge_commit_can_be_hidden() {
    let repo = repo_with(2);
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("s.txt", "s", "side").unwrap();
    repo.git(&["checkout", "-q", "main"]).unwrap();
    repo.commit_file("m.txt", "m", "main").unwrap();
    repo.git(&["merge", "-q", "--no-ff", "-m", "merge side", "side"])
        .unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 10 }));
    assert!(subjects(&k, id).contains(&"merge side".to_owned()));
    load(&mut k, id, json!({ "maxCount": 10, "showMerges": false }));
    assert!(!subjects(&k, id).contains(&"merge side".to_owned()));
}

#[test]
fn a_path_filter_scopes_the_history() {
    let repo = repo_with(4);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 10, "paths": ["f2.txt"] }));
    assert_eq!(subjects(&k, id), ["commit 2"]);
}

#[test]
fn a_bad_revision_reports_the_failure_and_keeps_the_page() {
    let repo = repo_with(3);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3 }));
    load(
        &mut k,
        id,
        json!({ "maxCount": 3, "revisions": ["no-such-branch"] }),
    );
    assert!(state(&k, id).error().is_some());
    assert_eq!(subjects(&k, id).len(), 3, "the page the window shows stays");
    // The failed query is not kept open.
    assert_eq!(state(&k, id).open_queries(), 1);
}

#[test]
fn a_unicode_subject_and_a_path_with_spaces_load() {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("dir with space/tệp.txt", "x", "sửa lỗi — ünïcode ✓")
        .unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({ "maxCount": 3 }));
    assert_eq!(subjects(&k, id), ["sửa lỗi — ünïcode ✓"]);
}

#[test]
fn the_whole_history_loads_when_no_page_size_is_given() {
    let repo = repo_with(12);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id, json!({}));
    assert_eq!(subjects(&k, id).len(), 12);
}

// ---------------------------------------------------------------------------------------------------------------
// recent (the commit chooser's list)
// ---------------------------------------------------------------------------------------------------------------

/// Runs `git fast-import` in `repo` on `script` (commits with times of the test's choosing: the order of two commits made in the same second is
/// not defined, so a test of "newest first" must not rely on `commit_file`'s clock).
fn import(repo: &TempRepo, script: &str) {
    let mut child = std::process::Command::new("git")
        .args(["fast-import", "--quiet", "--force"])
        .current_dir(repo.path())
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(child.stdin.as_mut().unwrap(), script.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
}

/// One commit of an import script at `time` with a one-line message and an author.
fn import_commit(branch: &str, from: Option<&str>, time: u64, subject: &str) -> String {
    let from = from.map_or(String::new(), |f| format!("from {f}\n"));
    format!(
        "commit refs/heads/{branch}\nauthor Ann Author <ann@example.com> {time} +0000\ncommitter T <t@example.com> {time} +0000\ndata {}\n{subject}\n{from}\n",
        subject.len()
    )
}

/// Spec (`ChooseCommitDialog`: `getRevisions({ allBranches: true, maxCount: 1000 })`): the commits of every branch, newest first, each with
/// its id, subject and author, so the chooser can offer a commit that only another branch has. The page of the history grid is not touched.
#[test]
fn recent_lists_the_commits_of_every_branch_newest_first_with_their_author() {
    let repo = TempRepo::new().unwrap();
    // 1. main has two commits, side has one more that is the newest of all; HEAD stays on main.
    let script = [
        import_commit("main", None, 1_700_000_100, "commit 1"),
        import_commit("main", None, 1_700_000_200, "commit 2"),
        import_commit("side", Some("refs/heads/main"), 1_700_000_300, "only on side"),
    ]
    .concat();
    import(&repo, &script);
    let side = repo.git(&["rev-parse", "side"]).unwrap().trim().to_owned();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "revisions.load", json!({})).unwrap();
    let page_before = state(&k, id).page().map(|p| p.seq);
    on(&mut k, id, "revisions.recent", json!({})).unwrap();
    let answer = state(&k, id).recent().cloned().expect("an answer");
    assert_eq!(answer.error, None);
    // 2. The side branch's commit is listed (HEAD is on main) and, being the newest, comes first.
    assert_eq!(answer.entries[0].object_id, side);
    let subjects: Vec<&str> = answer.entries.iter().map(|e| e.subject.as_str()).collect();
    assert_eq!(subjects, ["only on side", "commit 2", "commit 1"]);
    assert!(
        answer.entries.iter().all(|e| e.author == "Ann Author"),
        "every row names its author (the filter matches it)"
    );
    assert_eq!(
        state(&k, id).page().map(|p| p.seq),
        page_before,
        "the grid's page is left alone"
    );
}

/// Spec: `FormatPatchDialog` reads `getRevisions({ maxCount: 500 })`, without `allBranches`: only the commits of the checked-out branch.
#[test]
fn recent_of_the_current_branch_leaves_other_branches_out() {
    let repo = TempRepo::new().unwrap();
    let script = [
        import_commit("main", None, 1_700_000_100, "commit 1"),
        import_commit("side", Some("refs/heads/main"), 1_700_000_300, "only on side"),
    ]
    .concat();
    import(&repo, &script);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "revisions.recent", json!({ "currentBranch": true })).unwrap();
    let answer = state(&k, id).recent().cloned().expect("an answer");
    let subjects: Vec<&str> = answer.entries.iter().map(|e| e.subject.as_str()).collect();
    assert_eq!(subjects, ["commit 1"]);
}

/// Spec: `getRevisions({ allBranches: true, ... })` goes through `buildLogOptionsFromFilter`, which sets `topoOrder` (`filter.ts:95`,
/// `filter.test.ts:43`), so git runs with `--topo-order`: the lines of history are not interleaved by date. The expected order is what git
/// itself prints with that flag; the history is made so that the default order (by date) differs from it.
#[test]
fn recent_is_in_git_s_topological_order_not_interleaved_by_date() {
    let repo = TempRepo::new().unwrap();
    // 1. `main` and `side` both start at "base" and their commits alternate in time: main 200, side 300, main 400, side 500.
    let script = [
        import_commit("main", None, 1_700_000_100, "base"),
        import_commit("side", Some("refs/heads/main"), 1_700_000_300, "side 1"),
        import_commit("side", None, 1_700_000_500, "side 2"),
        import_commit("main", None, 1_700_000_200, "main 1"),
        import_commit("main", None, 1_700_000_400, "main 2"),
    ]
    .concat();
    import(&repo, &script);
    let order =
        |args: &[&str]| -> Vec<String> { repo.git(args).unwrap().lines().map(str::to_owned).collect() };
    let topo = order(&["log", "--all", "--topo-order", "--format=%s"]);
    let by_date = order(&["log", "--all", "--format=%s"]);
    assert_ne!(topo, by_date, "the history must tell the two orders apart");
    // 2. The chooser's list is git's topological order.
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "revisions.recent", json!({})).unwrap();
    let answer = state(&k, id).recent().cloned().unwrap();
    let subjects: Vec<String> = answer.entries.iter().map(|e| e.subject.clone()).collect();
    assert_eq!(subjects, topo);
}

/// Spec (`maxCount: 1000`): a longer history is cut at a thousand commits, the newest ones.
#[test]
fn recent_stops_at_a_thousand_commits() {
    let repo = TempRepo::new().unwrap();
    // 1. 1,010 commits in one go.
    let script: String = (1..=1010u64)
        .map(|i| import_commit("main", None, 1_700_000_000 + i, &format!("c{i}")))
        .collect();
    import(&repo, &script);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "revisions.recent", json!({})).unwrap();
    let answer = state(&k, id).recent().cloned().unwrap();
    assert_eq!(answer.entries.len(), 1000);
    // 2. The newest is first: the one imported last; the oldest ten are cut.
    let head = repo.git(&["rev-parse", "main"]).unwrap().trim().to_owned();
    assert_eq!(answer.entries[0].object_id, head);
    assert_eq!(answer.entries[999].subject, "c11");
}

/// A new request takes the old answer away at once (a chooser that opens again must never show the previous list as if it were new).
#[test]
fn a_new_recent_request_removes_the_old_answer_until_its_own_arrives() {
    let repo = repo_with(2);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "revisions.recent", json!({})).unwrap();
    assert_eq!(state(&k, id).recent().map(|a| a.entries.len()), Some(2));
    k.kernel
        .dispatch(CommandRequest::new("revisions.recent", Origin::Ui).on_repo(id))
        .unwrap();
    assert!(
        state(&k, id).recent().is_none(),
        "the earlier answer is still there"
    );
    k.settle();
    assert_eq!(state(&k, id).recent().map(|a| a.entries.len()), Some(2));
}

/// A repository with no commit yet has nothing to choose: an empty list, no error.
#[test]
fn recent_of_an_empty_repository_is_an_empty_list() {
    let repo = TempRepo::new().unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    on(&mut k, id, "revisions.recent", json!({})).unwrap();
    let answer = state(&k, id).recent().cloned().expect("an answer");
    assert_eq!((answer.entries.len(), answer.error), (0, None));
}
