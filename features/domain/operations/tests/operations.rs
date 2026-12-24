//! P3-06 `operations`. Ported from `$SRC` `operation-service.test.ts` (9 cases: repoChanged only for a succeeded
//! state-changing command, not for a read, not for a failure, for a failure when asked, progress relay, caller sink
//! (here: the slice), cancel, no announce after a stop, caller abort); the rest is written from the contract
//! (ARCHITECTURE §9.4: before-hook, git, after-hook, event) on real git. Long-running git is a repository hook
//! (`pre-commit`) so a stop really has a process tree to kill.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gx_contracts::Origin;
use gx_feature_operations::{Hook, OperationsFeature, OperationsState, Outcome, FINISHED_KEPT};
use gx_feature_status::StatusFeature;
use gx_feature_workspace::WorkspaceFeature;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    SessionId, Slice,
};
use gx_platform::{LaunchKind, LaunchRequest, LaunchResult, Launcher};
use gx_test_support::{TempRepo, TestKernel};
use serde::Deserialize;
use serde_json::{json, Value};

/// Records the events the tests look at.
#[derive(Clone, Default)]
struct Seen(Vec<(String, Value)>);
impl Slice for Seen {}

#[derive(Deserialize)]
struct Recorded {
    name: String,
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
        ctx.slice_mut::<Seen>()?.0.push((p.name, p.payload));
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
        for name in ["RepoChanged", "Operations.Finished", "Operations.Started"] {
            ins.subscribe(
                name,
                Arc::new(|_view, event| {
                    vec![CommandRequest::new("spy.record", Origin::Event)
                        .with_params(json!({ "name": event.name, "payload": event.payload }))]
                }),
            );
        }
        Ok(())
    }
}

/// A launcher that logs every script and can look at the repository when it is called.
struct FakeLauncher {
    exit: Option<i32>,
    log: Mutex<Vec<String>>,
    repo: std::path::PathBuf,
    supports_scripts: bool,
}

impl Launcher for FakeLauncher {
    fn supports(&self, kind: LaunchKind) -> bool {
        self.supports_scripts && kind == LaunchKind::Script
    }
    fn launch(&self, request: &LaunchRequest) -> LaunchResult {
        // The tag `done` shows whether git already ran when this script started.
        let tags = std::process::Command::new("git")
            .args(["tag", "--list", "done"])
            .current_dir(&self.repo)
            .output()
            .unwrap();
        let seen = !tags.stdout.is_empty();
        self.log
            .lock()
            .unwrap()
            .push(format!("{}:git_ran={seen}", request.command));
        LaunchResult { exit_code: self.exit }
    }
}

fn launcher(repo: &TempRepo, exit: Option<i32>, supports_scripts: bool) -> Arc<FakeLauncher> {
    Arc::new(FakeLauncher {
        exit,
        log: Mutex::new(Vec::new()),
        repo: repo.path().to_path_buf(),
        supports_scripts,
    })
}

fn kernel_with(launcher: Option<&Arc<FakeLauncher>>) -> TestKernel {
    let mut builder = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(Spy);
    if let Some(l) = launcher {
        let handle: Arc<dyn Launcher> = l.clone();
        builder = builder.service(handle);
    }
    builder.build().unwrap()
}

fn kernel() -> TestKernel {
    kernel_with(None)
}

/// A kernel whose git is the production runner: the harness runner only kills the child, but a stop must end the
/// whole process tree (git, its hook shell and the hook's children).
fn kernel_std() -> TestKernel {
    let runner: Arc<dyn gx_contracts::GitRunner> = Arc::new(gx_platform::StdGitRunner::new(
        "git",
        "git version test",
        Vec::new(),
    ));
    TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(Spy)
        .git(runner)
        .build()
        .unwrap()
}

fn repo() -> TempRepo {
    let repo = TempRepo::new().unwrap();
    repo.commit_file("a.txt", "one\n", "first").unwrap();
    repo
}

