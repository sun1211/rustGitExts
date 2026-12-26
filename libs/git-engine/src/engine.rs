//! The `GitRepository` engine interface and its CLI implementation (architect §4.4, §4.3 `engines/cli`).
//! Ported: $SRC packages/core/src/engines/{git-repository,cli}.ts.
//!
//! `GitRepository` is the one surface every service calls, so services never know which engine runs underneath.
//! Blocking API (SD3): callers run it on an Io-pool thread; cancelling is a `CancelToken`, which the platform
//! runner turns into a process-tree kill.
//!
//! Deviations from `$SRC`:
//! - `read_revisions` hands its batches to a callback instead of an async iterator;
//! - `execute` cannot "settle the moment the signal aborts" while a hook keeps a pipe open (`rejectOnAbort`): the
//!   runner kills the process tree on cancel, which is what makes the pipes close (P2 `StdGitRunner`);
//! - no `interactive` hooks (the askpass bridge lives in the platform runner);
//! - `get_file_content` returns bytes (a binary file is not text); `get_diff` decodes lossily.

use crate::execution::StderrSink;
use crate::log_stream::RevisionStream;
use crate::module::{ExecuteOptions, GitModule};
use gx_contracts::{CancelToken, GitRunner};
use gx_git_commands::commands::read::{
    ConfigScope, DescribeOptions, DiffFileOptions, DiffOptions, LogOptions, LsTreeOptions, RefsFilter,
    StatusOptions,
};
use gx_git_commands::GitCommand;
use gx_git_model::{
    AheadBehind, BlameLine, BranchTracking, Conflict, GitExtError, GitItemStatus, GitRef, GitRevision,
    ObjectId, RelativePath, Remote, RepoState, Stash, Submodule, Worktree,
};
use gx_git_parsers::{DiffNumstatEntry, FilledCredential, GitConfigEntry, ReflogEntry, TreeEntry};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A feature an engine may fully, partly, or not at all support (architect §4.5). The UI reads the capabilities
/// and hides/disables features from this data; it never branches on engine or platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EngineFeature {
    Log,
    Status,
    Diff,
    Blame,
    Commit,
    Amend,
    StageLines,
    Branch,
    Tag,
    Checkout,
    Merge,
    Rebase,
    RebaseInteractive,
    CherryPick,
    Revert,
    Reset,
    Stash,
    Clean,
    Fetch,
    Pull,
    Push,
    Clone,
    RemotesSsh,
    RemotesHttps,
    Submodules,
    Worktrees,
    SparseCheckout,
    Bisect,
    Reflog,
    Notes,
    GpgSign,
    GpgVerify,
    FormatPatch,
    ApplyPatch,
    Archive,
    Gc,
    Fsck,
    Lfs,
    Hooks,
    ExternalTools,
    Console,
}

impl EngineFeature {
    /// Every feature, in the order of `$SRC` `EngineFeature`.
    pub const ALL: [EngineFeature; 41] = [
        Self::Log,
        Self::Status,
        Self::Diff,
        Self::Blame,
        Self::Commit,
        Self::Amend,
        Self::StageLines,
        Self::Branch,
        Self::Tag,
        Self::Checkout,
        Self::Merge,
        Self::Rebase,
        Self::RebaseInteractive,
        Self::CherryPick,
        Self::Revert,
        Self::Reset,
        Self::Stash,
        Self::Clean,
        Self::Fetch,
        Self::Pull,
        Self::Push,
        Self::Clone,
        Self::RemotesSsh,
        Self::RemotesHttps,
        Self::Submodules,
        Self::Worktrees,
        Self::SparseCheckout,
        Self::Bisect,
        Self::Reflog,
        Self::Notes,
        Self::GpgSign,
        Self::GpgVerify,
        Self::FormatPatch,
        Self::ApplyPatch,
        Self::Archive,
        Self::Gc,
        Self::Fsck,
        Self::Lfs,
        Self::Hooks,
        Self::ExternalTools,
        Self::Console,
    ];

