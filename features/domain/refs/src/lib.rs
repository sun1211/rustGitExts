//! Feature `refs`: branches, remotes, tags, stashes, submodules and worktrees for the left panel, and the
//! per-commit facts of the commit-info panel. Ported: $SRC packages/core/src/services/{refs-service,
//! repository-info-service}.ts (`getRefs`, `getOverview`, `getCommitDetails`).
//!
//! - `refs.load` reads the refs and the overview in one job (latest request wins) and replaces what the session shows.
//! - `refs.commitDetails{objectId}` reads one commit's describe, containing branches and tags (latest wins).
//! - A history-affecting `RepoChanged` reloads for the tab on screen once something was loaded (what the
//!   `useRefs` hook did); a parked tab is told again when it is back (the status feature re-announces its held change).
//!
//! DEVIATIONS (for review): `getBranches/getRemoteBranches/getTags` are selectors over the one loaded list, not three
//! reads (one `for-each-ref` serves them all); `resolveRevision`, `getMergeBase` live in `revisions` (P3-04);
//! `grep`, `getObjectText`, `getTree`, `getFileContent`, `getConfigEntries` belong to `files` / `settings`.

use std::sync::Arc;

use gx_contracts::Origin;
use gx_git_commands::commands::read::{DescribeOptions, RefsFilter};
use gx_git_engine::GitModule;
use gx_git_model::{
    try_parse_object_id, BranchTracking, GitRef, GitRevision, RefKind, Remote, Stash, Submodule, Worktree,
};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, SessionId, Slice,
};
use gx_repo_model::reasons::{is_history_affecting, to_repo_changed_reason};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Announced when a load finished (payload null; `repo` = the session).
pub const LOADED_EVENT: &str = "Refs.Loaded";
/// Announced when a load failed.
pub const LOAD_FAILED_EVENT: &str = "Refs.LoadFailed";

const LOCAL_PREFIX: &str = "refs/heads/";
const REMOTE_PREFIX: &str = "refs/remotes/";
const TAG_PREFIX: &str = "refs/tags/";

/// What the left panel and the toolbar show next to the refs (`RepositoryOverview`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    /// `None` on a detached HEAD.
    pub current_branch: Option<String>,
    pub tracking: Vec<BranchTracking>,
    pub remotes: Vec<Remote>,
    pub stashes: Vec<Stash>,
    pub submodules: Vec<Submodule>,
    pub worktrees: Vec<Worktree>,
    /// The effective `user.email` (the last entry wins), as configured; the grid tints the commits written by it.
    #[serde(default)]
    pub user_email: Option<String>,
}

/// One commit's facts for the commit-info panel (`CommitDetails`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetails {
    pub object_id: String,
    pub revision: Option<GitRevision>,
    pub describe: Option<String>,
    /// Short names of local branches containing the commit.
    pub local_branches: Vec<String>,
    /// Short names of remote-tracking branches containing the commit.
    pub remote_branches: Vec<String>,
    pub tags: Vec<String>,
}

/// Splits `for-each-ref --contains` names into branches and tags. Pure.
pub fn split_containing(names: &[String]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let strip = |prefix: &str, keep: &dyn Fn(&str) -> bool| -> Vec<String> {
        names
            .iter()
            .filter(|n| n.starts_with(prefix) && keep(n))
            .map(|n| n[prefix.len()..].to_owned())
            .collect()
    };
    (
        strip(LOCAL_PREFIX, &|_| true),
        // 1. `origin/HEAD` is a symbolic alias of another remote branch, not a branch worth listing.
        strip(REMOTE_PREFIX, &|n| !n.ends_with("/HEAD")),
        strip(TAG_PREFIX, &|_| true),
    )
}

/// Per-session refs state.
#[derive(Clone, Default)]
pub struct RefsState {
    seq: u64,
    loaded_once: bool,
    refs: Vec<GitRef>,
    overview: Option<Overview>,
    error: Option<String>,
    details_seq: u64,
    details: Option<CommitDetails>,
}

impl Slice for RefsState {}