fn open(k: &mut TestKernel, repo: &TempRepo) -> SessionId {
    k.run("workspace.open", json!({ "path": repo.path().to_string_lossy() }))
        .unwrap();
    k.kernel.view().active_session().unwrap()
}

/// Starts an operation and waits for it to end; answers its id.
fn start(k: &mut TestKernel, id: SessionId, params: Value) -> Result<String, CommandError> {
    let id = begin(k, id, params)?;
    k.settle();
    Ok(id)
}

/// Starts an operation and does NOT wait.
fn begin(k: &mut TestKernel, id: SessionId, params: Value) -> Result<String, CommandError> {
    let out = k.kernel.dispatch(
        CommandRequest::new("operations.start", Origin::Ui)
            .on_repo(id)
            .with_params(params),
    )?;
    Ok(out.as_str().unwrap().to_owned())
}

/// Runs a session command without waiting for jobs (a stop must not wait for the job it stops).
fn run_on(_k: &mut TestKernel, id: SessionId, command: &str, params: Value) -> Result<Value, CommandError> {
    _k.kernel.dispatch(
        CommandRequest::new(command, Origin::Ui)
            .on_repo(id)
            .with_params(params),
    )
}

fn tag(label: &str, name: &str) -> Value {
    json!({ "label": label, "steps": [{ "argv": ["tag", name], "changesRepoState": true }] })
}

fn read(argv: Value) -> Value {
    json!({ "label": "Read", "steps": [{ "argv": argv }] })
}

fn state(k: &TestKernel, id: SessionId) -> OperationsState {
    k.kernel.view().session::<OperationsState>(id).unwrap().clone()
}

fn seen(k: &TestKernel) -> Vec<(String, Value)> {
    k.kernel.view().slice::<Seen>().unwrap().0.clone()
}

fn seen_named(k: &TestKernel, name: &str) -> usize {
    seen(k).iter().filter(|(n, _)| n == name).count()
}

fn last_finished(k: &TestKernel, id: SessionId) -> gx_feature_operations::Finished {
    state(k, id).finished().back().unwrap().clone()
}

/// Installs a `pre-commit` hook that prints `body` to stderr and then sleeps (a git that takes long).
fn slow_commit_hook(repo: &TempRepo, body: &str) -> String {
    // A sleep length no other test uses, so a process search finds only this test's sleeper.
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let length = format!(
        "29.{:04}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
    );
    use std::os::unix::fs::PermissionsExt;
    let hook = repo.path().join(".git/hooks/pre-commit");
    std::fs::write(
        &hook,
        format!("#!/bin/sh\n{body}\ntouch \"$(git rev-parse --git-dir)/hook-started\"\nsleep {length}\n"),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    repo.write("b.txt", "two\n").unwrap();
    repo.git(&["add", "b.txt"]).unwrap();
    format!("sleep {length}")
}

fn commit_params() -> Value {
    json!({ "label": "Commit", "steps": [{ "argv": ["commit", "-m", "second"], "changesRepoState": true }] })
}

fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !ok() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn hook_started(repo: &TempRepo) -> bool {
    repo.path().join(".git/hook-started").exists()
}

fn sleepers(pattern: &str) -> bool {
    std::process::Command::new("pgrep")
        .args(["-f", pattern])
        .output()
        .map(|o| !o.stdout.is_empty())
        .unwrap_or(false)
}

// -- ported from operation-service.test.ts ---------------------------------------------------------------------

#[test]
fn announces_repo_changed_only_for_a_succeeded_state_changing_command() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    start(&mut k, id, tag("Tag", "v1")).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(seen_named(&k, "RepoChanged"), 1);
    let (_, payload) = seen(&k).into_iter().find(|(n, _)| n == "RepoChanged").unwrap();
    assert_eq!(payload["reason"], "operation");
}

#[test]
fn a_read_command_announces_nothing() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    start(&mut k, id, read(json!(["rev-parse", "HEAD"]))).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(last_finished(&k, id).stdout.trim().len(), 40);
    assert_eq!(seen_named(&k, "RepoChanged"), 0);
}

