//! Feature `operations`: runs every git command that changes a repository or talks to a remote, shows its live
//! progress, can stop it, and announces the result. Ported: $SRC `packages/core/src/services/operation-service.ts`
//! (`execute`, `cancelRunning`, `onProgress`) and the service-map methods `cancelOperations`, `notifyOperation`.
//!
//! Order of one operation (same as `OperationService`, ARCHITECTURE §9.4): before-hooks → git (stderr progress
//! parsed live) → after-hooks (only when git succeeded) → `Operations.Finished` → `RepoChanged{operation}` when the
//! command changes the repository and succeeded (or failed and the caller asked for it: a conflicted merge).
//! The command log entry is written by the logging `GitRunner` underneath (feature `command-log`), so the argv is
//! recorded redacted without this feature knowing about it.
//!
//! DEVIATIONS (for review):
//! 1. Before/after scripts are handed in as ready-to-run hooks (`before`, `after`). Which scripts are bound to
//!    `BeforePush` etc. and their token substitution are known to the `scripts` feature, and features never
//!    reference each other (I4); the caller (command facade / UI, P4) reads `ScriptsState::for_event` and passes the
//!    plan. A `cancels` before-hook that exits non-zero (or cannot start) stops the operation before git runs.
//! 2. `RepoChanged` is requested by id (`status.repoChanged`), not by calling the status feature.
//! 3. `AwaitingUser` is a slice state set and cleared by commands (`operations.awaitUser`, `operations.answered`);
//!    the credential flow that uses it is P3-09.
//! 4. `setBusy` is a window action (shell, P4-04), not here.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use gx_contracts::{CancelToken, Origin, RepoSessionInfo};
use gx_git_commands::operation::Guard as StateGuard;
use gx_git_engine::{CliGitRepository, GitRepository, OperationResultKind, OperationSink};
use gx_git_engine::{ExecuteOptions, GitModule};
use gx_git_model::rules::repo_state_gating::{
    can_abort_operation, can_commit, can_continue_operation, can_start_new_operation,
};
use gx_git_parsers::{find_latest_progress, is_authentication_failure, GitProgress};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobSpec, Pool, SessionId, Slice,
};
use gx_platform::{AskpassSetup, LaunchKind, LaunchRequest, Launcher};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Announced when an operation started (payload `{id, label}`; `repo` = the session).
pub const STARTED_EVENT: &str = "Operations.Started";
/// Announced when an operation ended (payload = [`Finished`]; `repo` = the session).
pub const FINISHED_EVENT: &str = "Operations.Finished";
/// How many finished operations a session remembers (the process window lists them).
pub const FINISHED_KEPT: usize = 50;
/// The command the status feature answers to (a command id is the only thing one feature knows of another).
const REPO_CHANGED_COMMAND: &str = "status.repoChanged";

pub use gx_git_commands::operation::{Guard, Hook, Hooks, OperationSpec, Step};

/// How an operation ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    /// Git exited 0.
    Succeeded,
    /// Git exited non-zero.
    Failed,
    /// Stopped by the user (`operations.cancel`).
    Cancelled,
    /// A cancelling before-hook said no; git never ran.
    Blocked,
}

/// One ended operation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finished {
    /// `op-<n>`.
    pub id: String,
    /// What the user called it ("Push", "Fetch origin").
    pub label: String,
    /// The result.
    pub outcome: Outcome,
    /// Git's exit code (`-1` when git did not run or was killed).
    pub exit_code: i32,
    /// Git's complete stdout.
    pub stdout: String,
    /// Git's complete stderr.
    pub stderr: String,
}

/// What an operation waits for from the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Awaiting {
    /// The operation that waits.
    pub operation: String,
    /// `credential`, `confirm` ...: the dialog the UI draws.
    pub kind: String,
    /// What to show (a host, a question).
    pub detail: String,
}

