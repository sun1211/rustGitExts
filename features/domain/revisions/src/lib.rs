//! L3 domain feature `revisions`: the history list of a repository (pages read from one open `git log` per query),
//! the graph laid out on the Cpu pool, locate / resolve / merge-base lookups, and the cache rules that keep a page
//! fresh when the repository changes.
//!
//! Ported: `$SRC` `packages/core/src/services/revision-service.ts` (`getRevisions`, `locate`, the streamed queries,
//! HEAD cache, `releaseStreams`, `dispose`, `firstPageServed`), the revision part of `repository-info-service.ts`
//! (`resolveRevision`, `getMergeBase`) and the reload rule of `packages/react/src/hooks.ts` (`useRevisions`).
//!
//! Decisions (recorded for review):
//! - Only the streamed path exists: the Rust engine always streams, so the `--skip` paging fallback is gone.
//! - Incremental pages (`token` / `reused`) saved IPC bytes. The UI reads the slice in the same process, so they are
//!   not needed: "not needed: no IPC".
//! - The page lives in the session slice ([`RevisionsState::page`]); a load replaces it. `releaseStreams` drops the
//!   open `git log` processes and cached rows but keeps the page the window is showing.
//! - A history-affecting `RepoChanged` invalidates the cache; the current tab then loads its last request again (what
//!   `useRevisions` did), a parked tab waits until it is resumed.
//! - `getOverview` belongs to the `refs` feature (P3-05, `RepositoryInfoService`).

mod cache;
mod commit_graph;
mod filter;

use std::path::PathBuf;
use std::sync::Arc;

use gx_contracts::{Origin, RepoSessionInfo};
use gx_git_commands::commands::read::{rev_list_ids, rev_parse, LogOptions};
use gx_git_engine::{ExecuteOptions, GitModule};
use gx_git_model::GitRevision;
use gx_graph::GraphRow;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, SessionId, Slice,
};
use gx_repo_model::reasons::{is_history_affecting, to_repo_changed_reason, RepoChangedReason};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub use cache::{RevisionCache, MAX_OPEN_QUERIES};
pub use commit_graph::{GraphBook, GraphState, Plan, MAX_TRACKED_GRAPH_STATES};
pub use filter::{FilterParams, LoadParams};

/// A page was stored. `repo` is the session.
pub const PAGE_READY_EVENT: &str = "Revisions.PageReady";
/// A load failed. Payload `{error}`.
pub const LOAD_FAILED_EVENT: &str = "Revisions.LoadFailed";
/// The cache was invalidated by a history change.
pub const INVALIDATED_EVENT: &str = "Revisions.Invalidated";

/// The feature.
pub struct RevisionsFeature;

impl Feature for RevisionsFeature {
    fn id(&self) -> &'static str {
        "revisions"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.session_slice::<RevisionsState>()?;
        commit_graph::install(installer)?;
        installer.command::<Load>()?;
        installer.command::<RowsRead>()?;
        installer.command::<PageReady>()?;
        installer.command::<Invalidate>()?;
        installer.command::<ReleaseStreams>()?;
        installer.command::<Viewport>()?;
        installer.command::<Locate>()?;
        installer.command::<Located>()?;
        installer.command::<Resolve>()?;
        installer.command::<Resolved>()?;
        installer.command::<Range>()?;
        installer.command::<Ranged>()?;
        installer.command::<Recent>()?;
        installer.command::<Recented>()?;
        installer.command::<MergeBase>()?;
        installer.command::<MergeBaseDone>()?;
        // A history change (a commit, checkout or fetch) invalidates what was read; a working-tree save or a config
        // edit cannot move a commit or a ref, so it keeps the rows (`isHistoryAffecting`).
        installer.subscribe(
            "RepoChanged",
            Arc::new(|view, event| {
                let Some(repo) = event.repo else { return Vec::new() };
                let reason = event.payload.get("reason").and_then(to_repo_changed_reason);
                // An unknown reason cannot be shown to be irrelevant: treat it as history-affecting.
                if reason.is_some_and(|r| !is_history_affecting(r)) {
                    return Vec::new();
                }
                // Only the tab on screen reads again; a parked one reads when it is back (it is told then).
                let is_current = view.active_session() == Some(repo);
                vec![CommandRequest::new(Invalidate::ID, Origin::Event)
                    // Refresh and coming back to the window are asks for everything that is loaded.
                    .with_params(json!({
                        "reload": is_current,
                        "everything": matches!(reason, Some(RepoChangedReason::Manual | RepoChangedReason::Focus)),
                    }))
                    .on_repo(repo)]
            }),
        );
        // A parked tab gives back its processes and cached rows (the window keeps the page it shows).
        installer.subscribe(
            "Workspace.StreamsReleased",
            Arc::new(|_view, event| match event.repo {
                Some(repo) => vec![CommandRequest::new(ReleaseStreams::ID, Origin::Event).on_repo(repo)],
                None => Vec::new(),
            }),
        );
        Ok(())
    }
}

