//! P3-04 commit-graph scheduling. Ported from `$SRC` `commit-graph.test.ts` / `commit-graph.integration.test.ts`: the
//! decision table of `ensureCommitGraph` and the three moments of `scheduleCommitGraph` (first page + 2 s, 5 s
//! fallback, 10 s after a history event). Real git; time is the kernel's fake clock, so no test sleeps.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, SystemTime};

use gx_contracts::Origin;
use gx_feature_revisions::{GraphBook, RevisionsFeature, MAX_TRACKED_GRAPH_STATES};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{CommandRequest, SessionId};
use gx_test_support::{TempRepo, TestKernel};
use serde_json::json;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const HOUR_MS: i64 = 60 * 60 * 1000;
/// The kernel's fake clock starts here (`gx_test_support`).
const CLOCK_START_MS: i64 = 1_700_000_000_000;

fn kernel() -> TestKernel {
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(RevisionsFeature)
        .build()
        .unwrap()
}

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

fn load(k: &mut TestKernel, id: SessionId) {
    k.kernel
        .dispatch(
            CommandRequest::new("revisions.load", Origin::Ui)
                .on_repo(id)
                .with_params(json!({ "filter": { "maxCount": 3 } })),
        )
        .unwrap();
    k.settle();
}

fn changed(k: &mut TestKernel, id: SessionId, reason: &str) {
    k.kernel
        .dispatch(
            CommandRequest::new("status.repoChanged", Origin::Ui)
                .on_repo(id)
                .with_params(json!({ "reason": reason })),
        )
        .unwrap();
    k.settle();
}

fn advance(k: &mut TestKernel, ms: i64) {
    k.clock.advance(ms);
    k.settle();
}

/// The `git commit-graph write` calls, as their argv after `commit-graph`.
fn writes(k: &TestKernel) -> Vec<Vec<String>> {
    k.runner
        .calls()
        .into_iter()
        .filter(|argv| argv.iter().any(|a| a == "commit-graph"))
        .map(|argv| argv.into_iter().skip_while(|a| a != "commit-graph").collect())
        .collect()
}

/// How often the graph file was looked for (every check asks git where it is).
fn checks(k: &TestKernel) -> usize {
    k.runner
        .calls()
        .iter()
        .filter(|argv| argv.iter().any(|a| a == "--git-path"))
        .count()
}

fn graph_file(repo: &TempRepo) -> std::path::PathBuf {
    repo.path().join(".git/objects/info/commit-graph")
}

// ---------------------------------------------------------------- the decision table

#[test]
fn without_a_graph_the_first_check_writes_a_full_one() {
    let repo = repo_with(5);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    assert_eq!(
        writes(&k),
        [["commit-graph", "write", "--reachable", "--no-progress"]]
    );
    assert!(graph_file(&repo).exists(), "git really wrote the file");
}