#[test]
fn a_failed_command_announces_nothing_and_keeps_git_s_words() {
    let repo = repo();
    repo.git(&["tag", "v1"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    start(&mut k, id, tag("Tag", "v1")).unwrap();
    let finished = last_finished(&k, id);
    assert_eq!(finished.outcome, Outcome::Failed);
    assert_eq!(finished.exit_code, 128);
    assert!(finished.stderr.contains("already exists"), "{}", finished.stderr);
    assert_eq!(seen_named(&k, "RepoChanged"), 0);
}

#[test]
fn a_failed_command_announces_when_the_caller_asks_for_conflicts() {
    let repo = repo();
    repo.git(&["tag", "v1"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "v1");
    params["notifyOnFailure"] = json!(true);
    start(&mut k, id, params).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Failed);
    assert_eq!(seen_named(&k, "RepoChanged"), 1);
    // A failed READ stays silent even then: it changed nothing.
    let mut bad = read(json!(["rev-parse", "nope-not-a-ref"]));
    bad["notifyOnFailure"] = json!(true);
    start(&mut k, id, bad).unwrap();
    assert_eq!(seen_named(&k, "RepoChanged"), 1);
}

#[test]
fn shows_the_live_progress_git_prints_while_it_runs() {
    let repo = repo();
    slow_commit_hook(&repo, "printf 'Receiving objects:  42%% (21/50)\\r' >&2");
    let mut k = kernel_std();
    let id = open(&mut k, &repo);
    let op = begin(&mut k, id, commit_params()).unwrap();
    wait_until("the hook", || hook_started(&repo));
    // The progress cell is shared with the job: the slice reads it without a command.
    wait_until("progress", || {
        state(&k, id)
            .running()
            .iter()
            .any(|r| r.live().progress.is_some())
    });
    let running = state(&k, id).running().to_vec();
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].id, op);
    let progress = running[0].live().progress.unwrap();
    assert_eq!(
        (
            progress.stage.as_str(),
            progress.percent,
            progress.current,
            progress.total
        ),
        ("Receiving objects", 42, Some(21), Some(50))
    );
    assert_eq!(running[0].live().phase, "git");
    run_on(&mut k, id, "operations.cancel", json!(null)).unwrap();
    k.settle();
}

#[test]
fn cancel_stops_a_running_command_and_leaves_no_process_behind() {
    let repo = repo();
    let pattern = slow_commit_hook(&repo, "true");
    let mut k = kernel_std();
    let id = open(&mut k, &repo);
    begin(&mut k, id, commit_params()).unwrap();
    wait_until("the hook", || hook_started(&repo));
    assert!(sleepers(&pattern));
    assert_eq!(
        run_on(&mut k, id, "operations.cancel", json!(null)).unwrap(),
        json!(1)
    );
    k.settle();
    let finished = last_finished(&k, id);
    assert_eq!(finished.outcome, Outcome::Cancelled);
    // The whole tree is gone: git, the hook shell and its sleep.
    wait_until("no sleep left", || !sleepers(&pattern));
    // Nothing is running any more, so a second Stop is a no-op; and a stop announces no change.
    assert_eq!(
        run_on(&mut k, id, "operations.cancel", json!(null)).unwrap(),
        json!(0)
    );
    assert_eq!(seen_named(&k, "RepoChanged"), 0);
    assert!(state(&k, id).running().is_empty());
}

#[test]
fn cancel_only_touches_the_operations_of_its_own_repository() {
    let a = repo();
    let b = repo();
    slow_commit_hook(&a, "true");
    let mut k = kernel_std();
    let ia = open(&mut k, &a);
    let ib = open(&mut k, &b);
    begin(&mut k, ia, commit_params()).unwrap();
    wait_until("the hook", || hook_started(&a));
    assert_eq!(
        run_on(&mut k, ib, "operations.cancel", json!(null)).unwrap(),
        json!(0)
    );
    assert_eq!(state(&k, ia).running().len(), 1);
    assert_eq!(
        run_on(&mut k, ia, "operations.cancel", json!(null)).unwrap(),
        json!(1)
    );
    k.settle();
}