/// The history page the window shows.
#[derive(Debug, Clone)]
pub struct Page {
    /// The request that produced it (increases with every load).
    pub seq: u64,
    /// Rows, newest first.
    pub revisions: Arc<Vec<Arc<GitRevision>>>,
    /// One laid-out row per revision.
    pub graph: Arc<Vec<Arc<GraphRow>>>,
    /// The checked-out commit (`rev-parse HEAD`), authoritative even on a detached HEAD; `None` on an unborn branch.
    pub head_id: Option<String>,
}

/// The answer of the last `revisions.locate`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocateAnswer {
    /// Which answer this is; every answer has a higher number than the one before.
    pub seq: u64,
    /// The commit that was looked for.
    pub object_id: String,
    /// Its position, or `None` when it is not within the search limit.
    pub index: Option<usize>,
}

/// What a dialog shows about the commit a typed revision names (`CommitSummary` in the original).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitSummary {
    /// The first line of its message.
    pub subject: String,
    /// The local, then the remote-tracking branches that contain it.
    pub branches: Vec<String>,
    /// The tags that contain it.
    pub tags: Vec<String>,
    /// Its parents, numbered from 1, when it is a merge (two or more parents): what Cherry pick and Revert list so a mainline can be
    /// chosen (`useParents`). Empty for any other commit.
    #[serde(default)]
    pub parents: Vec<ParentSummary>,
}

/// One parent of a merge commit (`ParentInfo`: its number and the revision's subject, author and date).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParentSummary {
    /// 1 for the first parent (`-m 1`).
    pub number: usize,
    pub subject: String,
    pub author: String,
    /// Unix seconds; 0 means "not set".
    pub author_unix_time: i64,
}

/// The answer of the last `revisions.resolve`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveAnswer {
    /// What the user typed.
    pub expression: String,
    /// The commit it names, if any.
    pub object_id: Option<String>,
    /// Its subject and the refs that contain it; `None` when there is no commit or git could not read it.
    pub summary: Option<CommitSummary>,
    /// The number of this answer (1 for the session's first, then growing): a caller that asked again tells a new answer from the
    /// one that was already there, even when the text is the same.
    pub seq: u64,
}

/// One commit a rebase would re-apply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RangeEntry {
    pub object_id: String,
    pub subject: String,
    /// Its whole message (what a `reword` starts from).
    pub message: String,
}

/// The answer of the last `revisions.range`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeAnswer {
    /// The commit the range was read from.
    pub onto: String,
    /// What HEAD has and `onto` has not, oldest first.
    pub entries: Vec<RangeEntry>,
    /// Why git could not list them.
    pub error: Option<String>,
}

/// One commit of the chooser's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentEntry {
    pub object_id: String,
    pub subject: String,
    /// Its author's name (the chooser's filter matches it); empty when git printed none.
    pub author: String,
}

/// The answer of the last `revisions.recent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentAnswer {
    /// The newest commits of every branch, newest first.
    pub entries: Vec<RecentEntry>,
    /// Why git could not list them.
    pub error: Option<String>,
}

/// The answer of the last `revisions.mergeBase`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeBaseAnswer {
    /// The two revisions.
    pub first: String,
    /// The second revision.
    pub second: String,
    /// Their merge base, if they have one.
    pub object_id: Option<String>,
}

/// Per-session revisions state.
#[derive(Clone, Default)]
pub struct RevisionsState {
    cache: RevisionCache,
    page: Option<Page>,
    /// The number of the newest load request.
    seq: u64,
    /// The newest request, loaded again after a history change.
    last: Option<LoadParams>,
    /// How many rows the window needs back when the history changes under it (none: all that were asked for).
    needed: Option<u64>,
    error: Option<String>,
    first_page_served: bool,
    /// The first commit-graph check was scheduled (once per session).
    graph_scheduled: bool,
    located: Option<LocateAnswer>,
    resolved: Option<ResolveAnswer>,
    /// The newest resolve answer of each named slot (`revisions.resolve` with a `slot`).
    resolved_slots: std::collections::BTreeMap<String, ResolveAnswer>,
    ranged: Option<RangeAnswer>,
    recent: Option<RecentAnswer>,
    merge_base: Option<MergeBaseAnswer>,
}

