//! Feature `repo-tools`: submodules, worktrees, sparse checkout, archive, format patch, apply patch, add files,
//! maintenance (gc, fsck, prune, lost objects), notes, and the repository's own text files. Ported: $SRC
//! `repo-tools-service.ts` (`SubmoduleService`, `WorktreeService`, `SparseCheckoutService`, `ArchiveService`,
//! `PatchService`, `MaintenanceService`), `repo-config-service.ts` (`NotesService`) and the matching service-map rows
//! (ARCHITECTURE Appendix B `repo-tools`).
//!
//! Commands that run git build their argv with `libs/git-commands` and hand the run to the `operations` feature.
//! Reads and file writes are Io jobs; their answers land in the session slice under their kind
//! (`RepoToolsState::answer`), the newest request of a kind wins.
//!
//! Safety decisions (for review): (1) a repository file is one of three names (`.gitignore`, `.mailmap`,
//! `.git/info/exclude`), never a path the caller types; (2) a working file is a relative path that stays inside the
//! working folder and outside `.git` (no `..`, no absolute path, no `.git` part); (3) `prune`, a forced worktree
//! removal and deleting `index.lock` cannot be undone, so they ask first; (4) the lock file is removed only when it
//! is `index.lock` of this repository's git directory; (5) the list of submodules and worktrees is part of the
//! `refs` overview, not repeated here.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use gx_contracts::{Origin, RepoSessionInfo};
use gx_git_commands::commands::local::{
    add_files, add_submodule, apply_mailbox_patch, apply_patch, apply_patch_check, archive, create_branch,
    create_tag, edit_notes, format_patch, fsck, gc, prune, remove_from_index, sparse_checkout_disable,
    sparse_checkout_init, sparse_checkout_set, submodule_deinit, submodule_sync, submodule_update,
    worktree_add, worktree_prune, worktree_remove, AddFilesOptions, ApplyMailboxOptions, ApplyPatchOptions,
    ArchiveFormat, CreateTagOptions, FsckOptions,
};
use gx_git_commands::commands::read::sparse_checkout_list;
use gx_git_commands::operation::{Hooks, OperationSpec, Step};
use gx_git_engine::{ExecuteOptions, GitModule};
use gx_git_parsers::{parse_fsck_output, FsckObjectType};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, SessionId, Slice,
};
use gx_platform::FileSystem;
use serde::Deserialize;
use serde_json::{json, Value};

/// Announced when an answer arrived (payload `{kind}`; `repo` = the session).
pub const ANSWER_EVENT: &str = "RepoTools.Answered";

/// One kind's latest answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// Which request this answers (counts up per kind).
    pub seq: u64,
    /// The value, or why it could not be produced.
    pub result: Result<Value, String>,
}

/// Per-session state.
#[derive(Clone, Default)]
pub struct RepoToolsState {
    seqs: BTreeMap<&'static str, u64>,
    answers: BTreeMap<&'static str, Answer>,
}

impl Slice for RepoToolsState {}

impl RepoToolsState {
    /// The latest answer of `kind` (`sparseList`, `lostObjects`, `patchPlan`, `patchText`, `repoFile`, `workingFile`, `write`).
    pub fn answer(&self, kind: &str) -> Option<&Answer> {
        self.answers.get(kind)
    }
}

/// The feature.
pub struct RepoToolsFeature;

impl Feature for RepoToolsFeature {
    fn id(&self) -> &'static str {
        "repo-tools"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.session_slice::<RepoToolsState>()?;
        installer.command::<Git>()?;
        installer.command::<ReadCmd>()?;
        installer.command::<WriteCmd>()?;
        installer.command::<Answered>()?;
        installer.strings(&[
            ("repoTools.invalid", "That input is not valid"),
            ("repoTools.confirm", "This cannot be undone. Continue?"),
            (
                "repoTools.badPath",
                "That path is not a file inside this repository",
            ),
        ]);
        Ok(())
    }
}

/// Who may change the repository.
const ORIGINS: &[Origin] = &[
    Origin::Ui,
    Origin::Shortcut,
    Origin::Menu,
    Origin::Launch,
    Origin::Control,
    Origin::Event,
];