#[test]
fn a_fresh_graph_is_left_alone() {
    let repo = repo_with(5);
    repo.git(&["commit-graph", "write", "--reachable"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // Made "now" (real time) is after the fake clock's 2023: the file is not older than a day.
    load(&mut k, id);
    advance(&mut k, 2000);
    assert_eq!(checks(&k), 1);
    assert!(writes(&k).is_empty());
}

#[test]
fn a_split_graph_chain_counts_as_present() {
    let repo = repo_with(5);
    repo.git(&["commit-graph", "write", "--reachable", "--split"])
        .unwrap();
    assert!(!graph_file(&repo).exists());
    assert!(repo
        .path()
        .join(".git/objects/info/commit-graphs/commit-graph-chain")
        .exists());
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    assert!(writes(&k).is_empty(), "a chain is a graph: no full write over it");
}

/// Gives the graph file another age. Git writes the file read-only, so only root could open it for writing; its owner may change the time
/// through a handle opened for reading.
fn set_file_time(repo: &TempRepo, time: SystemTime) {
    // Windows changes a time only through a handle opened for writing, which a read-only file refuses.
    if cfg!(windows) {
        gx_test_support::make_writable(&graph_file(repo)).unwrap();
    }
    std::fs::OpenOptions::new()
        .read(true)
        .write(cfg!(windows))
        .open(graph_file(repo))
        .unwrap()
        .set_modified(time)
        .unwrap();
}

#[test]
fn at_open_a_day_old_graph_gets_a_split_write_never_a_full_rewrite() {
    let repo = repo_with(5);
    repo.git(&["commit-graph", "write", "--reachable"]).unwrap();
    // Older than a day by the fake clock: file time = fake now - 2 days (far in the past of real time).
    let old =
        SystemTime::UNIX_EPOCH + Duration::from_millis(u64::try_from(CLOCK_START_MS - 2 * DAY_MS).unwrap());
    set_file_time(&repo, old);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    assert_eq!(
        writes(&k),
        [[
            "commit-graph",
            "write",
            "--reachable",
            "--split",
            "--size-multiple=4",
            "--no-progress"
        ]]
    );
}

#[test]
fn a_graph_just_under_a_day_old_is_still_fresh() {
    let repo = repo_with(3);
    repo.git(&["commit-graph", "write", "--reachable"]).unwrap();
    let almost = SystemTime::UNIX_EPOCH
        + Duration::from_millis(u64::try_from(CLOCK_START_MS - DAY_MS + 60_000).unwrap());
    set_file_time(&repo, almost);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    assert!(writes(&k).is_empty());
}

#[test]
fn the_user_turning_commit_graphs_off_is_respected() {
    let repo = repo_with(3);
    repo.git(&["config", "core.commitGraph", "false"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    assert!(writes(&k).is_empty());
    assert_eq!(checks(&k), 0, "it does not even look for the file");
    assert!(!graph_file(&repo).exists());
}

// ---------------------------------------------------------------- the moments

#[test]
fn nothing_runs_before_the_pause_after_the_first_page_is_over() {
    let repo = repo_with(3);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 1999);
    assert_eq!(checks(&k), 0);
    advance(&mut k, 1);
    assert_eq!(checks(&k), 1);
}

#[test]
fn without_a_page_the_check_starts_after_five_seconds_and_the_pause() {
    let repo = repo_with(3);
    let mut k = kernel();
    open(&mut k, &repo);
    advance(&mut k, 4999);
    advance(&mut k, 1);
    // The wait is over; the 2 s pause starts now.
    advance(&mut k, 1999);
    assert_eq!(checks(&k), 0);
    advance(&mut k, 1);
    assert_eq!(checks(&k), 1);
    assert_eq!(writes(&k).len(), 1);
}

#[test]
fn a_page_after_the_five_second_wait_does_not_start_a_second_check() {
    let repo = repo_with(3);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    advance(&mut k, 5000);
    advance(&mut k, 2000);
    assert_eq!(checks(&k), 1);
    load(&mut k, id);
    advance(&mut k, 5000);
    assert_eq!(checks(&k), 1);
    // And a second page is no new trigger either.
    load(&mut k, id);
    advance(&mut k, 5000);
    assert_eq!(checks(&k), 1);
}

#[test]
fn a_history_event_checks_after_ten_quiet_seconds_and_a_burst_restarts_the_wait() {
    let repo = repo_with(3);
    repo.git(&["commit-graph", "write", "--reachable"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    assert_eq!(checks(&k), 1);
    changed(&mut k, id, "watcher");
    // The status feature's own 400 ms debounce is not involved: `repoChanged` is immediate.
    advance(&mut k, 9000);
    changed(&mut k, id, "watcher");
    advance(&mut k, 9999);
    assert_eq!(checks(&k), 1);
    advance(&mut k, 1);
    assert_eq!(checks(&k), 2);
}

#[test]
fn a_working_tree_or_config_event_does_not_schedule_anything() {
    let repo = repo_with(3);
    repo.git(&["commit-graph", "write", "--reachable"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    changed(&mut k, id, "worktree");
    changed(&mut k, id, "config");
    advance(&mut k, 60_000);
    assert_eq!(checks(&k), 1);
}

#[test]
fn later_in_the_session_a_split_write_needs_a_history_change_and_an_hour() {
    let repo = repo_with(3);
    repo.git(&["commit-graph", "write", "--reachable"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    assert!(writes(&k).is_empty());
    // History changed, but the last check was minutes ago: looked at, nothing written.
    changed(&mut k, id, "watcher");
    advance(&mut k, 10_000);
    assert_eq!(checks(&k), 2);
    assert!(writes(&k).is_empty());
    // An hour on, with history changed: a split write.
    advance(&mut k, HOUR_MS);
    changed(&mut k, id, "operation");
    advance(&mut k, 10_000);
    assert_eq!(writes(&k).len(), 1);
    assert!(writes(&k)[0].iter().any(|a| a == "--split"));
    // Written for that change: another event within the hour writes nothing…
    changed(&mut k, id, "watcher");
    advance(&mut k, 10_000);
    assert_eq!(writes(&k).len(), 1);
    // …and a later check without a new change writes nothing even after hours.
    advance(&mut k, 5 * HOUR_MS);
    changed(&mut k, id, "focus");
    advance(&mut k, 10_000);
    assert_eq!(
        writes(&k).len(),
        2,
        "focus is history-affecting and a new change after the write"
    );
}

#[test]
fn an_hour_of_quiet_without_changes_writes_nothing() {
    let repo = repo_with(3);
    repo.git(&["commit-graph", "write", "--reachable"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    advance(&mut k, 5 * DAY_MS);
    assert!(writes(&k).is_empty());
    assert_eq!(checks(&k), 1);
}

#[test]
fn a_closed_tab_checks_nothing() {
    let repo = repo_with(3);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(id))
        .unwrap();
    k.settle();
    advance(&mut k, 60_000);
    assert_eq!(checks(&k), 0);
    assert_eq!(k.kernel.timer_count(), 0);
    assert!(k.kernel.follow_up_errors().is_empty());
}

#[test]
fn state_is_remembered_per_repository_so_a_reopened_tab_does_not_rewrite() {
    let repo = repo_with(3);
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    assert_eq!(writes(&k).len(), 1);
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(id))
        .unwrap();
    k.settle();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    assert_eq!(writes(&k).len(), 1, "the file exists and was just written");
    let book = k.kernel.view().slice::<GraphBook>().unwrap();
    assert_eq!(book.tracked(), 1);
}

// ---------------------------------------------------------------- the bound on remembered repositories

#[test]
fn only_a_bounded_number_of_repositories_are_remembered() {
    let mut book = GraphBook::default();
    for i in 0..(MAX_TRACKED_GRAPH_STATES + 50) {
        book.note_history_change(&format!("/repo-{i}"));
    }
    assert_eq!(book.tracked(), MAX_TRACKED_GRAPH_STATES);
    // The oldest were forgotten, the newest kept.
    assert!(book.state_of("/repo-0").is_none());
    assert_eq!(
        book.state_of(&format!("/repo-{}", MAX_TRACKED_GRAPH_STATES + 49))
            .unwrap()
            .generation,
        1
    );
}

#[test]
fn using_a_repository_again_keeps_it_from_being_forgotten() {
    let mut book = GraphBook::default();
    book.note_history_change("/old");
    for i in 0..(MAX_TRACKED_GRAPH_STATES - 1) {
        book.note_history_change(&format!("/r{i}"));
    }
    // "/old" is the oldest; using it now makes it the newest.
    book.note_history_change("/old");
    book.note_history_change("/one-more");
    assert_eq!(book.state_of("/old").unwrap().generation, 2);
    assert!(book.state_of("/r0").is_none());
}

#[test]
fn a_reopened_tab_after_a_write_does_not_write_again_without_a_new_change() {
    let repo = repo_with(3);
    repo.git(&["commit-graph", "write", "--reachable"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    // A change and an hour on: one split write that covers it.
    advance(&mut k, HOUR_MS);
    changed(&mut k, id, "watcher");
    advance(&mut k, 10_000);
    assert_eq!(writes(&k).len(), 1);
    // Closed and reopened two hours later: nothing changed since the write, so nothing is written.
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(id))
        .unwrap();
    k.settle();
    advance(&mut k, 2 * HOUR_MS);
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    assert_eq!(writes(&k).len(), 1);
}

#[test]
fn closing_a_tab_cancels_its_pending_history_check() {
    let repo = repo_with(3);
    repo.git(&["commit-graph", "write", "--reachable"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    load(&mut k, id);
    advance(&mut k, 2000);
    changed(&mut k, id, "watcher");
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(id))
        .unwrap();
    k.settle();
    assert_eq!(k.kernel.timer_count(), 0);
    advance(&mut k, 60_000);
    assert_eq!(checks(&k), 1);
    assert!(k.kernel.follow_up_errors().is_empty());
}