impl Slice for RevisionsState {}

impl RevisionsState {
    /// The page the window shows (none before the first load).
    pub fn page(&self) -> Option<&Page> {
        self.page.as_ref()
    }
    /// Why the last load failed (a bad revision, an unborn branch); cleared by the next good load.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    /// True once a page was returned for this session (the commit-graph write waits for it).
    pub fn first_page_served(&self) -> bool {
        self.first_page_served
    }
    /// The newest locate answer.
    pub fn located(&self) -> Option<&LocateAnswer> {
        self.located.as_ref()
    }
    /// The newest resolve answer.
    pub fn resolved(&self) -> Option<&ResolveAnswer> {
        self.resolved.as_ref()
    }
    /// The newest resolve answer of `slot` (the empty slot is [`Self::resolved`]): a dialog with several boxes that each show the commit
    /// they name gives each its own slot, so one lookup does not take the other's place.
    pub fn resolved_in(&self, slot: &str) -> Option<&ResolveAnswer> {
        if slot.is_empty() {
            self.resolved.as_ref()
        } else {
            self.resolved_slots.get(slot)
        }
    }
    /// The newest range answer.
    pub fn ranged(&self) -> Option<&RangeAnswer> {
        self.ranged.as_ref()
    }
    /// The newest answer of the commit chooser's list.
    pub fn recent(&self) -> Option<&RecentAnswer> {
        self.recent.as_ref()
    }
    /// The newest merge-base answer.
    pub fn merge_base(&self) -> Option<&MergeBaseAnswer> {
        self.merge_base.as_ref()
    }
    /// How many `git log` processes this session keeps open.
    pub fn open_queries(&self) -> usize {
        self.cache.open_queries()
    }
    /// The request that is loaded again after a history change.
    pub fn last_request(&self) -> Option<&LoadParams> {
        self.last.as_ref()
    }
    /// True while a newer page than the one shown is on its way.
    pub fn is_loading(&self) -> bool {
        self.error.is_none() && self.page.as_ref().map_or(0, |page| page.seq) != self.seq
    }
    /// What `revisions.viewport` was told last.
    pub fn needed_rows(&self) -> Option<u64> {
        self.needed
    }
}

fn scoped(label: &'static str) -> CommandMeta {
    CommandMeta {
        repo_scoped: true,
        ..CommandMeta::basic(label)
    }
}

fn job_only(label: &'static str) -> CommandMeta {
    CommandMeta {
        origins: &[Origin::Job],
        ..scoped(label)
    }
}

fn session(ctx: &Ctx<'_>) -> Result<SessionId, CommandError> {
    // The kernel refuses a repo-scoped command without a session, so this is a bug, not a user error.
    ctx.repo()
        .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))
}

fn working_dir(ctx: &Ctx<'_>, id: SessionId) -> Result<PathBuf, CommandError> {
    Ok(PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir))
}

// ---------------------------------------------------------------------------------------------------------------
// load
// ---------------------------------------------------------------------------------------------------------------

/// `revisions.load`: reads a page of history for a filter and lays out its graph. "Latest request wins": a newer load
/// replaces an older one still reading.
struct Load;

impl Command for Load {
    const ID: &'static str = "revisions.load";
    type Params = LoadParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("revisions.load")
    }
    fn run(ctx: &mut Ctx<'_>, p: LoadParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = working_dir(ctx, id)?;
        // 1. Number the request; an older request's answer is dropped when it arrives.
        let state = ctx.session_mut::<RevisionsState>(id)?;
        state.seq += 1;
        let seq = state.seq;
        state.last = Some(p.clone());
        let cache = state.cache.clone();
        cache.forget_older_than(seq);
        // 2. The read runs on the Io pool: a `git log` stream, and HEAD once per change.
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("revisions/read/{}", id.0))),
            name: "revisions-read",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let error = read_rows(&module, &cache, &p, seq).err();
                CommandRequest::new(RowsRead::ID, Origin::Job)
                    .with_params(json!({ "seq": seq, "error": error }))
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