// -- written from the contract ---------------------------------------------------------------------------------

#[test]
fn runs_before_hook_then_git_then_after_hook_in_that_order() {
    let repo = repo();
    let launcher = launcher(&repo, Some(0), true);
    let mut k = kernel_with(Some(&launcher));
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "done");
    params["before"] = json!([{ "command": "before.sh", "cancels": true }]);
    params["after"] = json!([{ "command": "after.sh" }]);
    start(&mut k, id, params).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Succeeded);
    // The before-script saw no tag yet, the after-script saw it: git ran between them.
    assert_eq!(
        *launcher.log.lock().unwrap(),
        ["before.sh:git_ran=false", "after.sh:git_ran=true"]
    );
    // And the announcement came last.
    let names: Vec<_> = seen(&k).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        ["Operations.Started", "Operations.Finished", "RepoChanged"]
    );
}

#[test]
fn a_cancelling_before_hook_that_fails_stops_the_operation_before_git() {
    let repo = repo();
    let launcher = launcher(&repo, Some(1), true);
    let mut k = kernel_with(Some(&launcher));
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "done");
    params["before"] =
        json!([{ "command": "no.sh", "cancels": true }, { "command": "second.sh", "cancels": true }]);
    params["after"] = json!([{ "command": "after.sh" }]);
    start(&mut k, id, params).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Blocked);
    // Git never ran, the second hook never started, no after-hook, no announcement.
    assert_eq!(repo.git(&["tag", "--list", "done"]).unwrap().trim(), "");
    assert_eq!(*launcher.log.lock().unwrap(), ["no.sh:git_ran=false"]);
    assert_eq!(seen_named(&k, "RepoChanged"), 0);
}

#[test]
fn a_before_hook_that_may_not_cancel_cannot_stop_the_operation() {
    let repo = repo();
    let launcher = launcher(&repo, Some(1), true);
    let mut k = kernel_with(Some(&launcher));
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "done");
    params["before"] = json!([{ "command": "noisy.sh" }]);
    start(&mut k, id, params).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(repo.git(&["tag", "--list", "done"]).unwrap().trim(), "done");
}

#[test]
fn a_cancelling_hook_that_cannot_start_stops_the_operation_but_a_plain_one_does_not() {
    let repo = repo();
    // A launcher that cannot run scripts at all.
    let launcher = launcher(&repo, Some(0), false);
    let mut k = kernel_with(Some(&launcher));
    let id = open(&mut k, &repo);
    let mut blocked = tag("Tag", "one");
    blocked["before"] = json!([{ "command": "x.sh", "cancels": true }]);
    start(&mut k, id, blocked).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Blocked);
    let mut plain = tag("Tag", "two");
    plain["before"] = json!([{ "command": "x.sh" }]);
    start(&mut k, id, plain).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Succeeded);
    // No launcher service at all behaves the same.
    let mut k2 = kernel();
    let id2 = open(&mut k2, &repo);
    let mut none = tag("Tag", "three");
    none["before"] = json!([{ "command": "x.sh", "cancels": true }]);
    start(&mut k2, id2, none).unwrap();
    assert_eq!(last_finished(&k2, id2).outcome, Outcome::Blocked);
}

#[test]
fn after_hooks_do_not_run_when_git_failed() {
    let repo = repo();
    repo.git(&["tag", "done"]).unwrap();
    let launcher = launcher(&repo, Some(0), true);
    let mut k = kernel_with(Some(&launcher));
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "done");
    params["after"] = json!([{ "command": "after.sh" }]);
    start(&mut k, id, params).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Failed);
    assert!(launcher.log.lock().unwrap().is_empty());
}

