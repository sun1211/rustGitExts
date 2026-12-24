//! Feature `search`: hybrid commit search over a lazily built, incrementally refreshed index (ADR 0019). Ported:
//! $SRC packages/core/src/services/search-service.ts (the engine is in [`engine`]); this file is the kernel side.
//!
//! - `search.run{...request}` normalises the untrusted request (bounds, types), then searches in a job (latest wins:
//!   a newer search cancels the older one, and its answer never shows).
//! - A history-affecting `RepoChanged` marks the index stale; the next search refreshes it by reading only the new
//!   commits. Working-tree, index and config changes keep it (they cannot change the commit list).
//! - `Workspace.IndexReleased` (a parked tab) gives the index memory back; the next search rebuilds it lazily.
//! - Searching is read-only: it never announces `RepoChanged`.
//!
//! The engine lives behind a mutex shared with the job; history changes and releases reach it through atomic
//! counters, so a long search never blocks the command thread.

mod engine;
mod history;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use gx_contracts::{Origin, RepoSessionInfo};
use gx_git_engine::GitModule;
use gx_git_model::SearchResponse;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, SessionId, Slice,
};
use gx_repo_model::reasons::{is_history_affecting, to_repo_changed_reason};
use gx_search::normalize_search_request;
use serde::Deserialize;
use serde_json::{json, Value};

pub use engine::{History, SearchEngine, Stop};
pub use history::GitHistory;

/// Announced when a search answered (payload null; `repo` = the session).
pub const DONE_EVENT: &str = "Search.Done";

/// Per-session search state.
#[derive(Clone, Default)]
pub struct SearchState {
    engine: Arc<Mutex<SearchEngine>>,
    /// History-affecting changes seen; the job tells the engine when this moved.
    changes: Arc<AtomicU64>,
    /// Index releases requested; the job applies one when this moved (the command applies it at once when it can).
    releases: Arc<AtomicU64>,
    seq: u64,
    response: Option<SearchResponse>,
    error: Option<String>,
    /// The `seq` of the newest search that answered; behind `seq` while one runs.
    answered: u64,
}

impl Slice for SearchState {}

impl SearchState {
    /// The answer of the newest finished search.
    pub fn response(&self) -> Option<&SearchResponse> {
        self.response.as_ref()
    }
    /// Whether the newest search has not answered yet (what is shown is then the previous answer).
    pub fn is_searching(&self) -> bool {
        self.answered != self.seq
    }
    /// Why the newest search failed; cleared by the next good one.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    /// How many commits the current-branch index holds right now (0 while a search holds the engine).
    pub fn indexed(&self, scope: gx_git_model::SearchScope) -> usize {
        self.engine.try_lock().map_or(0, |e| e.indexed(scope))
    }
}

/// The feature.
pub struct SearchFeature;

impl Feature for SearchFeature {
    fn id(&self) -> &'static str {
        "search"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.session_slice::<SearchState>()?;
        installer.command::<Run>()?;
        installer.command::<Done>()?;
        installer.command::<HistoryChanged>()?;
        installer.command::<ReleaseIndex>()?;
        installer.subscribe(
            "RepoChanged",
            Arc::new(|_view, event| {
                let Some(repo) = event.repo else { return Vec::new() };
                let reason = event.payload.get("reason").and_then(to_repo_changed_reason);
                // An unknown reason cannot be shown to be irrelevant: treat it as history-affecting.
                if reason.is_some_and(|r| !is_history_affecting(r)) {
                    return Vec::new();
                }
                vec![CommandRequest::new(HistoryChanged::ID, Origin::Event).on_repo(repo)]
            }),
        );
        installer.subscribe(
            "Workspace.IndexReleased",
            Arc::new(|_view, event| match event.repo {
                Some(repo) => vec![CommandRequest::new(ReleaseIndex::ID, Origin::Event).on_repo(repo)],
                None => Vec::new(),
            }),
        );
        Ok(())
    }
}