impl RefsState {
    /// Every branch, remote branch and tag read (tag dereference entries included, as git prints them).
    pub fn refs(&self) -> &[GitRef] {
        &self.refs
    }
    fn of_kind(&self, kind: RefKind) -> Vec<&GitRef> {
        self.refs.iter().filter(|r| r.kind == kind).collect()
    }
    /// Local branches.
    pub fn branches(&self) -> Vec<&GitRef> {
        self.of_kind(RefKind::Head)
    }
    /// Remote-tracking branches.
    pub fn remote_branches(&self) -> Vec<&GitRef> {
        self.of_kind(RefKind::Remote)
    }
    /// Tags.
    pub fn tags(&self) -> Vec<&GitRef> {
        self.of_kind(RefKind::Tag)
    }
    /// The overview of the last good load.
    pub fn overview(&self) -> Option<&Overview> {
        self.overview.as_ref()
    }
    /// Why the last load failed; cleared by the next good one.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    /// The details of the last requested commit.
    pub fn details(&self) -> Option<&CommitDetails> {
        self.details.as_ref()
    }
}

/// The feature.
pub struct RefsFeature;

impl Feature for RefsFeature {
    fn id(&self) -> &'static str {
        "refs"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.session_slice::<RefsState>()?;
        installer.command::<Load>()?;
        installer.command::<Loaded>()?;
        installer.command::<CommitDetailsCmd>()?;
        installer.command::<DetailsLoaded>()?;
        installer.subscribe(
            "RepoChanged",
            Arc::new(|view, event| {
                let Some(repo) = event.repo else { return Vec::new() };
                let reason = event.payload.get("reason").and_then(to_repo_changed_reason);
                // An unknown reason cannot be shown to be irrelevant: treat it as history-affecting.
                if reason.is_some_and(|r| !is_history_affecting(r)) {
                    return Vec::new();
                }
                // Only a tab that showed refs and is on screen reads again.
                let wanted = view.session::<RefsState>(repo).is_some_and(|s| s.loaded_once);
                if wanted && view.active_session() == Some(repo) {
                    vec![CommandRequest::new(Load::ID, Origin::Event).on_repo(repo)]
                } else {
                    Vec::new()
                }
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

fn working_dir(ctx: &Ctx<'_>, id: SessionId) -> Result<std::path::PathBuf, CommandError> {
    Ok(std::path::PathBuf::from(
        &ctx.session::<gx_contracts::RepoSessionInfo>(id)?.working_dir,
    ))
}

/// The overview: the six reads `getOverview` made at once.
fn read_overview(module: &GitModule) -> Result<Overview, String> {
    let e = |error: gx_git_model::GitExtError| error.to_string();
    Ok(Overview {
        current_branch: module.get_current_branch().map_err(e)?,
        tracking: module.get_branch_tracking().map_err(e)?,
        remotes: module.get_remotes().map_err(e)?,
        stashes: module.get_stashes().map_err(e)?,
        submodules: module.get_submodules().map_err(e)?,
        worktrees: module.get_worktrees().map_err(e)?,
        // The identity is optional: a repository without one simply tints nothing.
        user_email: module.get_setting("user.email").map_err(e)?,
    })
}

/// `refs.load`: reads the refs and the overview. Latest request wins.
struct Load;

impl Command for Load {
    const ID: &'static str = "refs.load";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("refs.load")
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = working_dir(ctx, id)?;
        // 1. Number the request; an older answer is dropped when it arrives.
        let state = ctx.session_mut::<RefsState>(id)?;
        state.seq += 1;
        state.loaded_once = true;
        let seq = state.seq;
        // 2. The reads run on the Io pool.
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("refs/load/{}", id.0))),
            name: "refs-load",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let result = module
                    .get_refs(RefsFilter::All)
                    .map_err(|e| e.to_string())
                    .and_then(|refs| read_overview(&module).map(|overview| (refs, overview)));
                let params = match result {
                    Ok((refs, overview)) => {
                        json!({ "seq": seq, "refs": refs, "overview": overview, "error": null })
                    }
                    Err(error) => json!({ "seq": seq, "refs": [], "overview": null, "error": error }),
                };
                CommandRequest::new(Loaded::ID, Origin::Job)
                    .with_params(params)
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct LoadedParams {
    seq: u64,
    refs: Vec<GitRef>,
    overview: Option<Overview>,
    error: Option<String>,
}

/// `refs.loaded`: a load finished.
struct Loaded;

impl Command for Loaded {
    const ID: &'static str = "refs.loaded";
    type Params = LoadedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        job_only("refs.loaded")
    }
    fn run(ctx: &mut Ctx<'_>, p: LoadedParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<RefsState>(id)?;
        // 1. Superseded: nothing to show.
        if p.seq != state.seq {
            return Ok(());
        }
        // 2. A failed load keeps what the panel shows and says why.
        if let Some(error) = p.error {
            state.error = Some(error);
            ctx.emit(LOAD_FAILED_EVENT, Some(id), Value::Null);
            return Ok(());
        }
        state.error = None;
        state.refs = p.refs;
        state.overview = p.overview;
        ctx.emit(LOADED_EVENT, Some(id), Value::Null);
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DetailsParams {
    object_id: String,
}

/// `refs.commitDetails`: reads one commit's describe and containing refs. Latest request wins.
struct CommitDetailsCmd;

impl Command for CommitDetailsCmd {
    const ID: &'static str = "refs.commitDetails";
    type Params = DetailsParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        scoped("refs.commitDetails")
    }
    fn run(ctx: &mut Ctx<'_>, p: DetailsParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = working_dir(ctx, id)?;
        // 1. Only a real object id reaches git (a leading dash would be an option).
        let Some(object_id) = try_parse_object_id(&p.object_id) else {
            return Err(CommandError::InvalidParams(format!(
                "not an object id: {}",
                p.object_id
            )));
        };
        let state = ctx.session_mut::<RefsState>(id)?;
        state.details_seq += 1;
        let seq = state.details_seq;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("refs/details/{}", id.0))),
            name: "refs-details",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let read = || -> Result<CommitDetails, String> {
                    let e = |error: gx_git_model::GitExtError| error.to_string();
                    let revision = module.get_revision(&object_id).map_err(e)?;
                    let describe = module
                        .get_describe(
                            object_id.as_str(),
                            &DescribeOptions {
                                tags: true,
                                always: false,
                            },
                        )
                        .map_err(e)?;
                    // Branches and tags from one `for-each-ref --contains` process instead of two history walks.
                    let containing = module.get_refs_containing(object_id.as_str()).map_err(e)?;
                    let (local_branches, remote_branches, tags) = split_containing(&containing);
                    Ok(CommitDetails {
                        object_id: object_id.as_str().to_owned(),
                        revision,
                        describe,
                        local_branches,
                        remote_branches,
                        tags,
                    })
                };
                let params = match read() {
                    Ok(details) => json!({ "seq": seq, "details": details, "error": null }),
                    Err(error) => json!({ "seq": seq, "details": null, "error": error }),
                };
                CommandRequest::new(DetailsLoaded::ID, Origin::Job)
                    .with_params(params)
                    .on_repo(id)
            }),
        });
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct DetailsLoadedParams {
    seq: u64,
    details: Option<CommitDetails>,
    error: Option<String>,
}

/// `refs.detailsLoaded`: a details read finished.
struct DetailsLoaded;

impl Command for DetailsLoaded {
    const ID: &'static str = "refs.detailsLoaded";
    type Params = DetailsLoadedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        job_only("refs.detailsLoaded")
    }
    fn run(ctx: &mut Ctx<'_>, p: DetailsLoadedParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<RefsState>(id)?;
        if p.seq != state.details_seq {
            return Ok(());
        }
        // A failed read leaves the previous details and the error in the shared slot.
        if let Some(error) = p.error {
            state.error = Some(error);
            return Ok(());
        }
        state.details = p.details;
        Ok(())
    }
}
