//! P3-01 kernel tests: one test per ARCHITECTURE section 20 invariant the kernel owns (I1, I2, I3, I6, I8, I9), plus
//! the pipeline steps, install checks, the scheduler, the inbox and the message lookup. `$SRC` has no counterpart
//! (its event bus is a different design), so the SPEC is ARCHITECTURE sections 6-12 and 20.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gx_contracts::{Message, MessageArg, Origin};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, ReadView, SessionId, Slice,
};
use gx_test_support::TestKernel;
use serde::Deserialize;
use serde_json::{json, Value};

// ---------------- a probe feature ----------------

/// App slice of the probe.
#[derive(Clone, Default)]
struct Probe {
    value: i64,
    log: Vec<String>,
    effect_runs: Arc<AtomicUsize>,
}
impl Slice for Probe {}

/// Per-session slice.
#[derive(Clone, Default)]
struct Doc {
    text: String,
}
impl Slice for Doc {}

#[derive(Deserialize)]
struct Inc {
    by: i64,
}

struct IncCmd;
impl Command for IncCmd {
    const ID: &'static str = "probe.inc";
    type Params = Inc;
    type Output = i64;
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.inc")
    }
    fn run(ctx: &mut Ctx<'_>, p: Inc) -> Result<i64, CommandError> {
        let probe = ctx.slice_mut::<Probe>()?;
        probe.value += p.by;
        let value = probe.value;
        ctx.emit("Probe.Changed", None, json!({ "value": value }));
        Ok(value)
    }
}

/// Changes everything a command can change, then fails: nothing may remain (I2).
struct FailAfterChanges;
impl Command for FailAfterChanges {
    const ID: &'static str = "probe.fail_after_changes";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.fail")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let runs = Arc::clone(&ctx.slice::<Probe>()?.effect_runs);
        ctx.slice_mut::<Probe>()?.value += 1000;
        let session = ctx.create_session();
        ctx.session_mut::<Doc>(session)?.text = "ghost".into();
        ctx.emit("Probe.Changed", None, json!({ "value": 1000 }));
        ctx.effect("probe.effect", move |_| {
            runs.fetch_add(1, Ordering::SeqCst);
            None
        });
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: None,
            name: "ghost-job",
            run: Box::new(|_| CommandRequest::new("probe.inc", Origin::Job).with_params(json!({"by": 1}))),
        });
        ctx.enqueue(CommandRequest::new("probe.inc", Origin::Event).with_params(json!({"by": 5})));
        ctx.timer_after(
            "ghost-timer",
            Duration::from_secs(1),
            CommandRequest::new("probe.inc", Origin::Timer),
        );
        Err(CommandError::Failed {
            key: "probe.failed".into(),
            detail: "boom".into(),
        })
    }
}

/// Succeeds with an effect, a follow-up and an event.
struct Everything;
impl Command for Everything {
    const ID: &'static str = "probe.everything";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.everything")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let runs = Arc::clone(&ctx.slice::<Probe>()?.effect_runs);
        ctx.effect("probe.effect", move |_| {
            runs.fetch_add(1, Ordering::SeqCst);
            Some(CommandRequest::new("probe.note", Origin::Event).with_params(json!({"text": "effect-done"})))
        });
        ctx.enqueue(
            CommandRequest::new("probe.note", Origin::Event).with_params(json!({"text": "follow-up"})),
        );
        ctx.emit("Probe.Everything", None, Value::Null);
        Ok(())
    }
}

/// Sets or cancels a named timer from inside a command.
#[derive(Deserialize)]
struct TimerParams {
    /// "after", "every" or "cancel".
    action: String,
    key: String,
    secs: u64,
    text: String,
}
struct TimerCmd;
impl Command for TimerCmd {
    const ID: &'static str = "probe.timer";
    type Params = TimerParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.timer")
    }
    fn run(ctx: &mut Ctx<'_>, p: TimerParams) -> Result<(), CommandError> {
        let request = CommandRequest::new("probe.note", Origin::Ui).with_params(json!({ "text": p.text }));
        let secs = Duration::from_secs(p.secs);
        match p.action.as_str() {
            "after" => ctx.timer_after(&p.key, secs, request),
            "every" => ctx.timer_every(&p.key, secs, request),
            _ => ctx.cancel_timer(&p.key),
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Note {
    text: String,
}
struct NoteCmd;
impl Command for NoteCmd {
    const ID: &'static str = "probe.note";
    type Params = Note;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.note")
    }
    fn run(ctx: &mut Ctx<'_>, p: Note) -> Result<(), CommandError> {
        ctx.slice_mut::<Probe>()?.log.push(p.text);
        Ok(())
    }
}

/// Only the UI may run it.
struct UiOnly;
impl Command for UiOnly {
    const ID: &'static str = "probe.ui_only";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Ui],
            ..CommandMeta::basic("probe.ui_only")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        ctx.slice_mut::<Probe>()?.log.push("ui_only ran".into());
        Ok(())
    }
}

