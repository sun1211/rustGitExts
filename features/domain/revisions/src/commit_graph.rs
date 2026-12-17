//! Keeps git's commit-graph file (`objects/info/commit-graph`) present and fresh for an open repository, in the
//! background. Ported: $SRC packages/core/src/services/commit-graph.ts (`ensureCommitGraph`, `scheduleCommitGraph`).
//!
//! Why: `git log --topo-order` without that file loads and sorts every commit before printing the first one (~0.8 s
//! per page on 70k commits, ~0.05 s with the file), and many clones never get it.
//!
//! | Graph                                                    | What happens                          |
//! |----------------------------------------------------------|---------------------------------------|
//! | none (no file, no chain)                                 | a full write                          |
//! | exists; first check of the session and file >= 24 h old  | a `--split` write (only new commits)  |
//! | exists; history changed since the last write, >= 1 h on  | a `--split` write                     |
//! | otherwise                                                | nothing                               |
//!
//! Moments: at open, after the first page was served (or 5 s) plus a 2 s pause; after history-affecting
//! `RepoChanged`, debounced 10 s. All three are kernel timers (keyed per session, so a newer one replaces the old).
//!
//! DEVIATIONS (recorded for review): (1) state lives in a kernel slice ([`GraphBook`]) keyed by the working dir, not a
//! module-level map; (2) a write remembers the generation it STARTED with, so a change during the write is still
//! pending afterwards ($SRC used the generation at the end and would lose it); (3) `core.commitgraph` is read with
//! `config --list` like the other settings readers, and the last entry wins.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gx_contracts::Origin;
use gx_git_commands::commands::read::{config_list, rev_parse, write_commit_graph, CommitGraphOptions};
use gx_git_engine::{ExecuteOptions, GitModule};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobKey, JobSpec, Pool,
    SessionId, Slice,
};
use serde::Deserialize;
use serde_json::json;

use crate::{scoped, session, working_dir, RevisionsState};

/// At open, a graph this old is assumed to be missing commits (some may have landed while the app was closed).
pub const MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;
/// After a history change, the graph is brought up to date at most this often.
pub const RECHECK_MS: i64 = 60 * 60 * 1000;
/// Wait for the first page of history, but not longer than this, before the first check.
pub const FIRST_PAGE_WAIT_MS: u64 = 5000;
/// A pause after the first page, so the page's own work is over before another walk of the history starts.
pub const AFTER_FIRST_PAGE_PAUSE_MS: u64 = 2000;
/// History events are debounced this long before the graph is considered again (a fetch raises a burst of them).
pub const AFTER_EVENT_DEBOUNCE_MS: u64 = 10_000;
/// Most repositories whose state is remembered; the least recently used is forgotten first.
pub const MAX_TRACKED_GRAPH_STATES: usize = 200;

/// What is known about one repository's graph in this process. `generation` counts history-affecting events; a write
/// remembers the generation it covered, so "history changed since the last write" is a comparison.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GraphState {
    pub generation: u64,
    pub written_generation: u64,
    /// When the graph was last written or judged current; `None` until the first check.
    pub checked_at: Option<i64>,
}

/// What a check does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// Nothing to write; `checked_at` is remembered when it was unset.
    Skip,
    /// No graph at all: a full write.
    Full,
    /// A graph exists but is stale: append the new commits.
    Split,
}

/// Decides what to do. Pure: `mtime_ms` is the graph file's (or chain's) modification time, `None` when there is none.
pub fn plan(mtime_ms: Option<i64>, state: &GraphState, now_ms: i64) -> Plan {
    // 1. No graph: a full write (nothing to append to).
    let Some(mtime) = mtime_ms else { return Plan::Full };
    // 2. First check of the session: judge by the file's age. Later: only when history changed and an hour passed.
    let stale = match state.checked_at {
        None => now_ms - mtime >= MAX_AGE_MS,
        Some(checked) => state.generation > state.written_generation && now_ms - checked >= RECHECK_MS,
    };
    if stale {
        Plan::Split
    } else {
        Plan::Skip
    }
}

/// The states of the repositories seen so far, plus the writes in flight (one per repository at a time).
#[derive(Clone, Default)]
pub struct GraphBook {
    /// Least recently used first.
    states: Vec<(String, GraphState)>,
    /// Repository -> the session whose job is writing.
    in_flight: Vec<(String, SessionId)>,
}

impl Slice for GraphBook {}

