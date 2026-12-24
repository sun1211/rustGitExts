//! L3 domain feature `status`: the working-tree status of each open repository, refreshed on demand and when the
//! repository changes, plus the `RepoChanged` notifications (OS watchers, debounced, pausable).
//!
//! Ported: `$SRC` `packages/core/src/services/status-monitor-service.ts` (`refresh`, the 30 s minimum interval,
//! snapshot), `repo-changed-bus.ts` (`notify`) and the policy half of `apps/desktop/src/main/repo-watcher.ts`
//! (400 ms debounce, strongest reason wins, pause/resume, `checkNow`). The OS half is `gx_platform::RepoWatch`.
//!
//! Decisions (recorded for review):
//! - `RepoChanged` is an event (`{reason}`, `repo` = the session); the bus of `$SRC` is gone, features subscribe to
//!   the event. This feature itself subscribes to refresh the status (forced) whenever a repository changed.
//! - `$SRC` has no periodic status poll (the old 2 s `.git` poll became event driven); none is added.
//! - A watcher starts when `Workspace.RepoOpened` is announced and stops with `Workspace.SessionClosed`; a tab
//!   parked by the workspace (`Workspace.SessionPaused`) holds its changes and tells once, with the strongest reason,
//!   when it resumes.

mod host;
mod state;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gx_contracts::{Origin, RepoSessionInfo};
use gx_git_commands::commands::read::StatusOptions;
use gx_git_engine::GitModule;
use gx_git_model::models::repo_state::RepoState;
use gx_git_model::models::status::GitItemStatus;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, SessionId, Slice,
};
use gx_platform::strongest_reason;
use gx_repo_model::reasons::{is_history_affecting, to_repo_changed_reason, RepoChangedReason};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub use host::RepoWatchHost;
pub use state::{StatusSnapshot, StatusState};

/// Contract minimum interval between two status refreshes (convention §4.6).
pub const STATUS_MIN_UPDATE_INTERVAL_MS: i64 = 30_000;
/// Quiet period after the last change before `RepoChanged` is announced.
pub const DEBOUNCE_MS: u64 = 400;
/// Announced when a repository changed. Payload `{reason}`; `repo` is the session.
pub const REPO_CHANGED_EVENT: &str = "RepoChanged";
/// Announced after a new status snapshot was stored. `repo` is the session.
pub const STATUS_CHANGED_EVENT: &str = "Status.Changed";
/// The command a watch posts.
pub(crate) const COMMAND_TOUCHED: &str = "status.touched";

/// How often a repository's status is read again by itself (the Contract timing).
pub const PERIODIC_REFRESH_MS: u64 = 5 * 60_000;
/// The same on WSL, where file notifications are unreliable.
pub const PERIODIC_REFRESH_WSL_MS: u64 = 60_000;

/// The feature.
pub struct StatusFeature {
    periodic_ms: u64,
}

impl StatusFeature {
    /// With the periodic refresh of a normal machine (5 minutes).
    pub fn new() -> Self {
        Self {
            periodic_ms: PERIODIC_REFRESH_MS,
        }
    }

    /// With the periodic refresh of a WSL machine (60 seconds).
    pub fn for_wsl() -> Self {
        Self {
            periodic_ms: PERIODIC_REFRESH_WSL_MS,
        }
    }

    /// With another period (tests).
    pub fn with_period(period: Duration) -> Self {
        Self {
            periodic_ms: u64::try_from(period.as_millis()).unwrap_or(u64::MAX),
        }
    }
}

impl Default for StatusFeature {
    fn default() -> Self {
        Self::new()
    }
}

/// Settings the commands read.
#[derive(Debug, Clone)]
struct StatusConfig {
    periodic_ms: u64,
}

impl Slice for StatusConfig {}