/// Disabled while the counter is negative (stands in for RepoState gating).
struct Gated;
impl Command for Gated {
    const ID: &'static str = "probe.gated";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.gated")
    }
    fn enabled(view: &ReadView<'_>, _repo: Option<SessionId>, _p: &()) -> Result<(), Message> {
        match view.slice::<Probe>() {
            Some(p) if p.value >= 0 => Ok(()),
            _ => Err(Message::new("probe.gated.disabled")),
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        ctx.slice_mut::<Probe>()?.log.push("gated ran".into());
        Ok(())
    }
}

struct OpenDoc;
impl Command for OpenDoc {
    const ID: &'static str = "probe.open_doc";
    type Params = ();
    type Output = u64;
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.open_doc")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<u64, CommandError> {
        Ok(ctx.create_session().0)
    }
}

struct CloseDoc;
impl Command for CloseDoc {
    const ID: &'static str = "probe.close_doc";
    type Params = u64;
    type Output = bool;
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.close_doc")
    }
    fn run(ctx: &mut Ctx<'_>, id: u64) -> Result<bool, CommandError> {
        Ok(ctx.close_session(SessionId(id)))
    }
}

struct CloseThenFail;
impl Command for CloseThenFail {
    const ID: &'static str = "probe.close_then_fail";
    type Params = u64;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.close_then_fail")
    }
    fn run(ctx: &mut Ctx<'_>, id: u64) -> Result<(), CommandError> {
        ctx.close_session(SessionId(id));
        Err(CommandError::Internal("nope".into()))
    }
}

#[derive(Deserialize)]
struct SetText {
    text: String,
}
struct SetDoc;
impl Command for SetDoc {
    const ID: &'static str = "probe.set_doc";
    type Params = SetText;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            repo_scoped: true,
            ..CommandMeta::basic("probe.set_doc")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: SetText) -> Result<(), CommandError> {
        let repo = ctx
            .repo()
            .ok_or_else(|| CommandError::Internal("no repo".into()))?;
        ctx.session_mut::<Doc>(repo)?.text = p.text;
        Ok(())
    }
}

/// Starts a job; its completion is `probe.job_done`.
#[derive(Deserialize)]
struct StartJob {
    key: Option<String>,
    sleep_ms: u64,
    tag: String,
    #[serde(default)]
    panic: bool,
}
struct StartJobCmd;
impl Command for StartJobCmd {
    const ID: &'static str = "probe.start_job";
    type Params = StartJob;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.start_job")
    }
    fn run(ctx: &mut Ctx<'_>, p: StartJob) -> Result<(), CommandError> {
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: p.key.map(JobKey::new),
            name: "probe-job",
            run: Box::new(move |env| {
                // Sleep in small steps so a replaced job notices its token.
                let end = Instant::now() + Duration::from_millis(p.sleep_ms);
                while Instant::now() < end && !env.cancel.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(5));
                }
                assert!(!p.panic, "job asked to panic");
                CommandRequest::new("probe.job_done", Origin::Job).with_params(json!({ "tag": p.tag }))
            }),
        });
        Ok(())
    }
}

#[derive(Deserialize)]
struct JobDone {
    tag: String,
}
struct JobDoneCmd;
impl Command for JobDoneCmd {
    const ID: &'static str = "probe.job_done";
    type Params = JobDone;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.job_done")
    }
    fn run(ctx: &mut Ctx<'_>, p: JobDone) -> Result<(), CommandError> {
        ctx.slice_mut::<Probe>()?.log.push(format!("done:{}", p.tag));
        Ok(())
    }
}

/// A job whose completion claims to be a UI request for a UI-only command (a job is an entry point too: I3).
struct JobToUiOnly;
impl Command for JobToUiOnly {
    const ID: &'static str = "probe.job_to_ui_only";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.job_to_ui_only")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: None,
            name: "to-ui-only",
            run: Box::new(|_| CommandRequest::new("probe.ui_only", Origin::Ui)),
        });
        Ok(())
    }
}

/// A job that runs git through the runner it is given.
struct GitJobCmd;
impl Command for GitJobCmd {
    const ID: &'static str = "probe.git_job";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.git_job")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: None,
            name: "git-job",
            run: Box::new(|env| {
                let request = gx_contracts::GitRequest {
                    argv: vec!["check-ref-format".into(), "--branch".into(), "ok;name".into()],
                    cwd: std::env::temp_dir(),
                    env: Vec::new(),
                    stdin: None,
                };
                let exit = env.git.run(&request, env.cancel).map_or(-1, |o| o.status.code);
                CommandRequest::new("probe.note", Origin::Job)
                    .with_params(json!({ "text": format!("git-exit:{exit}") }))
            }),
        });
        Ok(())
    }
}

struct LoopCmd;
impl Command for LoopCmd {
    const ID: &'static str = "probe.loop";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("probe.loop")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        ctx.enqueue(CommandRequest::new("probe.loop", Origin::Event));
        Ok(())
    }
}

/// A handler that answers an event with a note command.
fn note_handler(prefix: &'static str) -> gx_kernel::EventHandler {
    Arc::new(move |_view, event| {
        vec![CommandRequest::new("probe.note", Origin::Event)
            .with_params(json!({"text": format!("{prefix}:{}", event.payload["value"])}))]
    })
}