fn session(ctx: &Ctx<'_>) -> Result<SessionId, CommandError> {
    // The kernel refuses a repo-scoped command without a session, so this is a bug, not a user error.
    ctx.repo()
        .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))
}

fn invalid(detail: impl Into<String>) -> CommandError {
    CommandError::Failed {
        key: "repoTools.invalid".into(),
        detail: detail.into(),
    }
}

fn confirm() -> CommandError {
    CommandError::NeedsConfirm(gx_contracts::Message::new("repoTools.confirm"))
}

/// A name or revision that is empty, starts with `-` or holds a line break never reaches git.
fn check_name(name: &str) -> Result<(), CommandError> {
    if name.trim().is_empty() || name.starts_with('-') || name.contains(['\n', '\r', '\0']) {
        return Err(invalid(name));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// Commands that run git
// ---------------------------------------------------------------------------------------------------------------

/// What `repoTools.git` runs.
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum GitAction {
    AddSubmodule {
        remote_path: String,
        local_path: String,
        #[serde(default)]
        branch: Option<String>,
        #[serde(default)]
        force: bool,
    },
    UpdateSubmodules {
        #[serde(default)]
        paths: Vec<String>,
        #[serde(default)]
        remote: bool,
    },
    RemoveSubmodule {
        path: String,
    },
    SyncSubmodules {
        #[serde(default)]
        name: Option<String>,
    },
    AddWorktree {
        path: String,
        branch: String,
        #[serde(default)]
        new_branch: Option<String>,
    },
    RemoveWorktree {
        path: String,
        #[serde(default)]
        force: bool,
        #[serde(default)]
        confirmed: bool,
    },
    PruneWorktrees,
    SparseInit {
        #[serde(default)]
        cone: bool,
    },
    SparseSet {
        patterns: Vec<String>,
    },
    SparseDisable,
    Archive {
        revision: String,
        output_file: String,
        #[serde(default)]
        format: ArchiveFormat,
        #[serde(default)]
        paths: Vec<String>,
    },
    FormatPatch {
        revision_range: String,
        output_dir: String,
        #[serde(default)]
        single: bool,
    },
    ApplyPatch {
        patch_file: String,
        #[serde(default)]
        options: ApplyPatchOptions,
    },
    /// The files of a `patchPlan` answer, one after another; git's first refusal ends it.
    ApplyPatches {
        files: Vec<PatchFile>,
        #[serde(default)]
        options: ApplyMailboxOptions,
    },
    /// `recovered-<short id>` for each object, as a branch or as a lightweight tag.
    Recover {
        object_ids: Vec<String>,
        #[serde(default)]
        tags: bool,
    },
    AddFiles {
        pattern: String,
        #[serde(default)]
        options: AddFilesOptions,
    },
    Gc {
        #[serde(default)]
        aggressive: bool,
    },
    Fsck,
    Prune {
        #[serde(default)]
        confirmed: bool,
    },
    EditNotes {
        object_id: String,
        message: String,
    },
}

/// A patch file and how git takes it: a mail (`git am`, which commits) or a plain diff (`git apply`).
#[derive(Debug, Deserialize)]
struct PatchFile {
    file: String,
    mailbox: bool,
}

#[derive(Debug, Deserialize)]
struct GitParams {
    #[serde(flatten)]
    action: GitAction,
    #[serde(default)]
    hooks: Hooks,
}

/// `repoTools.git`: one of the repository tools that is a git command.
struct Git;

impl Command for Git {
    const ID: &'static str = "repoTools.git";
    type Params = GitParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            repo_scoped: true,
            changes_repo: true,
            destructive: true,
            ..CommandMeta::basic("repoTools.git")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: GitParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let (label, steps) = steps_of(p.action)?;
        let spec = OperationSpec {
            label: label.into(),
            steps,
            hooks: p.hooks,
            ..OperationSpec::default()
        };
        ctx.enqueue(
            CommandRequest::new("operations.start", Origin::Event)
                .on_repo(id)
                .with_params(spec.to_params()),
        );
        Ok(())
    }
}

/// Validates one action and builds its steps.
fn steps_of(action: GitAction) -> Result<(&'static str, Vec<Step>), CommandError> {
    Ok(match action {
        GitAction::AddSubmodule {
            remote_path,
            local_path,
            branch,
            force,
        } => {
            check_name(&remote_path)?;
            check_name(&local_path)?;
            if let Some(branch) = &branch {
                check_name(branch)?;
            }
            (
                "Add submodule",
                vec![add_submodule(&remote_path, &local_path, branch.as_deref(), force).into()],
            )
        }
        GitAction::UpdateSubmodules { paths, remote } => {
            paths.iter().try_for_each(|p| check_name(p))?;
            ("Update submodules", vec![submodule_update(&paths, remote).into()])
        }
        GitAction::RemoveSubmodule { path } => {
            check_name(&path)?;
            // Deinit first; the entry leaves the index only when that worked.
            (
                "Remove submodule",
                vec![submodule_deinit(&path).into(), remove_from_index(&path).into()],
            )
        }
        GitAction::SyncSubmodules { name } => {
            if let Some(name) = &name {
                check_name(name)?;
            }
            ("Sync submodules", vec![submodule_sync(name.as_deref()).into()])
        }
        GitAction::AddWorktree {
            path,
            branch,
            new_branch,
        } => {
            check_name(&path)?;
            // 1. With a new branch git gets only that name (`worktree add -b <new> <path>`): the existing-branch box is not used, and the
            //    dialog sends it as typed, empty included. Without one, the branch is what is checked out and must be a name.
            if let Some(new_branch) = &new_branch {
                check_name(new_branch)?;
            } else {
                check_name(&branch)?;
            }
            (
                "Add worktree",
                vec![worktree_add(&path, &branch, new_branch.as_deref()).into()],
            )
        }
        GitAction::RemoveWorktree {
            path,
            force,
            confirmed,
        } => {
            check_name(&path)?;
            // A forced removal deletes a tree with uncommitted work in it.
            if force && !confirmed {
                return Err(confirm());
            }
            ("Remove worktree", vec![worktree_remove(&path, force).into()])
        }
        GitAction::PruneWorktrees => ("Prune worktrees", vec![worktree_prune().into()]),
        GitAction::SparseInit { cone } => ("Sparse checkout", vec![sparse_checkout_init(cone).into()]),
        GitAction::SparseSet { patterns } => {
            patterns.iter().try_for_each(|p| check_name(p))?;
            ("Sparse checkout", vec![sparse_checkout_set(&patterns).into()])
        }
        GitAction::SparseDisable => ("Sparse checkout", vec![sparse_checkout_disable().into()]),
        GitAction::Archive {
            revision,
            output_file,
            format,
            paths,
        } => {
            check_name(&revision)?;
            check_name(&output_file)?;
            (
                "Archive",
                vec![archive(&revision, &output_file, format, &paths).into()],
            )
        }
        GitAction::FormatPatch {
            revision_range,
            output_dir,
            single,
        } => {
            check_name(&revision_range)?;
            check_name(&output_dir)?;
            (
                "Format patch",
                vec![format_patch(&revision_range, &output_dir, single).into()],
            )
        }
        GitAction::ApplyPatch { patch_file, options } => {
            check_name(&patch_file)?;
            // `apply --check` first: a patch that does not fit changes nothing.
            (
                "Apply patch",
                vec![
                    apply_patch_check(&patch_file, &options).into(),
                    apply_patch(&patch_file, &options).into(),
                ],
            )
        }
        GitAction::ApplyPatches { files, options } => {
            let mut steps: Vec<Step> = Vec::with_capacity(files.len());
            for PatchFile { file, mailbox } in &files {
                check_name(file)?;
                if *mailbox {
                    steps.push(apply_mailbox_patch(file, &options).into());
                } else {
                    // `apply --check` first: a patch that does not fit changes nothing.
                    let plain = ApplyPatchOptions::default();
                    steps.push(apply_patch_check(file, &plain).into());
                    steps.push(apply_patch(file, &plain).into());
                }
            }
            ("Apply patch", steps)
        }
        GitAction::Recover { object_ids, tags } => {
            object_ids.iter().try_for_each(|id| check_name(id))?;
            let steps = object_ids.iter().map(|id| {
                let short: String = id.chars().take(8).collect();
                let name = format!("recovered-{short}");
                if tags {
                    create_tag(&name, id, &CreateTagOptions::default()).into()
                } else {
                    create_branch(&name, id, false, false).into()
                }
            });
            ("Recover objects", steps.collect())
        }
        GitAction::AddFiles { pattern, options } => {
            if pattern.trim().is_empty() || pattern.contains(['\n', '\r', '\0']) {
                return Err(invalid(pattern));
            }
            ("Add files", vec![add_files(&pattern, &options).into()])
        }
        GitAction::Gc { aggressive } => ("Garbage collection", vec![gc(aggressive).into()]),
        GitAction::Fsck => ("Check repository", vec![fsck(None).into()]),
        GitAction::Prune { confirmed } => {
            // `git prune` deletes unreachable objects for good.
            if !confirmed {
                return Err(confirm());
            }
            ("Prune", vec![prune().into()])
        }
        GitAction::EditNotes { object_id, message } => {
            check_name(&object_id)?;
            if message.trim().is_empty() {
                return Err(invalid("empty note"));
            }
            // The note text goes in on stdin (`-F -`): no temp file.
            (
                "Edit note",
                vec![Step::from(edit_notes(&object_id, "-")).with_stdin(message)],
            )
        }
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Reads and file writes
// ---------------------------------------------------------------------------------------------------------------

/// The text files the repository tools edit.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum RepoFile {
    Gitignore,
    Exclude,
    Gitattributes,
    Mailmap,
    Config,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Read {
    /// `sparse-checkout list`.
    SparseList,
    /// Dangling / unreachable objects (`fsck`).
    LostObjects {
        #[serde(default)]
        options: FsckOptions,
    },
    /// What applying this path means: the file itself, or a folder's patches in name order, each with how git takes it.
    PatchPlan { path: String },
    /// The text of a patch file the person chose, anywhere on the disk.
    PatchText { path: String },
    /// One of the repository's own text files.
    RepoFile { file: RepoFile },
    /// A file of the working tree.
    WorkingFile { path: String },
}

impl Read {
    fn kind(&self) -> &'static str {
        match self {
            Read::SparseList => "sparseList",
            Read::LostObjects { .. } => "lostObjects",
            Read::PatchPlan { .. } => "patchPlan",
            Read::PatchText { .. } => "patchText",
            Read::RepoFile { .. } => "repoFile",
            Read::WorkingFile { .. } => "workingFile",
        }
    }
}

#[derive(Debug, Deserialize)]
struct ReadParams {
    request: Read,
}

/// `repoTools.read`.
struct ReadCmd;

impl Command for ReadCmd {
    const ID: &'static str = "repoTools.read";
    type Params = ReadParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            repo_scoped: true,
            ..CommandMeta::basic("repoTools.read")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ReadParams) -> Result<(), CommandError> {
        let request = p.request;
        if let Read::WorkingFile { path } = &request {
            check_working_path(path)?;
        }
        start_job(ctx, request.kind(), move |env, cwd| read(env, cwd, &request))
    }
}

/// The writes.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Write {
    RepoFile {
        file: RepoFile,
        content: String,
    },
    WorkingFile {
        path: String,
        content: String,
    },
    /// Adds names to the end of `.gitignore`, one per line (the Commit dialog's "Add to .gitignore"): read and written in one job, so
    /// two quick uses cannot overwrite each other with a stale read.
    AppendIgnore {
        names: Vec<String>,
    },
    /// Removes a stale `index.lock` (git says another process is running when none is).
    DeleteIndexLock {
        #[serde(default)]
        confirmed: bool,
    },
}

#[derive(Debug, Deserialize)]
struct WriteParams {
    request: Write,
}

/// `repoTools.write`.
struct WriteCmd;

impl Command for WriteCmd {
    const ID: &'static str = "repoTools.write";
    type Params = WriteParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            repo_scoped: true,
            changes_repo: true,
            destructive: true,
            ..CommandMeta::basic("repoTools.write")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: WriteParams) -> Result<(), CommandError> {
        let request = p.request;
        match &request {
            Write::WorkingFile { path, .. } => check_working_path(path)?,
            Write::DeleteIndexLock { confirmed: false } => return Err(confirm()),
            Write::AppendIgnore { names } => check_ignore_names(names)?,
            _ => {}
        }
        start_job(ctx, "write", move |env, cwd| write(env, cwd, &request))
    }
}