    /// The kebab-case name `$SRC` (and the UI contract) uses.
    pub fn name(self) -> &'static str {
        match self {
            Self::Log => "log",
            Self::Status => "status",
            Self::Diff => "diff",
            Self::Blame => "blame",
            Self::Commit => "commit",
            Self::Amend => "amend",
            Self::StageLines => "stage-lines",
            Self::Branch => "branch",
            Self::Tag => "tag",
            Self::Checkout => "checkout",
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::RebaseInteractive => "rebase-interactive",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
            Self::Reset => "reset",
            Self::Stash => "stash",
            Self::Clean => "clean",
            Self::Fetch => "fetch",
            Self::Pull => "pull",
            Self::Push => "push",
            Self::Clone => "clone",
            Self::RemotesSsh => "remotes-ssh",
            Self::RemotesHttps => "remotes-https",
            Self::Submodules => "submodules",
            Self::Worktrees => "worktrees",
            Self::SparseCheckout => "sparse-checkout",
            Self::Bisect => "bisect",
            Self::Reflog => "reflog",
            Self::Notes => "notes",
            Self::GpgSign => "gpg-sign",
            Self::GpgVerify => "gpg-verify",
            Self::FormatPatch => "format-patch",
            Self::ApplyPatch => "apply-patch",
            Self::Archive => "archive",
            Self::Gc => "gc",
            Self::Fsck => "fsck",
            Self::Lfs => "lfs",
            Self::Hooks => "hooks",
            Self::ExternalTools => "external-tools",
            Self::Console => "console",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineCapabilityLevel {
    Full,
    Partial,
    None,
}

/// The level of every [`EngineFeature`] an engine offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineCapabilities {
    levels: Vec<(EngineFeature, EngineCapabilityLevel)>,
}

impl EngineCapabilities {
    /// Every feature at the same level.
    pub fn all(level: EngineCapabilityLevel) -> Self {
        Self {
            levels: EngineFeature::ALL.iter().map(|f| (*f, level)).collect(),
        }
    }