/// Where a running operation is, shared with the job that runs it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Live {
    /// The latest transfer progress line git printed.
    pub progress: Option<GitProgress>,
    /// `before`, `git` or `after`.
    pub phase: &'static str,
}

/// An operation in flight.
#[derive(Clone)]
pub struct Running {
    /// `op-<n>`.
    pub id: String,
    /// Display name.
    pub label: String,
    cancel: CancelToken,
    live: Arc<Mutex<Live>>,
}

impl Running {
    /// Where it is now.
    pub fn live(&self) -> Live {
        lock(&self.live).clone()
    }
}

/// Per-session state: running and finished operations, and who waits for the person.
#[derive(Clone, Default)]
pub struct OperationsState {
    next: u64,
    running: Vec<Running>,
    finished: VecDeque<Finished>,
    awaiting: Option<Awaiting>,
}

impl Slice for OperationsState {}

impl OperationsState {
    /// Operations in flight, oldest first.
    pub fn running(&self) -> &[Running] {
        &self.running
    }

    /// Ended operations, oldest first (at most [`FINISHED_KEPT`]).
    pub fn finished(&self) -> &VecDeque<Finished> {
        &self.finished
    }

    /// What waits for the person, if anything.
    pub fn awaiting(&self) -> Option<&Awaiting> {
        self.awaiting.as_ref()
    }
}

/// The feature.
pub struct OperationsFeature;

impl Feature for OperationsFeature {
    fn id(&self) -> &'static str {
        "operations"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.session_slice::<OperationsState>()?;
        installer.command::<Start>()?;
        installer.command::<Done>()?;
        installer.command::<Cancel>()?;
        installer.command::<Notify>()?;
        installer.command::<AwaitUser>()?;
        installer.command::<Answered>()?;
        installer.strings(&[
            ("operations.start", "Start an operation"),
            ("operations.invalid", "The git command is empty"),
            ("operations.unknown", "There is no such operation"),
        ]);
        Ok(())
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn session(ctx: &Ctx<'_>) -> Result<SessionId, CommandError> {
    // The kernel refuses a repo-scoped command without a session, so this is a bug, not a user error.
    ctx.repo()
        .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))
}

fn scoped(label: &'static str) -> CommandMeta {
    CommandMeta {
        repo_scoped: true,
        ..CommandMeta::basic(label)
    }
}

/// Asks the status feature to announce `RepoChanged{operation}`.
fn request_repo_changed(ctx: &mut Ctx<'_>, id: SessionId) {
    ctx.enqueue(
        CommandRequest::new(REPO_CHANGED_COMMAND, Origin::Event)
            .on_repo(id)
            .with_params(json!({ "reason": "operation" })),
    );
}

// ---------------------------------------------------------------------------------------------------------------
// start
// ---------------------------------------------------------------------------------------------------------------

/// `operations.start`: queues one operation and answers its id.
struct Start;

impl Command for Start {
    const ID: &'static str = "operations.start";
    type Params = OperationSpec;
    type Output = String;
    fn metadata() -> CommandMeta {
        CommandMeta {
            // Never a watcher, timer, job or askpass: an operation is something a person or a feature decided.
            origins: &[
                Origin::Ui,
                Origin::Shortcut,
                Origin::Menu,
                Origin::Launch,
                Origin::Control,
                Origin::Event,
            ],
            ..scoped("operations.start")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: OperationSpec) -> Result<String, CommandError> {
        let id = session(ctx)?;
        // 1. An empty step would run bare `git`; a first word of `git` is a program name, not a subcommand.
        if p.steps.is_empty()
            || p.steps.iter().any(|step| {
                step.argv
                    .first()
                    .is_none_or(|first| first.is_empty() || first == "git")
            })
        {
            return Err(CommandError::Failed {
                key: "operations.invalid".into(),
                detail: String::new(),
            });
        }
        let cwd = PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
        // 2. Number it and remember it as running, with a token the cancel command and the job share.
        let state = ctx.session_mut::<OperationsState>(id)?;
        state.next += 1;
        let op_id = format!("op-{}", state.next);
        let cancel = CancelToken::new();
        let live = Arc::new(Mutex::new(Live {
            progress: None,
            phase: "before",
        }));
        state.running.push(Running {
            id: op_id.clone(),
            label: p.label.clone(),
            cancel: cancel.clone(),
            live: Arc::clone(&live),
        });
        let job = Pipeline {
            id: op_id.clone(),
            label: p.label.clone(),
            steps: p.steps,
            guard: p.guard,
            notify_on_failure: p.notify_on_failure,
            before: p.hooks.before,
            after: p.hooks.after,
            cancel,
            live,
            cwd,
            session: id,
        };
        ctx.emit(STARTED_EVENT, Some(id), json!({ "id": op_id, "label": p.label }));
        // 4. Many operations may run at once (a fetch while a script runs), so there is no replace-key.
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: None,
            name: "operation",
            run: Box::new(move |env| {
                job.run(
                    env.services.get::<Arc<dyn Launcher>>(),
                    env.services.get::<AskpassSetup>(),
                    env.git,
                )
            }),
        });
        Ok(op_id)
    }
}