struct ProbeFeature;
impl Feature for ProbeFeature {
    fn id(&self) -> &'static str {
        "probe"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, ins: &mut Installer<'_>) -> Result<(), InstallError> {
        ins.slice(Probe::default())?;
        ins.session_slice::<Doc>()?;
        ins.command::<IncCmd>()?;
        ins.command::<FailAfterChanges>()?;
        ins.command::<Everything>()?;
        ins.command::<NoteCmd>()?;
        ins.command::<TimerCmd>()?;
        ins.command::<UiOnly>()?;
        ins.command::<Gated>()?;
        ins.command::<OpenDoc>()?;
        ins.command::<CloseDoc>()?;
        ins.command::<CloseThenFail>()?;
        ins.command::<SetDoc>()?;
        ins.command::<StartJobCmd>()?;
        ins.command::<JobDoneCmd>()?;
        ins.command::<JobToUiOnly>()?;
        ins.command::<GitJobCmd>()?;
        ins.command::<LoopCmd>()?;
        ins.strings(&[
            ("probe.hello", "Hello {name}, you have {count} items"),
            ("error.noRepository", "No repository is open"),
        ]);
        ins.contribute("menu", json!({"command": "probe.inc", "place": "File"}));
        ins.subscribe("Probe.Changed", note_handler("handler-a"));
        Ok(())
    }
}

/// A second feature that subscribes to the same event after `ProbeFeature` (install order).
struct SecondFeature;
impl Feature for SecondFeature {
    fn id(&self) -> &'static str {
        "second"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, ins: &mut Installer<'_>) -> Result<(), InstallError> {
        ins.subscribe("Probe.Changed", note_handler("handler-b"));
        ins.subscribe(
            "Probe.Everything",
            Arc::new(|_view, _event| {
                vec![CommandRequest::new("probe.note", Origin::Event)
                    .with_params(json!({"text": "from-event"}))]
            }),
        );
        Ok(())
    }
}

fn kernel() -> TestKernel {
    TestKernel::builder()
        .feature(ProbeFeature)
        .feature(SecondFeature)
        .build()
        .unwrap()
}

fn probe(k: &TestKernel) -> Probe {
    k.kernel.view().slice::<Probe>().unwrap().clone()
}

fn run_ok(k: &mut TestKernel, id: &str, params: Value) -> Value {
    k.run(id, params).unwrap()
}

fn start_job(k: &mut TestKernel, params: Value) {
    k.kernel
        .dispatch(CommandRequest::new("probe.start_job", Origin::Ui).with_params(params))
        .unwrap();
}

// ---------------- I1: every store change happens inside a command ----------------

#[test]
fn i1_a_command_changes_the_store_and_each_committed_command_is_one_version() {
    let mut k = kernel();
    assert_eq!(k.kernel.view().version(), 0);
    assert_eq!(run_ok(&mut k, "probe.inc", json!({"by": 5})), json!(5));
    assert_eq!(probe(&k).value, 5);
    // inc (1) + the two handler notes it caused (2).
    assert_eq!(k.kernel.view().version(), 3);
}

#[test]
fn i1_a_failed_command_does_not_move_the_version() {
    let mut k = kernel();
    let before = k.kernel.view().version();
    assert!(k.run("probe.fail_after_changes", Value::Null).is_err());
    assert_eq!(k.kernel.view().version(), before);
}

// ---------------- I2: a failed command leaves state, events, jobs and effects unchanged ----------------

#[test]
fn i2_a_failing_command_leaves_slices_sessions_events_jobs_effects_and_follow_ups_unchanged() {
    let mut k = kernel();
    run_ok(&mut k, "probe.inc", json!({"by": 1}));
    let before = probe(&k);
    let sessions_before = k.kernel.sessions();
    let stats_before = k.kernel.job_stats();
    let version_before = k.kernel.view().version();
    let runs = Arc::clone(&before.effect_runs);

    let error = k.run("probe.fail_after_changes", Value::Null).unwrap_err();
    assert_eq!(
        error,
        CommandError::Failed {
            key: "probe.failed".into(),
            detail: "boom".into()
        }
    );

    let after = probe(&k);
    assert_eq!(after.value, before.value, "slice change must be undone");
    assert_eq!(
        after.log, before.log,
        "no event handler may have run (their notes would be in the log)"
    );
    assert_eq!(
        k.kernel.sessions(),
        sessions_before,
        "a session created by the failed command must be gone"
    );
    assert_eq!(k.kernel.view().active_session(), None);
    assert_eq!(runs.load(Ordering::SeqCst), 0, "the effect must not run");
    assert_eq!(k.kernel.job_stats(), stats_before, "the job must not start");
    assert_eq!(k.kernel.view().version(), version_before);
    // The follow-up (`probe.inc by 5`) was dropped too: the value is still 1.
    assert_eq!(after.value, 1);
}