/// Names for `.gitignore` are lines: at least one, none empty, none that would make more than one line (or a line the file cannot hold).
fn check_ignore_names(names: &[String]) -> Result<(), CommandError> {
    let bad = |what: &str| CommandError::InvalidParams(format!("appendIgnore: {what}"));
    if names.is_empty() {
        return Err(bad("no names"));
    }
    if names
        .iter()
        .any(|n| n.is_empty() || n.contains(['\n', '\r', '\0']))
    {
        return Err(bad("a name is empty or is not one line"));
    }
    Ok(())
}

/// A relative path that stays inside the working folder and outside `.git`.
fn check_working_path(path: &str) -> Result<(), CommandError> {
    let bad = || CommandError::Failed {
        key: "repoTools.badPath".into(),
        detail: path.into(),
    };
    if path.is_empty() || path.contains('\0') {
        return Err(bad());
    }
    let p = Path::new(path);
    let mut depth = 0_usize;
    for part in p.components() {
        match part {
            Component::Normal(name) => {
                // The git directory is the repository's own business, not a working file.
                if name.eq_ignore_ascii_case(".git") {
                    return Err(bad());
                }
                depth += 1;
            }
            // `.` is harmless; `..`, a root or a drive letter leave the folder.
            Component::CurDir => {}
            _ => return Err(bad()),
        }
    }
    if depth == 0 {
        return Err(bad());
    }
    Ok(())
}

