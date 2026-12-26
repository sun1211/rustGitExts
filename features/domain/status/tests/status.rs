//! P3-03 status tests. Ported from `$SRC` `status-monitor-service.test.ts` (4 cases); the policy half of
//! `repo-watcher.test.ts` (debounce, strongest reason, pause/resume, held changes, stop) runs here on the kernel's fake
//! clock, its OS half is in `crates/platform/tests/repo_watch.rs`. The rest is written from the spec.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_git_model::models::repo_state::RepoState;
use std::path::Path;
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use gx_contracts::Origin;
use gx_feature_status::{
    RepoWatchHost, StatusFeature, StatusState, DEBOUNCE_MS, PERIODIC_REFRESH_MS, PERIODIC_REFRESH_WSL_MS,
    STATUS_MIN_UPDATE_INTERVAL_MS,
};
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    SessionId, Slice,
};
use gx_platform::native_repo_watch_starter;
use gx_test_support::{TempRepo, TestKernel};
use serde::Deserialize;
use serde_json::{json, Value};

/// Records the events the tests look at.
#[derive(Clone, Default)]
struct Seen(Vec<(String, Option<u64>, Value)>);
impl Slice for Seen {}

#[derive(Deserialize)]
struct Recorded {
    name: String,
    repo: Option<u64>,
    payload: Value,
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
        ctx.slice_mut::<Seen>()?.0.push((p.name, p.repo, p.payload));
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
        for name in ["RepoChanged", "Status.Changed"] {
            ins.subscribe(
                name,
                Arc::new(|_view, event| {
                    vec![
                        CommandRequest::new("spy.record", Origin::Event).with_params(json!({
                            "name": event.name,
                            "repo": event.repo.map(|r| r.0),
                            "payload": event.payload,
                        })),
                    ]
                }),
            );
        }
        Ok(())
    }
}

/// A kernel with the workspace (to open sessions), the status feature and a real watch host.
fn kernel() -> (TestKernel, RepoWatchHost) {
    let host = RepoWatchHost::new(native_repo_watch_starter());
    let k = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(Spy)
        .service(host.clone())
        .build()
        .unwrap();
    host.bind(k.kernel.inbox());
    (k, host)
}

fn open(k: &mut TestKernel, path: &Path) -> SessionId {
    k.run("workspace.open", json!({ "path": path.to_string_lossy() }))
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

fn as_origin(
    k: &mut TestKernel,
    id: SessionId,
    origin: Origin,
    command: &str,
    params: Value,
) -> Result<Value, CommandError> {
    let result = k.kernel.dispatch(
        CommandRequest::new(command, origin)
            .on_repo(id)
            .with_params(params),
    );
    k.settle();
    result
}

fn status(k: &TestKernel, id: SessionId) -> StatusState {
    k.kernel.view().session::<StatusState>(id).unwrap().clone()
}

fn seen(k: &TestKernel, name: &str) -> Vec<(Option<u64>, Value)> {
    k.kernel
        .view()
        .slice::<Seen>()
        .unwrap()
        .0
        .iter()
        .filter(|(n, _, _)| n == name)
        .map(|(_, r, p)| (*r, p.clone()))
        .collect()
}

fn reasons(k: &TestKernel) -> Vec<String> {
    seen(k, "RepoChanged")
        .into_iter()
        .map(|(_, p)| p["reason"].as_str().unwrap().to_owned())
        .collect()
}

fn status_calls(k: &TestKernel) -> usize {
    k.runner
        .calls()
        .iter()
        .filter(|argv| argv.iter().any(|a| a == "status"))
        .count()
}

fn repo() -> TempRepo {
    TempRepo::new().unwrap()
}

fn advance(k: &mut TestKernel, ms: i64) {
    k.clock.advance(ms);
    assert!(k.settle());
}

// ---------------------------------------------------------------- ported: status-monitor-service.test.ts

#[test]
fn there_is_no_snapshot_before_the_first_refresh() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    assert!(status(&k, id).snapshot().is_none());
}