#[test]
fn i2_a_command_that_closes_a_session_and_then_fails_keeps_the_session() {
    let mut k = kernel();
    let id = run_ok(&mut k, "probe.open_doc", Value::Null).as_u64().unwrap();
    run_ok(&mut k, "probe.set_doc", json!({"text": "keep me"}));
    assert!(k.run("probe.close_then_fail", json!(id)).is_err());
    assert!(k.kernel.view().has_session(SessionId(id)));
    assert_eq!(
        k.kernel.view().session::<Doc>(SessionId(id)).unwrap().text,
        "keep me"
    );
    assert_eq!(k.kernel.view().active_session(), Some(SessionId(id)));
}

// ---------------- I3: every entry point goes through the same pipeline and policy ----------------

#[test]
fn i3_the_ui_may_run_a_ui_only_command() {
    let mut k = kernel();
    run_ok(&mut k, "probe.ui_only", Value::Null);
    assert!(probe(&k).log.contains(&"ui_only ran".to_owned()));
}

#[test]
fn i3_every_other_origin_is_forbidden_from_a_ui_only_command() {
    let mut k = kernel();
    for origin in [
        Origin::Shortcut,
        Origin::Menu,
        Origin::Launch,
        Origin::Watch,
        Origin::Timer,
        Origin::Askpass,
        Origin::Control,
        Origin::Job,
        Origin::Event,
    ] {
        let result = k.run_as(origin, "probe.ui_only", Value::Null);
        assert_eq!(result, Err(CommandError::Forbidden), "{origin:?}");
    }
    assert!(!probe(&k).log.contains(&"ui_only ran".to_owned()));
}

#[test]
fn i3_a_request_posted_to_the_inbox_by_a_platform_thread_meets_the_same_policy() {
    let mut k = kernel();
    let inbox = k.kernel.inbox();
    std::thread::spawn(move || inbox.post(CommandRequest::new("probe.ui_only", Origin::Watch)))
        .join()
        .unwrap();
    assert!(k.settle());
    assert!(k
        .kernel
        .follow_up_errors()
        .iter()
        .any(|(id, e)| id == "probe.ui_only" && *e == CommandError::Forbidden));
    assert!(!probe(&k).log.contains(&"ui_only ran".to_owned()));
}

#[test]
fn i3_a_due_timer_meets_the_same_policy() {
    let mut k = kernel();
    // Even a request that claims to be from the UI runs as `Timer` when a timer fires it.
    k.kernel.schedule_after(
        Duration::from_millis(100),
        CommandRequest::new("probe.ui_only", Origin::Ui),
    );
    k.clock.advance(100);
    assert!(k.settle());
    assert!(k
        .kernel
        .follow_up_errors()
        .iter()
        .any(|(id, e)| id == "probe.ui_only" && *e == CommandError::Forbidden));
    assert!(!probe(&k).log.contains(&"ui_only ran".to_owned()));
}

#[test]
fn i3_a_job_completion_meets_the_same_policy_and_runs_with_origin_job() {
    let mut k = kernel();
    run_ok(&mut k, "probe.job_to_ui_only", Value::Null);
    assert!(k
        .kernel
        .follow_up_errors()
        .iter()
        .any(|(id, e)| id == "probe.ui_only" && *e == CommandError::Forbidden));
    assert!(!probe(&k).log.contains(&"ui_only ran".to_owned()));
}

#[test]
fn i3_enabled_gating_applies_to_the_ui_path_and_to_handler_commands() {
    let mut k = kernel();
    run_ok(&mut k, "probe.inc", json!({"by": -1}));
    match k.run("probe.gated", Value::Null) {
        Err(CommandError::Disabled(m)) => assert_eq!(m.key, "probe.gated.disabled"),
        other => panic!("expected Disabled, got {other:?}"),
    }
    // The same gate applies to a request that comes from a handler or job.
    let result = k.run_as(Origin::Event, "probe.gated", Value::Null);
    assert!(matches!(result, Err(CommandError::Disabled(_))), "{result:?}");
    assert!(!probe(&k).log.contains(&"gated ran".to_owned()));
    run_ok(&mut k, "probe.inc", json!({"by": 5}));
    run_ok(&mut k, "probe.gated", Value::Null);
    assert!(probe(&k).log.contains(&"gated ran".to_owned()));
}

#[test]
fn i3_an_event_handler_cannot_claim_to_be_the_ui() {
    // A handler answers `Probe.Changed` with a request that claims `Ui`; the kernel runs it as `Event`.
    struct Claimer;
    impl Feature for Claimer {
        fn id(&self) -> &'static str {
            "claimer"
        }
        fn kind(&self) -> FeatureKind {
            FeatureKind::Domain
        }
        fn install(&self, ins: &mut Installer<'_>) -> Result<(), InstallError> {
            ins.subscribe(
                "Probe.Changed",
                Arc::new(|_v, _e| vec![CommandRequest::new("probe.ui_only", Origin::Ui)]),
            );
            Ok(())
        }
    }
    let mut k = TestKernel::builder()
        .feature(ProbeFeature)
        .feature(Claimer)
        .build()
        .unwrap();
    run_ok(&mut k, "probe.inc", json!({"by": 1}));
    assert!(k
        .kernel
        .follow_up_errors()
        .iter()
        .any(|(id, e)| id == "probe.ui_only" && *e == CommandError::Forbidden));
    assert!(!probe(&k).log.contains(&"ui_only ran".to_owned()));
}