fn scoped(label: &'static str) -> CommandMeta {
    CommandMeta {
        repo_scoped: true,
        ..CommandMeta::basic(label)
    }
}

fn session(ctx: &Ctx<'_>) -> Result<SessionId, CommandError> {
    // The kernel refuses a repo-scoped command without a session, so this is a bug, not a user error.
    ctx.repo()
        .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))
}

/// `search.run`: searches the commits. The request is untrusted: it is rebuilt field by field.
struct Run;

impl Command for Run {
    const ID: &'static str = "search.run";
    type Params = Value;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("search.run")
    }
    fn run(ctx: &mut Ctx<'_>, raw: Value) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = std::path::PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
        // 1. Unknown fields dropped, every value coerced to its type and bounds.
        let request = normalize_search_request(&raw);
        // 2. Number the search; an older answer is dropped when it arrives.
        let state = ctx.session_mut::<SearchState>(id)?;
        state.seq += 1;
        let seq = state.seq;
        let (engine, changes, releases) = (
            Arc::clone(&state.engine),
            Arc::clone(&state.changes),
            Arc::clone(&state.releases),
        );
        // 3. The search runs on the Io pool (it reads git); the newest search replaces a running one.
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("search/run/{}", id.0))),
            name: "search-run",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let history = GitHistory::new(&module);
                let mut engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
                // 4. Catch up with what happened while no search ran.
                engine.sync(changes.load(Ordering::Acquire), releases.load(Ordering::Acquire));
                let result = engine.search(&request, &history, &|| env.cancel.is_cancelled());
                let params = match result {
                    Ok(response) => json!({ "seq": seq, "response": response, "error": null }),
                    // A cancelled search is replaced by a newer one: say nothing.
                    Err(Stop::Cancelled) => json!({ "seq": seq, "response": null, "error": null }),
                    Err(Stop::Failed(error)) => json!({ "seq": seq, "response": null, "error": error }),
                };
                CommandRequest::new(Done::ID, Origin::Job)
                    .with_params(params)
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct DoneParams {
    seq: u64,
    response: Option<SearchResponse>,
    error: Option<String>,
}

/// `search.done`: a search finished.
struct Done;

impl Command for Done {
    const ID: &'static str = "search.done";
    type Params = DoneParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..scoped("search.done")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: DoneParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<SearchState>(id)?;
        // 1. Superseded: nothing to show.
        if p.seq != state.seq {
            return Ok(());
        }
        // 2. A failure keeps the last good answer and says why; a cancelled search (neither) changes nothing.
        if let Some(error) = p.error {
            state.error = Some(error);
        } else if let Some(response) = p.response {
            state.error = None;
            state.response = Some(response);
        } else {
            return Ok(());
        }
        state.answered = p.seq;
        ctx.emit(DONE_EVENT, Some(id), Value::Null);
        Ok(())
    }
}

/// `search.historyChanged`: commits or refs may have changed.
struct HistoryChanged;

impl Command for HistoryChanged {
    const ID: &'static str = "search.historyChanged";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..scoped("search.historyChanged")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        ctx.session::<SearchState>(id)?
            .changes
            .fetch_add(1, Ordering::AcqRel);
        Ok(())
    }
}

/// `search.releaseIndex`: a parked tab gives the index memory back.
struct ReleaseIndex;

impl Command for ReleaseIndex {
    const ID: &'static str = "search.releaseIndex";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event, Origin::Ui],
            ..scoped("search.releaseIndex")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session::<SearchState>(id)?;
        // 1. Ask first, so a search that starts now sees the request even if the engine is busy.
        let wanted = state.releases.fetch_add(1, Ordering::AcqRel) + 1;
        // 2. An idle engine gives its memory back at once; a busy one does it when its search ends.
        if let Ok(mut engine) = state.engine.try_lock() {
            engine.sync(state.changes.load(Ordering::Acquire), wanted);
        }
        Ok(())
    }
}