impl GraphBook {
    /// The state of `key`, created if new; it becomes the most recently used and the oldest beyond the cap is forgotten.
    fn touch(&mut self, key: &str) -> &mut GraphState {
        // 1. Existing: move to the end. New: append a blank one.
        let entry = match self.states.iter().position(|(k, _)| k == key) {
            Some(position) => self.states.remove(position),
            None => (key.to_owned(), GraphState::default()),
        };
        self.states.push(entry);
        // 2. Beyond the cap the least recently used goes (it only loses its "checked within the hour" memory).
        while self.states.len() > MAX_TRACKED_GRAPH_STATES {
            self.states.remove(0);
        }
        let last = self.states.len() - 1;
        &mut self.states[last].1
    }

    /// Notes that commits or refs may have changed (tests; the `graphNoted` command does the same in the kernel).
    pub fn note_history_change(&mut self, key: &str) {
        self.touch(key).generation += 1;
    }

    /// How many repositories' states are held.
    pub fn tracked(&self) -> usize {
        self.states.len()
    }

    /// The remembered state of a repository (tests, diagnostics).
    pub fn state_of(&self, key: &str) -> Option<GraphState> {
        self.states.iter().find(|(k, _)| k == key).map(|(_, s)| *s)
    }
}

/// Registers the commands, the slice and the three moments.
pub fn install(installer: &mut Installer<'_>) -> Result<(), InstallError> {
    installer.slice(GraphBook::default())?;
    installer.command::<Opened>()?;
    installer.command::<Waited>()?;
    installer.command::<Noted>()?;
    installer.command::<Check>()?;
    installer.command::<Checked>()?;
    installer.command::<Closed>()?;
    // At open: the workspace announces the tab (I4: only the event name is shared).
    installer.subscribe(
        "Workspace.RepoOpened",
        Arc::new(|_view, event| match event.repo {
            Some(repo) => vec![CommandRequest::new(Opened::ID, Origin::Event).on_repo(repo)],
            None => Vec::new(),
        }),
    );
    // After history changes: a commit, a fetch, a checkout.
    installer.subscribe(
        "RepoChanged",
        Arc::new(|_view, event| {
            let Some(repo) = event.repo else { return Vec::new() };
            let reason = event
                .payload
                .get("reason")
                .and_then(gx_repo_model::reasons::to_repo_changed_reason);
            // An unknown reason cannot be shown to be irrelevant: treat it as history-affecting.
            if reason.is_some_and(|r| !gx_repo_model::reasons::is_history_affecting(r)) {
                return Vec::new();
            }
            vec![CommandRequest::new(Noted::ID, Origin::Event).on_repo(repo)]
        }),
    );
    installer.subscribe(
        "Workspace.SessionClosed",
        Arc::new(|_view, event| match event.repo {
            Some(repo) => {
                vec![CommandRequest::new(Closed::ID, Origin::Event).with_params(json!({ "repo": repo.0 }))]
            }
            None => Vec::new(),
        }),
    );
    Ok(())
}

fn wait_key(id: SessionId) -> String {
    format!("revisions/graph/wait/{}", id.0)
}
fn open_key(id: SessionId) -> String {
    format!("revisions/graph/open/{}", id.0)
}
fn event_key(id: SessionId) -> String {
    format!("revisions/graph/event/{}", id.0)
}

/// The first page was served (or the wait ran out): the first check comes after a short pause. Once per session.
pub(crate) fn start_pause(ctx: &mut Ctx<'_>, id: SessionId) -> Result<(), CommandError> {
    let state = ctx.session_mut::<RevisionsState>(id)?;
    // 1. A second trigger (the page after the 5 s wait) must not restart the pause.
    if state.graph_scheduled {
        return Ok(());
    }
    state.graph_scheduled = true;
    // 2. The wait is over either way.
    ctx.cancel_timer(&wait_key(id));
    let request = CommandRequest::new(Check::ID, Origin::Timer).on_repo(id);
    ctx.timer_after(
        &open_key(id),
        Duration::from_millis(AFTER_FIRST_PAGE_PAUSE_MS),
        request,
    );
    Ok(())
}

/// `revisions.graphOpened`: a tab opened; the first check waits for its first page, but at most 5 s.
struct Opened;

impl Command for Opened {
    const ID: &'static str = "revisions.graphOpened";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..scoped("revisions.graphOpened")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let request = CommandRequest::new(Waited::ID, Origin::Timer).on_repo(id);
        ctx.timer_after(&wait_key(id), Duration::from_millis(FIRST_PAGE_WAIT_MS), request);
        Ok(())
    }
}