    pub fn level(&self, feature: EngineFeature) -> EngineCapabilityLevel {
        self.levels
            .iter()
            .find(|(f, _)| *f == feature)
            .map_or(EngineCapabilityLevel::None, |(_, level)| *level)
    }
}

/// One file's diff request: the file plus the options of `diff_file` (selection, whitespace, context, no-index).
#[derive(Clone, Debug, Default)]
pub struct DiffRequest {
    pub path: String,
    pub options: DiffFileOptions,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffResult {
    pub patch: String,
}

#[derive(Clone, Debug, Default)]
pub struct BlameRequest {
    pub path: String,
    pub revision: Option<String>,
}

/// Where a running command's output goes.
#[derive(Default)]
pub struct OperationSink<'a> {
    /// Gets the complete stdout once the command succeeded.
    pub on_output: Option<&'a mut dyn FnMut(&str)>,
    /// Live stderr text while the command runs: git's transfer progress ("Writing objects:  62% (186/300)").
    pub on_progress: Option<StderrSink>,
    /// Bytes written to the command's stdin (a commit message for `-F -`, a patch for `apply -`).
    pub stdin: Option<std::sync::Arc<[u8]>>,
    /// Extra environment for this run only (the askpass bridge's variables for a command that talks to a remote).
    pub env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationResultKind {
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationResult {
    pub kind: OperationResultKind,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

/// The engine surface `services/` calls (architect §4.4). An unsupported member returns
/// `GitExtError::UnsupportedByEngine`.
pub trait GitRepository: Send + Sync {
    fn capabilities(&self) -> EngineCapabilities;
    fn working_dir(&self) -> &Path;

    fn get_state(&self) -> Result<RepoState, GitExtError>;
    /// Batches of revisions, newest first (`RevisionService` streams these to the UI). The CLI engine yields the
    /// whole result as one batch: callers ask for bounded windows via `max_count` and issue follow-up reads.
    fn read_revisions(
        &self,
        filter: &LogOptions,
        cancel: &CancelToken,
        on_batch: &mut dyn FnMut(Vec<GitRevision>),
    ) -> Result<(), GitExtError>;
    /// The whole history `filter` describes (`max_count`/`skip` ignored) as one open stream, read a page at a time.
    /// `None`: this engine has no stream and is paged with `read_revisions` and `skip` instead.
    fn open_revision_stream(
        &self,
        _filter: &LogOptions,
    ) -> Option<Result<Box<dyn RevisionStream>, GitExtError>> {
        None
    }
    fn get_refs(&self, filter: RefsFilter) -> Result<Vec<GitRef>, GitExtError>;
    fn get_status(&self, query: &StatusOptions) -> Result<Vec<GitItemStatus>, GitExtError>;
    /// The changed-file list between two revisions (or index/worktree when omitted): the file picker of a diff view.
    fn get_changed_files(&self, request: &DiffOptions) -> Result<Vec<GitItemStatus>, GitExtError>;
    /// Added/removed line counts per changed file for the same selection `get_changed_files` lists.
    fn get_diff_stat(&self, request: &DiffOptions) -> Result<Vec<DiffNumstatEntry>, GitExtError>;
    fn get_diff(&self, request: &DiffRequest) -> Result<DiffResult, GitExtError>;
    fn get_blame(&self, request: &BlameRequest) -> Result<Vec<BlameLine>, GitExtError>;
    fn get_file_content(&self, revision: &str, path: &str) -> Result<Vec<u8>, GitExtError>;
    fn get_conflicted_file_paths(&self) -> Result<Vec<RelativePath>, GitExtError>;
    fn get_conflicts(&self) -> Result<Vec<Conflict>, GitExtError>;
    fn get_reflog(&self, reference: &str) -> Result<Vec<ReflogEntry>, GitExtError>;
    fn get_submodules(&self) -> Result<Vec<Submodule>, GitExtError>;
    fn get_worktrees(&self) -> Result<Vec<Worktree>, GitExtError>;
    fn get_merge_base(&self, revisions: &[String]) -> Result<Option<ObjectId>, GitExtError>;
    /// The checked-out branch's short name, or `None` on a detached HEAD.
    fn get_current_branch(&self) -> Result<Option<String>, GitExtError>;
    /// One commit with its full body and notes (the commit-info panel), or `None` if it doesn't exist.
    fn get_revision(&self, object_id: &ObjectId) -> Result<Option<GitRevision>, GitExtError>;
    fn get_remotes(&self) -> Result<Vec<Remote>, GitExtError>;
    fn get_stashes(&self) -> Result<Vec<Stash>, GitExtError>;
    /// The same repository with every read it runs waiting at background priority ($SRC docs/plan/04-performance R5-03):
    /// the user's own reads overtake it in the queue and at most two background reads run at once. An engine
    /// without a read queue returns itself.
    fn background(&self) -> Box<dyn GitRepository>;
    fn get_branch_tracking(&self) -> Result<Vec<BranchTracking>, GitExtError>;
    /// Folders git ignores that hold nothing tracked, as relative paths.
    fn get_ignored_directories(&self) -> Result<Vec<String>, GitExtError>;
    fn get_ahead_behind(&self, branch: &str, upstream: &str) -> Result<Option<AheadBehind>, GitExtError>;
    fn get_branches_containing(
        &self,
        object_id: &str,
        include_remote: bool,
    ) -> Result<Vec<String>, GitExtError>;
    fn get_tags_containing(&self, object_id: &str) -> Result<Vec<String>, GitExtError>;
    /// Full names of the branches, remote-tracking branches and tags containing the commit (one git process).
    fn get_refs_containing(&self, object_id: &str) -> Result<Vec<String>, GitExtError>;
    fn get_describe(&self, revision: &str, options: &DescribeOptions) -> Result<Option<String>, GitExtError>;
    /// Files and folders at `revision` (one level, or the whole tree when `recursive`).
    fn get_tree(&self, revision: &str, options: &LsTreeOptions) -> Result<Vec<TreeEntry>, GitExtError>;
    /// Layered `git config --list` entries, optionally restricted to one scope.
    fn get_config_entries(&self, scope: Option<ConfigScope>) -> Result<Vec<GitConfigEntry>, GitExtError>;
    /// Resolves a credential for `url` via git's credential subsystem (convention §7.6).
    fn fill_credential(&self, url: &str) -> Result<FilledCredential, GitExtError>;
    /// Runs any `GitCommand`: the general door mutating services use via `OperationService`.
    fn execute(
        &self,
        command: &GitCommand,
        sink: OperationSink<'_>,
        cancel: &CancelToken,
    ) -> Result<OperationResult, GitExtError>;
}

/// `CliGitRepository`: a thin adapter from [`GitModule`] to [`GitRepository`]. Full capability: it drives the real
/// system `git`.
#[derive(Clone)]
pub struct CliGitRepository {
    working_dir: PathBuf,
    module: GitModule,
}

impl CliGitRepository {
    pub fn new(runner: Arc<dyn GitRunner>, working_dir: impl Into<PathBuf>) -> Self {
        let working_dir = working_dir.into();
        Self {
            module: GitModule::new(runner, working_dir.clone()),
            working_dir,
        }
    }

    /// The module underneath, for services that need a member the interface does not list.
    pub fn module(&self) -> &GitModule {
        &self.module
    }
}

impl GitRepository for CliGitRepository {
    fn capabilities(&self) -> EngineCapabilities {
        // The cli engine supports every feature: it is the system `git` binary itself (architect §4.5).
        EngineCapabilities::all(EngineCapabilityLevel::Full)
    }

    fn working_dir(&self) -> &Path {
        &self.working_dir
    }

    fn get_state(&self) -> Result<RepoState, GitExtError> {
        self.module.get_state()
    }

    fn read_revisions(
        &self,
        filter: &LogOptions,
        cancel: &CancelToken,
        on_batch: &mut dyn FnMut(Vec<GitRevision>),
    ) -> Result<(), GitExtError> {
        // 1. Cancelled before the read: nothing runs. 2. Cancelled while it ran: the result is dropped.
        let cancelled = || GitExtError::Cancelled("The revision read was cancelled.".to_string());
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        let revisions = self.module.get_revisions(filter)?;
        if cancel.is_cancelled() {
            return Err(cancelled());
        }
        on_batch(revisions);
        Ok(())
    }

    fn open_revision_stream(
        &self,
        filter: &LogOptions,
    ) -> Option<Result<Box<dyn RevisionStream>, GitExtError>> {
        Some(self.module.open_log_stream(filter))
    }

    fn get_refs(&self, filter: RefsFilter) -> Result<Vec<GitRef>, GitExtError> {
        self.module.get_refs(filter)
    }

    fn get_status(&self, query: &StatusOptions) -> Result<Vec<GitItemStatus>, GitExtError> {
        self.module.get_status(query)
    }

    fn get_changed_files(&self, request: &DiffOptions) -> Result<Vec<GitItemStatus>, GitExtError> {
        self.module.get_diff_files(request)
    }

    fn get_diff_stat(&self, request: &DiffOptions) -> Result<Vec<DiffNumstatEntry>, GitExtError> {
        self.module.get_diff_numstat(request)
    }

    fn get_diff(&self, request: &DiffRequest) -> Result<DiffResult, GitExtError> {
        let bytes = self.module.get_diff_content(&request.path, &request.options)?;
        Ok(DiffResult {
            patch: String::from_utf8_lossy(&bytes).into_owned(),
        })
    }

    fn get_blame(&self, request: &BlameRequest) -> Result<Vec<BlameLine>, GitExtError> {
        self.module.get_blame(&request.path, request.revision.as_deref())
    }

    fn get_file_content(&self, revision: &str, path: &str) -> Result<Vec<u8>, GitExtError> {
        self.module.get_file_content(revision, path)
    }

    fn get_conflicted_file_paths(&self) -> Result<Vec<RelativePath>, GitExtError> {
        self.module.get_conflicted_file_paths()
    }

    fn get_conflicts(&self) -> Result<Vec<Conflict>, GitExtError> {
        self.module.get_conflicts()
    }

    fn get_reflog(&self, reference: &str) -> Result<Vec<ReflogEntry>, GitExtError> {
        self.module.get_reflog(reference)
    }

    fn get_submodules(&self) -> Result<Vec<Submodule>, GitExtError> {
        self.module.get_submodules()
    }

    fn get_worktrees(&self) -> Result<Vec<Worktree>, GitExtError> {
        self.module.get_worktrees()
    }

    fn get_merge_base(&self, revisions: &[String]) -> Result<Option<ObjectId>, GitExtError> {
        self.module.get_merge_base(revisions)
    }

    fn get_current_branch(&self) -> Result<Option<String>, GitExtError> {
        self.module.get_current_branch()
    }

    fn get_revision(&self, object_id: &ObjectId) -> Result<Option<GitRevision>, GitExtError> {
        self.module.get_revision(object_id)
    }

    fn get_remotes(&self) -> Result<Vec<Remote>, GitExtError> {
        self.module.get_remotes()
    }

    fn get_stashes(&self) -> Result<Vec<Stash>, GitExtError> {
        self.module.get_stashes()
    }

    fn background(&self) -> Box<dyn GitRepository> {
        // The same repository, its reads at background priority: the module view shares slots, cache and runner.
        Box::new(Self {
            working_dir: self.working_dir.clone(),
            module: self.module.background(),
        })
    }

    fn get_branch_tracking(&self) -> Result<Vec<BranchTracking>, GitExtError> {
        self.module.get_branch_tracking()
    }

    fn get_ignored_directories(&self) -> Result<Vec<String>, GitExtError> {
        self.module.get_ignored_directories()
    }

    fn get_ahead_behind(&self, branch: &str, upstream: &str) -> Result<Option<AheadBehind>, GitExtError> {
        self.module.get_ahead_behind(branch, upstream)
    }

    fn get_branches_containing(
        &self,
        object_id: &str,
        include_remote: bool,
    ) -> Result<Vec<String>, GitExtError> {
        self.module.get_branches_containing(object_id, include_remote)
    }

    fn get_tags_containing(&self, object_id: &str) -> Result<Vec<String>, GitExtError> {
        self.module.get_tags_containing(object_id)
    }

    fn get_refs_containing(&self, object_id: &str) -> Result<Vec<String>, GitExtError> {
        self.module.get_refs_containing(object_id)
    }

    fn get_describe(&self, revision: &str, options: &DescribeOptions) -> Result<Option<String>, GitExtError> {
        self.module.get_describe(revision, options)
    }

    fn get_tree(&self, revision: &str, options: &LsTreeOptions) -> Result<Vec<TreeEntry>, GitExtError> {
        self.module.get_tree(revision, options)
    }

    fn get_config_entries(&self, scope: Option<ConfigScope>) -> Result<Vec<GitConfigEntry>, GitExtError> {
        self.module.get_config_entries(scope)
    }

    fn fill_credential(&self, url: &str) -> Result<FilledCredential, GitExtError> {
        self.module.fill_credential(url)
    }

    fn execute(
        &self,
        command: &GitCommand,
        sink: OperationSink<'_>,
        cancel: &CancelToken,
    ) -> Result<OperationResult, GitExtError> {
        let options = ExecuteOptions {
            cancel: cancel.clone(),
            on_stderr: sink.on_progress,
            stdin: sink.stdin,
            env: sink.env,
            ..ExecuteOptions::default()
        };
        match self.module.execute(command, &options) {
            Ok(result) => {
                let stdout = result.stdout_text().into_owned();
                if let Some(on_output) = sink.on_output {
                    on_output(&stdout);
                }
                Ok(OperationResult {
                    kind: OperationResultKind::Succeeded,
                    stdout,
                    stderr: result.stderr_text().into_owned(),
                    exit_code: result.exit_code,
                })
            }
            // Cancellation surfaces as "no error" to the UI (convention §10); the caller checks `kind`.
            Err(_) if cancel.is_cancelled() => Ok(OperationResult {
                kind: OperationResultKind::Cancelled,
                stdout: String::new(),
                stderr: String::new(),
                exit_code: -1,
            }),
            Err(GitExtError::Git {
                exit_code, stderr, ..
            }) => Ok(OperationResult {
                kind: OperationResultKind::Failed,
                stdout: String::new(),
                stderr,
                exit_code,
            }),
            Err(other) => Err(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_git_commands::read_command;
    use gx_test_support::{FakeGitRunner, FakeResult};
    use std::sync::Mutex;

    fn repo(runner: &Arc<FakeGitRunner>) -> CliGitRepository {
        CliGitRepository::new(Arc::clone(runner) as Arc<dyn GitRunner>, "/repo")
    }

    fn fake(results: Vec<FakeResult>) -> Arc<FakeGitRunner> {
        let runner = Arc::new(FakeGitRunner::new());
        for r in results {
            runner.enqueue(r);
        }
        runner
    }

    // Ported: $SRC test/engines/cli.test.ts
    #[test]
    fn engine_cli_reports_full_capability_for_every_feature() {
        let caps = repo(&fake(vec![])).capabilities();
        assert_eq!(caps.level(EngineFeature::Rebase), EngineCapabilityLevel::Full);
        assert_eq!(caps.level(EngineFeature::Log), EngineCapabilityLevel::Full);
        // Every one of the 41 features, not only the two above.
        assert!(EngineFeature::ALL
            .iter()
            .all(|f| caps.level(*f) == EngineCapabilityLevel::Full));
        assert_eq!(EngineFeature::ALL.len(), 41);
    }

    #[test]
    fn engine_cli_read_revisions_yields_one_batch_with_the_parsed_revisions() {
        let record = [
            &"a".repeat(40),
            &"b".repeat(40),
            "",
            "0",
            "0",
            "",
            "",
            "",
            "",
            "Subject",
        ]
        .map(String::from);
        let runner = fake(vec![FakeResult::ok(&format!("{}\0", record.join("\n")))]);
        let mut batches: Vec<usize> = Vec::new();
        repo(&runner)
            .read_revisions(&LogOptions::default(), &CancelToken::new(), &mut |b| {
                batches.push(b.len())
            })
            .expect("ok");
        assert_eq!(batches, [1]);
    }

    #[test]
    fn engine_cli_execute_returns_succeeded_with_decoded_output_on_a_zero_exit() {
        let runner = fake(vec![FakeResult::ok("ok\n")]);
        let result = repo(&runner)
            .execute(
                &read_command(vec!["status".into()]),
                OperationSink::default(),
                &CancelToken::new(),
            )
            .expect("ok");
        assert_eq!(
            result,
            OperationResult {
                kind: OperationResultKind::Succeeded,
                stdout: "ok\n".into(),
                stderr: String::new(),
                exit_code: 0
            }
        );
    }

    #[test]
    fn engine_cli_execute_returns_failed_with_the_errors_stderr_and_exit_code_on_a_non_zero_exit() {
        let runner = fake(vec![FakeResult::failed(128, "fatal: no repo")]);
        let result = repo(&runner)
            .execute(
                &read_command(vec!["status".into()]),
                OperationSink::default(),
                &CancelToken::new(),
            )
            .expect("ok");
        assert_eq!(
            result,
            OperationResult {
                kind: OperationResultKind::Failed,
                stdout: String::new(),
                stderr: "fatal: no repo".into(),
                exit_code: 128
            }
        );
    }

    #[test]
    fn engine_cli_execute_calls_the_sink_with_decoded_stdout_on_success() {
        let runner = fake(vec![FakeResult::ok("output")]);
        let mut seen: Vec<String> = Vec::new();
        let mut on_output = |text: &str| seen.push(text.to_string());
        let sink = OperationSink {
            on_output: Some(&mut on_output),
            on_progress: None,
            stdin: None,
            env: Vec::new(),
        };
        repo(&runner)
            .execute(&read_command(vec!["status".into()]), sink, &CancelToken::new())
            .expect("ok");
        assert_eq!(seen, ["output"]);
    }

    #[test]
    fn engine_cli_execute_streams_stderr_to_the_sinks_on_progress_while_the_command_runs() {
        let runner = fake(vec![FakeResult {
            stderr: b"Writing objects:  62% (186/300)\r".to_vec(),
            ..FakeResult::default()
        }]);
        let seen = Arc::new(Mutex::new(String::new()));
        let target = Arc::clone(&seen);
        let sink = OperationSink {
            on_output: None,
            on_progress: Some(Arc::new(move |t| {
                if let Ok(mut s) = target.lock() {
                    s.push_str(t);
                }
            })),
            stdin: None,
            env: Vec::new(),
        };
        let result = repo(&runner)
            .execute(
                &read_command(vec!["push".into(), "--progress".into()]),
                sink,
                &CancelToken::new(),
            )
            .expect("ok");
        assert_eq!(
            seen.lock().map(|s| s.clone()).unwrap_or_default(),
            "Writing objects:  62% (186/300)\r"
        );
        assert_eq!(result.kind, OperationResultKind::Succeeded);
    }

    #[test]
    fn engine_cli_execute_settles_as_cancelled_when_its_token_is_cancelled() {
        // The runner reports the kill as Cancelled (the fake does so for a cancelled token).
        let runner = fake(vec![]);
        let cancel = CancelToken::new();
        cancel.cancel();
        let result = repo(&runner)
            .execute(
                &read_command(vec!["push".into(), "--progress".into()]),
                OperationSink::default(),
                &cancel,
            )
            .expect("ok");
        assert_eq!(
            result,
            OperationResult {
                kind: OperationResultKind::Cancelled,
                stdout: String::new(),
                stderr: String::new(),
                exit_code: -1
            }
        );
    }

    // Edge (P1-10): a read cancelled before it starts never calls the batch callback; background() is the same repo.
    #[test]
    fn engine_cli_edge_cancelled_read_revisions_and_background_view() {
        let runner = fake(vec![]);
        let cancel = CancelToken::new();
        cancel.cancel();
        let mut called = false;
        let err = repo(&runner)
            .read_revisions(&LogOptions::default(), &cancel, &mut |_| called = true)
            .expect_err("cancelled");
        assert!(matches!(err, GitExtError::Cancelled(_)));
        assert!(!called && runner.calls().is_empty());
        let view = repo(&runner).background();
        assert_eq!(view.working_dir(), Path::new("/repo"));
        assert_eq!(
            view.capabilities().level(EngineFeature::Push),
            EngineCapabilityLevel::Full
        );
    }
}
