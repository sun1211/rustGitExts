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
use gx_git_commands::{GitCommand, GitCommandKind};
use gx_git_engine::{CliGitRepository, GitRepository, OperationResultKind, OperationSink};
use gx_git_parsers::{find_latest_progress, GitProgress};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobSpec, Pool, SessionId, Slice,
};
use gx_platform::{LaunchKind, LaunchRequest, Launcher};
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

/// A script to run around git, ready to start (no tokens left to substitute).
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Hook {
    /// Program.
    pub command: String,
    /// Arguments (argv, never a shell line).
    #[serde(default)]
    pub args: Vec<String>,
    /// Working folder; the repository when absent.
    #[serde(default)]
    pub cwd: Option<String>,
    /// A `Before*` script that may stop the operation: a non-zero exit (or a start failure) does.
    #[serde(default)]
    pub cancels: bool,
}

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

/// What `operations.start` takes.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartParams {
    label: String,
    /// Built by the owning feature from `libs/git-commands`; no `git` at index 0.
    argv: Vec<String>,
    #[serde(default)]
    accesses_remote: bool,
    #[serde(default)]
    changes_repo_state: bool,
    /// Announce `RepoChanged` also when git failed (merge, rebase, cherry-pick, revert, am: a conflict is a change).
    #[serde(default)]
    notify_on_failure: bool,
    #[serde(default)]
    before: Vec<Hook>,
    #[serde(default)]
    after: Vec<Hook>,
}

/// `operations.start`: queues one operation and answers its id.
struct Start;

impl Command for Start {
    const ID: &'static str = "operations.start";
    type Params = StartParams;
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
    fn run(ctx: &mut Ctx<'_>, p: StartParams) -> Result<String, CommandError> {
        let id = session(ctx)?;
        // 1. An empty argv would run bare `git`; a first word that is not a subcommand is a program name or an option.
        if p.argv
            .first()
            .is_none_or(|first| first.is_empty() || first == "git")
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
        // 3. The kind follows the two flags the way `libs/git-commands` builds it: remote wins over mutate.
        let kind = if p.accesses_remote {
            GitCommandKind::Remote
        } else if p.changes_repo_state {
            GitCommandKind::Mutate
        } else {
            GitCommandKind::Read
        };
        let command = GitCommand {
            argv: p.argv,
            accesses_remote: p.accesses_remote,
            changes_repo_state: p.changes_repo_state,
            kind,
        };
        let job = Pipeline {
            id: op_id.clone(),
            label: p.label.clone(),
            command,
            notify_on_failure: p.notify_on_failure,
            before: p.before,
            after: p.after,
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
            run: Box::new(move |env| job.run(env.services.get::<Arc<dyn Launcher>>(), env.git)),
        });
        Ok(op_id)
    }
}

/// Everything the job needs, owned (a job gets immutable inputs).
struct Pipeline {
    id: String,
    label: String,
    command: GitCommand,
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

    /// Runs one hook; `true` when it let the operation go on. Only a `cancels` hook can say no.
    fn hook_allows(&self, hook: &Hook, launcher: Option<&Arc<dyn Launcher>>) -> bool {
        // 1. No launcher that runs scripts: the script cannot run, which only matters to a cancelling one.
        let exit = launcher.filter(|l| l.supports(LaunchKind::Script)).and_then(|l| {
            l.launch(&LaunchRequest {
                kind: LaunchKind::Script,
                command: hook.command.clone(),
                args: hook.args.clone(),
                cwd: Some(hook.cwd.as_ref().map_or_else(|| self.cwd.clone(), PathBuf::from)),
            })
            .exit_code
        });
        // 2. Exit 0 lets it go on; anything else (or no exit code) stops it only when the hook may cancel.
        exit == Some(0) || !hook.cancels
    }

    fn run(
        self,
        launcher: Option<Arc<dyn Launcher>>,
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
            if !self.hook_allows(hook, launcher.as_ref()) {
                return self.done(
                    finished(Outcome::Blocked, -1, String::new(), String::new()),
                    false,
                );
            }
        }
        if self.cancel.is_cancelled() {
            return self.done(
                finished(Outcome::Cancelled, -1, String::new(), String::new()),
                false,
            );
        }
        // 2. Git, with stderr parsed for transfer progress as it arrives.
        self.set_phase("git");
        let repository = CliGitRepository::new(Arc::clone(git), self.cwd.clone());
        let live = Arc::clone(&self.live);
        let on_progress: gx_git_engine::execution::StderrSink = Arc::new(move |text: &str| {
            // 2a. A chunk may hold several redraws; only the latest line matters, and a chunk without one changes nothing.
            if let Some(progress) = find_latest_progress(text.as_bytes()) {
                lock(&live).progress = Some(progress);
            }
        });
        let result = repository.execute(
            &self.command,
            OperationSink {
                on_output: None,
                on_progress: Some(on_progress),
            },
            &self.cancel,
        );
        let result = match result {
            Ok(result) => result,
            // 2b. Git could not run at all (not installed, folder gone): a failure the person can read.
            Err(error) => {
                return self.done(
                    finished(Outcome::Failed, -1, String::new(), error.to_string()),
                    false,
                )
            }
        };
        let outcome = match result.kind {
            OperationResultKind::Succeeded => Outcome::Succeeded,
            OperationResultKind::Failed => Outcome::Failed,
            OperationResultKind::Cancelled => Outcome::Cancelled,
        };
        // 3. After-hooks run only for a git that succeeded; their answer cannot undo it.
        if outcome == Outcome::Succeeded {
            self.set_phase("after");
            for hook in &self.after {
                self.hook_allows(hook, launcher.as_ref());
            }
        }
        // 4. `RepoChanged` goes out for a state-changing command that succeeded, or failed when the caller asked
        //    (never for a stop: nothing is known to have changed).
        let notify = self.command.changes_repo_state
            && (outcome == Outcome::Succeeded || (outcome == Outcome::Failed && self.notify_on_failure));
        self.done(
            finished(outcome, result.exit_code, result.stdout, result.stderr),
            notify,
        )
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
