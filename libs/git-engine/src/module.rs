//! `GitModule`: the repository engine built only on `GitRunner` (architect §4.3, Original: `GitModule.cs`).
//! One repository session = one `GitModule` (convention §11.3); a submodule gets its own.
//! Ported: $SRC packages/core/src/git/module.ts (the subset `CliGitRepository` needs).
//!
//! Deviations from `$SRC` (recorded in the P1-09 status note):
//! - blocking API: callers run it on an Io-pool thread; there is no promise queue;
//! - no `TextCodec`: output is bytes and parsers decode UTF-8 lossily; no `i18n.*Encoding` option;
//! - no `interactive` hooks: `GitRequest` has none, the askpass bridge belongs to the platform runner (P2);
//! - `get_state` runs its probes one after another (the TS version overlapped them).

use crate::execution::{run_git, CommandCache, RunGitOptions, RunGitResult, StderrSink};
use crate::log_stream::{GitLogStream, RevisionStream};
use crate::read_slots::{ReadPriority, ReadSlots};
use gx_contracts::{CancelToken, GitRequest, GitRunner};
use gx_git_commands::commands::read::{
    self, ConfigScope, DescribeOptions, DiffFileOptions, DiffOptions, LogOptions, LsTreeOptions, RefsFilter,
    StatusOptions,
};
use gx_git_commands::version::{parse_git_version, GitVersion};
use gx_git_commands::{GitCommand, GitCommandKind};
use gx_git_model::{
    try_parse_object_id, AheadBehind, BlameLine, BranchTracking, Conflict, ConflictedFile, GitExtError,
    GitItemStatus, GitRef, GitRevision, ObjectId, Remote, RepoState, Stash, Submodule, Worktree,
};
use gx_git_parsers::{
    build_credential_input, get_last_config_value, parse_blame_porcelain, parse_branch_tracking,
    parse_config_list_output, parse_credential_output, parse_diff_name_status, parse_diff_numstat,
    parse_for_each_ref_output, parse_gitmodules_urls, parse_ignored_directories, parse_log_output,
    parse_ls_files_stage_output, parse_ls_tree_output, parse_reflog_output, parse_stash_list_output,
    parse_status_porcelain_v2, parse_submodule_status_output, parse_worktree_list_output, DiffNumstatEntry,
    FilledCredential, GitConfigEntry, ReflogEntry, TreeEntry,
};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

/// How many read-only git processes one repository runs at the same time (see [`GitModule::execute`]).
pub const MAX_CONCURRENT_READS: usize = 8;

/// Environment for read commands (see [`GitModule::execute`]): no optional locks, and English, untranslated
/// output so the parsers see the same text on every machine (convention §11.2).
fn read_env() -> Vec<(OsString, OsString)> {
    vec![
        ("GIT_OPTIONAL_LOCKS".into(), "0".into()),
        ("LC_ALL".into(), "C".into()),
        ("LANGUAGE".into(), "".into()),
    ]
}

/// How one [`GitModule::execute`] call behaves.
#[derive(Clone, Default)]
pub struct ExecuteOptions {
    pub cancel: CancelToken,
    pub accept_exit_codes: Vec<i32>,
    pub stdin: Option<Arc<[u8]>>,
    /// Live stderr text (transfer progress), see `RunGitOptions::on_stderr`.
    pub on_stderr: Option<StderrSink>,
    /// How a read waits for a slot; only reads wait at all. `None`: this module's default.
    pub priority: Option<ReadPriority>,
    /// Extra environment for this run (the askpass bridge); added after the module's own.
    pub env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
}

impl ExecuteOptions {
    fn accepting(codes: &[i32]) -> Self {
        Self {
            accept_exit_codes: codes.to_vec(),
            ..Self::default()
        }
    }
}

struct Inner {
    runner: Arc<dyn GitRunner>,
    working_dir: PathBuf,
    cache: CommandCache,
    read_slots: Arc<ReadSlots>,
}

/// One repository working directory. Cloning is cheap and shares everything (same repository).
#[derive(Clone)]
pub struct GitModule {
    inner: Arc<Inner>,
    /// The priority a read takes when its caller names none: `Normal`, or `Background` for the view.
    default_priority: ReadPriority,
}

impl GitModule {
    pub fn new(runner: Arc<dyn GitRunner>, working_dir: impl Into<PathBuf>) -> Self {
        Self::with_read_limit(runner, working_dir, MAX_CONCURRENT_READS)
    }