impl Feature for StatusFeature {
    fn id(&self) -> &'static str {
        "status"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.slice(StatusConfig {
            periodic_ms: self.periodic_ms,
        })?;
        installer.session_slice::<StatusState>()?;
        installer.command::<Refresh>()?;
        installer.command::<Periodic>()?;
        installer.command::<Refreshed>()?;
        installer.command::<RepoChanged>()?;
        installer.command::<Touched>()?;
        installer.command::<DebounceFired>()?;
        installer.command::<Paused>()?;
        installer.command::<Resumed>()?;
        installer.command::<StartWatching>()?;
        installer.command::<Watching>()?;
        installer.command::<SessionClosed>()?;
        installer.command::<CheckNow>()?;
        installer.command::<SetWindowVisible>()?;
        // A repository changed: read its status again (forced; the minimum interval is for callers that just ask).
        installer.subscribe(
            REPO_CHANGED_EVENT,
            Arc::new(|_view, event| match event.repo {
                Some(repo) => {
                    // A save or a config change moves neither HEAD nor a merge that is not there.
                    let light = to_repo_changed_reason(&event.payload["reason"])
                        .is_some_and(|reason| !is_history_affecting(reason));
                    vec![CommandRequest::new(Refresh::ID, Origin::Event)
                        .with_params(json!({ "force": true, "light": light }))
                        .on_repo(repo)]
                }
                None => Vec::new(),
            }),
        );
        // The workspace announces tabs coming and going (I4: only event names and payloads are shared).
        installer.subscribe(
            "Workspace.RepoOpened",
            Arc::new(|_view, event| match event.repo {
                Some(repo) => vec![CommandRequest::new(StartWatching::ID, Origin::Event).on_repo(repo)],
                None => Vec::new(),
            }),
        );
        installer.subscribe(
            "Workspace.SessionPaused",
            Arc::new(|_view, event| match event.repo {
                Some(repo) => vec![CommandRequest::new(Paused::ID, Origin::Event).on_repo(repo)],
                None => Vec::new(),
            }),
        );
        installer.subscribe(
            "Workspace.SessionResumed",
            Arc::new(|_view, event| match event.repo {
                Some(repo) => vec![CommandRequest::new(Resumed::ID, Origin::Event).on_repo(repo)],
                None => Vec::new(),
            }),
        );
        installer.subscribe(
            "Workspace.SessionClosed",
            Arc::new(|_view, event| match event.repo {
                Some(repo) => vec![CommandRequest::new(SessionClosed::ID, Origin::Event)
                    .with_params(json!({ "repo": repo.0 }))],
                None => Vec::new(),
            }),
        );
        Ok(())
    }
}

/// The key of a session's debounce timer.
fn debounce_key(id: SessionId) -> String {
    format!("status/debounce/{}", id.0)
}

/// The session a repo-scoped command runs for.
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

// ---------------------------------------------------------------------------------------------------------------
// refresh
// ---------------------------------------------------------------------------------------------------------------

/// What `status.refresh` takes.
#[derive(Debug, Default, Deserialize)]
struct RefreshParams {
    #[serde(default)]
    force: bool,
    /// Only files changed: the branch is not read again, and the repository state only while an operation is in progress (its
    /// conflicts follow the index).
    #[serde(default)]
    light: bool,
}

/// `status.refresh`: re-reads the status unless `force` is false and the minimum interval has not passed.
struct Refresh;

impl Command for Refresh {
    const ID: &'static str = "status.refresh";
    type Params = RefreshParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("status.refresh")
    }
    fn run(ctx: &mut Ctx<'_>, p: RefreshParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let now = ctx.now_ms();
        // 1. Too soon after the last read: the cached snapshot stands (`$SRC` returned it).
        let recent = ctx
            .session::<StatusState>(id)?
            .snapshot()
            .is_some_and(|s| now - s.refreshed_at < STATUS_MIN_UPDATE_INTERVAL_MS);
        if !p.force && recent {
            return Ok(());
        }
        let cwd = PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
        // A full read still running is about to be replaced: this one then has to be full too, or its news would be lost.
        let state = ctx.session_mut::<StatusState>(id)?;
        let light = p.light && !state.owes_full && state.repo_state.is_some();
        let with_state = !light || !matches!(state.repo_state, Some(RepoState::Clean));
        state.owes_full = !light;
        // 2. One read at a time per repository; a newer request replaces an older one still running.
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("status/refresh/{}", id.0))),
            name: "status-refresh",
            run: Box::new(move |env| {
                // Background reads never block on index.lock (convention §11.3).
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let result = module.get_status(&StatusOptions {
                    no_optional_locks: true,
                    include_untracked: true,
                });
                // The repository state (merge, rebase, ...) and the branch HEAD is on travel with the status: the
                // window shows them together, so one job answers all three.
                let repo_state = with_state.then(|| module.get_state().ok()).flatten();
                let branch = (!light)
                    .then(|| module.get_current_branch().ok().flatten())
                    .flatten();
                let params = match result {
                    Ok(files) => RefreshedParams {
                        files,
                        refreshed_at: now,
                        error: None,
                        repo_state,
                        branch,
                        with_state,
                        light,
                    },
                    Err(error) => RefreshedParams {
                        files: Vec::new(),
                        refreshed_at: now,
                        error: Some(error.to_string()),
                        repo_state: None,
                        branch: None,
                        with_state,
                        light,
                    },
                };
                CommandRequest::new(Refreshed::ID, Origin::Job)
                    .with_params(serde_json::to_value(params).unwrap_or(Value::Null))
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

/// What the refresh job reports.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RefreshedParams {
    files: Vec<GitItemStatus>,
    refreshed_at: i64,
    error: Option<String>,
    repo_state: Option<RepoState>,
    branch: Option<String>,
    /// Whether the read looked at the state; without it the known one stands.
    with_state: bool,
    /// Whether the read left the branch out; the known one stands.
    light: bool,
}

/// `status.refreshed`: the refresh job's answer.
struct Refreshed;

impl Command for Refreshed {
    const ID: &'static str = "status.refreshed";
    type Params = RefreshedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..scoped("status.refreshed")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: RefreshedParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<StatusState>(id)?;
        // 1. A failed read keeps the last good snapshot and says why.
        if let Some(error) = p.error {
            state.last_error = Some(error);
            return Ok(());
        }
        // 2. A good read replaces the snapshot and clears the error.
        state.last_error = None;
        if p.with_state {
            state.repo_state = p.repo_state;
        }
        if !p.light {
            state.branch = p.branch;
            state.owes_full = false;
        }
        state.snapshot = Some(StatusSnapshot {
            files: p.files,
            refreshed_at: p.refreshed_at,
        });
        ctx.emit(STATUS_CHANGED_EVENT, Some(id), Value::Null);
        Ok(())
    }
}