type Work = Box<dyn FnOnce(&gx_kernel::JobEnv<'_>, &Path) -> Result<Value, String> + Send>;

/// Numbers a request of `kind`, runs `work` on the Io pool (newest of a kind wins) and answers through `Answered`.
fn start_job(
    ctx: &mut Ctx<'_>,
    kind: &'static str,
    work: impl FnOnce(&gx_kernel::JobEnv<'_>, &Path) -> Result<Value, String> + Send + 'static,
) -> Result<(), CommandError> {
    let id = session(ctx)?;
    let cwd = PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
    let state = ctx.session_mut::<RepoToolsState>(id)?;
    let seq = state.seqs.entry(kind).or_insert(0);
    *seq += 1;
    let seq = *seq;
    let work: Work = Box::new(work);
    ctx.spawn(JobSpec {
        pool: Pool::Io,
        key: Some(JobKey::new(format!("repoTools/{kind}/{}", id.0))),
        name: "repo-tools",
        run: Box::new(move |env| {
            let result = work(env, &cwd);
            CommandRequest::new(Answered::ID, Origin::Job)
                .on_repo(id)
                .with_params(json!({ "kind": kind, "seq": seq, "result": result }))
        }),
    });
    Ok(())
}

/// `applyPatchFile`: a folder means every `.patch`, `.diff` and `.mbox` in it, by name.
fn patch_plan(path: &Path) -> std::io::Result<Value> {
    let mut files = vec![path.to_owned()];
    if std::fs::metadata(path)?.is_dir() {
        files = std::fs::read_dir(path)?
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|file| {
                let extension = file.extension().map(|e| e.to_string_lossy().to_lowercase());
                matches!(extension.as_deref(), Some("patch" | "diff" | "mbox"))
            })
            .collect();
        files.sort();
    }
    let mut plan = Vec::with_capacity(files.len());
    for file in files {
        // Only the headers are read: a patch can be huge.
        let mut head = Vec::new();
        std::io::Read::read_to_end(
            &mut std::io::Read::take(std::fs::File::open(&file)?, 4000),
            &mut head,
        )?;
        plan.push(json!({ "file": file, "mailbox": is_mailbox(&String::from_utf8_lossy(&head)) }));
    }
    Ok(json!(plan))
}

/// `/^(From [0-9a-f]{7,}|From: |Subject: )/m`.
fn is_mailbox(head: &str) -> bool {
    head.lines().any(|line| {
        let id = line.strip_prefix("From ").map(|rest| {
            rest.bytes()
                .take_while(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                .count()
        });
        id.is_some_and(|digits| digits >= 7) || line.starts_with("From: ") || line.starts_with("Subject: ")
    })
}

fn fs_of(env: &gx_kernel::JobEnv<'_>) -> Result<Arc<dyn FileSystem>, String> {
    env.services
        .get::<Arc<dyn FileSystem>>()
        .ok_or_else(|| "no file system".to_owned())
}

/// The repository's git directory (a worktree or submodule keeps `.git` elsewhere).
fn git_dir(module: &GitModule, cwd: &Path) -> Result<PathBuf, String> {
    let command =
        gx_git_commands::read_command(["rev-parse", "--absolute-git-dir"].map(String::from).to_vec());
    let out = module
        .execute(&command, &ExecuteOptions::default())
        .map_err(|e| e.to_string())?;
    let text = out.stdout_text();
    let line = text.trim();
    Ok(if line.is_empty() {
        cwd.join(".git")
    } else {
        PathBuf::from(line)
    })
}

/// Where git itself reads `name` (`rev-parse --git-path`): for a linked worktree some files are shared with the main one.
fn git_path(module: &GitModule, cwd: &Path, name: &str) -> Result<PathBuf, String> {
    let command = gx_git_commands::read_command(["rev-parse", "--git-path", name].map(String::from).to_vec());
    let out = module
        .execute(&command, &ExecuteOptions::default())
        .map_err(|e| e.to_string())?;
    let line = out.stdout_text().trim().to_owned();
    if line.is_empty() {
        return Err(format!("Could not locate {name} in the git directory."));
    }
    // The answer is relative to the folder git ran in; joining an absolute one replaces the folder.
    Ok(cwd.join(line))
}

fn repo_file_path(module: &GitModule, cwd: &Path, file: RepoFile) -> Result<PathBuf, String> {
    Ok(match file {
        RepoFile::Gitignore => cwd.join(".gitignore"),
        RepoFile::Gitattributes => cwd.join(".gitattributes"),
        RepoFile::Mailmap => cwd.join(".mailmap"),
        RepoFile::Config => git_path(module, cwd, "config")?,
        RepoFile::Exclude => git_path(module, cwd, "info/exclude")?,
    })
}

fn read(env: &gx_kernel::JobEnv<'_>, cwd: &Path, request: &Read) -> Result<Value, String> {
    let module = GitModule::new(Arc::clone(env.git), cwd);
    match request {
        Read::SparseList => {
            // Git refuses to list in a repository that is not sparse: that is no rules (`SparseCheckoutService.list`).
            let Ok(out) = module.execute(&sparse_checkout_list(), &ExecuteOptions::default()) else {
                return Ok(json!([]));
            };
            // One pattern per line; blank lines are noise.
            Ok(json!(out
                .stdout_text()
                .lines()
                .filter(|l| !l.trim().is_empty())
                .collect::<Vec<_>>()))
        }
        Read::LostObjects { options } => {
            let command = fsck(Some(options));
            // fsck exits non-zero when it finds problems; what it printed is still the answer.
            let out = module
                .execute(
                    &command,
                    &ExecuteOptions {
                        accept_exit_codes: (1..=255).collect(),
                        ..ExecuteOptions::default()
                    },
                )
                .map_err(|e| e.to_string())?;
            let mut text = out.stdout.clone();
            text.push(b'\n');
            text.extend_from_slice(&out.stderr);
            let found: Vec<Value> = parse_fsck_output(&text)
                .into_iter()
                .map(|o| {
                    // A commit is shown with its subject and author; one that cannot be read is listed without them.
                    let revision = (o.kind == FsckObjectType::Commit)
                        .then(|| gx_git_model::try_parse_object_id(&o.object_id))
                        .flatten()
                        .and_then(|id| module.get_revision(&id).ok().flatten());
                    json!({
                        "state": format!("{:?}", o.state).to_lowercase(),
                        "type": format!("{:?}", o.kind).to_lowercase(),
                        "objectId": o.object_id,
                        "subject": revision.as_ref().map(|r| r.subject.clone()),
                        "author": revision.as_ref().map(|r| r.author.clone()),
                    })
                })
                .collect();
            Ok(json!(found))
        }
        Read::PatchPlan { path } => patch_plan(Path::new(path)).map_err(|e| e.to_string()),
        Read::PatchText { path } => {
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            Ok(json!(String::from_utf8_lossy(&bytes)))
        }
        Read::RepoFile { file } => {
            let path = repo_file_path(&module, cwd, *file)?;
            // A file that does not exist yet is an empty file, not an error.
            match fs_of(env)?.read_file(&path) {
                Ok(bytes) => Ok(json!(String::from_utf8_lossy(&bytes))),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!("")),
                Err(e) => Err(e.to_string()),
            }
        }
        Read::WorkingFile { path } => {
            let bytes = fs_of(env)?
                .read_file(&cwd.join(path))
                .map_err(|e| e.to_string())?;
            Ok(json!(String::from_utf8_lossy(&bytes)))
        }
    }
}

fn write(env: &gx_kernel::JobEnv<'_>, cwd: &Path, request: &Write) -> Result<Value, String> {
    let module = GitModule::new(Arc::clone(env.git), cwd);
    let fs = fs_of(env)?;
    match request {
        Write::RepoFile { file, content } => {
            let path = repo_file_path(&module, cwd, *file)?;
            if let Some(parent) = path.parent() {
                fs.create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs.write_file(&path, content.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        Write::WorkingFile { path, content } => {
            let full = cwd.join(path);
            // A symlink could lead out of the working folder: refuse to write through one.
            if std::fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err("refusing to write through a symbolic link".into());
            }
            if let Some(parent) = full.parent() {
                fs.create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs.write_file(&full, content.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        Write::AppendIgnore { names } => {
            let path = repo_file_path(&module, cwd, RepoFile::Gitignore)?;
            // 1. What is there now, as bytes (a file that is not text is kept as it is); no file is an empty one.
            let mut content = match fs.read_file(&path) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(e) => return Err(e.to_string()),
            };
            // 2. A line break first when the last line has none, then the names one per line, the last one ended too.
            if !content.is_empty() && !content.ends_with(b"\n") {
                content.push(b'\n');
            }
            content.extend_from_slice(names.join("\n").as_bytes());
            content.push(b'\n');
            fs.write_file(&path, &content).map_err(|e| e.to_string())?;
        }
        Write::DeleteIndexLock { .. } => {
            let lock = git_dir(&module, cwd)?.join("index.lock");
            // The answer says whether there was one (removing a missing file is not an error).
            let existed = fs.stat(&lock).is_some();
            fs.remove(&lock, false).map_err(|e| e.to_string())?;
            return Ok(json!(existed));
        }
    }
    Ok(Value::Null)
}

#[derive(Debug, Deserialize)]
struct AnsweredParams {
    kind: String,
    seq: u64,
    result: Result<Value, String>,
}

/// `repoTools.answered`: the job's answer (only a job sends it).
struct Answered;

impl Command for Answered {
    const ID: &'static str = "repoTools.answered";
    type Params = AnsweredParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            repo_scoped: true,
            ..CommandMeta::basic("repoTools.answered")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: AnsweredParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let Some(kind) = [
            "sparseList",
            "lostObjects",
            "patchPlan",
            "patchText",
            "repoFile",
            "workingFile",
            "write",
        ]
        .into_iter()
        .find(|k| *k == p.kind) else {
            return Err(CommandError::InvalidParams(format!("unknown kind {}", p.kind)));
        };
        let state = ctx.session_mut::<RepoToolsState>(id)?;
        // An older answer of the same kind is dropped.
        if state.seqs.get(kind).copied() != Some(p.seq) {
            return Ok(());
        }
        let wrote = kind == "write" && p.result.is_ok();
        state.answers.insert(
            kind,
            Answer {
                seq: p.seq,
                result: p.result,
            },
        );
        ctx.emit(ANSWER_EVENT, Some(id), json!({ "kind": kind }));
        // A written file changed the working tree: announce it like any other change.
        if wrote {
            ctx.enqueue(
                CommandRequest::new("status.repoChanged", Origin::Event)
                    .on_repo(id)
                    .with_params(json!({ "reason": "worktree" })),
            );
        }
        Ok(())
    }
}
