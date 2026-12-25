//! L3 domain feature `workspace`: opens and closes repository sessions, keeps the current one, parks the tabs that
//! are not on screen, and answers the Dashboard's questions (scan a folder, branch of each recent repository,
//! `git init`).
//!
//! Ported: `$SRC` `packages/core/src/services/workspace-service.ts` (`openRepository`, `init`, `closeRepository`,
//! `clearCurrent`, `listOpen`, `getCurrent`), the service-map methods `openRepository` (`assertGitRepository`),
//! `getRepoBranches`, `getDashboardInfo`, `scanRepositories`, and `apps/desktop/src/main/{session-parking,head-branch}.ts`.
//!
//! Decisions (recorded for review):
//! - `workspace.open` checks the folder first (it exists and `git rev-parse --git-dir` succeeds) in an Io job, as
//!   `assertGitRepository` did; a repository that is already open is focused at once, without a job.
//! - `Workspace.RepoOpened{path}` replaces the direct `history.recordOpened` call: the `recent` feature subscribes (I4).
//! - `clone` needs credentials and progress, so it is done with the remote feature (P3-09); `init` is here.
//! - Parking (pause a tab's watcher, release its streams and index) is announced as events
//!   (`Workspace.SessionPaused/Resumed/StreamsReleased/IndexReleased`); the features that own those resources
//!   subscribe to them. The waits are kernel timers set by the commands.

mod head_branch;
mod parking;
mod state;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gx_contracts::{Origin, RepoSessionInfo};
use gx_git_commands::commands::local::init_repository;
use gx_git_commands::commands::read::rev_parse;
use gx_git_engine::{ExecuteOptions, GitModule};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, SessionId,
};
use gx_platform::{scan_repositories, ScanLimit, ScanOptions};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub use head_branch::{map_with_concurrency, read_branch_from_head_file, HeadBranch};
pub use parking::{Action, Parking, TimerKind, IDLE_RELEASE_MS, INDEX_IDLE_FACTOR, PARK_RELEASE_MS};
pub use state::{
    current_path, find_session, list_open, DashboardView, FoundRepo, InitView, OpenFailure, ScanView,
    WorkspaceState,
};

/// A repository session was created and focused. Payload `{path}`; `repo` is the session.
pub const REPO_OPENED_EVENT: &str = "Workspace.RepoOpened";
/// The current repository changed. Payload `{path}` (`null` on the Dashboard).
pub const CURRENT_CHANGED_EVENT: &str = "Workspace.CurrentChanged";
/// A tab was closed. Payload `{path}`; `repo` is the id it had.
pub const SESSION_CLOSED_EVENT: &str = "Workspace.SessionClosed";
/// `workspace.open` could not open the folder. Payload `{path, key}`.
pub const OPEN_FAILED_EVENT: &str = "Workspace.OpenFailed";
/// A tab left the screen: its watcher must stop reporting (changes are remembered).
pub const SESSION_PAUSED_EVENT: &str = "Workspace.SessionPaused";
/// A tab came back: its watcher reports again (one notification if something changed meanwhile).
pub const SESSION_RESUMED_EVENT: &str = "Workspace.SessionResumed";
/// The tab's `git log` processes must be stopped (they reopen on demand).
pub const STREAMS_RELEASED_EVENT: &str = "Workspace.StreamsReleased";
/// The tab's search index must be dropped (rebuilt on the next search).
pub const INDEX_RELEASED_EVENT: &str = "Workspace.IndexReleased";

/// The feature.
pub struct WorkspaceFeature;