/// Reads the rows and HEAD, and parks them for the layout job.
fn read_rows(module: &GitModule, cache: &RevisionCache, p: &LoadParams, seq: u64) -> Result<(), String> {
    let (options, max_count, preview, key) = filter::query_of(&p.filter);
    // 1. The checked-out commit's line gets the graph's first column. Resolved once per change, not once per page.
    let head = cache
        .head(|| {
            let accept_unborn = ExecuteOptions {
                // Exit 1 is "no such commit": an unborn branch, not a failure.
                accept_exit_codes: vec![1],
                ..ExecuteOptions::default()
            };
            let result = module.execute(
                &rev_parse(&["--verify".into(), "--quiet".into(), "HEAD^{commit}".into()]),
                &accept_unborn,
            )?;
            let text = result.stdout_text();
            Ok(gx_git_model::try_parse_object_id(text.trim()).map(|id| id.as_str().to_owned()))
        })
        .map_err(|e| e.to_string())?;
    // 2. The rows of the query. A read that a repository event cut short (its stream was closed and dropped
    //    meanwhile) is read again from a fresh stream, so a caller never gets a page truncated by an unrelated refresh.
    let mut last = None;
    for _ in 0..3 {
        let query = cache
            .query(&key, preview, || module.open_log_stream(&options))
            .map_err(|e| e.to_string())?;
        let rows = match query.take(max_count.unwrap_or(usize::MAX)) {
            Ok(rows) => rows,
            Err(error) => {
                // A failed git (an unborn branch, a bad revision) leaves nothing to continue from.
                cache.drop_query(&key);
                return Err(error.to_string());
            }
        };
        let registered = cache.is_registered(&key, &query);
        last = Some((rows, query));
        if registered {
            break;
        }
    }
    let Some((revisions, query)) = last else {
        return Err("no rows".to_owned());
    };
    cache.put_pending(
        seq,
        cache::Pending {
            revisions,
            head,
            query,
        },
    );
    Ok(())
}

/// What the read job reports.
#[derive(Debug, Deserialize, Serialize)]
struct RowsReadParams {
    seq: u64,
    error: Option<String>,
}

/// `revisions.rowsRead`: the read job's answer; starts the layout on the Cpu pool.
struct RowsRead;