#[test]
fn a_hook_runs_in_its_own_folder_or_the_repository() {
    let repo = repo();
    let seen_cwd = Arc::new(Mutex::new(Vec::new()));
    struct Cwd(Arc<Mutex<Vec<Option<std::path::PathBuf>>>>);
    impl Launcher for Cwd {
        fn supports(&self, _kind: LaunchKind) -> bool {
            true
        }
        fn launch(&self, request: &LaunchRequest) -> LaunchResult {
            self.0.lock().unwrap().push(request.cwd.clone());
            LaunchResult { exit_code: Some(0) }
        }
    }
    let handle: Arc<dyn Launcher> = Arc::new(Cwd(Arc::clone(&seen_cwd)));
    let mut k = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .service(handle)
        .build()
        .unwrap();
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "v9");
    params["before"] = json!([{ "command": "a" }, { "command": "b", "cwd": "/elsewhere", "args": ["x"] }]);
    start(&mut k, id, params).unwrap();
    let cwds = seen_cwd.lock().unwrap().clone();
    assert_eq!(cwds.len(), 2);
    assert_eq!(cwds[0].as_deref(), Some(repo.path()));
    assert_eq!(cwds[1].as_deref(), Some(std::path::Path::new("/elsewhere")));
}

#[test]
fn refuses_an_empty_command_a_program_name_and_origins_that_never_start_operations() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for argv in [json!([]), json!([""]), json!(["git", "status"])] {
        let err = begin(&mut k, id, json!({ "label": "x", "steps": [{ "argv": argv }] })).unwrap_err();
        assert!(
            matches!(err, CommandError::Failed { ref key, .. } if key == "operations.invalid"),
            "{err:?}"
        );
    }
    for origin in [Origin::Timer, Origin::Watch, Origin::Job, Origin::Askpass] {
        let err = k
            .kernel
            .dispatch(
                CommandRequest::new("operations.start", origin)
                    .on_repo(id)
                    .with_params(tag("T", "x")),
            )
            .unwrap_err();
        assert!(matches!(err, CommandError::Forbidden), "{origin:?}: {err:?}");
    }
    assert!(state(&k, id).running().is_empty());
    assert!(state(&k, id).finished().is_empty());
}

#[test]
fn only_a_job_may_post_a_result() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let forged = json!({ "finished": { "id": "op-9", "label": "x", "outcome": "succeeded", "exitCode": 0, "stdout": "", "stderr": "" }, "notify": true });
    let err = k
        .kernel
        .dispatch(
            CommandRequest::new("operations.done", Origin::Ui)
                .on_repo(id)
                .with_params(forged),
        )
        .unwrap_err();
    assert!(matches!(err, CommandError::Forbidden), "{err:?}");
    assert_eq!(seen_named(&k, "RepoChanged"), 0);
}

#[test]
fn numbers_operations_and_keeps_only_the_newest_finished_ones() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    for _ in 0..(FINISHED_KEPT + 2) {
        start(&mut k, id, read(json!(["rev-parse", "HEAD"]))).unwrap();
    }
    let finished = state(&k, id).finished().clone();
    assert_eq!(finished.len(), FINISHED_KEPT);
    assert_eq!(finished.front().unwrap().id, "op-3");
    assert_eq!(finished.back().unwrap().id, format!("op-{}", FINISHED_KEPT + 2));
}

#[test]
fn two_operations_can_run_at_once_and_both_finish() {
    let repo = repo();
    slow_commit_hook(&repo, "true");
    let mut k = kernel_std();
    let id = open(&mut k, &repo);
    let slow = begin(&mut k, id, commit_params()).unwrap();
    wait_until("the hook", || hook_started(&repo));
    // A second, quick operation is not queued behind the slow one.
    // (`begin`, not `start`: waiting for everything would wait for the slow one too.)
    let quick = begin(&mut k, id, read(json!(["rev-parse", "HEAD"]))).unwrap();
    wait_until("quick done", || {
        // The kernel applies a job's answer when it reads its inbox.
        k.kernel.process_inbox();
        state(&k, id).finished().iter().any(|f| f.id == quick)
    });
    assert!(state(&k, id).running().iter().any(|r| r.id == slow));
    run_on(&mut k, id, "operations.cancel", json!(null)).unwrap();
    k.settle();
    assert!(state(&k, id).running().is_empty());
}