/// `revisions.graphWaited`: no page came within 5 s; go on anyway.
struct Waited;

impl Command for Waited {
    const ID: &'static str = "revisions.graphWaited";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Timer],
            ..scoped("revisions.graphWaited")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        start_pause(ctx, id)
    }
}

/// `revisions.graphNoted`: history may have changed; the next check may bring the graph up to date (debounced 10 s).
struct Noted;

impl Command for Noted {
    const ID: &'static str = "revisions.graphNoted";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..scoped("revisions.graphNoted")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let key = working_dir(ctx, id)?.to_string_lossy().into_owned();
        ctx.slice_mut::<GraphBook>()?.note_history_change(&key);
        // Every change restarts the quiet period (the timer of the same key is replaced).
        let request = CommandRequest::new(Check::ID, Origin::Timer).on_repo(id);
        ctx.timer_after(
            &event_key(id),
            Duration::from_millis(AFTER_EVENT_DEBOUNCE_MS),
            request,
        );
        Ok(())
    }
}

/// What the job reports.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckedParams {
    key: String,
    /// "none" (graph is fine), "full", "split", "off" (user disabled it / git cannot say) or "failed".
    outcome: String,
    /// The generation the check started with (what a write covered).
    generation: u64,
    now: i64,
}

/// `revisions.graphCheck`: looks at the graph and writes it when needed. Never an error: only an optimization.
struct Check;

impl Command for Check {
    const ID: &'static str = "revisions.graphCheck";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Timer],
            ..scoped("revisions.graphCheck")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = working_dir(ctx, id)?;
        let key = cwd.to_string_lossy().into_owned();
        let now = ctx.now_ms();
        // 1. One write per repository at a time (reopening a tab must not start a second one). A job whose session
        //    is gone never reports back, so its mark is stale and ignored.
        let live: Vec<SessionId> = ctx.view().sessions().to_vec();
        let book = ctx.slice_mut::<GraphBook>()?;
        book.in_flight.retain(|(_, owner)| live.contains(owner));
        if book.in_flight.iter().any(|(k, _)| *k == key) {
            return Ok(());
        }
        book.in_flight.push((key.clone(), id));
        let snapshot = *book.touch(&key);
        // 2. Nobody waits for this: it runs on the Io pool with background read priority.
        let job_key = key.clone();
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("revisions/graph/{}", id.0))),
            name: "revisions-commit-graph",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd.clone()).background();
                let outcome = ensure(&module, &cwd, &snapshot, now);
                CommandRequest::new(Checked::ID, Origin::Job).with_params(json!({
                    "key": job_key,
                    "outcome": outcome,
                    "generation": snapshot.generation,
                    "now": now,
                }))
            }),
        });
        Ok(())
    }
}

/// The job's work. Returns the outcome name; never fails (a read-only repository or an old git leaves everything
/// working as before).
fn ensure(module: &GitModule, cwd: &Path, state: &GraphState, now: i64) -> &'static str {
    // 1. The user switched the feature off (`core.commitgraph=false`): git would ignore the file anyway.
    let Ok(listed) = module.execute(&config_list(None), &ExecuteOptions::default()) else {
        return "failed";
    };
    let entries = gx_git_parsers::config::parse_config_list_output(&listed.stdout);
    if gx_git_parsers::config::get_last_config_value(&entries, "core.commitgraph") == Some("false") {
        return "off";
    }
    // 2. `--git-path` resolves linked worktrees and `GIT_OBJECT_DIRECTORY`; it may answer relative to the working dir.
    let argv = ["--git-path".to_owned(), "objects/info/commit-graph".to_owned()];
    let Ok(located) = module.execute(&rev_parse(&argv), &ExecuteOptions::default()) else {
        return "off";
    };
    let printed = located.stdout_text().trim().to_owned();
    if printed.is_empty() {
        return "off";
    }
    let path = resolve_from(cwd, &printed);
    // 3. A split graph (`commit-graphs/commit-graph-chain`, from `git maintenance` or our own split write) counts too.
    let chain = path
        .parent()
        .map(|dir| dir.join("commit-graphs").join("commit-graph-chain"));
    let mtime = modified_ms(&path).or_else(|| chain.and_then(|c| modified_ms(&c)));
    // 4. Decide, then write.
    let (options, name) = match plan(mtime, state, now) {
        Plan::Skip => return "none",
        Plan::Full => (CommitGraphOptions { split: false }, "full"),
        Plan::Split => (CommitGraphOptions { split: true }, "split"),
    };
    match module.execute(&write_commit_graph(&options), &ExecuteOptions::default()) {
        Ok(_) => name,
        Err(_) => "failed",
    }
}