impl Command for RowsRead {
    const ID: &'static str = "revisions.rowsRead";
    type Params = RowsReadParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        job_only("revisions.rowsRead")
    }
    fn run(ctx: &mut Ctx<'_>, p: RowsReadParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<RevisionsState>(id)?;
        // 1. A newer request started meanwhile: this one's rows will never be shown.
        if p.seq != state.seq {
            return Ok(());
        }
        // 2. A failed read keeps the page the window shows and says why.
        if let Some(error) = p.error {
            state.error = Some(error.clone());
            ctx.emit(LOAD_FAILED_EVENT, Some(id), json!({ "error": error }));
            return Ok(());
        }
        let cache = state.cache.clone();
        let seq = p.seq;
        // 3. The graph layout is CPU work: its own pool, latest wins.
        ctx.spawn(JobSpec {
            pool: Pool::Cpu,
            key: Some(JobKey::new(format!("revisions/layout/{}", id.0))),
            name: "revisions-layout",
            run: Box::new(move |_env| {
                if let Some(pending) = cache.take_pending(seq) {
                    let graph = pending.query.layout(&pending.revisions, pending.head.as_deref());
                    cache.put_done(
                        seq,
                        cache::Done {
                            revisions: pending.revisions,
                            graph,
                            head: pending.head,
                        },
                    );
                }
                CommandRequest::new(PageReady::ID, Origin::Job)
                    .with_params(json!({ "seq": seq }))
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

/// What the layout job reports.
#[derive(Debug, Deserialize)]
struct PageReadyParams {
    seq: u64,
}

/// `revisions.pageReady`: the layout job's answer; the page is stored.
struct PageReady;

impl Command for PageReady {
    const ID: &'static str = "revisions.pageReady";
    type Params = PageReadyParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        job_only("revisions.pageReady")
    }
    fn run(ctx: &mut Ctx<'_>, p: PageReadyParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<RevisionsState>(id)?;
        // 1. Superseded, or its rows were dropped: nothing to show.
        if p.seq != state.seq {
            return Ok(());
        }
        let Some(done) = state.cache.take_done(p.seq) else {
            return Ok(());
        };
        // 2. The page replaces the one shown; the error of an earlier failed load is over.
        state.error = None;
        // The first page triggers the commit-graph scheduling (once; later pages change nothing).
        let first = !state.first_page_served;
        state.first_page_served = true;
        state.page = Some(Page {
            seq: p.seq,
            revisions: Arc::new(done.revisions),
            graph: Arc::new(done.graph),
            head_id: done.head,
        });
        ctx.emit(PAGE_READY_EVENT, Some(id), Value::Null);
        if first {
            commit_graph::start_pause(ctx, id)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// invalidation and release
// ---------------------------------------------------------------------------------------------------------------

/// What `revisions.invalidate` takes.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct InvalidateParams {
    /// Load the last request again (the tab is on screen).
    reload: bool,
    /// All of it, not only the rows the window needs.
    everything: bool,
}

/// `revisions.invalidate`: history may have changed; forget what was read.
struct Invalidate;

impl Command for Invalidate {
    const ID: &'static str = "revisions.invalidate";
    type Params = InvalidateParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event, Origin::Ui],
            ..scoped("revisions.invalidate")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: InvalidateParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<RevisionsState>(id)?;
        // 1. Every open `git log` is stopped and HEAD is resolved again with the next page.
        state.cache.close_all();
        let mut last = state.last.clone();
        // Rows far below the ones on screen are read again when the person scrolls to them (`rowsNeededAfterChange`).
        if let (false, Some(last), Some(needed)) = (p.everything, last.as_mut(), state.needed) {
            last.filter.max_count = last.filter.max_count.map(|count| count.min(needed));
        }
        ctx.emit(INVALIDATED_EVENT, Some(id), Value::Null);
        // 2. The tab on screen shows fresh history: it loads its last request again.
        if let (true, Some(last)) = (p.reload, last) {
            ctx.enqueue(
                CommandRequest::new(Load::ID, Origin::Event)
                    .with_params(serde_json::to_value(last).unwrap_or(Value::Null))
                    .on_repo(id),
            );
        }
        Ok(())
    }
}

/// What `revisions.viewport` takes.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ViewportParams {
    rows: Option<u64>,
}

/// `revisions.viewport`: how many rows the grid needs back after a change of the history (none: all of them).
struct Viewport;

impl Command for Viewport {
    const ID: &'static str = "revisions.viewport";
    type Params = ViewportParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("revisions.viewport")
    }
    fn run(ctx: &mut Ctx<'_>, p: ViewportParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        ctx.session_mut::<RevisionsState>(id)?.needed = p.rows;
        Ok(())
    }
}

/// `revisions.releaseStreams`: a parked tab gives back its `git log` processes and cached rows. The service stays
/// usable: the next load opens a stream again.
struct ReleaseStreams;

impl Command for ReleaseStreams {
    const ID: &'static str = "revisions.releaseStreams";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event, Origin::Ui],
            ..scoped("revisions.releaseStreams")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        ctx.session::<RevisionsState>(id)?.cache.close_streams();
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// locate / resolve / merge base
// ---------------------------------------------------------------------------------------------------------------

/// What `revisions.locate` takes.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocateParams {
    #[serde(default)]
    filter: FilterParams,
    object_id: String,
    search_limit: u64,
}

/// `revisions.locate`: the position of a commit in the history a filter describes, looking at most `searchLimit`
/// commits deep. One id-only listing: no messages are read.
struct Locate;

impl Command for Locate {
    const ID: &'static str = "revisions.locate";
    type Params = LocateParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("revisions.locate")
    }
    fn run(ctx: &mut Ctx<'_>, p: LocateParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = working_dir(ctx, id)?;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("revisions/locate/{}", id.0))),
            name: "revisions-locate",
            run: Box::new(move |env| {
                // 1. Same query as the page (so the same order), but as many ids as `searchLimit`.
                let (mut options, _, _, _) = filter::query_of(&p.filter);
                options.max_count = Some(p.search_limit);
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let index = module
                    .execute(
                        &rev_list_ids(&options),
                        &ExecuteOptions {
                            cancel: env.cancel.clone(),
                            ..ExecuteOptions::default()
                        },
                    )
                    .ok()
                    .and_then(|result| result.stdout_text().lines().position(|line| line == p.object_id));
                CommandRequest::new(Located::ID, Origin::Job)
                    .with_params(json!({ "objectId": p.object_id, "index": index }))
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

/// What the locate job reports.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocatedParams {
    object_id: String,
    index: Option<usize>,
}

/// `revisions.located`: the locate job's answer.
struct Located;

impl Command for Located {
    const ID: &'static str = "revisions.located";
    type Params = LocatedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        job_only("revisions.located")
    }
    fn run(ctx: &mut Ctx<'_>, p: LocatedParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<RevisionsState>(id)?;
        let seq = state.located.as_ref().map_or(0, |a| a.seq) + 1;
        state.located = Some(LocateAnswer {
            seq,
            object_id: p.object_id,
            index: p.index,
        });
        ctx.emit("Revisions.Located", Some(id), Value::Null);
        Ok(())
    }
}

/// What `revisions.resolve` takes.
#[derive(Debug, Deserialize)]
struct ResolveParams {
    expression: String,
    /// Which lookup this is (empty: the one every dialog with a single box shares).
    #[serde(default)]
    slot: String,
}

/// `revisions.resolve`: a user-typed revision expression (hash, partial hash, branch, tag, `HEAD~2`, ...) to a commit id.
struct Resolve;

impl Command for Resolve {
    const ID: &'static str = "revisions.resolve";
    type Params = ResolveParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("revisions.resolve")
    }
    fn run(ctx: &mut Ctx<'_>, p: ResolveParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = working_dir(ctx, id)?;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("revisions/resolve/{}/{}", id.0, p.slot))),
            name: "revisions-resolve",
            run: Box::new(move |env| {
                let trimmed = p.expression.trim().to_owned();
                let mut summary = None;
                // 1. A leading dash would be parsed by git as an option, never a revision: no process starts.
                let object_id = if trimmed.is_empty() || trimmed.starts_with('-') {
                    None
                } else {
                    let module = GitModule::new(Arc::clone(env.git), cwd);
                    let argv = [
                        "--verify".to_owned(),
                        "--quiet".to_owned(),
                        format!("{trimmed}^{{commit}}"),
                    ];
                    let options = ExecuteOptions {
                        accept_exit_codes: vec![1],
                        cancel: env.cancel.clone(),
                        ..ExecuteOptions::default()
                    };
                    let resolved = module
                        .execute(&rev_parse(&argv), &options)
                        .ok()
                        .and_then(|r| gx_git_model::try_parse_object_id(r.stdout_text().trim()));
                    // 2. A commit that exists also gets its subject and the refs that contain it (what the creating dialogs show
                    //    under their box); a read that fails leaves the summary out, the id still counts.
                    summary = resolved.as_ref().and_then(|oid| {
                        let revision = module.get_revision(oid).ok()??;
                        let containing = module.get_refs_containing(oid.as_str()).ok()?;
                        let (local, remote, tags) = gx_git_model::split_containing(&containing);
                        // 3. A merge (two or more parents) also lists them, numbered from 1, so a mainline can be chosen; a parent
                        //    that cannot be read leaves the list out whole (the dialog would offer a wrong number otherwise).
                        let parent_ids = revision.parent_ids.clone().unwrap_or_default();
                        let parents = if parent_ids.len() >= 2 {
                            parent_ids
                                .iter()
                                .enumerate()
                                .map(|(index, parent)| {
                                    let read = module.get_revision(parent).ok()??;
                                    Some(ParentSummary {
                                        number: index + 1,
                                        subject: read.subject,
                                        author: read.author.unwrap_or_default().to_string(),
                                        author_unix_time: read.author_unix_time,
                                    })
                                })
                                .collect::<Option<Vec<_>>>()
                                .unwrap_or_default()
                        } else {
                            Vec::new()
                        };
                        Some(CommitSummary {
                            subject: revision.subject,
                            branches: local.into_iter().chain(remote).collect(),
                            tags,
                            parents,
                        })
                    });
                    resolved.map(|oid| oid.as_str().to_owned())
                };
                CommandRequest::new(Resolved::ID, Origin::Job)
                    .with_params(
                        json!({ "expression": p.expression, "objectId": object_id, "summary": summary, "slot": p.slot }),
                    )
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

/// What the resolve job reports.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResolvedParams {
    expression: String,
    #[serde(default)]
    slot: String,
    object_id: Option<String>,
    #[serde(default)]
    summary: Option<CommitSummary>,
}

/// `revisions.resolved`: the resolve job's answer.
struct Resolved;

impl Command for Resolved {
    const ID: &'static str = "revisions.resolved";
    type Params = ResolvedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        job_only("revisions.resolved")
    }
    fn run(ctx: &mut Ctx<'_>, p: ResolvedParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<RevisionsState>(id)?;
        // The next number follows the answer that is there in the same slot (none yet: 1).
        let seq = state.resolved_in(&p.slot).map_or(0, |a| a.seq) + 1;
        let answer = ResolveAnswer {
            expression: p.expression,
            object_id: p.object_id,
            summary: p.summary,
            seq,
        };
        // The slot-less answer is the one every single-box dialog reads; a named slot has its own.
        if p.slot.is_empty() {
            state.resolved = Some(answer);
        } else {
            state.resolved_slots.insert(p.slot, answer);
        }
        ctx.emit("Revisions.Resolved", Some(id), Value::Null);
        Ok(())
    }
}

/// How many commits a rebase lists at most (`maxCount: 500` of the original's Rebase dialog).
const RANGE_LIMIT: u64 = 500;

/// What `revisions.range` takes.
#[derive(Debug, Deserialize)]
struct RangeParams {
    onto: String,
}

/// `revisions.range`: the commits a rebase onto `onto` would re-apply (everything HEAD has and `onto` has not), oldest first, with
/// their whole messages. A read of its own: the page the history grid shows is not touched (the original's `getRevisions` has no state).
struct Range;

impl Command for Range {
    const ID: &'static str = "revisions.range";
    type Params = RangeParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("revisions.range")
    }
    fn run(ctx: &mut Ctx<'_>, p: RangeParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        // 1. Only a commit id goes into the range: anything else could be read by git as an option or name more than one revision.
        let is_id = (4..=64).contains(&p.onto.len()) && p.onto.bytes().all(|b| b.is_ascii_hexdigit());
        if !is_id {
            return Err(CommandError::InvalidParams("onto must be a commit id".into()));
        }
        let cwd = working_dir(ctx, id)?;
        // 2. The answer of an earlier request goes away now, not when the new one arrives: a reader that asks again must never find the old
        //    answer (for the same commit or another) and take it for the new one.
        ctx.session_mut::<RevisionsState>(id)?.ranged = None;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("revisions/range/{}", id.0))),
            name: "revisions-range",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let options = LogOptions {
                    extra_args: vec![format!("{}..HEAD", p.onto)],
                    max_count: Some(RANGE_LIMIT),
                    ..LogOptions::default()
                };
                // 3. Newest first from git; the rebase replays oldest first. A commit without a loaded body has a one-line message.
                let result = module.get_revisions(&options).map(|revisions| {
                    revisions
                        .into_iter()
                        .rev()
                        .map(|r| RangeEntry {
                            object_id: r.object_id.as_str().to_owned(),
                            message: r.body.clone().unwrap_or_else(|| r.subject.clone()),
                            subject: r.subject,
                        })
                        .collect::<Vec<_>>()
                });
                let (entries, error) = match result {
                    Ok(entries) => (entries, None),
                    Err(e) => (Vec::new(), Some(e.to_string())),
                };
                CommandRequest::new(Ranged::ID, Origin::Job)
                    .with_params(json!({ "onto": p.onto, "entries": entries, "error": error }))
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

/// What the range job reports.
#[derive(Debug, Deserialize)]
struct RangedParams {
    onto: String,
    entries: Vec<RangeEntry>,
    #[serde(default)]
    error: Option<String>,
}

/// `revisions.ranged`: the range job's answer.
struct Ranged;

impl Command for Ranged {
    const ID: &'static str = "revisions.ranged";
    type Params = RangedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        job_only("revisions.ranged")
    }
    fn run(ctx: &mut Ctx<'_>, p: RangedParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        ctx.session_mut::<RevisionsState>(id)?.ranged = Some(RangeAnswer {
            onto: p.onto,
            entries: p.entries,
            error: p.error,
        });
        ctx.emit("Revisions.Ranged", Some(id), Value::Null);
        Ok(())
    }
}