/// Everything the job needs, owned (a job gets immutable inputs).
struct Pipeline {
    id: String,
    label: String,
    steps: Vec<Step>,
    guard: Option<StateGuard>,
    notify_on_failure: bool,
    before: Vec<Hook>,
    after: Vec<Hook>,
    cancel: CancelToken,
    live: Arc<Mutex<Live>>,
    cwd: PathBuf,
    session: SessionId,
}

impl Pipeline {
    fn set_phase(&self, phase: &'static str) {
        lock(&self.live).phase = phase;
    }

    /// Runs one hook; `true` when it succeeded (a background one only has to start).
    fn hook_ok(&self, hook: &Hook, launcher: Option<&Arc<dyn Launcher>>) -> bool {
        // 1. No launcher that runs scripts: the script cannot run.
        let Some(launcher) = launcher.filter(|l| l.supports(LaunchKind::Script)) else {
            return false;
        };
        let request = LaunchRequest {
            kind: LaunchKind::Script,
            command: hook.command.clone(),
            args: hook.args.clone(),
            cwd: Some(hook.cwd.as_ref().map_or_else(|| self.cwd.clone(), PathBuf::from)),
        };
        // 2. "Run in background": started on its own thread and not waited for.
        if hook.background {
            let launcher = Arc::clone(launcher);
            std::thread::spawn(move || launcher.launch(&request));
            return true;
        }
        // 3. Exit 0 is success; anything else (or no exit code) is not.
        launcher.launch(&request).exit_code == Some(0)
    }

    /// Whether the person lets this hook run: always, unless it asks. Nobody to ask is a no.
    fn hook_confirmed(&self, hook: &Hook, askpass: Option<&AskpassSetup>) -> bool {
        if !hook.ask {
            return true;
        }
        let question = format!("Do you want to execute '{}'?", hook.name);
        askpass.is_some_and(|setup| {
            setup.broker.confirm(self.session.0, &self.id, &question, &|| {
                self.cancel.is_cancelled()
            })
        })
    }