impl Feature for WorkspaceFeature {
    fn id(&self) -> &'static str {
        "workspace"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.slice(WorkspaceState {
            parking: Parking::new(PARK_RELEASE_MS, IDLE_RELEASE_MS),
            choice: 0,
            last_error: None,
            failures: 0,
            scan: None,
            scans_finished: 0,
            dashboard: None,
            init: None,
        })?;
        // The shared session slice: this feature writes it, every other feature reads it.
        installer.session_slice::<RepoSessionInfo>()?;
        installer.command::<Open>()?;
        installer.command::<Opened>()?;
        installer.command::<Close>()?;
        installer.command::<ClearCurrent>()?;
        installer.command::<Activity>()?;
        installer.command::<IdleDelay>()?;
        installer.command::<ReleaseTimer>()?;
        installer.command::<IdleTimer>()?;
        installer.command::<Init>()?;
        installer.command::<InitFinished>()?;
        installer.command::<Scan>()?;
        installer.command::<Scanned>()?;
        installer.command::<LoadDashboard>()?;
        installer.command::<DashboardLoaded>()?;
        installer.strings(&[
            ("workspace.folderMissing", "The folder does not exist"),
            ("workspace.notARepository", "The folder is not a git repository"),
        ]);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Current repository and parking
// ---------------------------------------------------------------------------------------------------------------

/// The key of a parked tab's release timer.
fn release_key(id: SessionId) -> String {
    format!("workspace/release/{}", id.0)
}

/// The key of the current tab's idle timer.
const IDLE_KEY: &str = "workspace/idle";

/// The folder of a session, or empty when it is gone.
fn path_of(ctx: &Ctx<'_>, id: SessionId) -> String {
    ctx.view()
        .session::<RepoSessionInfo>(id)
        .map(|info| info.working_dir.clone())
        .unwrap_or_default()
}

/// Carries out what the parking machine asked: events for the features that own watchers, streams and indexes, and
/// kernel timers for the waits.
fn apply_actions(ctx: &mut Ctx<'_>, actions: Vec<Action>) {
    for action in actions {
        match action {
            // 1. Watcher and resource changes are events (the owners of those resources subscribe).
            Action::Pause(id) => announce(ctx, SESSION_PAUSED_EVENT, id),
            Action::Resume(id) => announce(ctx, SESSION_RESUMED_EVENT, id),
            Action::ReleaseStreams(id) => announce(ctx, STREAMS_RELEASED_EVENT, id),
            Action::ReleaseIndex(id) => announce(ctx, INDEX_RELEASED_EVENT, id),
            // 2. Waits are kernel timers that run a command when they end.
            Action::SetTimer(TimerKind::Release(id), after_ms) => {
                let request =
                    CommandRequest::new(ReleaseTimer::ID, Origin::Timer).with_params(json!({ "repo": id.0 }));
                ctx.timer_after(&release_key(id), millis(after_ms), request);
            }
            Action::SetTimer(TimerKind::Idle, after_ms) => {
                let request = CommandRequest::new(IdleTimer::ID, Origin::Timer);
                ctx.timer_after(IDLE_KEY, millis(after_ms), request);
            }
            Action::CancelTimer(TimerKind::Release(id)) => ctx.cancel_timer(&release_key(id)),
            Action::CancelTimer(TimerKind::Idle) => ctx.cancel_timer(IDLE_KEY),
        }
    }
}

/// Milliseconds as a duration (never negative).
fn millis(ms: i64) -> Duration {
    Duration::from_millis(u64::try_from(ms.max(0)).unwrap_or(0))
}

/// Emits a parking event about one session.
fn announce(ctx: &mut Ctx<'_>, name: &str, id: SessionId) {
    let path = path_of(ctx, id);
    ctx.emit(name, Some(id), json!({ "path": path }));
}

/// Makes `next` the current repository (`None`: the Dashboard) and tells the parking machine.
fn change_current(ctx: &mut Ctx<'_>, next: Option<SessionId>) -> Result<(), CommandError> {
    let now = ctx.now_ms();
    // 1. Nothing to do when the current repository stays the same.
    let previous = ctx.slice::<WorkspaceState>()?.parking.current();
    ctx.set_active(next);
    let actions = ctx
        .slice_mut::<WorkspaceState>()?
        .parking
        .on_current_changed(next, now);
    apply_actions(ctx, actions);
    // 2. One event per real change, with the folder (or `null`).
    if previous != next {
        let path = next.map(|id| path_of(ctx, id));
        ctx.emit(CURRENT_CHANGED_EVENT, next, json!({ "path": path }));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// open / close
// ---------------------------------------------------------------------------------------------------------------

/// What `workspace.open` takes.
#[derive(Debug, Deserialize)]
struct PathParams {
    path: String,
}

/// What `workspace.open` takes: the folder, and whether a refusal stays unsaid.
#[derive(Debug, Deserialize)]
struct OpenParams {
    path: String,
    /// Coming back to the last repository at start-up tries the open and, when it fails, shows the Dashboard instead without telling
    /// anyone (`index.ts`); every other open that is refused is told.
    #[serde(default)]
    quiet: bool,
}

/// `workspace.open`: opens `path` (or focuses its session) and makes it current.
struct Open;

impl Command for Open {
    const ID: &'static str = "workspace.open";
    type Params = OpenParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("workspace.open")
    }
    fn run(ctx: &mut Ctx<'_>, p: OpenParams) -> Result<(), CommandError> {
        // 0. This is now the last thing the person chose; an open still on its way comes behind it.
        let state = ctx.slice_mut::<WorkspaceState>()?;
        state.choice += 1;
        let choice = state.choice;
        // 1. Already open: focus it, no job (`$SRC` returned the existing session).
        if let Some(id) = find_session(&ctx.view(), &p.path) {
            return change_current(ctx, Some(id));
        }
        // 2. Otherwise check the folder in a job (it may be a slow network folder) and report in `workspace.opened`.
        let path = p.path;
        let quiet = p.quiet;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            // Several opens may run at once (two tabs): no replace-the-previous key.
            key: None,
            name: "workspace-open",
            run: Box::new(move |env| {
                let error = check_repository(Arc::clone(env.git), &path, env.cancel);
                CommandRequest::new(Opened::ID, Origin::Job)
                    .with_params(json!({ "path": path, "error": error, "quiet": quiet, "choice": choice }))
            }),
        });
        Ok(())
    }
}