/// The key of a session's periodic timer.
fn periodic_key(id: SessionId) -> String {
    format!("status/periodic/{}", id.0)
}

/// `status.periodic`: the periodic timer fired (only a timer sends it): a normal, interval-gated refresh.
struct Periodic;

impl Command for Periodic {
    const ID: &'static str = "status.periodic";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Timer],
            ..scoped("status.periodic")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        // 1. A parked tab does no work in the background.
        if ctx.session::<StatusState>(id)?.paused {
            return Ok(());
        }
        // 2. A plain refresh: skipped when a read is recent enough.
        ctx.enqueue(
            CommandRequest::new(Refresh::ID, Origin::Timer)
                .with_params(json!({}))
                .on_repo(id),
        );
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// RepoChanged: immediate, debounced and held
// ---------------------------------------------------------------------------------------------------------------

/// What carries a reason.
#[derive(Debug, Deserialize)]
struct ReasonParams {
    reason: RepoChangedReason,
}

/// Announces `RepoChanged` for a session.
fn announce(ctx: &mut Ctx<'_>, id: SessionId, reason: RepoChangedReason) {
    ctx.emit(REPO_CHANGED_EVENT, Some(id), json!({ "reason": reason }));
}

/// `status.repoChanged`: something GitExt did (an operation, Refresh, window focus) changed the repository; said at
/// once (`RepoChangedBus.notify`).
struct RepoChanged;

impl Command for RepoChanged {
    const ID: &'static str = "status.repoChanged";
    type Params = ReasonParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("status.repoChanged")
    }
    fn run(ctx: &mut Ctx<'_>, p: ReasonParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        announce(ctx, id, p.reason);
        Ok(())
    }
}

/// `status.touched`: a watcher saw a change. Debounced; a paused tab holds it.
struct Touched;

impl Command for Touched {
    const ID: &'static str = COMMAND_TOUCHED;
    type Params = ReasonParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Watch],
            ..scoped("status.touched")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ReasonParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<StatusState>(id)?;
        // 1. A parked (background) repository must not wake anything: remember the strongest change for `resume`.
        if state.paused {
            state.held = strongest_reason(state.held, Some(p.reason));
            return Ok(());
        }
        // 2. Within one debounce window the strongest reason wins: a ref change makes the whole burst a "watcher"
        //    notification (history must reload then), a config change outranks a plain save.
        state.pending = strongest_reason(state.pending, Some(p.reason));
        // 3. Every change restarts the quiet period (the timer of the same key is replaced).
        let request = CommandRequest::new(DebounceFired::ID, Origin::Timer).on_repo(id);
        ctx.timer_after(&debounce_key(id), Duration::from_millis(DEBOUNCE_MS), request);
        Ok(())
    }
}

/// `status.debounceFired`: the quiet period ended (only a timer sends it).
struct DebounceFired;

impl Command for DebounceFired {
    const ID: &'static str = "status.debounceFired";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Timer],
            ..scoped("status.debounceFired")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        // 1. What was waiting goes out as one notification (a burst always has at least one reason; `Watcher` is
        //    the safe answer should that ever be violated).
        let fired = ctx
            .session_mut::<StatusState>(id)?
            .pending
            .take()
            .unwrap_or(RepoChangedReason::Watcher);
        announce(ctx, id, fired);
        Ok(())
    }
}

/// `status.paused`: the tab left the screen (the workspace announced it).
struct Paused;