    fn run(
        self,
        launcher: Option<Arc<dyn Launcher>>,
        askpass: Option<AskpassSetup>,
        git: &Arc<dyn gx_contracts::GitRunner>,
    ) -> CommandRequest {
        let finished = |outcome: Outcome, exit_code: i32, stdout: String, stderr: String| Finished {
            id: self.id.clone(),
            label: self.label.clone(),
            outcome,
            exit_code,
            stdout,
            stderr,
        };
        // 1. Before-hooks, in order; the first that says no ends the operation before git runs.
        for hook in &self.before {
            if self.cancel.is_cancelled() {
                return self.done(
                    finished(Outcome::Cancelled, -1, String::new(), String::new()),
                    false,
                );
            }
            // A "no" to the question ends the operation quietly; a script that may stop it and fails blocks it, in words.
            if !self.hook_confirmed(hook, askpass.as_ref()) {
                return self.done(
                    finished(Outcome::Cancelled, -1, String::new(), String::new()),
                    false,
                );
            }
            if !self.hook_ok(hook, launcher.as_ref()) && hook.cancels {
                let why = format!("The script '{}' stopped the operation.", hook.name);
                return self.done(finished(Outcome::Blocked, -1, String::new(), why), false);
            }
        }
        if self.cancel.is_cancelled() {
            return self.done(
                finished(Outcome::Cancelled, -1, String::new(), String::new()),
                false,
            );
        }
        // 2. A state rule (no commit during a conflict, no new operation during a rebase) is read from git now,
        //    not from what the screen showed a moment ago.
        let repository = CliGitRepository::new(Arc::clone(git), self.cwd.clone());
        if let Some(refusal) = self.refused(git) {
            return self.done(finished(Outcome::Blocked, -1, String::new(), refusal), false);
        }
        // 3. Steps in order; the first that does not succeed ends the operation with its own result.
        self.set_phase("git");
        let any_dirty = self.steps.iter().any(|s| s.when_dirty);
        let dirty = any_dirty && self.has_local_changes(git);
        let mut last = (Outcome::Succeeded, 0, String::new(), String::new());
        // `true` once a step that changes the repository succeeded: that change must be announced even if a later step fails.
        let mut changed = false;
        // Steps that ran (or tried to): the ones a failure may have to undo.
        let mut ran = 0;
        for (index, step) in self.steps.iter().enumerate() {
            if step.when_dirty && !dirty {
                continue;
            }
            // The step that fails (or is stopped before it starts) is not undone: it did not complete.
            ran = index;
            if self.cancel.is_cancelled() {
                last = (Outcome::Cancelled, -1, String::new(), String::new());
                break;
            }
            let command = step.command();
            let live = Arc::clone(&self.live);
            let on_progress: gx_git_engine::execution::StderrSink = Arc::new(move |text: &str| {
                // 3a. A chunk may hold several redraws; only the latest line matters, and a chunk without one changes nothing.
                if let Some(progress) = find_latest_progress(text.as_bytes()) {
                    lock(&live).progress = Some(progress);
                }
            });
            // 3a2. A step that talks to a remote gets an askpass helper, so a password prompt reaches the person instead
            //      of failing; the session lives only as long as this step. Without a setup git simply cannot prompt.
            let bridge = askpass
                .as_ref()
                .filter(|_| step.accesses_remote)
                .and_then(|setup| self.start_bridge(setup));
            let result = repository.execute(
                &command,
                OperationSink {
                    on_output: None,
                    on_progress: Some(on_progress),
                    stdin: step.stdin.as_ref().map(|text| Arc::from(text.as_bytes())),
                    env: bridge
                        .as_ref()
                        .map(|session| session.env().iter().map(|(k, v)| (k.into(), v.into())).collect())
                        .unwrap_or_default(),
                },
                &self.cancel,
            );
            // 3a3. The step is over: stop the bridge and drop a prompt nobody answered.
            drop(bridge);
            if let Some(setup) = &askpass {
                // A sign-in the server refused forgets the saved answer it used, before `cancel` drops the note of it.
                if result
                    .as_ref()
                    .is_ok_and(|r| is_authentication_failure(&r.stderr))
                {
                    setup.broker.forget_saved(self.session.0, &self.id);
                }
                setup.broker.cancel(self.session.0, &self.id);
            }
            last = match result {
                Ok(r) => (
                    match r.kind {
                        OperationResultKind::Succeeded => Outcome::Succeeded,
                        OperationResultKind::Failed => Outcome::Failed,
                        OperationResultKind::Cancelled => Outcome::Cancelled,
                    },
                    r.exit_code,
                    r.stdout,
                    r.stderr,
                ),
                // 3b. Git could not run at all (not installed, folder gone): a failure the person can read.
                Err(error) => (Outcome::Failed, -1, String::new(), error.to_string()),
            };
            if last.0 != Outcome::Succeeded {
                break;
            }
            changed |= step.changes_repo_state;
        }
        // 3c. A step that did not succeed puts back what earlier steps took away (a stash pop after a failed or
        //     stopped checkout), newest first. It runs with a fresh token: a stop must not stop the rescue.
        if last.0 != Outcome::Succeeded {
            for step in self.steps.iter().take(ran).rev() {
                let Some(argv) = &step.undo else { continue };
                if step.when_dirty && !dirty {
                    continue;
                }
                let undo = Step {
                    argv: argv.clone(),
                    changes_repo_state: true,
                    ..Step::default()
                };
                let _ = repository.execute(&undo.command(), OperationSink::default(), &CancelToken::new());
                changed = true;
            }
        }
        let (outcome, exit_code, stdout, stderr) = last;
        // 4. After-hooks run only when every step succeeded; their answer cannot undo it.
        if outcome == Outcome::Succeeded {
            self.set_phase("after");
            // The first that is declined or fails ends the rest, as the original does; git's result stands.
            for hook in &self.after {
                if !self.hook_confirmed(hook, askpass.as_ref()) || !self.hook_ok(hook, launcher.as_ref()) {
                    break;
                }
            }
        }
        // 5. `RepoChanged` goes out when something changed (a step that changes the repository succeeded), or when
        //    the last step failed and the caller asked (a conflict). A stop announces only what already changed.
        let notify = changed
            || (outcome == Outcome::Failed
                && self.notify_on_failure
                && self.steps.iter().any(|s| s.changes_repo_state));
        self.done(finished(outcome, exit_code, stdout, stderr), notify)
    }