/// `None` when `path` is a git repository, else the catalogue key that says why not (`assertGitRepository`).
fn check_repository(
    git: Arc<dyn gx_contracts::GitRunner>,
    path: &str,
    cancel: &gx_contracts::CancelToken,
) -> Option<String> {
    // 1. The folder must exist.
    if !Path::new(path).is_dir() {
        return Some("workspace.folderMissing".to_owned());
    }
    // 2. `git rev-parse --git-dir` must succeed; a failing command (exit code, spawn error) means "not a repository".
    let module = GitModule::new(git, PathBuf::from(path));
    let options = ExecuteOptions {
        cancel: cancel.clone(),
        ..ExecuteOptions::default()
    };
    match module.execute(&rev_parse(&["--git-dir".to_owned()]), &options) {
        Ok(_) => None,
        Err(_) => Some("workspace.notARepository".to_owned()),
    }
}

/// What the open job reports.
#[derive(Debug, Deserialize, Serialize)]
struct OpenedParams {
    path: String,
    error: Option<String>,
    /// The open asked for no word about a refusal.
    #[serde(default)]
    quiet: bool,
    /// The number of the choice that asked for this open.
    #[serde(default)]
    choice: u64,
}

/// `workspace.opened`: the open job's answer (only a job sends it).
struct Opened;

impl Command for Opened {
    const ID: &'static str = "workspace.opened";
    type Params = OpenedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..CommandMeta::basic("workspace.opened")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: OpenedParams) -> Result<(), CommandError> {
        // 1. Refused and asked to stay quiet: nothing is kept, counted or announced.
        if p.error.is_some() && p.quiet {
            return Ok(());
        }
        // 2. Refused: keep the reason for the UI, change nothing else.
        if let Some(key) = p.error {
            let state = ctx.slice_mut::<WorkspaceState>()?;
            state.failures += 1;
            state.last_error = Some(OpenFailure {
                path: p.path.clone(),
                key: key.clone(),
            });
            ctx.emit(OPEN_FAILED_EVENT, None, json!({ "path": p.path, "key": key }));
            return Ok(());
        }
        let state = ctx.slice_mut::<WorkspaceState>()?;
        state.last_error = None;
        // Something else was chosen while the folder was checked (unlike `$SRC`, where the open that ended last won; owner, 2026-12-25).
        let late = p.choice < state.choice;
        let front = state.parking.current();
        // 3. Opened by another request while the job ran: focus that session instead of making a second one.
        if let Some(id) = find_session(&ctx.view(), &p.path) {
            return if late {
                Ok(())
            } else {
                change_current(ctx, Some(id))
            };
        }
        // 4. A new session that knows its folder; `create_session` focuses it, `change_current` tells the parking.
        let id = ctx.create_session();
        ctx.session_mut::<RepoSessionInfo>(id)?.working_dir = p.path.clone();
        ctx.emit(REPO_OPENED_EVENT, Some(id), json!({ "path": p.path }));
        // 5. A late one gets its tab and rests; what was chosen after it stays in front.
        if late {
            ctx.set_active(front);
            let actions = ctx.slice_mut::<WorkspaceState>()?.parking.on_opened_behind(id);
            apply_actions(ctx, actions);
            return Ok(());
        }
        change_current(ctx, Some(id))
    }
}

/// `workspace.close`: closes the repository session (the request's, or the current one).
struct Close;