impl Command for Paused {
    const ID: &'static str = "status.paused";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..scoped("status.paused")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<StatusState>(id)?;
        state.paused = true;
        // 1. What was waiting for its debounce is held too, not lost and not sent.
        let pending = state.pending.take();
        state.held = strongest_reason(state.held, pending);
        ctx.cancel_timer(&debounce_key(id));
        Ok(())
    }
}

/// `status.resumed`: the tab is back on screen.
struct Resumed;

impl Command for Resumed {
    const ID: &'static str = "status.resumed";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..scoped("status.resumed")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<StatusState>(id)?;
        state.paused = false;
        // 1. Something changed meanwhile (never true for the first arrival of a tab, which was not paused): one notification with the strongest reason held; nothing otherwise.
        if let Some(held) = state.held.take() {
            announce(ctx, id, held);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// watchers
// ---------------------------------------------------------------------------------------------------------------

/// `status.startWatching`: starts the OS watchers of a new session (needs the [`RepoWatchHost`] service).
struct StartWatching;

impl Command for StartWatching {
    const ID: &'static str = "status.startWatching";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..scoped("status.startWatching")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let dir = PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
        // 1. The status is read again by itself every period (the watchers can miss a change).
        let period = Duration::from_millis(ctx.slice::<StatusConfig>()?.periodic_ms);
        ctx.timer_every(
            &periodic_key(id),
            period,
            CommandRequest::new(Periodic::ID, Origin::Timer).on_repo(id),
        );
        // 2. A job: opening the watchers reads the folder, and the ignored list needs git (at background priority).
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: None,
            name: "status-start-watching",
            run: Box::new(move |env| {
                // 1. Without a host (a build with no OS watching) there is nothing to start.
                let started = match env.services.get::<RepoWatchHost>() {
                    Some(host) => {
                        let module = GitModule::new(Arc::clone(env.git), dir.clone()).background();
                        host.start(
                            id,
                            &dir,
                            Arc::new(move || module.get_ignored_directories().map_err(|e| e.to_string())),
                        );
                        true
                    }
                    None => false,
                };
                CommandRequest::new(Watching::ID, Origin::Job)
                    .with_params(json!({ "started": started }))
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

/// What the start job reports.
#[derive(Debug, Deserialize)]
struct WatchingParams {
    started: bool,
}

/// `status.watching`: the watchers are open (only a job sends it).
struct Watching;

impl Command for Watching {
    const ID: &'static str = "status.watching";
    type Params = WatchingParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..scoped("status.watching")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: WatchingParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        ctx.session_mut::<StatusState>(id)?.watching = p.started;
        Ok(())
    }
}

/// What `status.sessionClosed` takes (the session no longer exists, so it cannot be repo-scoped).
#[derive(Debug, Deserialize)]
struct ClosedParams {
    repo: u64,
}

/// `status.sessionClosed`: the tab closed; its watchers and timer go.
struct SessionClosed;

impl Command for SessionClosed {
    const ID: &'static str = "status.sessionClosed";
    type Params = ClosedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..CommandMeta::basic("status.sessionClosed")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ClosedParams) -> Result<(), CommandError> {
        let id = SessionId(p.repo);
        // 1. A pending notification and the periodic read of a closed tab must not fire.
        ctx.cancel_timer(&debounce_key(id));
        ctx.cancel_timer(&periodic_key(id));
        // 2. The OS watchers stop after the commit.
        ctx.effect("status-stop-watching", move |services| {
            if let Some(host) = services.get::<RepoWatchHost>() {
                host.stop(id);
            }
            None
        });
        Ok(())
    }
}

/// `status.checkNow`: look at the repository right now (window focus, wake from sleep).
struct CheckNow;

impl Command for CheckNow {
    const ID: &'static str = "status.checkNow";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("status.checkNow")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        // The findings arrive as `status.touched` from the watch's own thread.
        ctx.effect("status-check-now", move |services| {
            if let Some(host) = services.get::<RepoWatchHost>() {
                host.check_now(id);
            }
            None
        });
        Ok(())
    }
}

/// What `status.setWindowVisible` takes.
#[derive(Debug, Deserialize)]
struct VisibleParams {
    visible: bool,
}

/// `status.setWindowVisible`: whether any window is visible; fallback polls sleep while none is.
struct SetWindowVisible;

impl Command for SetWindowVisible {
    const ID: &'static str = "status.setWindowVisible";
    type Params = VisibleParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("status.setWindowVisible")
    }
    fn run(ctx: &mut Ctx<'_>, p: VisibleParams) -> Result<(), CommandError> {
        ctx.effect("status-window-visible", move |services| {
            if let Some(host) = services.get::<RepoWatchHost>() {
                host.set_window_visible(p.visible);
            }
            None
        });
        Ok(())
    }
}