#[test]
fn notify_announces_an_operation_change_made_outside_the_pipeline() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    run_on(&mut k, id, "operations.notify", json!(null)).unwrap();
    k.settle();
    assert_eq!(seen_named(&k, "RepoChanged"), 1);
}

#[test]
fn a_running_operation_can_wait_for_the_person_and_ending_clears_it() {
    let repo = repo();
    slow_commit_hook(&repo, "true");
    let mut k = kernel_std();
    let id = open(&mut k, &repo);
    // 1. Nothing runs: nothing can wait.
    let nothing = json!({ "operation": "op-1", "kind": "credential", "detail": "example.org" });
    let err = k
        .kernel
        .dispatch(
            CommandRequest::new("operations.awaitUser", Origin::Event)
                .on_repo(id)
                .with_params(nothing.clone()),
        )
        .unwrap_err();
    assert!(
        matches!(err, CommandError::Failed { ref key, .. } if key == "operations.unknown"),
        "{err:?}"
    );
    // 2. A running one can; the slice says what the dialog shows.
    let op = begin(&mut k, id, commit_params()).unwrap();
    wait_until("the hook", || hook_started(&repo));
    let ask = json!({ "operation": op, "kind": "credential", "detail": "example.org" });
    k.kernel
        .dispatch(
            CommandRequest::new("operations.awaitUser", Origin::Event)
                .on_repo(id)
                .with_params(ask),
        )
        .unwrap();
    assert_eq!(state(&k, id).awaiting().unwrap().detail, "example.org");
    // 3. An answer for another operation leaves it; the right one clears it.
    run_on(&mut k, id, "operations.answered", json!({ "operation": "op-99" })).unwrap();
    assert!(state(&k, id).awaiting().is_some());
    run_on(&mut k, id, "operations.answered", json!({ "operation": op })).unwrap();
    assert!(state(&k, id).awaiting().is_none());
    // 4. Ending the operation clears a prompt that was left.
    k.kernel
        .dispatch(
            CommandRequest::new("operations.awaitUser", Origin::Event)
                .on_repo(id)
                .with_params(json!({ "operation": op, "kind": "confirm", "detail": "" })),
        )
        .unwrap();
    run_on(&mut k, id, "operations.cancel", json!(null)).unwrap();
    k.settle();
    assert!(state(&k, id).awaiting().is_none());
}

#[test]
fn hook_params_are_read_as_data_not_a_shell_line() {
    // `Hook` has only a program, argv and a folder; there is no field a shell could read.
    let hook: Hook = serde_json::from_value(json!({ "command": "a b; rm -rf /", "args": ["$(x)"] })).unwrap();
    assert_eq!(hook.command, "a b; rm -rf /");
    assert_eq!(hook.args, ["$(x)"]);
    assert!(!hook.cancels);
}

#[test]
fn a_stop_during_a_before_hook_ends_the_operation_before_git_runs() {
    let repo = repo();
    // A hook that does not return until the test lets it (a script that waits for a person).
    struct Gate(Arc<(Mutex<bool>, std::sync::Condvar)>, Arc<Mutex<bool>>);
    impl Launcher for Gate {
        fn supports(&self, _kind: LaunchKind) -> bool {
            true
        }
        fn launch(&self, _request: &LaunchRequest) -> LaunchResult {
            *self.1.lock().unwrap() = true;
            let (open, signal) = &*self.0;
            let mut open = open.lock().unwrap();
            while !*open {
                open = signal.wait(open).unwrap();
            }
            LaunchResult { exit_code: Some(0) }
        }
    }
    let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let entered = Arc::new(Mutex::new(false));
    let handle: Arc<dyn Launcher> = Arc::new(Gate(Arc::clone(&gate), Arc::clone(&entered)));
    let mut k = TestKernel::builder()
        .feature(WorkspaceFeature)
        .feature(StatusFeature::new())
        .feature(OperationsFeature)
        .feature(Spy)
        .service(handle)
        .build()
        .unwrap();
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "never");
    params["before"] = json!([{ "command": "wait.sh" }]);
    begin(&mut k, id, params).unwrap();
    wait_until("the hook", || *entered.lock().unwrap());
    assert_eq!(state(&k, id).running()[0].live().phase, "before");
    run_on(&mut k, id, "operations.cancel", json!(null)).unwrap();
    // Let the hook return; the stop was said while it ran, so git must not start.
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    k.settle();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Cancelled);
    assert_eq!(repo.git(&["tag", "--list", "never"]).unwrap().trim(), "");
    assert_eq!(seen_named(&k, "RepoChanged"), 0);
}