#[test]
fn refresh_reads_the_status_and_announces_the_new_snapshot() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    let started = k.kernel.now_ms();
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    let snapshot = status(&k, id).snapshot().cloned().unwrap();
    assert_eq!(snapshot.refreshed_at, started);
    assert_eq!(seen(&k, "Status.Changed"), vec![(Some(id.0), Value::Null)]);
}

#[test]
fn a_refresh_within_the_minimum_interval_is_skipped_unless_forced() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    let first = status_calls(&k);
    advance(&mut k, 1000);
    // Too soon: the cached snapshot stands and no git process runs.
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    assert_eq!(status_calls(&k), first);
    assert_eq!(status(&k, id).snapshot().unwrap().refreshed_at, 1_700_000_000_000);
    // After the interval it reads again.
    advance(&mut k, STATUS_MIN_UPDATE_INTERVAL_MS);
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    assert_eq!(status_calls(&k), first + 1);
    assert_eq!(
        status(&k, id).snapshot().unwrap().refreshed_at,
        1_700_000_000_000 + 1000 + STATUS_MIN_UPDATE_INTERVAL_MS
    );
}

#[test]
fn force_always_reads_again_regardless_of_the_interval() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    advance(&mut k, 1);
    let before = status_calls(&k);
    on(&mut k, id, "status.refresh", json!({ "force": true })).unwrap();
    assert_eq!(status_calls(&k), before + 1);
    assert_eq!(status(&k, id).snapshot().unwrap().refreshed_at, 1_700_000_000_001);
}

// ---------------------------------------------------------------- written from the spec: status content

#[test]
fn the_snapshot_lists_the_changed_files() {
    let a = repo();
    a.commit_file("tracked.txt", "one", "first").unwrap();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    a.write("tracked.txt", "two").unwrap();
    a.write("new.txt", "n").unwrap();
    on(&mut k, id, "status.refresh", json!({ "force": true })).unwrap();
    let mut names: Vec<String> = status(&k, id)
        .snapshot()
        .unwrap()
        .files
        .iter()
        .map(|f| f.name.clone())
        .collect();
    names.sort();
    assert_eq!(names, vec!["new.txt".to_owned(), "tracked.txt".to_owned()]);
}

#[test]
fn a_background_read_never_takes_the_optional_locks() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    let call = k
        .runner
        .calls()
        .into_iter()
        .find(|argv| argv.iter().any(|a| a == "status"))
        .unwrap();
    let lock = call.iter().position(|a| a == "--no-optional-locks").unwrap();
    let sub = call.iter().position(|a| a == "status").unwrap();
    // A global option must precede the subcommand.
    assert!(lock < sub, "{call:?}");
}

#[test]
fn a_failed_read_keeps_the_last_good_snapshot_and_says_why() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    // Break the repository under the session.
    std::fs::remove_dir_all(a.path().join(".git")).unwrap();
    on(&mut k, id, "status.refresh", json!({ "force": true })).unwrap();
    let state = status(&k, id);
    assert!(state.last_error().is_some());
    assert!(state.snapshot().is_some(), "the last good snapshot stays");
    // Said once only: no second `Status.Changed` for a failure.
    assert_eq!(seen(&k, "Status.Changed").len(), 1);
}

#[test]
fn a_later_good_read_clears_the_error() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    // Why HEAD and not `.git`: Windows refuses to rename a folder while the watcher holds a folder inside it open.
    let (head, away) = (a.path().join(".git/HEAD"), a.path().join(".git/HEAD-away"));
    std::fs::rename(&head, &away).unwrap();
    on(&mut k, id, "status.refresh", json!({ "force": true })).unwrap();
    assert!(status(&k, id).last_error().is_some());
    std::fs::rename(&away, &head).unwrap();
    on(&mut k, id, "status.refresh", json!({ "force": true })).unwrap();
    assert!(status(&k, id).last_error().is_none());
}

#[test]
fn only_a_job_may_report_a_refresh() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    let result = on(
        &mut k,
        id,
        "status.refreshed",
        json!({ "files": [], "refreshedAt": 1, "error": null }),
    );
    assert_eq!(result, Err(CommandError::Forbidden));
    assert!(status(&k, id).snapshot().is_none());
}