// ---------------- I6: no command blocks the dispatcher ----------------

#[test]
fn i6_dispatching_a_command_that_requests_a_slow_job_returns_before_the_job_ends() {
    let mut k = kernel();
    let started = Instant::now();
    start_job(&mut k, json!({"sleep_ms": 400, "tag": "slow", "key": null}));
    assert!(
        started.elapsed() < Duration::from_millis(200),
        "dispatch waited for the job: {:?}",
        started.elapsed()
    );
    assert_eq!(k.kernel.pending_jobs(), 1);
    assert!(k.settle());
    assert!(probe(&k).log.contains(&"done:slow".to_owned()));
}

// ---------------- I8: git runs only through the GitRunner a job is given, as argv ----------------

#[test]
fn i8_a_job_runs_git_through_the_runner_and_the_argv_reaches_it_verbatim() {
    let mut k = kernel();
    run_ok(&mut k, "probe.git_job", Value::Null);
    let calls = k.runner.calls();
    assert_eq!(
        calls,
        vec![vec![
            "check-ref-format".to_owned(),
            "--branch".to_owned(),
            "ok;name".to_owned()
        ]]
    );
    // Real git answered; `;` was not treated as a shell separator (exit 0 and a note recorded).
    assert!(
        probe(&k).log.contains(&"git-exit:0".to_owned()),
        "{:?}",
        probe(&k).log
    );
}

// ---------------- I9: every job ends exactly once; outdated completions are discarded ----------------

#[test]
fn i9_the_latest_job_of_a_key_wins_and_the_replaced_one_is_cancelled_and_dropped() {
    let mut k = kernel();
    start_job(
        &mut k,
        json!({"key": "revisions/r1", "sleep_ms": 2000, "tag": "old"}),
    );
    start_job(
        &mut k,
        json!({"key": "revisions/r1", "sleep_ms": 10, "tag": "new"}),
    );
    assert!(k.settle());
    let log = probe(&k).log;
    assert!(log.contains(&"done:new".to_owned()), "{log:?}");
    assert!(
        !log.contains(&"done:old".to_owned()),
        "an outdated completion must be dropped: {log:?}"
    );
    let stats = k.kernel.job_stats();
    assert_eq!(stats.spawned, 2);
    assert_eq!(stats.completed, 1);
    assert_eq!(stats.cancelled + stats.discarded, 1);
    assert_eq!(
        stats.ended(),
        stats.spawned,
        "every job ends exactly once: {stats:?}"
    );
    assert_eq!(k.kernel.pending_jobs(), 0);
}

#[test]
fn i9_jobs_without_a_key_all_complete() {
    let mut k = kernel();
    for tag in ["a", "b", "c"] {
        start_job(&mut k, json!({"sleep_ms": 5, "tag": tag, "key": null}));
    }
    assert!(k.settle());
    let log = probe(&k).log;
    for tag in ["a", "b", "c"] {
        assert!(log.contains(&format!("done:{tag}")), "{log:?}");
    }
    assert_eq!(k.kernel.job_stats().completed, 3);
}

#[test]
fn i9_different_keys_do_not_replace_each_other() {
    let mut k = kernel();
    start_job(&mut k, json!({"key": "k1", "sleep_ms": 20, "tag": "one"}));
    start_job(&mut k, json!({"key": "k2", "sleep_ms": 20, "tag": "two"}));
    assert!(k.settle());
    let log = probe(&k).log;
    assert!(
        log.contains(&"done:one".to_owned()) && log.contains(&"done:two".to_owned()),
        "{log:?}"
    );
}

#[test]
fn i9_a_panicking_job_ends_once_as_failed_and_the_kernel_keeps_working() {
    let mut k = kernel();
    start_job(
        &mut k,
        json!({"sleep_ms": 1, "tag": "boom", "panic": true, "key": null}),
    );
    assert!(k.settle());
    let stats = k.kernel.job_stats();
    assert_eq!((stats.spawned, stats.failed, stats.completed), (1, 1, 0));
    assert!(!probe(&k).log.contains(&"done:boom".to_owned()));
    assert_eq!(run_ok(&mut k, "probe.inc", json!({"by": 2})), json!(2));
}

#[test]
fn i9_cancel_all_jobs_cancels_running_work_and_each_job_still_ends_once() {
    let mut k = kernel();
    start_job(&mut k, json!({"key": "x", "sleep_ms": 5000, "tag": "long"}));
    k.kernel.cancel_all_jobs();
    assert!(k.settle());
    let stats = k.kernel.job_stats();
    assert_eq!(stats.ended(), stats.spawned, "{stats:?}");
    assert!(stats.cancelled + stats.discarded >= 1, "{stats:?}");
    assert!(!probe(&k).log.contains(&"done:long".to_owned()));
}