fn steps(label: &str, steps: Value) -> Value {
    json!({ "label": label, "steps": steps })
}

#[test]
fn steps_run_in_order_and_the_first_failure_ends_the_operation_with_its_result() {
    let repo = repo();
    repo.git(&["tag", "taken"]).unwrap();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    // 1. All succeed: the last result is the operation's, and one announcement covers the lot.
    start(
        &mut k,
        id,
        steps(
            "Two",
            json!([
                { "argv": ["tag", "a"], "changesRepoState": true },
                { "argv": ["tag", "b"], "changesRepoState": true },
            ]),
        ),
    )
    .unwrap();
    assert_eq!(repo.git(&["tag", "--list", "a", "b"]).unwrap().lines().count(), 2);
    assert_eq!(seen_named(&k, "RepoChanged"), 1);
    // 2. The second fails: its words are the result, the third never runs, and the first's change is announced.
    start(
        &mut k,
        id,
        steps(
            "Three",
            json!([
                { "argv": ["tag", "c"], "changesRepoState": true },
                { "argv": ["tag", "taken"], "changesRepoState": true },
                { "argv": ["tag", "d"], "changesRepoState": true },
            ]),
        ),
    )
    .unwrap();
    let finished = last_finished(&k, id);
    assert_eq!(finished.outcome, Outcome::Failed);
    assert!(finished.stderr.contains("already exists"));
    assert_eq!(repo.git(&["tag", "--list", "c", "d"]).unwrap().trim(), "c");
    assert_eq!(seen_named(&k, "RepoChanged"), 2);
    // 3. A first step that fails changes nothing and announces nothing (check before apply).
    start(
        &mut k,
        id,
        steps(
            "Check",
            json!([
                { "argv": ["rev-parse", "no-such-ref"] },
                { "argv": ["tag", "e"], "changesRepoState": true },
            ]),
        ),
    )
    .unwrap();
    assert_eq!(repo.git(&["tag", "--list", "e"]).unwrap().trim(), "");
    assert_eq!(seen_named(&k, "RepoChanged"), 2);
}

#[test]
fn a_when_dirty_step_runs_only_with_local_changes_to_tracked_files() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let flow = || {
        steps(
            "Switch",
            json!([
                { "argv": ["stash", "push"], "changesRepoState": true, "whenDirty": true },
                { "argv": ["tag", "switched"], "changesRepoState": true },
                { "argv": ["stash", "pop"], "changesRepoState": true, "whenDirty": true },
            ]),
        )
    };
    // 1. Clean tree (an untracked file does not count): no stash, no pop.
    repo.write("untracked.txt", "x").unwrap();
    start(&mut k, id, flow()).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(repo.git(&["stash", "list"]).unwrap().trim(), "");
    // 2. A stash already on the shelf must stay when the tree is clean (a blind pop would take it).
    repo.git(&["tag", "-d", "switched"]).unwrap();
    repo.write("a.txt", "changed\n").unwrap();
    repo.git(&["stash", "push"]).unwrap();
    start(&mut k, id, flow()).unwrap();
    assert_eq!(repo.git(&["stash", "list"]).unwrap().lines().count(), 1);
    // 3. A dirty tracked file is stashed, the middle step runs, and the change comes back.
    repo.git(&["stash", "drop"]).unwrap();
    repo.git(&["tag", "-d", "switched"]).unwrap();
    repo.write("a.txt", "dirty\n").unwrap();
    start(&mut k, id, flow()).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(
        std::fs::read_to_string(repo.path().join("a.txt")).unwrap(),
        "dirty\n"
    );
    assert_eq!(repo.git(&["stash", "list"]).unwrap().trim(), "");
}