#[test]
fn a_newer_read_replaces_an_older_one_of_the_same_repository() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    for _ in 0..3 {
        k.kernel
            .dispatch(
                CommandRequest::new("status.refresh", Origin::Ui)
                    .on_repo(id)
                    .with_params(json!({ "force": true })),
            )
            .unwrap();
    }
    assert!(k.settle());
    let stats = k.kernel.job_stats();
    // The three reads plus the watcher start job: only the newest read answers.
    assert_eq!(stats.ended(), stats.spawned);
    assert_eq!(seen(&k, "Status.Changed").len(), 1, "{stats:?}");
}

#[test]
fn the_snapshot_carries_the_branch_and_a_clean_repository_state() {
    let a = repo();
    a.commit_file("a.txt", "one", "first").unwrap();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    let state = status(&k, id);
    assert_eq!(state.branch(), Some("main"));
    assert_eq!(
        state.repo_state(),
        Some(gx_git_model::models::repo_state::RepoState::Clean)
    );
}

#[test]
fn a_detached_head_has_no_branch_and_a_merge_in_progress_is_seen() {
    let a = repo();
    let head = a.commit_file("a.txt", "one", "first").unwrap();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    a.git(&["checkout", "-q", "--detach"]).unwrap();
    std::fs::write(a.path().join(".git/MERGE_HEAD"), format!("{}\n", head.trim())).unwrap();
    on(&mut k, id, "status.refresh", json!({ "force": true })).unwrap();
    let state = status(&k, id);
    assert_eq!(state.branch(), None);
    assert!(matches!(
        state.repo_state(),
        Some(gx_git_model::models::repo_state::RepoState::Merging { .. })
    ));
}

// ---------------------------------------------------------------- RepoChanged: immediate, debounced, held

#[test]
fn repo_changed_is_announced_at_once_and_reads_the_status_again() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    let before = status_calls(&k);
    on(&mut k, id, "status.repoChanged", json!({ "reason": "operation" })).unwrap();
    assert_eq!(reasons(&k), vec!["operation".to_owned()]);
    // A change forces a read even inside the minimum interval.
    assert_eq!(status_calls(&k), before + 1);
}

#[test]
fn an_unknown_reason_is_refused() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    assert!(matches!(
        on(&mut k, id, "status.repoChanged", json!({ "reason": "nonsense" })),
        Err(CommandError::InvalidParams(_))
    ));
}

fn touched(k: &mut TestKernel, id: SessionId, reason: &str) {
    as_origin(
        k,
        id,
        Origin::Watch,
        "status.touched",
        json!({ "reason": reason }),
    )
    .unwrap();
}

#[test]
fn a_change_is_announced_after_the_quiet_period() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    touched(&mut k, id, "watcher");
    advance(&mut k, DEBOUNCE_MS as i64 - 1);
    assert!(reasons(&k).is_empty());
    advance(&mut k, 1);
    assert_eq!(reasons(&k), vec!["watcher".to_owned()]);
    // Said once, with the session.
    assert_eq!(seen(&k, "RepoChanged")[0].0, Some(id.0));
}

#[test]
fn every_change_restarts_the_quiet_period() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    touched(&mut k, id, "worktree");
    advance(&mut k, 300);
    touched(&mut k, id, "worktree");
    advance(&mut k, 300);
    assert!(
        reasons(&k).is_empty(),
        "300 ms after the second change is still quiet-period"
    );
    advance(&mut k, 100);
    assert_eq!(reasons(&k), vec!["worktree".to_owned()]);
}

#[test]
fn a_burst_of_a_save_and_a_commit_is_one_watcher_notification() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    touched(&mut k, id, "worktree");
    touched(&mut k, id, "watcher");
    touched(&mut k, id, "config");
    touched(&mut k, id, "worktree");
    advance(&mut k, DEBOUNCE_MS as i64);
    assert_eq!(reasons(&k), vec!["watcher".to_owned()]);
}

#[test]
fn config_outranks_a_plain_save() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    touched(&mut k, id, "worktree");
    touched(&mut k, id, "config");
    advance(&mut k, DEBOUNCE_MS as i64);
    assert_eq!(reasons(&k), vec!["config".to_owned()]);
}