#[test]
fn i9_the_progress_cell_of_a_keyed_job_is_readable_while_it_runs_and_forgotten_after() {
    let mut k = kernel();
    start_job(&mut k, json!({"key": "p", "sleep_ms": 100, "tag": "p"}));
    let cell = k.kernel.job_progress(&JobKey::new("p")).unwrap();
    cell.set_permille(2000);
    assert_eq!(cell.permille(), 1000, "values above 1000 are clamped");
    assert!(k.settle());
    assert!(
        k.kernel.job_progress(&JobKey::new("p")).is_none(),
        "a finished job's key is forgotten"
    );
}

// ---------------- pipeline steps ----------------

#[test]
fn pipeline_an_unknown_command_is_refused() {
    let mut k = kernel();
    assert_eq!(
        k.run("no.such", Value::Null),
        Err(CommandError::Unknown("no.such".into()))
    );
}

#[test]
fn pipeline_parameters_that_do_not_decode_are_refused_and_nothing_runs() {
    let mut k = kernel();
    assert!(matches!(
        k.run("probe.inc", json!({"by": "five"})),
        Err(CommandError::InvalidParams(_))
    ));
    assert!(matches!(
        k.run("probe.inc", Value::Null),
        Err(CommandError::InvalidParams(_))
    ));
    assert_eq!(probe(&k).value, 0);
}

#[test]
fn pipeline_a_repo_scoped_command_without_a_repository_is_disabled_with_a_catalogue_key() {
    let mut k = kernel();
    match k.run("probe.set_doc", json!({"text": "x"})) {
        Err(CommandError::Disabled(m)) => {
            assert_eq!(m.key, "error.noRepository");
            assert!(!k.kernel.i18n().is_missing(&m));
        }
        other => panic!("expected Disabled, got {other:?}"),
    }
}

#[test]
fn pipeline_sessions_open_close_and_the_active_one_follows() {
    let mut k = kernel();
    let a = run_ok(&mut k, "probe.open_doc", Value::Null).as_u64().unwrap();
    let b = run_ok(&mut k, "probe.open_doc", Value::Null).as_u64().unwrap();
    assert_ne!(a, b);
    assert_eq!(k.kernel.view().active_session(), Some(SessionId(b)));
    run_ok(&mut k, "probe.set_doc", json!({"text": "in b"}));
    // A request may target another session explicitly.
    k.kernel
        .dispatch(
            CommandRequest::new("probe.set_doc", Origin::Ui)
                .with_params(json!({"text": "in a"}))
                .on_repo(SessionId(a)),
        )
        .unwrap();
    assert_eq!(k.kernel.view().session::<Doc>(SessionId(a)).unwrap().text, "in a");
    assert_eq!(k.kernel.view().session::<Doc>(SessionId(b)).unwrap().text, "in b");
    assert_eq!(run_ok(&mut k, "probe.close_doc", json!(b)), json!(true));
    assert_eq!(k.kernel.view().active_session(), None);
    assert_eq!(run_ok(&mut k, "probe.close_doc", json!(b)), json!(false));
    assert!(k.kernel.view().session::<Doc>(SessionId(b)).is_none());
}

#[test]
fn pipeline_events_reach_handlers_in_install_order_after_the_commit() {
    let mut k = kernel();
    run_ok(&mut k, "probe.inc", json!({"by": 7}));
    assert_eq!(
        probe(&k).log,
        vec!["handler-a:7".to_owned(), "handler-b:7".to_owned()]
    );
}

#[test]
fn pipeline_effects_run_after_the_commit_and_their_follow_up_is_a_command() {
    let mut k = kernel();
    run_ok(&mut k, "probe.everything", Value::Null);
    let p = probe(&k);
    assert_eq!(p.effect_runs.load(Ordering::SeqCst), 1);
    // Pipeline order (ARCHITECTURE section 6): effects, then events, then the command's own follow-ups; each once.
    assert_eq!(
        p.log,
        vec![
            "effect-done".to_owned(),
            "from-event".to_owned(),
            "follow-up".to_owned()
        ]
    );
}

#[test]
fn pipeline_a_follow_up_loop_is_stopped_and_reported() {
    let mut k = kernel();
    assert!(k.run("probe.loop", Value::Null).is_ok());
    assert!(k
        .kernel
        .follow_up_errors()
        .iter()
        .any(|(_, e)| matches!(e, CommandError::Internal(m) if m.contains("too long"))));
    // The kernel still works afterwards.
    assert_eq!(run_ok(&mut k, "probe.inc", json!({"by": 1})), json!(1));
}

#[test]
fn pipeline_the_command_list_and_metadata_are_available_for_menus_and_hotkeys() {
    let k = kernel();
    let ids: Vec<String> = k.kernel.commands().into_iter().map(|(id, _)| id).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted, "the list is sorted so menus are stable");
    assert!(ids.contains(&"probe.inc".to_owned()));
    assert_eq!(
        k.kernel.command_meta("probe.ui_only").unwrap().origins,
        &[Origin::Ui]
    );
    assert!(k.kernel.command_meta("nope").is_none());
    assert_eq!(k.kernel.contributions("menu").len(), 1);
    assert!(k.kernel.contributions("nothing").is_empty());
}

// ---------------- install ----------------