impl Command for Close {
    const ID: &'static str = "workspace.close";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            repo_scoped: true,
            ..CommandMeta::basic("workspace.close")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = ctx
            .repo()
            // The kernel refuses a repo-scoped command without a session, so this is a bug, not a user error.
            .ok_or_else(|| CommandError::Internal("workspace.close without a session".into()))?;
        let path = path_of(ctx, id);
        // 1. The parking machine forgets the tab (cancels its timers); a closed current tab ends the current repository.
        let was_current = ctx.slice::<WorkspaceState>()?.parking.current() == Some(id);
        let actions = ctx.slice_mut::<WorkspaceState>()?.parking.on_session_closed(id);
        apply_actions(ctx, actions);
        // 2. The session goes; the kernel clears the focus when it was this one.
        ctx.close_session(id);
        // 3. Told after the commit: watchers and caches of that session stop; the current repository changed only
        //    when it was the one closed (a background tab closing is no "current changed").
        ctx.emit(SESSION_CLOSED_EVENT, Some(id), json!({ "path": path }));
        if was_current {
            ctx.emit(CURRENT_CHANGED_EVENT, None, json!({ "path": Value::Null }));
        }
        Ok(())
    }
}

/// `workspace.clearCurrent`: show the Dashboard; every session stays open.
struct ClearCurrent;

impl Command for ClearCurrent {
    const ID: &'static str = "workspace.clearCurrent";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("workspace.clearCurrent")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        // The Dashboard is a choice too: an open still on its way does not replace it.
        ctx.slice_mut::<WorkspaceState>()?.choice += 1;
        change_current(ctx, None)
    }
}

/// `workspace.activity`: the window sent a request, so the current tab is in use (moves the idle deadlines).
struct Activity;

impl Command for Activity {
    const ID: &'static str = "workspace.activity";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("workspace.activity")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let now = ctx.now_ms();
        let actions = ctx.slice_mut::<WorkspaceState>()?.parking.on_activity(now);
        apply_actions(ctx, actions);
        Ok(())
    }
}

/// What `workspace.idleDelay` carries.
#[derive(Debug, Deserialize)]
struct IdleDelayParams {
    ms: i64,
}

/// `workspace.idleDelay`: the idle time before the current tab gives memory back, set once at launch (`GITEXT_IDLE_RELEASE_MS`).
struct IdleDelay;

impl Command for IdleDelay {
    const ID: &'static str = "workspace.idleDelay";
    type Params = IdleDelayParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Launch],
            ..CommandMeta::basic("workspace.idleDelay")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: IdleDelayParams) -> Result<(), CommandError> {
        ctx.slice_mut::<WorkspaceState>()?.parking.set_idle_release(p.ms);
        Ok(())
    }
}

/// What a release timer carries.
#[derive(Debug, Deserialize)]
struct ReleaseParams {
    repo: u64,
}

/// `workspace.releaseTimer`: a parked tab's wait ended (only a timer sends it).
struct ReleaseTimer;

impl Command for ReleaseTimer {
    const ID: &'static str = "workspace.releaseTimer";
    type Params = ReleaseParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Timer],
            ..CommandMeta::basic("workspace.releaseTimer")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ReleaseParams) -> Result<(), CommandError> {
        let id = SessionId(p.repo);
        let exists = ctx.view().has_session(id);
        let actions = ctx
            .slice_mut::<WorkspaceState>()?
            .parking
            .on_release_timer(id, exists);
        apply_actions(ctx, actions);
        Ok(())
    }
}

/// `workspace.idleTimer`: the current tab's idle wait ended (only a timer sends it).
struct IdleTimer;

impl Command for IdleTimer {
    const ID: &'static str = "workspace.idleTimer";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Timer],
            ..CommandMeta::basic("workspace.idleTimer")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let now = ctx.now_ms();
        let current = ctx.slice::<WorkspaceState>()?.parking.current();
        let exists = current.is_some_and(|id| ctx.view().has_session(id));
        let actions = ctx
            .slice_mut::<WorkspaceState>()?
            .parking
            .on_idle_timer(now, exists);
        apply_actions(ctx, actions);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// init / scan / dashboard
// ---------------------------------------------------------------------------------------------------------------

/// What `workspace.init` takes.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InitParams {
    path: String,
    #[serde(default)]
    bare: bool,
}

/// `workspace.init`: `git init` at `path` (the folder is created when missing). The folder is not opened.
struct Init;