/// How many commits the commit chooser lists at most (`maxCount: 1000` of the original's `ChooseCommitDialog`).
const RECENT_LIMIT: u64 = 1000;

/// `revisions.recent`: the newest commits of every branch, in git's topological order, for the commit chooser; with `currentBranch` those of
/// the checked-out branch only, for Format patch. A read of its own: the page the history
/// grid shows is not touched (the original's `getRevisions` has no state).
struct Recent;

impl Command for Recent {
    const ID: &'static str = "revisions.recent";
    type Params = Value;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("revisions.recent")
    }
    fn run(ctx: &mut Ctx<'_>, p: Value) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = working_dir(ctx, id)?;
        // Without a ref `git log` walks HEAD; `--all` is every ref (`allBranches`).
        let every_branch = p.get("currentBranch").and_then(Value::as_bool) != Some(true);
        let refs = if every_branch {
            vec!["--all".to_owned()]
        } else {
            Vec::new()
        };
        // 1. The answer of an earlier request goes away now, so a chooser that opens again never shows the old list as the new one.
        ctx.session_mut::<RevisionsState>(id)?.recent = None;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("revisions/recent/{}", id.0))),
            name: "revisions-recent",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                // 2. The chosen refs, in topological order (`buildLogOptionsFromFilter` sets `topoOrder` for a walk that is not a reflog),
                //    at most RECENT_LIMIT of them.
                let options = LogOptions {
                    extra_args: refs,
                    max_count: Some(RECENT_LIMIT),
                    topo_order: true,
                    ..LogOptions::default()
                };
                let result = module.get_revisions(&options).map(|revisions| {
                    revisions
                        .into_iter()
                        .map(|r| RecentEntry {
                            object_id: r.object_id.as_str().to_owned(),
                            subject: r.subject,
                            author: r.author.unwrap_or_default().to_string(),
                        })
                        .collect::<Vec<_>>()
                });
                // 3. A failed read becomes an empty list with git's words, which the chooser shows in place of the rows.
                let (entries, error) = match result {
                    Ok(entries) => (entries, None),
                    Err(e) => (Vec::new(), Some(e.to_string())),
                };
                CommandRequest::new(Recented::ID, Origin::Job)
                    .with_params(json!({ "entries": entries, "error": error }))
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