struct DupCommand;
impl Feature for DupCommand {
    fn id(&self) -> &'static str {
        "dup"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, ins: &mut Installer<'_>) -> Result<(), InstallError> {
        ins.command::<IncCmd>()
    }
}

struct DupSlice;
impl Feature for DupSlice {
    fn id(&self) -> &'static str {
        "dupslice"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, ins: &mut Installer<'_>) -> Result<(), InstallError> {
        ins.slice(Probe::default())
    }
}

#[test]
fn install_a_duplicate_command_id_slice_or_feature_fails() {
    let dup_command = TestKernel::builder()
        .feature(ProbeFeature)
        .feature(DupCommand)
        .build()
        .err();
    assert!(matches!(dup_command, Some(InstallError::DuplicateCommand(id)) if id == "probe.inc"));
    let dup_slice = TestKernel::builder()
        .feature(ProbeFeature)
        .feature(DupSlice)
        .build()
        .err();
    assert!(matches!(dup_slice, Some(InstallError::DuplicateSlice(_))));
    let dup_feature = TestKernel::builder()
        .feature(ProbeFeature)
        .feature(ProbeFeature)
        .build()
        .err();
    assert!(matches!(dup_feature, Some(InstallError::DuplicateFeature(id)) if id == "probe"));
}

// ---------------- scheduler ----------------

fn note(text: &str) -> CommandRequest {
    CommandRequest::new("probe.note", Origin::Timer).with_params(json!({ "text": text }))
}

#[test]
fn scheduler_a_timer_fires_only_when_the_fake_clock_reaches_it() {
    let mut k = kernel();
    k.kernel.schedule_after(Duration::from_secs(30), note("tick"));
    assert_eq!(k.kernel.timer_count(), 1);
    k.clock.advance(29_999);
    assert!(k.settle());
    assert!(probe(&k).log.is_empty());
    k.clock.advance(1);
    assert!(k.settle());
    assert_eq!(probe(&k).log, vec!["tick".to_owned()]);
    assert_eq!(
        k.kernel.timer_count(),
        0,
        "a one-shot timer is gone once it fired"
    );
}

#[test]
fn scheduler_a_periodic_timer_repeats_and_can_be_cancelled() {
    let mut k = kernel();
    let id = k.kernel.schedule_every(Duration::from_secs(60), note("p"));
    for _ in 0..3 {
        k.clock.advance(60_000);
        assert!(k.settle());
    }
    assert_eq!(probe(&k).log.len(), 3);
    assert!(k.kernel.cancel_timer(id));
    assert!(!k.kernel.cancel_timer(id));
    k.clock.advance(120_000);
    assert!(k.settle());
    assert_eq!(probe(&k).log.len(), 3);
}

#[test]
fn scheduler_reports_when_it_is_next_due_so_an_idle_app_can_sleep() {
    let mut k = kernel();
    assert_eq!(k.kernel.next_timer_due_ms(), None);
    let now = k.kernel.now_ms();
    k.kernel.schedule_after(Duration::from_secs(5), note("x"));
    k.kernel.schedule_after(Duration::from_secs(2), note("y"));
    assert_eq!(k.kernel.next_timer_due_ms(), Some(now + 2000));
}

#[test]
fn scheduler_due_timers_run_earliest_first() {
    let mut k = kernel();
    k.kernel.schedule_after(Duration::from_secs(5), note("late"));
    k.kernel.schedule_after(Duration::from_secs(1), note("early"));
    k.clock.advance(10_000);
    assert!(k.settle());
    assert_eq!(probe(&k).log, vec!["early".to_owned(), "late".to_owned()]);
}

fn timer(k: &mut TestKernel, action: &str, key: &str, secs: u64, text: &str) {
    k.run(
        "probe.timer",
        json!({ "action": action, "key": key, "secs": secs, "text": text }),
    )
    .expect("timer command");
}

#[test]
fn scheduler_a_command_can_set_a_timer_that_fires_after_the_delay() {
    let mut k = kernel();
    timer(&mut k, "after", "t", 10, "fired");
    assert_eq!(k.kernel.timer_count(), 1);
    k.clock.advance(9_999);
    assert!(k.settle());
    assert!(probe(&k).log.is_empty());
    k.clock.advance(1);
    assert!(k.settle());
    assert_eq!(probe(&k).log, vec!["fired".to_owned()]);
}

#[test]
fn scheduler_a_command_timer_with_the_same_key_replaces_the_older_one() {
    let mut k = kernel();
    timer(&mut k, "after", "t", 10, "old");
    timer(&mut k, "after", "t", 20, "new");
    assert_eq!(k.kernel.timer_count(), 1);
    k.clock.advance(20_000);
    assert!(k.settle());
    assert_eq!(probe(&k).log, vec!["new".to_owned()]);
}

#[test]
fn scheduler_different_keys_are_independent_and_cancel_by_key() {
    let mut k = kernel();
    timer(&mut k, "after", "a", 5, "a");
    timer(&mut k, "after", "b", 5, "b");
    assert_eq!(k.kernel.timer_count(), 2);
    timer(&mut k, "cancel", "a", 0, "");
    assert_eq!(k.kernel.timer_count(), 1);
    // Cancelling a key that is not waiting changes nothing.
    timer(&mut k, "cancel", "zzz", 0, "");
    assert_eq!(k.kernel.timer_count(), 1);
    k.clock.advance(5_000);
    assert!(k.settle());
    assert_eq!(probe(&k).log, vec!["b".to_owned()]);
}