#[test]
fn only_a_watch_may_report_a_touch_and_only_a_timer_may_end_the_debounce() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    assert_eq!(
        on(&mut k, id, "status.touched", json!({ "reason": "worktree" })),
        Err(CommandError::Forbidden)
    );
    assert_eq!(
        on(&mut k, id, "status.debounceFired", Value::Null),
        Err(CommandError::Forbidden)
    );
}

#[test]
fn a_paused_tab_holds_changes_and_tells_once_with_the_strongest_reason_on_resume() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    as_origin(&mut k, id, Origin::Event, "status.paused", Value::Null).unwrap();
    touched(&mut k, id, "worktree");
    touched(&mut k, id, "watcher");
    touched(&mut k, id, "config");
    advance(&mut k, 10_000);
    assert!(reasons(&k).is_empty(), "a parked repository wakes nothing");
    assert_eq!(
        status(&k, id).held().map(|r| format!("{r:?}")),
        Some("Watcher".to_owned())
    );
    as_origin(&mut k, id, Origin::Event, "status.resumed", Value::Null).unwrap();
    assert_eq!(reasons(&k), vec!["watcher".to_owned()]);
    // Nothing is held any more: a second resume says nothing.
    as_origin(&mut k, id, Origin::Event, "status.resumed", Value::Null).unwrap();
    assert_eq!(reasons(&k).len(), 1);
}

#[test]
fn resuming_when_nothing_changed_says_nothing() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    as_origin(&mut k, id, Origin::Event, "status.paused", Value::Null).unwrap();
    as_origin(&mut k, id, Origin::Event, "status.resumed", Value::Null).unwrap();
    assert!(reasons(&k).is_empty());
}

#[test]
fn a_change_still_waiting_for_its_debounce_is_held_when_paused() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    touched(&mut k, id, "watcher");
    as_origin(&mut k, id, Origin::Event, "status.paused", Value::Null).unwrap();
    // Neither lost nor sent: the cancelled timer does not fire.
    advance(&mut k, 5_000);
    assert!(reasons(&k).is_empty());
    assert!(status(&k, id).pending().is_none());
    as_origin(&mut k, id, Origin::Event, "status.resumed", Value::Null).unwrap();
    assert_eq!(reasons(&k), vec!["watcher".to_owned()]);
}

#[test]
fn pausing_twice_changes_nothing() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    as_origin(&mut k, id, Origin::Event, "status.paused", Value::Null).unwrap();
    touched(&mut k, id, "config");
    as_origin(&mut k, id, Origin::Event, "status.paused", Value::Null).unwrap();
    as_origin(&mut k, id, Origin::Event, "status.resumed", Value::Null).unwrap();
    assert_eq!(reasons(&k), vec!["config".to_owned()]);
}

#[test]
fn a_closed_tab_announces_nothing_afterwards() {
    let a = repo();
    let (mut k, host) = kernel();
    let id = open(&mut k, a.path());
    touched(&mut k, id, "watcher");
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(id))
        .unwrap();
    k.settle();
    assert_eq!(k.kernel.timer_count(), 0, "no timer of a closed tab is left");
    advance(&mut k, 10_000);
    assert!(reasons(&k).is_empty());
    assert_eq!(host.count(), 0, "its OS watchers are stopped");
}

#[test]
fn switching_tabs_pauses_the_one_that_left_and_resumes_it_when_it_returns() {
    // The workspace announces `SessionPaused` / `SessionResumed`; the status feature follows (I4: events only).
    let (a, b) = (repo(), repo());
    let (mut k, _h) = kernel();
    let first = open(&mut k, a.path());
    let _second = open(&mut k, b.path());
    assert!(status(&k, first).is_paused());
    touched(&mut k, first, "worktree");
    advance(&mut k, 2_000);
    assert!(reasons(&k).is_empty());
    open(&mut k, a.path());
    assert!(!status(&k, first).is_paused());
    assert_eq!(reasons(&k), vec!["worktree".to_owned()]);
}