impl Command for Init {
    const ID: &'static str = "workspace.init";
    type Params = InitParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("workspace.init")
    }
    fn run(ctx: &mut Ctx<'_>, p: InitParams) -> Result<(), CommandError> {
        // 1. An empty path would make git init the parent folder's neighbour; refuse it before any process starts.
        if p.path.trim().is_empty() {
            return Err(CommandError::InvalidParams("path is required".into()));
        }
        // 2. The last result goes: a dialog waiting for this init's answer must not read the answer of an earlier one (the answer
        //    of the job below sets it again).
        ctx.slice_mut::<WorkspaceState>()?.init = None;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: None,
            name: "workspace-init",
            run: Box::new(move |env| {
                // 3. git runs in the parent folder (there is no repository yet), like `$SRC`'s throwaway engine; the
                //    folder itself is created first so git can initialise it.
                let target = PathBuf::from(&p.path);
                let parent = target
                    .parent()
                    .filter(|d| !d.as_os_str().is_empty())
                    .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
                let error = std::fs::create_dir_all(&target)
                    .map_err(|e| e.to_string())
                    .and_then(|()| {
                        GitModule::new(Arc::clone(env.git), parent)
                            .execute(
                                &init_repository(&p.path, p.bare),
                                &ExecuteOptions {
                                    cancel: env.cancel.clone(),
                                    ..ExecuteOptions::default()
                                },
                            )
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    })
                    .err();
                CommandRequest::new(InitFinished::ID, Origin::Job)
                    .with_params(json!({ "path": p.path, "error": error }))
            }),
        });
        Ok(())
    }
}

/// What the init job reports.
#[derive(Debug, Deserialize)]
struct InitFinishedParams {
    path: String,
    error: Option<String>,
}

/// `workspace.initFinished`: the init job's answer.
struct InitFinished;

impl Command for InitFinished {
    const ID: &'static str = "workspace.initFinished";
    type Params = InitFinishedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..CommandMeta::basic("workspace.initFinished")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: InitFinishedParams) -> Result<(), CommandError> {
        ctx.slice_mut::<WorkspaceState>()?.init = Some(InitView {
            path: p.path.clone(),
            error: p.error.clone(),
        });
        ctx.emit(
            "Workspace.InitFinished",
            None,
            json!({ "path": p.path, "error": p.error }),
        );
        Ok(())
    }
}

/// `workspace.scan`: finds repositories below a folder that is not itself one (a "projects" folder).
struct Scan;

/// What the scan job reports.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScannedParams {
    root: String,
    repositories: Vec<(String, String)>,
    truncated_by: Option<String>,
    folders_visited: usize,
    cancelled: bool,
}

impl Command for Scan {
    const ID: &'static str = "workspace.scan";
    type Params = PathParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("workspace.scan")
    }
    fn run(ctx: &mut Ctx<'_>, p: PathParams) -> Result<(), CommandError> {
        // 1. The dialog shows "searching" until the job answers.
        ctx.slice_mut::<WorkspaceState>()?.scan = Some(ScanView {
            root: p.path.clone(),
            running: true,
            ..ScanView::default()
        });
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            // Latest wins: a newer scan replaces (and cancels) an older one still walking.
            key: Some(JobKey::new("workspace/scan")),
            name: "workspace-scan",
            run: Box::new(move |env| {
                // 2. A repository is listed and not searched further: one inside another is a submodule or a vendored
                //    copy, not a clone to open (`scan-repositories.ts`).
                let options = ScanOptions {
                    descend_into_repositories: false,
                    cancel: Some(env.cancel),
                    ..ScanOptions::default()
                };
                let params = match scan_repositories(Path::new(&p.path), &options) {
                    Ok(result) => ScannedParams {
                        root: p.path.clone(),
                        repositories: result
                            .repositories
                            .into_iter()
                            .map(|r| (r.path.to_string_lossy().into_owned(), r.name))
                            .collect(),
                        truncated_by: result.truncated_by.map(limit_name),
                        folders_visited: result.folders_visited,
                        cancelled: false,
                    },
                    Err(_) => ScannedParams {
                        root: p.path.clone(),
                        repositories: Vec::new(),
                        truncated_by: None,
                        folders_visited: 0,
                        cancelled: true,
                    },
                };
                CommandRequest::new(Scanned::ID, Origin::Job)
                    .with_params(serde_json::to_value(params).unwrap_or(Value::Null))
            }),
        });
        Ok(())
    }
}