/// `path` as git printed it, made absolute against `base` when it is relative.
fn resolve_from(base: &Path, printed: &str) -> PathBuf {
    let path = PathBuf::from(printed);
    if path.is_absolute() {
        path
    } else {
        base.join(path)
    }
}

/// A file's modification time in ms since the epoch, or `None` when it cannot be read.
fn modified_ms(path: &Path) -> Option<i64> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

/// `revisions.graphChecked`: records what the check did.
struct Checked;

impl Command for Checked {
    const ID: &'static str = "revisions.graphChecked";
    type Params = CheckedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..CommandMeta::basic("revisions.graphChecked")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: CheckedParams) -> Result<(), CommandError> {
        let book = ctx.slice_mut::<GraphBook>()?;
        // 1. The write is over, whatever it did.
        book.in_flight.retain(|(k, _)| *k != p.key);
        let state = book.touch(&p.key);
        match p.outcome.as_str() {
            // 2. A write covered the generation it started with.
            "full" | "split" => {
                state.written_generation = p.generation;
                state.checked_at = Some(p.now);
            }
            // 3. Judged current: remembered once, so the next check is an "hour later" one.
            "none" => {
                state.checked_at.get_or_insert(p.now);
            }
            // 4. Switched off, unreadable or failed: nothing is learned.
            _ => {}
        }
        Ok(())
    }
}

/// What `revisions.graphClosed` takes (the session no longer exists).
#[derive(Debug, Deserialize)]
struct ClosedParams {
    repo: u64,
}

/// `revisions.graphClosed`: the tab closed; its pending moments go.
struct Closed;

impl Command for Closed {
    const ID: &'static str = "revisions.graphClosed";
    type Params = ClosedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Event],
            ..CommandMeta::basic("revisions.graphClosed")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ClosedParams) -> Result<(), CommandError> {
        let id = SessionId(p.repo);
        ctx.cancel_timer(&wait_key(id));
        ctx.cancel_timer(&open_key(id));
        ctx.cancel_timer(&event_key(id));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 100 * 24 * 60 * 60 * 1000;

    fn first() -> GraphState {
        GraphState::default()
    }

    fn later(generation: u64, written: u64, checked_ago: i64) -> GraphState {
        GraphState {
            generation,
            written_generation: written,
            checked_at: Some(NOW - checked_ago),
        }
    }

    #[test]
    fn no_graph_means_a_full_write_whatever_the_state() {
        assert_eq!(plan(None, &first(), NOW), Plan::Full);
        assert_eq!(plan(None, &later(0, 0, 1), NOW), Plan::Full);
    }

    #[test]
    fn the_first_check_judges_by_the_files_age_with_the_day_boundary_inclusive() {
        assert_eq!(plan(Some(NOW - MAX_AGE_MS + 1), &first(), NOW), Plan::Skip);
        assert_eq!(plan(Some(NOW - MAX_AGE_MS), &first(), NOW), Plan::Split);
        assert_eq!(plan(Some(NOW - 9 * MAX_AGE_MS), &first(), NOW), Plan::Split);
    }

    #[test]
    fn later_checks_need_a_history_change_and_an_hour_with_the_hour_boundary_inclusive() {
        // The file's age no longer matters once a check happened.
        let ancient = Some(0);
        assert_eq!(plan(ancient, &later(0, 0, 10 * RECHECK_MS), NOW), Plan::Skip);
        assert_eq!(plan(ancient, &later(1, 1, 10 * RECHECK_MS), NOW), Plan::Skip);
        assert_eq!(plan(ancient, &later(1, 0, RECHECK_MS - 1), NOW), Plan::Skip);
        assert_eq!(plan(ancient, &later(1, 0, RECHECK_MS), NOW), Plan::Split);
        assert_eq!(plan(ancient, &later(5, 2, 3 * RECHECK_MS), NOW), Plan::Split);
    }

    #[test]
    fn touching_a_state_moves_it_to_the_newest_place() {
        let mut book = GraphBook::default();
        book.note_history_change("a");
        book.note_history_change("b");
        book.note_history_change("a");
        assert_eq!(book.state_of("a").map(|s| s.generation), Some(2));
        assert_eq!(book.state_of("b").map(|s| s.generation), Some(1));
        assert_eq!(book.tracked(), 2);
    }
}