// ---------------------------------------------------------------- real watchers

/// Drives the kernel (inbox, timers) with real time until `done` or five seconds pass.
fn pump(k: &mut TestKernel, mut done: impl FnMut(&TestKernel) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        k.kernel.process_inbox();
        k.clock.advance(100);
        k.kernel.run_due_timers();
        k.settle();
        if done(k) {
            return true;
        }
        sleep(Duration::from_millis(50));
    }
    false
}

#[test]
fn opening_a_repository_starts_its_watchers_and_closing_it_stops_them() {
    let a = repo();
    let (mut k, host) = kernel();
    let id = open(&mut k, a.path());
    assert!(status(&k, id).is_watching());
    assert_eq!(host.count(), 1);
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(id))
        .unwrap();
    k.settle();
    assert_eq!(host.count(), 0);
}

#[test]
fn without_a_watch_host_nothing_is_watched_and_nothing_breaks() {
    let a = repo();
    let mut k = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .build()
        .unwrap();
    let id = open(&mut k, a.path());
    assert!(!status(&k, id).is_watching());
}

#[test]
fn a_file_saved_outside_the_app_becomes_a_repo_changed_and_a_fresh_status() {
    let a = repo();
    a.commit_file("a.txt", "one", "first").unwrap();
    let (mut k, host) = kernel();
    let id = open(&mut k, a.path());
    // Give the OS watchers time to be past their start-up settle window.
    sleep(Duration::from_millis(600));
    a.write("a.txt", "two").unwrap();
    assert!(
        pump(&mut k, |k| !seen(k, "Status.Changed").is_empty()),
        "an edit must refresh the status within 5 s"
    );
    assert!(reasons(&k).contains(&"worktree".to_owned()), "{:?}", reasons(&k));
    let files = status(&k, id).snapshot().cloned().unwrap().files;
    assert_eq!(
        files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
        vec!["a.txt"]
    );
    drop(host);
}

#[test]
fn a_commit_made_in_a_terminal_becomes_a_watcher_change() {
    let a = repo();
    a.commit_file("a.txt", "one", "first").unwrap();
    let (mut k, _h) = kernel();
    open(&mut k, a.path());
    sleep(Duration::from_millis(600));
    a.git(&["commit", "-q", "--allow-empty", "-m", "outside"])
        .unwrap();
    assert!(pump(&mut k, |k| reasons(k).contains(&"watcher".to_owned())));
}

#[test]
fn check_now_on_a_quiet_repository_raises_one_worktree_change() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    sleep(Duration::from_millis(600));
    on(&mut k, id, "status.checkNow", Value::Null).unwrap();
    assert!(pump(&mut k, |k| !reasons(k).is_empty()));
    assert_eq!(reasons(&k), vec!["worktree".to_owned()]);
}

#[test]
fn the_window_state_reaches_the_host_without_error() {
    let (mut k, _h) = kernel();
    k.run("status.setWindowVisible", json!({ "visible": false }))
        .unwrap();
    k.run("status.setWindowVisible", json!({ "visible": true }))
        .unwrap();
}

// ---------------------------------------------------------------- the periodic refresh (Contract timing)

#[test]
fn the_status_is_read_again_every_five_minutes() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    let before = status_calls(&k);
    advance(&mut k, PERIODIC_REFRESH_MS as i64 - 1);
    assert_eq!(status_calls(&k), before);
    advance(&mut k, 1);
    assert_eq!(status_calls(&k), before + 1);
    // And again one period later.
    advance(&mut k, PERIODIC_REFRESH_MS as i64);
    assert_eq!(status_calls(&k), before + 2);
    // Nothing the timers asked for was refused.
    assert!(
        k.kernel.follow_up_errors().is_empty(),
        "{:?}",
        k.kernel.follow_up_errors()
    );
}

#[test]
fn on_wsl_the_period_is_sixty_seconds() {
    let a = repo();
    let host = RepoWatchHost::new(native_repo_watch_starter());
    let mut k = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::for_wsl())
        .service(host.clone())
        .build()
        .unwrap();
    host.bind(k.kernel.inbox());
    let id = open(&mut k, a.path());
    let before = status_calls(&k);
    assert_eq!(PERIODIC_REFRESH_WSL_MS, 60_000);
    advance(&mut k, 59_999);
    assert_eq!(status_calls(&k), before);
    advance(&mut k, 1);
    assert_eq!(status_calls(&k), before + 1);
    let _ = id;
}