/// The name of the limit that ended a scan.
fn limit_name(limit: ScanLimit) -> String {
    match limit {
        ScanLimit::Results => "results",
        ScanLimit::Folders => "folders",
        ScanLimit::Time => "time",
    }
    .to_owned()
}

/// `workspace.scanned`: the scan job's answer.
struct Scanned;

impl Command for Scanned {
    const ID: &'static str = "workspace.scanned";
    type Params = ScannedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..CommandMeta::basic("workspace.scanned")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ScannedParams) -> Result<(), CommandError> {
        // 1. A cancelled scan was replaced by a newer one, whose answer comes later: leave the view as it is.
        if p.cancelled {
            return Ok(());
        }
        let state = ctx.slice_mut::<WorkspaceState>()?;
        state.scans_finished += 1;
        state.scan = Some(ScanView {
            root: p.root,
            repositories: p
                .repositories
                .into_iter()
                .map(|(path, name)| FoundRepo { path, name })
                .collect(),
            truncated_by: p.truncated_by,
            folders_visited: p.folders_visited,
            running: false,
        });
        ctx.emit("Workspace.ScanFinished", None, Value::Null);
        Ok(())
    }
}

/// What `workspace.loadDashboard` takes.
#[derive(Debug, Deserialize)]
struct DashboardParams {
    paths: Vec<String>,
}

/// What the Dashboard job reports.
#[derive(Debug, Deserialize, Serialize)]
struct DashboardLoadedParams {
    home: String,
    missing: Vec<String>,
    branches: BTreeMap<String, String>,
}

/// How many repositories are looked at at once: one git process per recent repository, all at once, would stall
/// the Dashboard on a long list (`getRepoBranches`).
const BRANCH_CONCURRENCY: usize = 6;

/// `workspace.loadDashboard`: which recent folders are gone and what branch each other one is on.
struct LoadDashboard;

impl Command for LoadDashboard {
    const ID: &'static str = "workspace.loadDashboard";
    type Params = DashboardParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("workspace.loadDashboard")
    }
    fn run(ctx: &mut Ctx<'_>, p: DashboardParams) -> Result<(), CommandError> {
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            // Latest wins: the list changes as the user types or removes entries.
            key: Some(JobKey::new("workspace/dashboard")),
            name: "workspace-dashboard",
            run: Box::new(move |env| {
                // 1. A missing folder is listed as missing and gets no branch.
                let (present, missing): (Vec<String>, Vec<String>) =
                    p.paths.into_iter().partition(|path| Path::new(path).is_dir());
                // 2. The branch of each present folder: HEAD file first (free), git only for unusual layouts.
                let git = Arc::clone(env.git);
                let looked =
                    map_with_concurrency(
                        &present,
                        BRANCH_CONCURRENCY,
                        |path| match read_branch_from_head_file(Path::new(path)) {
                            HeadBranch::Branch(name) => Some(name),
                            HeadBranch::Detached => None,
                            HeadBranch::Unknown => GitModule::new(Arc::clone(&git), PathBuf::from(path))
                                .get_current_branch()
                                .ok()
                                .flatten(),
                        },
                    );
                let branches: BTreeMap<String, String> = present
                    .into_iter()
                    .zip(looked)
                    .filter_map(|(path, branch)| branch.map(|b| (path, b)))
                    .collect();
                let home = std::env::var("HOME")
                    .or_else(|_| std::env::var("USERPROFILE"))
                    .unwrap_or_default();
                CommandRequest::new(DashboardLoaded::ID, Origin::Job).with_params(
                    serde_json::to_value(DashboardLoadedParams {
                        home,
                        missing,
                        branches,
                    })
                    .unwrap_or(Value::Null),
                )
            }),
        });
        Ok(())
    }
}

/// `workspace.dashboardLoaded`: the Dashboard job's answer.
struct DashboardLoaded;

impl Command for DashboardLoaded {
    const ID: &'static str = "workspace.dashboardLoaded";
    type Params = DashboardLoadedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..CommandMeta::basic("workspace.dashboardLoaded")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: DashboardLoadedParams) -> Result<(), CommandError> {
        ctx.slice_mut::<WorkspaceState>()?.dashboard = Some(DashboardView {
            home: p.home,
            missing: p.missing,
            branches: p.branches.into_iter().collect(),
        });
        ctx.emit("Workspace.DashboardLoaded", None, Value::Null);
        Ok(())
    }
}