/// What the recent job reports.
#[derive(Debug, Deserialize)]
struct RecentedParams {
    entries: Vec<RecentEntry>,
    #[serde(default)]
    error: Option<String>,
}

/// `revisions.recented`: the recent job's answer.
struct Recented;

impl Command for Recented {
    const ID: &'static str = "revisions.recented";
    type Params = RecentedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        job_only("revisions.recented")
    }
    fn run(ctx: &mut Ctx<'_>, p: RecentedParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        ctx.session_mut::<RevisionsState>(id)?.recent = Some(RecentAnswer {
            entries: p.entries,
            error: p.error,
        });
        ctx.emit("Revisions.Recented", Some(id), Value::Null);
        Ok(())
    }
}

/// What `revisions.mergeBase` takes.
#[derive(Debug, Deserialize)]
struct MergeBaseParams {
    first: String,
    second: String,
}

/// `revisions.mergeBase`: the best common ancestor of two revisions.
struct MergeBase;

impl Command for MergeBase {
    const ID: &'static str = "revisions.mergeBase";
    type Params = MergeBaseParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("revisions.mergeBase")
    }
    fn run(ctx: &mut Ctx<'_>, p: MergeBaseParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        // 1. A revision that starts with a dash would be read by git as an option.
        if p.first.starts_with('-') || p.second.starts_with('-') {
            return Err(CommandError::InvalidParams(
                "a revision cannot start with '-'".into(),
            ));
        }
        let cwd = working_dir(ctx, id)?;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("revisions/mergebase/{}", id.0))),
            name: "revisions-merge-base",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let found = module
                    .get_merge_base(&[p.first.clone(), p.second.clone()])
                    .ok()
                    .flatten()
                    .map(|oid| oid.as_str().to_owned());
                CommandRequest::new(MergeBaseDone::ID, Origin::Job)
                    .with_params(json!({ "first": p.first, "second": p.second, "objectId": found }))
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

/// What the merge-base job reports.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MergeBaseDoneParams {
    first: String,
    second: String,
    object_id: Option<String>,
}

/// `revisions.mergeBaseDone`: the merge-base job's answer.
struct MergeBaseDone;

impl Command for MergeBaseDone {
    const ID: &'static str = "revisions.mergeBaseDone";
    type Params = MergeBaseDoneParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        job_only("revisions.mergeBaseDone")
    }
    fn run(ctx: &mut Ctx<'_>, p: MergeBaseDoneParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        ctx.session_mut::<RevisionsState>(id)?.merge_base = Some(MergeBaseAnswer {
            first: p.first,
            second: p.second,
            object_id: p.object_id,
        });
        ctx.emit("Revisions.MergeBaseDone", Some(id), Value::Null);
        Ok(())
    }
}