    /// Starts the askpass bridge for one step; prompts go to the broker under this operation's id.
    fn start_bridge(&self, setup: &AskpassSetup) -> Option<gx_platform::AskpassSession> {
        let broker = Arc::clone(&setup.broker);
        let (scope, operation, cancel) = (self.session.0, self.id.clone(), self.cancel.clone());
        gx_platform::start_askpass_session(
            &setup.executable,
            Arc::new(move |prompt: &str| broker.prompt(scope, &operation, prompt, &|| cancel.is_cancelled())),
        )
        // A bridge that cannot start (no loopback socket) only means no prompting: git fails as it would headless.
        .ok()
    }

    /// The reason the state rule says no, if it does.
    fn refused(&self, git: &Arc<dyn gx_contracts::GitRunner>) -> Option<String> {
        let guard = self.guard?;
        let module = GitModule::new(Arc::clone(git), self.cwd.clone());
        let state = match module.get_state() {
            Ok(state) => state,
            Err(error) => return Some(error.to_string()),
        };
        match guard {
            StateGuard::CanCommit if !can_commit(state) => {
                Some("cannot commit: unresolved merge conflicts".into())
            }
            StateGuard::CanStartOperation if !can_start_new_operation(state) => {
                Some(format!("another operation is in progress ({state:?})"))
            }
            StateGuard::CanContinue if !can_continue_operation(state) => {
                Some("nothing to continue: no operation is in progress".into())
            }
            StateGuard::CanAbort if !can_abort_operation(state) => {
                Some("nothing to abort: no operation is in progress".into())
            }
            _ => None,
        }
    }

    /// Whether tracked files have local changes (untracked files are not stashed by default, so they do not count).
    fn has_local_changes(&self, git: &Arc<dyn gx_contracts::GitRunner>) -> bool {
        let module = GitModule::new(Arc::clone(git), self.cwd.clone());
        let command = gx_git_commands::read_command(
            // Why `--ignore-submodules=all`: `git stash push` saves no submodule change. Counting one would skip nothing in the push and
            // then pop an older stash of the person's.
            [
                "status",
                "--porcelain",
                "--untracked-files=no",
                "--ignore-submodules=all",
            ]
            .map(String::from)
            .to_vec(),
        );
        // A status that cannot be read counts as dirty: stashing nothing is harmless, skipping a needed stash is not.
        module
            .execute(&command, &ExecuteOptions::default())
            .map_or(true, |r| !r.stdout.is_empty())
    }