#[test]
fn scheduler_a_command_can_set_a_periodic_timer_and_cancel_it() {
    let mut k = kernel();
    timer(&mut k, "every", "p", 60, "p");
    for _ in 0..2 {
        k.clock.advance(60_000);
        assert!(k.settle());
    }
    assert_eq!(probe(&k).log.len(), 2);
    timer(&mut k, "cancel", "p", 0, "");
    k.clock.advance(120_000);
    assert!(k.settle());
    assert_eq!(probe(&k).log.len(), 2);
}

#[test]
fn scheduler_a_zero_period_is_clamped_so_it_cannot_spin() {
    let mut k = kernel();
    timer(&mut k, "every", "z", 0, "z");
    let now = k.kernel.now_ms();
    // The first run is one clamped period (1 ms) away, never "already due" forever.
    assert_eq!(k.kernel.next_timer_due_ms(), Some(now + 1));
}

#[test]
fn scheduler_a_key_can_be_reused_after_its_one_shot_fired() {
    let mut k = kernel();
    timer(&mut k, "after", "t", 1, "one");
    k.clock.advance(1_000);
    assert!(k.settle());
    // The fired timer is gone, so cancelling its key must not touch the new timer with a recycled id.
    timer(&mut k, "after", "u", 5, "two");
    timer(&mut k, "cancel", "t", 0, "");
    assert_eq!(k.kernel.timer_count(), 1);
}

#[test]
fn i2_a_failed_command_sets_no_timer() {
    let mut k = kernel();
    let _ = k.run("probe.fail_after_changes", Value::Null);
    assert_eq!(k.kernel.timer_count(), 0);
}

// ---------------- inbox ----------------

#[test]
fn inbox_requests_from_many_threads_all_arrive_and_run_on_the_dispatcher() {
    let mut k = kernel();
    let handles: Vec<_> = (0..8)
        .map(|n| {
            let inbox = k.kernel.inbox();
            std::thread::spawn(move || {
                for i in 0..10 {
                    inbox.post(
                        CommandRequest::new("probe.note", Origin::Watch)
                            .with_params(json!({"text": format!("t{n}-{i}")})),
                    );
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert!(k.settle());
    assert_eq!(probe(&k).log.len(), 80);
}

#[test]
fn inbox_settle_returns_false_when_a_job_does_not_end_in_time() {
    let mut k = kernel();
    start_job(&mut k, json!({"sleep_ms": 600, "tag": "slow", "key": null}));
    assert!(!k.kernel.settle(Duration::from_millis(50)));
    assert!(k.settle());
}

// ---------------- i18n ----------------

#[test]
fn i18n_looks_up_formats_arguments_and_reports_missing_keys() {
    let k = kernel();
    let i18n = k.kernel.i18n();
    assert_eq!(
        i18n.lookup("probe.hello"),
        Some("Hello {name}, you have {count} items")
    );
    let message = Message {
        key: "probe.hello".into(),
        args: vec![
            ("name".into(), MessageArg::Text("Ada".into())),
            ("count".into(), MessageArg::Number(3)),
        ],
    };
    assert_eq!(i18n.format(&message), "Hello Ada, you have 3 items");
    assert!(!i18n.is_missing(&message));
    let unknown = Message::new("no.such.key");
    assert!(i18n.is_missing(&unknown));
    assert_eq!(
        i18n.format(&unknown),
        "no.such.key",
        "a missing key shows the key, never an empty string"
    );
}

/// A post from another thread wakes an idle dispatcher, also through a handle given out before the waker was set.
#[test]
fn a_post_wakes_the_dispatcher() {
    let k = kernel();
    let inbox = k.kernel.inbox();
    let woken = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = std::sync::Arc::clone(&woken);
    k.kernel.wake_with(move || {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    std::thread::spawn(move || inbox.post(CommandRequest::new("no.such", Origin::Event)))
        .join()
        .unwrap();
    assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// The window draws slowly while a job runs (RES-C2), so a finished job has to wake it: its result would show up to a tenth of a second late.
#[test]
fn a_finished_job_wakes_the_window_once_its_result_is_there() {
    let mut k = kernel();
    let (woken, wakes) = std::sync::mpsc::channel();
    let woken = std::sync::Mutex::new(woken);
    k.kernel.wake_with(move || {
        let _ = woken.lock().unwrap().send(());
    });
    start_job(&mut k, json!({"key": "w", "sleep_ms": 1, "tag": "w"}));
    wakes
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the end of the job wakes the window");
    // Woken after the result was posted, not before: one look into the inbox finds it.
    assert_eq!(k.kernel.process_inbox(), 1);
    // A job that panics ends too.
    start_job(
        &mut k,
        json!({"key": null, "sleep_ms": 1, "tag": "boom", "panic": true}),
    );
    wakes
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("a failed job wakes it as well");
}