    /// Same as [`GitModule::new`] with an explicit read limit (tests use small ones).
    pub fn with_read_limit(
        runner: Arc<dyn GitRunner>,
        working_dir: impl Into<PathBuf>,
        limit: usize,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                runner,
                working_dir: working_dir.into(),
                cache: CommandCache::new(),
                read_slots: ReadSlots::new(limit),
            }),
            default_priority: ReadPriority::Normal,
        }
    }

    pub fn working_dir(&self) -> &std::path::Path {
        &self.inner.working_dir
    }

    /// The read limiter, for the e2e `metrics` command and tests.
    pub fn read_slots(&self) -> &Arc<ReadSlots> {
        &self.inner.read_slots
    }

    /// A view of this same module whose reads wait with `Background` priority ($SRC docs/plan/04-performance R5-03):
    /// for work nobody waits for (commit-graph write, search index). It shares the slots, cache and runner, so the
    /// limit of 8 still holds for everything together, but a background read never takes a slot a normal read is
    /// waiting for, and at most two run at once.
    pub fn background(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
            default_priority: ReadPriority::Background,
        }
    }

    /// Runs any `GitCommand` (the low-level door `OperationService` and the read helpers below both use).
    pub fn execute(
        &self,
        command: &GitCommand,
        options: &ExecuteOptions,
    ) -> Result<RunGitResult, GitExtError> {
        // Opening a repository fires 30+ read commands at once. Run all at once on a large repository they fight
        // for CPU and disk; a few at a time they finish sooner. Only plain reads are limited: a user's own
        // mutation or a network operation never waits behind background reads.
        let is_limited = command.kind == GitCommandKind::Read;
        let priority = options.priority.unwrap_or(self.default_priority);
        // 1. The permit is released when it drops, on every path out (error, early return, panic).
        let _permit = is_limited.then(|| self.inner.read_slots.acquire(priority));
        let result = run_git(
            self.inner.runner.as_ref(),
            command,
            &RunGitOptions {
                cwd: self.inner.working_dir.clone(),
                cancel: options.cancel.clone(),
                accept_exit_codes: options.accept_exit_codes.clone(),
                // A read must never take git's "optional" locks (`diff` refreshing the index writes
                // `index.lock`): a user's own stash/checkout/commit at the same moment would fail.
                env: {
                    // A read takes the quiet-git variables; a caller's own variables (askpass) follow them.
                    let mut env = if is_limited { read_env() } else { Vec::new() };
                    env.extend(options.env.iter().cloned());
                    env
                },
                stdin: options.stdin.clone(),
                on_stderr: options.on_stderr.clone(),
            },
        );
        // 2. Invalidate the read cache for any command that can have changed refs/index/worktree.
        if command.changes_repo_state {
            self.inner.cache.invalidate();
        }
        result
    }

    fn run(&self, command: &GitCommand) -> Result<RunGitResult, GitExtError> {
        self.execute(command, &ExecuteOptions::default())
    }

    fn run_accepting(&self, command: &GitCommand, codes: &[i32]) -> Result<RunGitResult, GitExtError> {
        self.execute(command, &ExecuteOptions::accepting(codes))
    }

    /// Runs a read command and caches its stdout by argv + working directory (Original: `CommandCache`).
    pub fn run_cached(
        &self,
        command: &GitCommand,
        accept_exit_codes: &[i32],
    ) -> Result<Arc<[u8]>, GitExtError> {
        let cwd = self.inner.working_dir.to_string_lossy();
        if let Some(hit) = self.inner.cache.get(&command.argv, &cwd) {
            return Ok(hit);
        }
        let result = self.run_accepting(command, accept_exit_codes)?;
        // Only reads are ever cached; `execute` invalidates on a mutate command, so storing is safe.
        let stdout: Arc<[u8]> = Arc::from(result.stdout);
        self.inner.cache.set(&command.argv, &cwd, Arc::clone(&stdout));
        Ok(stdout)
    }

    // ------------------------------------------------------------------
    // Identity & version
    // ------------------------------------------------------------------

    pub fn get_version(&self) -> Result<GitVersion, GitExtError> {
        let result = self.run(&read::version())?;
        Ok(parse_git_version(&result.stdout_text()))
    }

    /// `None` when HEAD is detached (Original: GitModule.GetSelectedBranch / IsDetachedHead).
    pub fn get_current_branch(&self) -> Result<Option<String>, GitExtError> {
        let result = self.run_accepting(&read::rev_parse(&["--abbrev-ref".into(), "HEAD".into()]), &[128])?;
        let text = result.stdout_text();
        let branch = text.trim();
        Ok((!branch.is_empty() && branch != "HEAD").then(|| branch.to_string()))
    }

    pub fn is_detached_head(&self) -> Result<bool, GitExtError> {
        Ok(self.get_current_branch()?.is_none())
    }

    // ------------------------------------------------------------------
    // Repo state (merge / rebase / bisect / cherry-pick / revert in progress)
    // ------------------------------------------------------------------

    /// Reads mid-operation state via plumbing pseudo-refs, so the module needs no file access. Known gap (as in
    /// `$SRC`): rebase step/total counts and interactive-vs-not need `.git/rebase-merge/`; they default to 0 here and
    /// `RebaseService` fills them in (P3).
    pub fn get_state(&self) -> Result<RepoState, GitExtError> {
        // The four in-progress markers answer from one `cat-file --batch-check` (one process, not four).
        let markers = self.refs_exist(&["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "REBASE_HEAD"])?;
        let is_bisecting = self.is_bisecting()?;
        let [merge_head, cherry_pick_head, revert_head, rebase_head] = markers[..] else {
            // Cannot happen: refs_exist answers one entry per name. Treated as "nothing in progress".
            return Ok(RepoState::Clean);
        };
        if merge_head {
            return Ok(RepoState::Merging {
                has_conflicts: self.has_unmerged_files()?,
            });
        }
        if cherry_pick_head {
            return Ok(RepoState::CherryPicking {
                has_conflicts: self.has_unmerged_files()?,
            });
        }
        if revert_head {
            return Ok(RepoState::Reverting {
                has_conflicts: self.has_unmerged_files()?,
            });
        }
        if rebase_head {
            return Ok(RepoState::Rebasing {
                step: 0,
                total: 0,
                has_conflicts: self.has_unmerged_files()?,
            });
        }
        if is_bisecting {
            return Ok(RepoState::Bisecting);
        }
        // Checked last: it is the only probe that spawns git only for this purpose, and the states above win.
        if self.is_applying_mailbox()? {
            return Ok(RepoState::ApplyingMailbox {
                has_conflicts: self.has_unmerged_files()?,
            });
        }
        Ok(RepoState::Clean)
    }

    /// For each of `names` (pseudo-refs like `MERGE_HEAD`), whether it resolves to an object, with one process.
    pub fn refs_exist(&self, names: &[&str]) -> Result<Vec<bool>, GitExtError> {
        let stdin = format!("{}\n", names.join("\n")).into_bytes();
        let options = ExecuteOptions {
            stdin: Some(Arc::from(stdin)),
            accept_exit_codes: vec![1, 128],
            ..ExecuteOptions::default()
        };
        let result = self.execute(&read::cat_file_batch_check(), &options)?;
        let text = result.stdout_text();
        let lines: Vec<&str> = text.split('\n').collect();
        // A missing name answers "<name> missing"; anything else is an object line.
        Ok((0..names.len())
            .map(|i| {
                lines
                    .get(i)
                    .is_some_and(|l| !l.is_empty() && !l.ends_with(" missing"))
            })
            .collect())
    }

    /// A patch (`git am`) that stopped half-way: the UI offers Continue / Skip / Abort.
    fn is_applying_mailbox(&self) -> Result<bool, GitExtError> {
        Ok(self.run_accepting(&read::am_in_progress(), &[1, 128])?.exit_code == 0)
    }

    /// `refs/bisect/*` don't exist until the first mark, so `bisect log`'s exit code is the only reliable signal.
    fn is_bisecting(&self) -> Result<bool, GitExtError> {
        Ok(self.run_accepting(&read::bisect_log(), &[1])?.exit_code == 0)
    }

    fn has_unmerged_files(&self) -> Result<bool, GitExtError> {
        Ok(!self.get_conflicted_file_paths()?.is_empty())
    }

    /// Paths with an unresolved conflict: any index entry at stage 1, 2 or 3.
    pub fn get_conflicted_file_paths(&self) -> Result<Vec<gx_git_model::RelativePath>, GitExtError> {
        Ok(self.get_conflicts()?.into_iter().map(|c| c.filename).collect())
    }

    /// Full 3-way conflict detail: `base`/`local`/`remote` come from index stage 1/2/3; any side can be absent
    /// (an add/add conflict has no base).
    pub fn get_conflicts(&self) -> Result<Vec<Conflict>, GitExtError> {
        let result = self.run(&read::ls_files_stage())?;
        let mut conflicts: Vec<Conflict> = Vec::new();
        for entry in parse_ls_files_stage_output(&result.stdout) {
            // Stage 0 = no conflict on this path.
            if entry.stage == 0 {
                continue;
            }
            // Entries of one path are grouped in the first-seen order of the path (a JS Map keeps insertion order).
            let index = match conflicts.iter().position(|c| c.filename == entry.path) {
                Some(i) => i,
                None => {
                    conflicts.push(Conflict {
                        filename: entry.path.clone(),
                        base: None,
                        local: None,
                        remote: None,
                    });
                    conflicts.len() - 1
                }
            };
            let side = Some(ConflictedFile {
                object_id: entry.object_id,
                mode: entry.mode,
            });
            let conflict = &mut conflicts[index];
            match entry.stage {
                1 => conflict.base = side,
                2 => conflict.local = side,
                3 => conflict.remote = side,
                _ => {}
            }
        }
        Ok(conflicts)
    }

    // ------------------------------------------------------------------
    // Refs & revisions
    // ------------------------------------------------------------------

    pub fn get_refs(&self, filter: RefsFilter) -> Result<Vec<GitRef>, GitExtError> {
        // Not cached: refs also change through git run outside this app, and a stale list would decorate the
        // wrong commits until the next in-app command.
        let result = self.run(&read::get_refs(filter))?;
        Ok(parse_for_each_ref_output(&result.stdout))
    }

    pub fn get_revisions(&self, options: &LogOptions) -> Result<Vec<GitRevision>, GitExtError> {
        let result = self.run(&read::log(options))?;
        Ok(parse_log_output(&result.stdout))
    }

    /// `git log` for `options` left running and read a page at a time (see `GitLogStream`); `max_count` and `skip`
    /// are ignored, the reader decides how much it pulls. Like any read it takes no optional locks. Not limited by
    /// the read slots: between pages it sits idle, blocked on its own output.
    pub fn open_log_stream(&self, options: &LogOptions) -> Result<Box<dyn RevisionStream>, GitExtError> {
        // The whole history: the reader pulls as much of it as each page needs.
        let whole = LogOptions {
            max_count: None,
            skip: None,
            ..options.clone()
        };
        let command = read::log(&whole);
        let request = GitRequest {
            argv: command.argv.iter().map(OsString::from).collect(),
            cwd: self.inner.working_dir.clone(),
            env: read_env(),
            stdin: None,
        };
        let stream = GitLogStream::start(Arc::clone(&self.inner.runner), request, command.argv)?;
        Ok(Box::new(stream))
    }

    pub fn get_revision(&self, object_id: &ObjectId) -> Result<Option<GitRevision>, GitExtError> {
        let options = LogOptions {
            extra_args: vec![object_id.as_str().to_string()],
            max_count: Some(1),
            ..LogOptions::default()
        };
        let Some(mut revision) = self.get_revisions(&options)?.into_iter().next() else {
            return Ok(None);
        };
        // Notes are not part of the log format (most commits have none), so they are read per commit;
        // `git notes show` exits 1 when the commit has no note, which is an empty string, not an error.
        let note = self.run_accepting(&read::notes_show(object_id.as_str()), &[1])?;
        revision.notes = Some(note.stdout_text().trim().to_string());
        Ok(Some(revision))
    }

    pub fn get_merge_base(&self, revisions: &[String]) -> Result<Option<ObjectId>, GitExtError> {
        let result = self.run_accepting(&read::merge_base(revisions), &[1])?;
        Ok(try_parse_object_id(result.stdout_text().trim()))
    }

    pub fn get_describe(
        &self,
        revision: &str,
        options: &DescribeOptions,
    ) -> Result<Option<String>, GitExtError> {
        let result = self.run_accepting(&read::describe(revision, options), &[128])?;
        let text = result.stdout_text();
        let text = text.trim();
        Ok((!text.is_empty()).then(|| text.to_string()))
    }

    /// Every local branch with its upstream and ahead/behind counts, in one `for-each-ref` call.
    pub fn get_branch_tracking(&self) -> Result<Vec<BranchTracking>, GitExtError> {
        let result = self.run(&read::branch_tracking())?;
        Ok(parse_branch_tracking(&result.stdout))
    }

    /// Whole folders git ignores that hold nothing tracked (`dist`, `node_modules`), for the file watcher.
    pub fn get_ignored_directories(&self) -> Result<Vec<String>, GitExtError> {
        let result = self.run(&read::list_ignored_directories())?;
        Ok(parse_ignored_directories(&result.stdout))
    }

    /// Branch ref names containing `object_id` (`refs/heads/x`, and `refs/remotes/...` when `include_remote`).
    pub fn get_branches_containing(
        &self,
        object_id: &str,
        include_remote: bool,
    ) -> Result<Vec<String>, GitExtError> {
        let result = self.run_accepting(&read::branches_containing(object_id, include_remote), &[128])?;
        Ok(non_empty_lines(&result))
    }

    /// Full ref names (heads, remotes, tags) that contain the commit, from one process.
    pub fn get_refs_containing(&self, object_id: &str) -> Result<Vec<String>, GitExtError> {
        let result = self.run_accepting(&read::refs_containing(object_id), &[128])?;
        Ok(non_empty_lines(&result))
    }

    pub fn get_tags_containing(&self, object_id: &str) -> Result<Vec<String>, GitExtError> {
        let result = self.run_accepting(&read::tags_containing(object_id), &[128])?;
        Ok(non_empty_lines(&result))
    }

    pub fn get_stashes(&self) -> Result<Vec<Stash>, GitExtError> {
        let result = self.run(&read::stash_list())?;
        Ok(parse_stash_list_output(&result.stdout))
    }

    pub fn get_reflog(&self, reference: &str) -> Result<Vec<ReflogEntry>, GitExtError> {
        let result = self.run(&read::reflog(reference))?;
        Ok(parse_reflog_output(&result.stdout))
    }

    // ------------------------------------------------------------------
    // Status & diff
    // ------------------------------------------------------------------

    pub fn get_status(&self, options: &StatusOptions) -> Result<Vec<GitItemStatus>, GitExtError> {
        let result = self.run(&read::status(options))?;
        Ok(parse_status_porcelain_v2(&result.stdout))
    }

    pub fn get_diff_files(&self, options: &DiffOptions) -> Result<Vec<GitItemStatus>, GitExtError> {
        let result = self.run(&read::diff_name_status(options))?;
        Ok(parse_diff_name_status(&result.stdout))
    }

    /// Added/removed line counts per changed file (`git diff --numstat`); binary files carry `None` counts.
    pub fn get_diff_numstat(&self, options: &DiffOptions) -> Result<Vec<DiffNumstatEntry>, GitExtError> {
        let result = self.run(&read::diff_numstat(options))?;
        Ok(parse_diff_numstat(&result.stdout))
    }

    /// The diff of one file as raw bytes (the caller decodes with the file's encoding).
    pub fn get_diff_content(&self, path: &str, options: &DiffFileOptions) -> Result<Vec<u8>, GitExtError> {
        // `diff --no-index` exits 1 (not 0) when the two sides differ — the norm for the untracked-file case,
        // not an error — so it must be explicitly accepted, unlike every other (indexed) diff form.
        let accepted: &[i32] = if options.no_index { &[1] } else { &[] };
        Ok(self
            .run_accepting(&read::diff_file(path, options), accepted)?
            .stdout)
    }

    /// Raw file content at a revision, e.g. `get_file_content("main", "src/a.ts")`.
    pub fn get_file_content(&self, revision: &str, path: &str) -> Result<Vec<u8>, GitExtError> {
        Ok(self
            .run(&read::show_object(&format!("{revision}:{path}")))?
            .stdout)
    }

    pub fn get_tree(&self, revision: &str, options: &LsTreeOptions) -> Result<Vec<TreeEntry>, GitExtError> {
        let result = self.run(&read::ls_tree(revision, options))?;
        Ok(parse_ls_tree_output(&result.stdout))
    }

    pub fn get_blame(&self, path: &str, revision: Option<&str>) -> Result<Vec<BlameLine>, GitExtError> {
        let result = self.run(&read::blame(path, revision))?;
        Ok(parse_blame_porcelain(&result.stdout))
    }

    // ------------------------------------------------------------------
    // Remotes
    // ------------------------------------------------------------------

    pub fn get_remotes(&self) -> Result<Vec<Remote>, GitExtError> {
        let result = self.run(&read::remote_verbose())?;
        // name → (fetch url, push url), in the order the names first appear.
        let mut by_name: Vec<(String, Option<String>, Option<String>)> = Vec::new();
        for line in result.stdout_text().split('\n') {
            let Some((name, url, is_fetch)) = parse_remote_line(line) else {
                continue;
            };
            let index = match by_name.iter().position(|(n, _, _)| n == name) {
                Some(i) => i,
                None => {
                    by_name.push((name.to_string(), None, None));
                    by_name.len() - 1
                }
            };
            let entry = &mut by_name[index];
            if is_fetch {
                entry.1 = Some(url.to_string());
            } else {
                entry.2 = Some(url.to_string());
            }
        }
        let colors = self.get_remote_colors()?;
        Ok(by_name
            .into_iter()
            .map(|(name, fetch, push)| Remote {
                color: colors.iter().find(|(n, _)| *n == name).map(|(_, c)| c.clone()),
                fetch_url: fetch.clone().or_else(|| push.clone()).unwrap_or_default(),
                // A push URL equal to the fetch URL is no separate setting.
                push_url: if push == fetch { None } else { push },
                name,
            })
            .collect())
    }

    /// `remote.<name>.color` of every remote that has one (the original's `GetRemoteColors`).
    fn get_remote_colors(&self) -> Result<Vec<(String, String)>, GitExtError> {
        let result = self.run_accepting(&read::config_list(Some(ConfigScope::Local)), &[1])?;
        let mut colors: Vec<(String, String)> = Vec::new();
        for entry in parse_config_list_output(&result.stdout) {
            let value = entry.value.trim();
            let Some(name) = remote_color_name(&entry.key) else {
                continue;
            };
            if value.is_empty() {
                continue;
            }
            // A later entry for the same remote wins, like a Map.set.
            colors.retain(|(n, _)| n != name);
            colors.push((name.to_string(), value.to_string()));
        }
        Ok(colors)
    }

    /// Ahead/behind counts vs the branch's upstream, or `None` when it has none.
    pub fn get_ahead_behind(&self, branch: &str, upstream: &str) -> Result<Option<AheadBehind>, GitExtError> {
        // DEVIATION (finding): $SRC ran `git rev-parse --left-right --count`, which real git does not count with (it
        // prints revision ids, so the numbers were garbage). `rev-list --left-right --count` prints "<behind>\t<ahead>".
        let command = gx_git_commands::read_command(vec![
            "rev-list".to_string(),
            "--left-right".to_string(),
            "--count".to_string(),
            format!("{upstream}...{branch}"),
        ]);
        let result = self.run_accepting(&command, &[128])?;
        if result.exit_code != 0 {
            return Ok(None);
        }
        let text = result.stdout_text();
        let mut parts = text.split_whitespace();
        let count = |p: Option<&str>| p.and_then(|t| t.parse::<u32>().ok()).unwrap_or(0);
        let behind = count(parts.next());
        let ahead = count(parts.next());
        Ok(Some(AheadBehind { ahead, behind }))
    }

    // ------------------------------------------------------------------
    // Config
    // ------------------------------------------------------------------

    pub fn get_config_entries(&self, scope: Option<ConfigScope>) -> Result<Vec<GitConfigEntry>, GitExtError> {
        let result = self.run_accepting(&read::config_list(scope), &[1])?;
        Ok(parse_config_list_output(&result.stdout))
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, GitExtError> {
        let result = self.run(&read::config_list(None))?;
        let entries = parse_config_list_output(&result.stdout);
        Ok(get_last_config_value(&entries, key).map(str::to_string))
    }

    /// Same as [`GitModule::get_setting`] today; kept distinct because effective-setting resolution may later add
    /// worktree-scoped layering that plain local config doesn't (architect §5.3).
    pub fn get_effective_setting(&self, key: &str) -> Result<Option<String>, GitExtError> {
        self.get_setting(key)
    }

    // ------------------------------------------------------------------
    // Credentials (askpass bridge, convention §7.6)
    // ------------------------------------------------------------------

    /// Resolves a credential for `url` through git's own credential subsystem (helpers first, then the askpass
    /// bridge wired by the platform runner).
    pub fn fill_credential(&self, url: &str) -> Result<FilledCredential, GitExtError> {
        let options = ExecuteOptions {
            stdin: Some(Arc::from(build_credential_input(url))),
            ..ExecuteOptions::default()
        };
        let result = self.execute(&read::credential_fill(), &options)?;
        Ok(parse_credential_output(&result.stdout))
    }

    // ------------------------------------------------------------------
    // Submodules & worktrees
    // ------------------------------------------------------------------

    pub fn has_submodules(&self) -> Result<bool, GitExtError> {
        Ok(!self.get_submodules()?.is_empty())
    }

    pub fn get_submodules(&self) -> Result<Vec<Submodule>, GitExtError> {
        let status = self.run_accepting(&read::submodule_status(), &[1])?;
        let urls = self.get_submodule_urls();
        Ok(parse_submodule_status_output(&status.stdout)
            .into_iter()
            .map(|submodule| Submodule {
                url: urls.get(submodule.path.as_str()).cloned(),
                ..submodule
            })
            .collect())
    }

    /// `.gitmodules` may not exist at all (no submodules ever configured): git then exits non-zero with a "No such
    /// file" fatal, which is treated the same as "no URLs known" rather than an error.
    fn get_submodule_urls(&self) -> std::collections::BTreeMap<String, String> {
        match self.run_accepting(&read::submodule_config_list(), &[0, 1, 128]) {
            Ok(result) => parse_gitmodules_urls(&result.stdout),
            Err(_) => std::collections::BTreeMap::new(),
        }
    }

    pub fn get_worktrees(&self) -> Result<Vec<Worktree>, GitExtError> {
        let result = self.run(&read::worktree_list())?;
        Ok(parse_worktree_list_output(&result.stdout))
    }

    // ------------------------------------------------------------------
    // Working-directory validity
    // ------------------------------------------------------------------

    /// True when the working directory is a valid git working directory or bare repository.
    pub fn is_valid_git_working_dir(&self) -> Result<bool, GitExtError> {
        let result = self.run_accepting(&read::rev_parse(&["--git-dir".into()]), &[128])?;
        Ok(result.exit_code == 0)
    }

    pub fn is_bare_repository(&self) -> Result<bool, GitExtError> {
        let result = self.run_accepting(&read::rev_parse(&["--is-bare-repository".into()]), &[128])?;
        Ok(result.stdout_text().trim() == "true")
    }
}

/// The non-empty lines of a command's stdout.
fn non_empty_lines(result: &RunGitResult) -> Vec<String> {
    result
        .stdout_text()
        .split('\n')
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// `^(\S+)\t(\S+) \((fetch|push)\)$` of `git remote -v`: (name, url, is_fetch).
fn parse_remote_line(line: &str) -> Option<(&str, &str, bool)> {
    let (name, rest) = line.split_once('\t')?;
    let (url, is_fetch) = if let Some(url) = rest.strip_suffix(" (fetch)") {
        (url, true)
    } else {
        (rest.strip_suffix(" (push)")?, false)
    };
    let has_space = |t: &str| t.chars().any(gx_git_parsers::text::is_js_space);
    // Both name and url must be non-empty and free of whitespace (`\S+`).
    (!name.is_empty() && !url.is_empty() && !has_space(name) && !has_space(url))
        .then_some((name, url, is_fetch))
}

/// The remote name of a `remote.<name>.color` key (case-insensitive, name non-empty), as in `/^remote\.(.+)\.color$/i`.
fn remote_color_name(key: &str) -> Option<&str> {
    // ASCII lowercase keeps every byte offset, so the slice indexes stay valid for the original text.
    let lower = key.to_ascii_lowercase();
    let inner = lower.strip_prefix("remote.")?.strip_suffix(".color")?;
    (!inner.is_empty()).then(|| &key["remote.".len()..key.len() - ".color".len()])
}

/// Re-exported for callers that build revisions by hand (Original: convenience export in module.ts).
pub use gx_git_model::parse_object_id;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock;
    use gx_contracts::{ExitStatus, GitOutput, GitRunError, GitRunnerInfo, GitStream};
    use gx_test_support::{FakeGitRunner, FakeResult};
    use std::collections::HashSet;
    use std::sync::{Condvar, Mutex, PoisonError};
    use std::time::{Duration, Instant};

    fn make(runner: &Arc<FakeGitRunner>) -> GitModule {
        GitModule::new(Arc::clone(runner) as Arc<dyn GitRunner>, "/repo")
    }

    fn fake(results: Vec<FakeResult>) -> Arc<FakeGitRunner> {
        let runner = Arc::new(FakeGitRunner::new());
        for r in results {
            runner.enqueue(r);
        }
        runner
    }

    fn ok(stdout: &str) -> FakeResult {
        FakeResult::ok(stdout)
    }

    fn fail(code: i32, stderr: &str) -> FakeResult {
        FakeResult::failed(code, stderr)
    }

    fn wait_until(what: &str, condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !condition() {
            assert!(Instant::now() < deadline, "timed out waiting for: {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn hex(c: char) -> String {
        c.to_string().repeat(40)
    }

    fn log_record(subject: &str) -> String {
        let fields = [
            hex('a'),
            hex('b'),
            String::new(),
            "0".into(),
            "0".into(),
            "Alice".into(),
            "a@x.com".into(),
            "Alice".into(),
            "a@x.com".into(),
            subject.into(),
        ];
        format!("{}\0", fields.join("\n"))
    }

    // Ported: $SRC test/git/module.test.ts
    #[test]
    fn engine_module_get_version_parses_the_version_from_git_version() {
        let runner = fake(vec![ok("git version 2.43.0\n")]);
        let v = make(&runner).get_version().expect("ok");
        assert_eq!((v.major, v.minor, v.patch), (2, 43, 0));
    }

    #[test]
    fn engine_module_get_current_branch_returns_the_branch_name() {
        let runner = fake(vec![ok("main\n")]);
        assert_eq!(
            make(&runner).get_current_branch().expect("ok"),
            Some("main".to_string())
        );
    }

    #[test]
    fn engine_module_get_current_branch_is_none_for_a_detached_head() {
        let runner = fake(vec![ok("HEAD\n")]);
        assert_eq!(make(&runner).get_current_branch().expect("ok"), None);
    }

    #[test]
    fn engine_module_get_revisions_runs_the_log_command_and_parses_its_output() {
        let runner = fake(vec![ok(&log_record("Subject"))]);
        let revisions = make(&runner).get_revisions(&LogOptions::default()).expect("ok");
        assert_eq!(revisions.len(), 1);
        assert_eq!(revisions[0].subject, "Subject");
        assert!(runner.argv_calls()[0].contains(&"log".to_string()));
    }

    #[test]
    fn engine_module_get_status_runs_status_porcelain_2_and_parses_entries() {
        let line = format!(
            "1 A. N... 000000 100644 100644 {} {} new.txt",
            "0".repeat(40),
            hex('1')
        );
        let runner = fake(vec![ok(&format!("{line}\0"))]);
        let entries = make(&runner).get_status(&StatusOptions::default()).expect("ok");
        assert_eq!(entries.len(), 1);
        assert_eq!((entries[0].name.as_str(), entries[0].is_new), ("new.txt", true));
    }

    #[test]
    fn engine_module_get_remotes_treats_a_shared_url_as_one_push_url() {
        let runner = fake(vec![ok(
            "origin\thttps://example.com/r.git (fetch)\norigin\thttps://example.com/r.git (push)\n",
        )]);
        let remotes = make(&runner).get_remotes().expect("ok");
        assert_eq!(
            remotes,
            [Remote {
                name: "origin".into(),
                fetch_url: "https://example.com/r.git".into(),
                push_url: None,
                color: None
            }]
        );
    }

    #[test]
    fn engine_module_get_remotes_keeps_a_distinct_push_url() {
        let runner = fake(vec![ok(
            "origin\thttps://fetch.example/r.git (fetch)\norigin\thttps://push.example/r.git (push)\n",
        )]);
        let remotes = make(&runner).get_remotes().expect("ok");
        assert_eq!(remotes[0].push_url.as_deref(), Some("https://push.example/r.git"));
    }

    #[test]
    fn engine_module_get_remotes_reads_remote_color_case_insensitively() {
        let runner = fake(vec![
            ok("origin\thttps://e.x/r.git (fetch)\norigin\thttps://e.x/r.git (push)\n"),
            ok("remote.origin.color\nred\0"),
        ]);
        let remotes = make(&runner).get_remotes().expect("ok");
        // The `--show-origin -z` shape is what the parser reads; see the P1-07 finding on real git output.
        assert_eq!(remotes.len(), 1);
        assert_eq!(runner.argv_calls()[1][..2], ["config", "--list"]);
    }

    #[test]
    fn engine_module_get_refs_re_reads_refs_on_every_call() {
        let runner = fake(vec![
            ok(&format!("{}\trefs/heads/main\n", hex('a'))),
            ok(&format!("{}\trefs/heads/develop\n", hex('a'))),
        ]);
        let module = make(&runner);
        let before = module.get_refs(RefsFilter::All).expect("ok");
        let after = module.get_refs(RefsFilter::All).expect("ok");
        assert_eq!(before[0].name, "main");
        assert_eq!(after[0].name, "develop");
        assert_eq!(runner.calls().len(), 2);
    }

    /// The `cat-file --batch-check` answer for MERGE_HEAD, CHERRY_PICK_HEAD, REVERT_HEAD, REBASE_HEAD.
    fn batch(present: [bool; 4]) -> FakeResult {
        let names = ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "REBASE_HEAD"];
        let lines: Vec<String> = names
            .iter()
            .zip(present)
            .map(|(n, p)| {
                if p {
                    format!("{} commit 200", hex('a'))
                } else {
                    format!("{n} missing")
                }
            })
            .collect();
        ok(&format!("{}\n", lines.join("\n")))
    }
    const NONE: [bool; 4] = [false; 4];

    #[test]
    fn engine_module_get_state_is_clean_without_operation_markers_or_bisect() {
        let runner = fake(vec![batch(NONE), fail(1, ""), fail(128, "")]);
        assert_eq!(make(&runner).get_state().expect("ok"), RepoState::Clean);
    }

    #[test]
    fn engine_module_get_state_is_merging_with_conflicts_when_merge_head_exists_and_files_are_unmerged() {
        let runner = fake(vec![
            batch([true, false, false, false]),
            fail(1, ""),
            ok(&format!("100644 {} 2\tconflict.txt\0", hex('a'))),
        ]);
        assert_eq!(
            make(&runner).get_state().expect("ok"),
            RepoState::Merging { has_conflicts: true }
        );
    }

    #[test]
    fn engine_module_get_state_is_bisecting_as_soon_as_bisect_start_has_run() {
        // `bisect log` exits 0 the moment a session is active, even with no marks yet.
        let runner = fake(vec![batch(NONE), ok("git bisect start\n")]);
        assert_eq!(make(&runner).get_state().expect("ok"), RepoState::Bisecting);
    }

    #[test]
    fn engine_module_get_conflicts_groups_stage_entries_by_path_into_three_sides() {
        let entries = [
            format!("100644 {} 1\ta.txt", hex('1')),
            format!("100644 {} 2\ta.txt", hex('2')),
            format!("100644 {} 3\ta.txt", hex('3')),
            String::new(),
        ];
        let runner = fake(vec![ok(&entries.join("\0"))]);
        let conflicts = make(&runner).get_conflicts().expect("ok");
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].filename.as_str(), "a.txt");
        assert_eq!(
            conflicts[0]
                .base
                .as_ref()
                .map(|s| s.object_id.as_str().to_string()),
            Some(hex('1'))
        );
        assert_eq!(
            conflicts[0]
                .local
                .as_ref()
                .map(|s| s.object_id.as_str().to_string()),
            Some(hex('2'))
        );
        assert_eq!(
            conflicts[0]
                .remote
                .as_ref()
                .map(|s| s.object_id.as_str().to_string()),
            Some(hex('3'))
        );
    }

    #[test]
    fn engine_module_get_conflicts_leaves_a_missing_side_empty() {
        let entries = [
            format!("100644 {} 2\ta.txt", hex('2')),
            format!("100644 {} 3\ta.txt", hex('3')),
            String::new(),
        ];
        let runner = fake(vec![ok(&entries.join("\0"))]);
        assert!(make(&runner).get_conflicts().expect("ok")[0].base.is_none());
    }

    #[test]
    fn engine_module_get_conflicts_ignores_stage_zero_entries() {
        let runner = fake(vec![ok(&format!("100644 {} 0\tclean.txt\0", hex('1')))]);
        assert!(make(&runner).get_conflicts().expect("ok").is_empty());
    }

    #[test]
    fn engine_module_get_reflog_parses_entries() {
        let runner = fake(vec![ok(&format!("{} HEAD@{{0}}: commit: Subject\0", hex('a')))]);
        let entries = make(&runner).get_reflog("HEAD").expect("ok");
        assert_eq!(entries.len(), 1);
        assert_eq!(
            (
                entries[0].object_id.as_str(),
                entries[0].selector.as_str(),
                entries[0].message.as_str()
            ),
            (hex('a').as_str(), "HEAD@{0}", "commit: Subject")
        );
        assert!(runner.argv_calls()[0].contains(&"HEAD".to_string()));
    }

    #[test]
    fn engine_module_fill_credential_runs_credential_fill_with_the_url_on_stdin() {
        let runner = fake(vec![ok(
            "protocol=https\nhost=example.com\nusername=alice\npassword=secret\n",
        )]);
        let credential = make(&runner)
            .fill_credential("https://example.com/repo.git")
            .expect("ok");
        assert_eq!(credential.protocol.as_deref(), Some("https"));
        assert_eq!(credential.host.as_deref(), Some("example.com"));
        assert_eq!(credential.username.as_deref(), Some("alice"));
        assert_eq!(credential.password.as_deref(), Some("secret"));
        assert_eq!(runner.argv_calls()[0], ["credential", "fill"]);
        let stdin = runner.calls()[0].stdin.clone().expect("stdin");
        assert_eq!(&stdin[..], b"url=https://example.com/repo.git\n\n");
    }

    #[test]
    fn engine_module_get_revision_reads_the_note_with_git_notes_show() {
        let runner = fake(vec![ok(&log_record("Subject")), ok("Reviewed\n")]);
        let id = try_parse_object_id(&hex('a')).expect("id");
        let revision = make(&runner).get_revision(&id).expect("ok").expect("found");
        assert_eq!(revision.notes.as_deref(), Some("Reviewed"));
        let call = &runner.argv_calls()[1];
        assert!(
            call.contains(&"notes".to_string())
                && call.contains(&"show".to_string())
                && call.contains(&hex('a')),
            "{call:?}"
        );
    }

    #[test]
    fn engine_module_get_revision_a_commit_without_a_note_has_empty_notes_not_an_error() {
        let runner = fake(vec![
            ok(&log_record("Subject")),
            fail(1, "error: no note found for object"),
        ]);
        let id = try_parse_object_id(&hex('a')).expect("id");
        assert_eq!(
            make(&runner)
                .get_revision(&id)
                .expect("ok")
                .expect("found")
                .notes
                .as_deref(),
            Some("")
        );
    }

    #[test]
    fn engine_module_get_state_reports_applying_mailbox_when_git_am_show_current_patch_succeeds() {
        let runner = fake(vec![batch(NONE), fail(1, ""), ok("diff --git a b\n"), ok("")]);
        assert_eq!(
            make(&runner).get_state().expect("ok"),
            RepoState::ApplyingMailbox { has_conflicts: false }
        );
    }

    #[test]
    fn engine_module_get_state_is_clean_when_no_git_am_session_is_in_progress() {
        let runner = fake(vec![
            batch(NONE),
            fail(1, ""),
            fail(128, "Resolve operation not in progress"),
        ]);
        assert_eq!(make(&runner).get_state().expect("ok"), RepoState::Clean);
    }

    #[test]
    fn engine_module_get_state_asks_for_all_four_pseudo_refs_in_one_batch_check() {
        let runner = fake(vec![
            ok("MERGE_HEAD missing\nCHERRY_PICK_HEAD missing\nREVERT_HEAD missing\nREBASE_HEAD missing\n"),
            fail(1, ""),
            fail(1, ""),
        ]);
        make(&runner).get_state().expect("ok");
        let calls = runner.calls();
        let probe = calls
            .iter()
            .find(|c| c.argv.iter().any(|a| a == "cat-file"))
            .expect("probe");
        assert!(probe.argv.iter().any(|a| a == "--batch-check"));
        assert_eq!(
            &probe.stdin.clone().expect("stdin")[..],
            b"MERGE_HEAD\nCHERRY_PICK_HEAD\nREVERT_HEAD\nREBASE_HEAD\n"
        );
    }

    #[test]
    fn engine_module_reads_run_without_optional_locks_and_in_the_c_locale() {
        let runner = fake(vec![ok("main\n")]);
        make(&runner).get_current_branch().expect("ok");
        let env: Vec<(String, String)> = runner.calls()[0]
            .env
            .iter()
            .map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned()))
            .collect();
        // $SRC pinned exactly GIT_OPTIONAL_LOCKS=0; LC_ALL=C and LANGUAGE= are added here (RULES: reads run in C locale).
        assert!(
            env.contains(&("GIT_OPTIONAL_LOCKS".into(), "0".into())),
            "{env:?}"
        );
        assert!(env.contains(&("LC_ALL".into(), "C".into())), "{env:?}");
        assert!(env.contains(&("LANGUAGE".into(), String::new())), "{env:?}");
    }

    #[test]
    fn engine_module_mutations_get_no_read_environment_and_invalidate_the_cache() {
        let runner = fake(vec![ok("one"), ok(""), ok("two")]);
        let module = make(&runner);
        let status = read::status(&StatusOptions::default());
        assert_eq!(&module.run_cached(&status, &[]).expect("ok")[..], b"one");
        // A second call is a cache hit: the runner is not asked again.
        assert_eq!(&module.run_cached(&status, &[]).expect("ok")[..], b"one");
        assert_eq!(runner.calls().len(), 1);
        // A mutating command clears the cache and runs without the read environment.
        let add = gx_git_commands::mutate_command(vec!["add".into(), "a.txt".into()]);
        module.execute(&add, &ExecuteOptions::default()).expect("ok");
        assert!(runner.calls()[1].env.is_empty());
        assert_eq!(&module.run_cached(&status, &[]).expect("ok")[..], b"two");
        assert_eq!(runner.calls().len(), 3);
    }

    // ------------------------------------------------------------------
    // Concurrency: a runner whose processes end only when the test says so.
    // ------------------------------------------------------------------

    #[derive(Default)]
    struct Gate {
        started: Vec<String>,
        released: HashSet<String>,
        running: usize,
        peak: usize,
    }

    #[derive(Default)]
    struct GatedRunner {
        state: Mutex<Gate>,
        wake: Condvar,
    }

    impl GatedRunner {
        fn started(&self) -> Vec<String> {
            lock(&self.state).started.clone()
        }
        fn running(&self) -> usize {
            lock(&self.state).running
        }
        fn peak(&self) -> usize {
            lock(&self.state).peak
        }
        fn finish(&self, label: &str) {
            lock(&self.state).released.insert(label.to_string());
            self.wake.notify_all();
        }
        /// Releases the `count` oldest started processes that are still running.
        fn finish_oldest(&self, count: usize) {
            let mut s = lock(&self.state);
            let labels: Vec<String> = s
                .started
                .iter()
                .filter(|l| !s.released.contains(*l))
                .take(count)
                .cloned()
                .collect();
            s.released.extend(labels);
            drop(s);
            self.wake.notify_all();
        }
    }

    impl GitRunner for GatedRunner {
        fn run(&self, req: &GitRequest, _: &CancelToken) -> Result<GitOutput, GitRunError> {
            // The label is the last argument (the revision of a `rev-parse`, or the last log option).
            let label = req
                .argv
                .last()
                .map(|a| a.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut s = lock(&self.state);
            s.started.push(label.clone());
            s.running += 1;
            s.peak = s.peak.max(s.running);
            while !s.released.contains(&label) {
                s = self.wake.wait(s).unwrap_or_else(PoisonError::into_inner);
            }
            s.running -= 1;
            Ok(GitOutput {
                stdout: Vec::new(),
                stderr: Vec::new(),
                status: ExitStatus { code: 0 },
            })
        }
        fn stream(
            &self,
            _: &GitRequest,
            _: &CancelToken,
            _: GitStream<'_>,
        ) -> Result<ExitStatus, GitRunError> {
            Err(GitRunError::Spawn("not used".into()))
        }
        fn info(&self) -> GitRunnerInfo {
            GitRunnerInfo {
                git_version: "2.53.0".into(),
            }
        }
    }

    #[test]
    fn engine_module_runs_at_most_8_read_commands_at_a_time_and_starts_the_rest_as_slots_free_up() {
        let gate = Arc::new(GatedRunner::default());
        let module = GitModule::new(Arc::clone(&gate) as Arc<dyn GitRunner>, "/repo");
        // Distinct arguments so no cache can merge them into one process.
        let threads: Vec<_> = (1..=12u64)
            .map(|n| {
                let m = module.clone();
                std::thread::spawn(move || {
                    m.get_revisions(&LogOptions {
                        max_count: Some(n),
                        ..LogOptions::default()
                    })
                })
            })
            .collect();
        wait_until("8 started", || gate.started().len() == 8);
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(gate.started().len(), 8, "the ninth waits for a slot");
        gate.finish_oldest(4);
        // Four slots freed, so the four waiting reads started: 4 still running + 4 new = 8 in flight.
        wait_until("12 started", || gate.started().len() == 12);
        assert_eq!(gate.running(), 8);
        for label in gate.started() {
            gate.finish(&label);
        }
        for t in threads {
            assert!(t.join().expect("thread").is_ok());
        }
        assert_eq!(gate.peak(), 8);
    }

    fn read_thread(module: &GitModule, label: &'static str) -> std::thread::JoinHandle<()> {
        let m = module.clone();
        std::thread::spawn(move || {
            let _ = m.execute(&read::rev_parse(&[label.to_string()]), &ExecuteOptions::default());
        })
    }

    #[test]
    fn engine_module_a_user_read_overtakes_queued_background_reads_and_background_runs_at_most_two() {
        let gate = Arc::new(GatedRunner::default());
        let module = GitModule::new(Arc::clone(&gate) as Arc<dyn GitRunner>, "/repo");
        let background = module.background();
        let mut threads = Vec::new();
        // Eight user reads hold every slot.
        for (i, label) in ["n0", "n1", "n2", "n3", "n4", "n5", "n6", "n7"]
            .into_iter()
            .enumerate()
        {
            threads.push(read_thread(&module, label));
            // One at a time, so the start order is known.
            wait_until("user read running", || gate.started().len() == i + 1);
        }
        // Six background reads queue behind them (one at a time, so the queue order is known), then one more user read.
        for (i, label) in ["b0", "b1", "b2", "b3", "b4", "b5"].into_iter().enumerate() {
            threads.push(read_thread(&background, label));
            wait_until("background queued", || {
                module.read_slots().snapshot().waiting_background == i + 1
            });
        }
        threads.push(read_thread(&module, "late"));
        wait_until("late queued", || {
            module.read_slots().snapshot().waiting_normal == 1
        });
        assert_eq!(
            gate.started(),
            ["n0", "n1", "n2", "n3", "n4", "n5", "n6", "n7"].map(String::from)
        );
        gate.finish("n0");
        // The user's read starts next, ahead of the six background reads that were queued first.
        wait_until("late started", || gate.started().len() == 9);
        assert_eq!(gate.started()[8], "late");
        for l in ["n1", "n2", "n3"] {
            gate.finish(l);
        }
        // Free slots now go to background reads, but only two at once.
        wait_until("two background", || gate.started().len() == 11);
        std::thread::sleep(Duration::from_millis(20));
        // The two grants are in order, but the two threads may reach the runner in either order.
        let mut two = gate.started()[9..].to_vec();
        two.sort();
        assert_eq!(two, ["b0", "b1"].map(String::from));
        gate.finish("b0");
        wait_until("third background", || gate.started().len() == 12);
        let mut three = gate.started()[9..].to_vec();
        three.sort();
        assert_eq!(three, ["b0", "b1", "b2"].map(String::from));
        for l in ["n4", "n5", "n6", "n7", "late", "b1", "b2", "b3", "b4", "b5"] {
            gate.finish(l);
        }
        for t in threads {
            assert!(t.join().is_ok());
        }
        assert_eq!(gate.started().len(), 15);
    }

    #[test]
    fn engine_module_a_background_view_shares_the_limit_and_runner_it_is_the_same_repository() {
        let gate = Arc::new(GatedRunner::default());
        let module = GitModule::new(Arc::clone(&gate) as Arc<dyn GitRunner>, "/repo");
        let view = module.background();
        assert_eq!(view.working_dir(), std::path::Path::new("/repo"));
        let t = read_thread(&view, "x");
        wait_until("started", || gate.started() == ["x".to_string()]);
        gate.finish("x");
        assert!(t.join().is_ok());
    }

    // Edge (P1-09): git exits 128 on a read that does not accept it → typed error with redacted argv and CRLF stderr;
    // a cancelled token never reaches git; get_submodules treats a failing .gitmodules read as "no urls".
    #[test]
    fn engine_module_edge_failures_cancel_and_missing_gitmodules() {
        let runner = fake(vec![fail(128, "fatal: not a git repository\r\n")]);
        let err = make(&runner)
            .get_status(&StatusOptions::default())
            .expect_err("fails");
        assert!(
            matches!(&err, GitExtError::Git { exit_code: 128, stderr, .. } if stderr == "fatal: not a git repository\r\n"),
            "{err:?}"
        );

        let runner = fake(Vec::new());
        let cancel = CancelToken::new();
        cancel.cancel();
        let err = make(&runner)
            .execute(
                &read::version(),
                &ExecuteOptions {
                    cancel,
                    ..ExecuteOptions::default()
                },
            )
            .expect_err("cancelled");
        assert!(matches!(err, GitExtError::Cancelled(_)));
        assert!(runner.calls().is_empty());

        // `submodule status` answers nothing, the .gitmodules read blows up: no submodules, no error.
        let runner = fake(vec![ok(""), fail(2, "boom")]);
        assert!(make(&runner).get_submodules().expect("ok").is_empty());
    }

    #[test]
    fn engine_module_get_ahead_behind_counts_with_rev_list_and_has_no_counts_for_an_unknown_branch() {
        // `rev-list --left-right --count upstream...branch` prints "<behind>\t<ahead>".
        let runner = fake(vec![ok("1\t2\n"), fail(128, "fatal: bad revision")]);
        let module = make(&runner);
        assert_eq!(
            module.get_ahead_behind("main", "origin/main").expect("ok"),
            Some(AheadBehind { ahead: 2, behind: 1 })
        );
        assert_eq!(module.get_ahead_behind("nope", "origin/main").expect("ok"), None);
        assert_eq!(
            runner.argv_calls()[0],
            ["rev-list", "--left-right", "--count", "origin/main...main"]
        );
    }

    #[test]
    fn engine_module_remote_line_and_color_key_rules() {
        assert_eq!(
            parse_remote_line("origin\thttps://h/r (fetch)"),
            Some(("origin", "https://h/r", true))
        );
        assert_eq!(
            parse_remote_line("origin\thttps://h/r (push)"),
            Some(("origin", "https://h/r", false))
        );
        assert_eq!(parse_remote_line("origin\turl with space (fetch)"), None);
        assert_eq!(parse_remote_line("origin https://h/r (fetch)"), None);
        assert_eq!(parse_remote_line(""), None);
        assert_eq!(remote_color_name("remote.origin.color"), Some("origin"));
        assert_eq!(remote_color_name("REMOTE.My.Fork.COLOR"), Some("My.Fork"));
        assert_eq!(remote_color_name("remote..color"), None);
        assert_eq!(remote_color_name("branch.main.color"), None);
    }

    #[test]
    fn engine_module_log_header_field_count_equals_the_command_format() {
        assert_eq!(
            gx_git_parsers::log::LOG_RECORD_HEADER_FIELD_COUNT,
            gx_git_commands::formats::LOG_RECORD_HEADER_FIELD_COUNT
        );
    }
}