    fn done(&self, finished: Finished, notify: bool) -> CommandRequest {
        CommandRequest::new(Done::ID, Origin::Job)
            .on_repo(self.session)
            .with_params(json!({ "finished": finished, "notify": notify }))
    }
}

// ---------------------------------------------------------------------------------------------------------------
// done / cancel / notify / awaiting
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct DoneParams {
    finished: Finished,
    notify: bool,
}

/// `operations.done`: the job's answer (only a job sends it).
struct Done;

impl Command for Done {
    const ID: &'static str = "operations.done";
    type Params = DoneParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..scoped("operations.done")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: DoneParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<OperationsState>(id)?;
        // 1. It is no longer running, and nothing waits for the person on its behalf.
        state.running.retain(|r| r.id != p.finished.id);
        if state
            .awaiting
            .as_ref()
            .is_some_and(|a| a.operation == p.finished.id)
        {
            state.awaiting = None;
        }
        // 2. Remember it; the oldest falls off past the limit.
        state.finished.push_back(p.finished.clone());
        while state.finished.len() > FINISHED_KEPT {
            state.finished.pop_front();
        }
        // 3. Say so, then announce the change the operation made.
        ctx.emit(
            FINISHED_EVENT,
            Some(id),
            serde_json::to_value(&p.finished).unwrap_or(Value::Null),
        );
        if p.notify {
            request_repo_changed(ctx, id);
        }
        Ok(())
    }
}

/// `operations.cancel` (`cancelOperations`): stops every running operation of this session; answers how many.
struct Cancel;

impl Command for Cancel {
    const ID: &'static str = "operations.cancel";
    type Params = ();
    type Output = u32;
    fn metadata() -> CommandMeta {
        scoped("operations.cancel")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<u32, CommandError> {
        let id = session(ctx)?;
        // 1. Cancelling kills the git process tree (the runner polls the token); each job then ends as `Cancelled`.
        let running = &ctx.session::<OperationsState>(id)?.running;
        let mut count = 0_u32;
        for operation in running {
            operation.cancel.cancel();
            count += 1;
        }
        Ok(count)
    }
}

/// `operations.notify` (`notifyOperation`): something outside the pipeline changed the repository (a tool the
/// person started); announce it as an operation.
struct Notify;

impl Command for Notify {
    const ID: &'static str = "operations.notify";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("operations.notify")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        request_repo_changed(ctx, id);
        Ok(())
    }
}

/// `operations.awaitUser`: a running operation needs the person (a credential, a confirmation).
struct AwaitUser;

impl Command for AwaitUser {
    const ID: &'static str = "operations.awaitUser";
    type Params = Awaiting;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Askpass, Origin::Event, Origin::Job],
            ..scoped("operations.awaitUser")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: Awaiting) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<OperationsState>(id)?;
        // 1. Only a running operation can wait.
        if !state.running.iter().any(|r| r.id == p.operation) {
            return Err(CommandError::Failed {
                key: "operations.unknown".into(),
                detail: p.operation,
            });
        }
        state.awaiting = Some(p);
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct AnsweredParams {
    operation: String,
}

/// `operations.answered`: the person answered (or gave up); the operation no longer waits.
struct Answered;

impl Command for Answered {
    const ID: &'static str = "operations.answered";
    type Params = AnsweredParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("operations.answered")
    }
    fn run(ctx: &mut Ctx<'_>, p: AnsweredParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<OperationsState>(id)?;
        // 1. Clearing is only for the operation that waits; another one's prompt stays.
        if state
            .awaiting
            .as_ref()
            .is_some_and(|a| a.operation == p.operation)
        {
            state.awaiting = None;
        }
        Ok(())
    }
}