#[test]
fn a_state_guard_refuses_a_commit_during_a_conflict_before_any_step() {
    let repo = repo();
    // A merge conflict: two branches change the same line.
    repo.git(&["checkout", "-q", "-b", "side"]).unwrap();
    repo.commit_file("a.txt", "side\n", "side").unwrap();
    repo.git(&["checkout", "-q", "-"]).unwrap();
    repo.commit_file("a.txt", "main\n", "main").unwrap();
    assert!(repo.git(&["merge", "side"]).is_err());
    let mut k = kernel();
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "nope");
    params["guard"] = json!("canCommit");
    start(&mut k, id, params).unwrap();
    let finished = last_finished(&k, id);
    assert_eq!(finished.outcome, Outcome::Blocked);
    assert!(
        finished.stderr.contains("unresolved merge conflicts"),
        "{}",
        finished.stderr
    );
    assert_eq!(repo.git(&["tag", "--list", "nope"]).unwrap().trim(), "");
    // A new operation is refused in the same state too; a clean repository allows both.
    let mut start_new = tag("Tag", "nope2");
    start_new["guard"] = json!("canStartOperation");
    start(&mut k, id, start_new).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Blocked);
    repo.git(&["merge", "--abort"]).unwrap();
    let mut ok = tag("Tag", "fine");
    ok["guard"] = json!("canCommit");
    start(&mut k, id, ok).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Succeeded);
}

#[test]
fn a_step_can_feed_text_to_git_stdin_without_a_file() {
    let repo = repo();
    let mut k = kernel();
    let id = open(&mut k, &repo);
    start(
        &mut k,
        id,
        steps(
            "Hash",
            json!([{ "argv": ["hash-object", "--stdin"], "stdin": "hello\n" }]),
        ),
    )
    .unwrap();
    // The well-known id of the blob "hello\n".
    assert_eq!(
        last_finished(&k, id).stdout.trim(),
        "ce013625030ba8dba906f756967f9e9ca394464a"
    );
}

// Spec (Windows original `RunEventScripts`): the first After script that fails ends the rest; git's result stands.
#[test]
fn a_failing_after_hook_ends_the_after_hooks_and_not_the_result() {
    let repo = repo();
    let launcher = launcher(&repo, Some(1), true);
    let mut k = kernel_with(Some(&launcher));
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "done");
    params["after"] = json!([{ "command": "first.sh" }, { "command": "second.sh" }]);
    start(&mut k, id, params).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Succeeded);
    assert_eq!(*launcher.log.lock().unwrap(), ["first.sh:git_ran=true"]);
}

// Spec ("ask for confirmation"): with nobody to ask a script that asks does not run, and a before one ends the operation as
// cancelled, before git.
#[test]
fn a_hook_that_asks_with_nobody_to_ask_does_not_run() {
    let repo = repo();
    let launcher = launcher(&repo, Some(0), true);
    let mut k = kernel_with(Some(&launcher));
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "done");
    params["before"] = json!([{ "command": "asks.sh", "ask": true }]);
    start(&mut k, id, params).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Cancelled);
    assert!(launcher.log.lock().unwrap().is_empty());
    assert_eq!(repo.git(&["tag", "--list", "done"]).unwrap().trim(), "");
}

// Spec ("run in background"): the script is started and not waited for, and its failure stops nothing.
#[test]
fn a_background_hook_cannot_stop_the_operation() {
    let repo = repo();
    let launcher = launcher(&repo, Some(1), true);
    let mut k = kernel_with(Some(&launcher));
    let id = open(&mut k, &repo);
    let mut params = tag("Tag", "done");
    params["before"] = json!([{ "command": "back.sh", "cancels": true, "background": true }]);
    start(&mut k, id, params).unwrap();
    assert_eq!(last_finished(&k, id).outcome, Outcome::Succeeded);
}