#[test]
fn a_parked_tab_does_not_read_in_the_background() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    as_origin(&mut k, id, Origin::Event, "status.paused", Value::Null).unwrap();
    let before = status_calls(&k);
    advance(&mut k, PERIODIC_REFRESH_MS as i64 * 2);
    assert_eq!(status_calls(&k), before);
}

#[test]
fn a_closed_tab_stops_its_periodic_read() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    k.kernel
        .dispatch(CommandRequest::new("workspace.close", Origin::Ui).on_repo(id))
        .unwrap();
    k.settle();
    assert_eq!(k.kernel.timer_count(), 0);
}

#[test]
fn only_a_timer_may_run_the_periodic_command() {
    let a = repo();
    let (mut k, _h) = kernel();
    let id = open(&mut k, a.path());
    assert_eq!(
        on(&mut k, id, "status.periodic", Value::Null),
        Err(CommandError::Forbidden)
    );
}

#[test]
fn the_periodic_read_respects_the_minimum_interval() {
    let a = repo();
    let host = RepoWatchHost::new(native_repo_watch_starter());
    let mut k = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::with_period(Duration::from_secs(10)))
        .service(host.clone())
        .build()
        .unwrap();
    host.bind(k.kernel.inbox());
    let id = open(&mut k, a.path());
    on(&mut k, id, "status.refresh", json!({})).unwrap();
    let before = status_calls(&k);
    // 10 s and 20 s after the read: the timer fires but the snapshot is younger than 30 s, so no git process.
    advance(&mut k, 10_000);
    advance(&mut k, 10_000);
    assert_eq!(status_calls(&k), before);
    // At 30 s the snapshot is old enough.
    advance(&mut k, 10_000);
    assert_eq!(status_calls(&k), before + 1);
}

/// `repoStateDependencies`: a save on a clean repository reads the status only; during a merge the state is read again, never the branch.
#[test]
fn a_save_reads_the_repository_state_only_while_an_operation_is_in_progress() {
    let repo = repo();
    repo.commit_file("a.txt", "one\n", "First").unwrap();
    let (mut k, _host) = kernel();
    let id = open(&mut k, repo.path());
    on(&mut k, id, "status.refresh", json!({ "force": true })).unwrap();
    let branch = status(&k, id).branch().map(str::to_owned);
    assert!(branch.is_some());
    // 1. HEAD is detached behind the app's back: a save must not look, a watcher change must.
    repo.git(&["checkout", "-q", "--detach"]).unwrap();
    on(&mut k, id, "status.repoChanged", json!({ "reason": "worktree" })).unwrap();
    assert_eq!(status(&k, id).branch().map(str::to_owned), branch);
    on(&mut k, id, "status.repoChanged", json!({ "reason": "watcher" })).unwrap();
    assert_eq!(status(&k, id).branch(), None);
    // 2. A merge in progress: once it is known, a save reads the state again and sees it end.
    let head = repo.git(&["rev-parse", "HEAD"]).unwrap().trim().to_owned();
    let marker = repo.path().join(".git/MERGE_HEAD");
    std::fs::write(&marker, format!("{head}\n")).unwrap();
    on(&mut k, id, "status.repoChanged", json!({ "reason": "worktree" })).unwrap();
    assert_eq!(status(&k, id).repo_state(), Some(RepoState::Clean));
    on(&mut k, id, "status.repoChanged", json!({ "reason": "watcher" })).unwrap();
    assert!(matches!(
        status(&k, id).repo_state(),
        Some(RepoState::Merging { .. })
    ));
    std::fs::remove_file(&marker).unwrap();
    on(&mut k, id, "status.repoChanged", json!({ "reason": "worktree" })).unwrap();
    assert_eq!(status(&k, id).repo_state(), Some(RepoState::Clean));
}
