//! Feature `history-ops`: merge, rebase, cherry-pick, revert, apply a mailbox patch (each with abort / continue /
//! skip), bisect, and conflicts (list and resolve). Ported: $SRC `merge-rebase-service.ts` (`MergeService`,
//! `RebaseService`, `CherryPickService`, `RevertService`, `ApplyMailboxService`, `BisectService`,
//! `ConflictService`) and the matching service-map methods.
//!
//! Every command builds its argv with `libs/git-commands` and hands the run to the `operations` feature, with the
//! state rule that belongs to it (ARCHITECTURE §12, `repo-state-gating`): a new operation only from a clean state,
//! continue and skip only while one is in progress, abort whenever one is.
//!
//! Decisions (for review): (1) a merge, rebase, cherry-pick, revert or mailbox apply that fails with a conflict
//! still announces `RepoChanged` (`notifyOnFailure`), as `$SRC` did, because MERGE_HEAD or the rebase folder now
//! exist and the conflict screen must show them; (2) `startMergetool` is the `external` feature's (P3-10), it needs
//! the tool configuration; (3) the conflict list is read on the Io pool and kept fresh after a repository change,
//! once somebody asked for it; (4) resolving "ours" or "theirs" is `checkout --ours|--theirs -- <path>` and then
//! `add`, one operation: if the checkout fails nothing is staged.

use std::path::PathBuf;
use std::sync::Arc;

use gx_contracts::{Origin, RepoSessionInfo};
use gx_git_commands::commands::local::{
    abort_apply_mailbox, abort_cherry_pick, abort_merge, abort_rebase, abort_revert, apply_mailbox_patch,
    checkout_files, cherry_pick, continue_apply_mailbox, continue_merge, continue_rebase, edit_todo_rebase,
    mark_bisect_bad, mark_bisect_good, merge_branch, rebase, remove_conflict, resolve_conflict, revert,
    skip_apply_mailbox, skip_bisect, skip_rebase, start_bisect, stop_bisect, ApplyMailboxOptions,
    CherryPickOptions, MergeOptions, RebaseOptions, RevertOptions,
};
use gx_git_commands::operation::{Guard, Hooks, OperationSpec, Step};
use gx_git_commands::GitCommand;
use gx_git_engine::GitModule;
use gx_git_model::Conflict;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, SessionId, Slice,
};
use gx_repo_model::reasons::to_repo_changed_reason;
use gx_repo_model::rebase_todo::{build_rebase_todo, validate_rebase_todo, RebaseAction, RebaseTodoEntry};
use serde::Deserialize;
use serde_json::json;

/// Announced when the conflict list changed (`repo` = the session).
pub const CONFLICTS_EVENT: &str = "History.ConflictsLoaded";

/// Per-session state: the conflicts the last read found.
#[derive(Clone, Default)]
pub struct HistoryState {
    seq: u64,
    asked: bool,
    conflicts: Vec<Conflict>,
    error: Option<String>,
    /// How many answers (good or failed) the state has taken for the newest request each time.
    listings: u64,
}

impl Slice for HistoryState {}

impl HistoryState {
    /// The unresolved conflicts.
    pub fn conflicts(&self) -> &[Conflict] {
        &self.conflicts
    }

    /// Why the last read failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// How many answers to `history.loadConflicts` the state has taken (a failed read counts: it ended). A screen that opened at `n`
    /// knows its own list has arrived once this is above `n`; until then an empty list only means "not read yet".
    pub fn listings(&self) -> u64 {
        self.listings
    }
}

/// The feature.
pub struct HistoryOpsFeature;

impl Feature for HistoryOpsFeature {
    fn id(&self) -> &'static str {
        "history-ops"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.session_slice::<HistoryState>()?;
        installer.command::<Merge>()?;
        installer.command::<MergeAbort>()?;
        installer.command::<MergeContinue>()?;
        installer.command::<Rebase>()?;
        installer.command::<RebaseAbort>()?;
        installer.command::<RebaseContinue>()?;
        installer.command::<RebaseSkip>()?;
        installer.command::<RebaseEditTodo>()?;
        installer.command::<CherryPick>()?;
        installer.command::<CherryPickAbort>()?;
        installer.command::<CherryPickContinue>()?;
        installer.command::<Revert>()?;
        installer.command::<RevertAbort>()?;
        installer.command::<RevertContinue>()?;
        installer.command::<ApplyMailbox>()?;
        installer.command::<MailboxAbort>()?;
        installer.command::<MailboxContinue>()?;
        installer.command::<MailboxSkip>()?;
        installer.command::<BisectCmd>()?;
        installer.command::<Resolve>()?;
        installer.command::<LoadConflicts>()?;
        installer.command::<ConflictsLoaded>()?;
        installer.subscribe(
            "RepoChanged",
            Arc::new(|view, event| {
                let Some(repo) = event.repo else { return Vec::new() };
                let reason = event.payload.get("reason").and_then(to_repo_changed_reason);
                // Only a config edit cannot change conflicts; a saved file may resolve one.
                if reason == Some(gx_repo_model::reasons::RepoChangedReason::Config) {
                    return Vec::new();
                }
                if view.session::<HistoryState>(repo).is_some_and(|s| s.asked) {
                    vec![CommandRequest::new(LoadConflicts::ID, Origin::Event).on_repo(repo)]
                } else {
                    Vec::new()
                }
            }),
        );
        installer.strings(&[
            ("history.merge", "Merge"),
            ("history.badName", "That is not a valid name or revision"),
            ("history.badPath", "That is not a file of this repository"),
            ("history.badRebase", "Give both 'from' and 'onto', or neither"),
        ]);
        Ok(())
    }
}

/// Who may start a repository change.
const ORIGINS: &[Origin] = &[
    Origin::Ui,
    Origin::Shortcut,
    Origin::Menu,
    Origin::Launch,
    Origin::Control,
    Origin::Event,
];

fn meta(label: &'static str) -> CommandMeta {
    CommandMeta {
        origins: ORIGINS,
        repo_scoped: true,
        changes_repo: true,
        ..CommandMeta::basic(label)
    }
}

fn session(ctx: &Ctx<'_>) -> Result<SessionId, CommandError> {
    // The kernel refuses a repo-scoped command without a session, so this is a bug, not a user error.
    ctx.repo()
        .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))
}

fn run(ctx: &mut Ctx<'_>, spec: &OperationSpec) -> Result<(), CommandError> {
    let id = session(ctx)?;
    ctx.enqueue(
        CommandRequest::new("operations.start", Origin::Event)
            .on_repo(id)
            .with_params(spec.to_params()),
    );
    Ok(())
}

/// A revision or branch that is empty, starts with `-` or holds a line break never reaches git.
fn check_name(name: &str) -> Result<(), CommandError> {
    if name.trim().is_empty() || name.starts_with('-') || name.contains(['\n', '\r', '\0']) {
        return Err(CommandError::Failed {
            key: "history.badName".into(),
            detail: name.into(),
        });
    }
    Ok(())
}

/// A repository path: not empty, no line break.
fn check_path(path: &str) -> Result<(), CommandError> {
    if path.trim().is_empty() || path.contains(['\n', '\r', '\0']) {
        return Err(CommandError::Failed {
            key: "history.badPath".into(),
            detail: path.into(),
        });
    }
    Ok(())
}

/// One operation with a guard; a conflict is a change (`notify`).
fn spec(label: &str, command: GitCommand, guard: Guard, notify: bool, hooks: Hooks) -> OperationSpec {
    OperationSpec {
        label: label.into(),
        steps: vec![Step::from(command)],
        notify_on_failure: notify,
        guard: Some(guard),
        hooks,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Commands that take no parameters
// ---------------------------------------------------------------------------------------------------------------

macro_rules! plain_command {
    ($type:ident, $id:literal, $label:literal, $guard:expr, $notify:expr, $build:expr) => {
        #[doc = concat!("`", $id, "`.")]
        struct $type;
        impl Command for $type {
            const ID: &'static str = $id;
            type Params = Hooks;
            type Output = ();
            fn metadata() -> CommandMeta {
                meta($id)
            }
            fn run(ctx: &mut Ctx<'_>, hooks: Hooks) -> Result<(), CommandError> {
                let build: fn() -> GitCommand = $build;
                run(ctx, &spec($label, build(), $guard, $notify, hooks))
            }
        }
    };
}

plain_command!(
    MergeAbort,
    "history.mergeAbort",
    "Abort merge",
    Guard::CanAbort,
    false,
    abort_merge
);
plain_command!(
    MergeContinue,
    "history.mergeContinue",
    "Continue merge",
    Guard::CanContinue,
    true,
    continue_merge
);
plain_command!(
    RebaseAbort,
    "history.rebaseAbort",
    "Abort rebase",
    Guard::CanAbort,
    false,
    abort_rebase
);
plain_command!(
    RebaseContinue,
    "history.rebaseContinue",
    "Continue rebase",
    Guard::CanContinue,
    true,
    continue_rebase
);
plain_command!(
    RebaseSkip,
    "history.rebaseSkip",
    "Skip commit",
    Guard::CanContinue,
    true,
    skip_rebase
);
plain_command!(
    RebaseEditTodo,
    "history.rebaseEditTodo",
    "Edit rebase list",
    Guard::CanContinue,
    false,
    edit_todo_rebase
);
plain_command!(
    CherryPickAbort,
    "history.cherryPickAbort",
    "Abort cherry-pick",
    Guard::CanAbort,
    false,
    abort_cherry_pick
);
plain_command!(
    CherryPickContinue,
    "history.cherryPickContinue",
    "Continue cherry-pick",
    Guard::CanContinue,
    true,
    continue_merge
);
plain_command!(
    RevertAbort,
    "history.revertAbort",
    "Abort revert",
    Guard::CanAbort,
    false,
    abort_revert
);
plain_command!(
    RevertContinue,
    "history.revertContinue",
    "Continue revert",
    Guard::CanContinue,
    true,
    continue_merge
);
plain_command!(
    MailboxAbort,
    "history.applyMailboxAbort",
    "Abort patch",
    Guard::CanAbort,
    false,
    abort_apply_mailbox
);
plain_command!(
    MailboxContinue,
    "history.applyMailboxContinue",
    "Continue patch",
    Guard::CanContinue,
    true,
    continue_apply_mailbox
);
plain_command!(
    MailboxSkip,
    "history.applyMailboxSkip",
    "Skip patch",
    Guard::CanContinue,
    true,
    skip_apply_mailbox
);

// ---------------------------------------------------------------------------------------------------------------
// Commands that start something
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct MergeParams {
    branch: String,
    #[serde(default)]
    options: MergeOptions,
    #[serde(default)]
    hooks: Hooks,
}

/// `history.merge`.
struct Merge;

impl Command for Merge {
    const ID: &'static str = "history.merge";
    type Params = MergeParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("history.merge")
    }
    fn run(ctx: &mut Ctx<'_>, p: MergeParams) -> Result<(), CommandError> {
        check_name(&p.branch)?;
        let command = merge_branch(&p.branch, &p.options);
        run(
            ctx,
            &spec(
                &format!("Merge {}", p.branch),
                command,
                Guard::CanStartOperation,
                true,
                p.hooks,
            ),
        )
    }
}

#[derive(Debug, Deserialize)]
struct RebaseParams {
    #[serde(flatten)]
    options: RebaseOptions,
    #[serde(default)]
    hooks: Hooks,
    /// A todo list arranged in the Rebase dialog (the original passes it next to the options): git is given it instead of its own.
    #[serde(default)]
    todo: Option<Vec<RebaseTodoEntry>>,
}

/// A commit id as it may stand in a todo line: hexadecimal only. The id is read by git line by line, so one with a line break would
/// add a line of its own (an `exec` line runs a command).
fn check_todo_id(id: &str) -> Result<(), CommandError> {
    let hex = id.len() >= 4 && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_hexdigit());
    if hex {
        return Ok(());
    }
    Err(CommandError::Failed {
        key: "history.badTodo".into(),
        detail: "A commit in the list has no valid id.".into(),
    })
}

/// Writes the arranged todo (and the message of each reworded commit) into a folder of its own in the temporary directory, readable by
/// this user only (the messages are repository content), and returns the todo file's path. Git copies the todo into place through
/// `sequence.editor` and reads the message files while the rebase goes on, so the folder stays; the operating system clears it.
fn write_todo(entries: &[RebaseTodoEntry]) -> Result<String, CommandError> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let failed = |why: std::io::Error| CommandError::Failed {
        key: "history.todoFile".into(),
        detail: why.kind().to_string(),
    };
    // 1. A folder no other program is using: the counter and the clock make the name, and `create` (not the recursive kind) fails when
    //    the name exists, so a folder of another run or another program is never taken over; then the next name is tried.
    let mut made = None;
    for _ in 0..100 {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let candidate = std::env::temp_dir().join(format!(
            "gitext-rebase-{}-{nanos}",
            COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        // Why: on Unix the temporary folder is shared, so the mode keeps others out; on Windows `%TEMP%` is inside the user's
        //      profile and the new folder inherits its user-only access list.
        #[allow(unused_mut)]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&candidate) {
            // 1a. The folder is ours.
            Ok(()) => {
                made = Some(candidate);
                break;
            }
            // 1b. Taken: try another name.
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            // 1c. Anything else (no space, no right) is the answer.
            Err(e) => return Err(failed(e)),
        }
    }
    let Some(dir) = made else {
        return Err(failed(std::io::ErrorKind::AlreadyExists.into()));
    };
    // 2. The todo names the message file of each reworded commit (`exec git commit --amend -F <file>`); the files are written under
    //    those names.
    let name_of = |index: usize| dir.join(format!("message-{index}.txt"));
    let text = build_rebase_todo(entries, |index| name_of(index).to_string_lossy().into_owned());
    for (index, entry) in entries.iter().enumerate() {
        if entry.action == RebaseAction::Reword {
            std::fs::write(name_of(index), entry.message.as_deref().unwrap_or_default()).map_err(failed)?;
        }
    }
    let todo = dir.join("todo.txt");
    std::fs::write(&todo, text).map_err(failed)?;
    Ok(todo.to_string_lossy().into_owned())
}

/// `history.rebase`.
struct Rebase;

impl Command for Rebase {
    const ID: &'static str = "history.rebase";
    type Params = RebaseParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("history.rebase")
    }
    fn run(ctx: &mut Ctx<'_>, p: RebaseParams) -> Result<(), CommandError> {
        check_name(&p.options.branch_name)?;
        for revision in [&p.options.onto, &p.options.from].into_iter().flatten() {
            check_name(revision)?;
        }
        // An arranged todo: refused when git would refuse it (or it could add a line of its own), else written for git to copy in.
        let mut options = p.options;
        if let Some(entries) = &p.todo {
            for entry in entries {
                check_todo_id(&entry.object_id)?;
            }
            if let Some(problem) = validate_rebase_todo(entries) {
                return Err(CommandError::Failed {
                    key: "history.badTodo".into(),
                    detail: problem,
                });
            }
            options.interactive = true;
            options.todo_file = Some(write_todo(entries)?);
        }
        // `from` and `onto` only make sense together.
        let command = rebase(&options).map_err(|_| CommandError::Failed {
            key: "history.badRebase".into(),
            detail: String::new(),
        })?;
        run(
            ctx,
            &spec(
                &format!("Rebase {}", options.branch_name),
                command,
                Guard::CanStartOperation,
                true,
                p.hooks,
            ),
        )
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CherryPickParams {
    object_id: String,
    #[serde(default)]
    options: CherryPickOptions,
    #[serde(default)]
    hooks: Hooks,
}

/// `history.cherryPick`.
struct CherryPick;

impl Command for CherryPick {
    const ID: &'static str = "history.cherryPick";
    type Params = CherryPickParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("history.cherryPick")
    }
    fn run(ctx: &mut Ctx<'_>, p: CherryPickParams) -> Result<(), CommandError> {
        check_name(&p.object_id)?;
        let command = cherry_pick(&p.object_id, &p.options);
        run(
            ctx,
            &spec("Cherry-pick", command, Guard::CanStartOperation, true, p.hooks),
        )
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RevertParams {
    object_id: String,
    #[serde(default)]
    options: RevertOptions,
    #[serde(default)]
    hooks: Hooks,
}

/// `history.revert`.
struct Revert;

impl Command for Revert {
    const ID: &'static str = "history.revert";
    type Params = RevertParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("history.revert")
    }
    fn run(ctx: &mut Ctx<'_>, p: RevertParams) -> Result<(), CommandError> {
        check_name(&p.object_id)?;
        let command = revert(&p.object_id, &p.options);
        run(
            ctx,
            &spec("Revert", command, Guard::CanStartOperation, true, p.hooks),
        )
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MailboxParams {
    patch_file: String,
    #[serde(default)]
    options: ApplyMailboxOptions,
    #[serde(default)]
    hooks: Hooks,
}

/// `history.applyMailbox`.
struct ApplyMailbox;

impl Command for ApplyMailbox {
    const ID: &'static str = "history.applyMailbox";
    type Params = MailboxParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("history.applyMailbox")
    }
    fn run(ctx: &mut Ctx<'_>, p: MailboxParams) -> Result<(), CommandError> {
        check_name(&p.patch_file)?;
        let command = apply_mailbox_patch(&p.patch_file, &p.options);
        run(
            ctx,
            &spec("Apply patch", command, Guard::CanStartOperation, true, p.hooks),
        )
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Bisect
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum BisectAction {
    Start,
    Good,
    Bad,
    Skip,
    Stop,
}

#[derive(Debug, Deserialize)]
struct BisectParams {
    action: BisectAction,
    /// The commit to mark (good and bad only); the current one when absent.
    #[serde(default)]
    revision: Option<String>,
}

/// `history.bisect`: start, mark good / bad, skip, or stop.
struct BisectCmd;

impl Command for BisectCmd {
    const ID: &'static str = "history.bisect";
    type Params = BisectParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("history.bisect")
    }
    fn run(ctx: &mut Ctx<'_>, p: BisectParams) -> Result<(), CommandError> {
        if let Some(revision) = &p.revision {
            check_name(revision)?;
        }
        let revision = p.revision.as_deref();
        let (label, command, guard, notify) = match p.action {
            // A bisect starts from a clean state only.
            BisectAction::Start => (
                "Start bisect",
                start_bisect(),
                Some(Guard::CanStartOperation),
                false,
            ),
            BisectAction::Good => ("Mark good", mark_bisect_good(revision), None, true),
            BisectAction::Bad => ("Mark bad", mark_bisect_bad(revision), None, true),
            BisectAction::Skip => ("Skip commit", skip_bisect(), None, true),
            // Stopping always works: it puts HEAD back.
            BisectAction::Stop => ("Stop bisect", stop_bisect(), None, false),
        };
        run(
            ctx,
            &OperationSpec {
                label: label.into(),
                steps: vec![Step::from(command)],
                notify_on_failure: notify,
                guard,
                hooks: Hooks::default(),
            },
        )
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Conflicts
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Resolution {
    Ours,
    Theirs,
    /// The file was edited by hand: just mark it resolved.
    Manual,
    /// The path is deleted.
    Delete,
}

#[derive(Debug, Deserialize)]
struct ResolveParams {
    path: String,
    resolution: Resolution,
}

/// `history.resolve`.
struct Resolve;

impl Command for Resolve {
    const ID: &'static str = "history.resolve";
    type Params = ResolveParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("history.resolve")
    }
    fn run(ctx: &mut Ctx<'_>, p: ResolveParams) -> Result<(), CommandError> {
        check_path(&p.path)?;
        let paths = [p.path.clone()];
        let steps = match p.resolution {
            Resolution::Delete => vec![Step::from(remove_conflict(&p.path))],
            Resolution::Manual => vec![Step::from(resolve_conflict(&p.path))],
            // Take one side, then mark it resolved; the second step only runs when the first worked.
            Resolution::Ours => vec![
                Step::from(checkout_files(&paths, Some("--ours"))),
                Step::from(resolve_conflict(&p.path)),
            ],
            Resolution::Theirs => vec![
                Step::from(checkout_files(&paths, Some("--theirs"))),
                Step::from(resolve_conflict(&p.path)),
            ],
        };
        run(
            ctx,
            &OperationSpec {
                label: format!("Resolve {}", p.path),
                steps,
                ..OperationSpec::default()
            },
        )
    }
}

/// `history.loadConflicts` (`ConflictService.list`): reads the unresolved conflicts; the newest request wins.
struct LoadConflicts;

impl Command for LoadConflicts {
    const ID: &'static str = "history.loadConflicts";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            repo_scoped: true,
            ..CommandMeta::basic("history.loadConflicts")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
        let state = ctx.session_mut::<HistoryState>(id)?;
        state.asked = true;
        state.seq += 1;
        let seq = state.seq;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("history/conflicts/{}", id.0))),
            name: "history-conflicts",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let result = module.get_conflicts().map_err(|e| e.to_string());
                CommandRequest::new(ConflictsLoaded::ID, Origin::Job)
                    .on_repo(id)
                    .with_params(json!({ "seq": seq, "result": result }))
            }),
        });
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct LoadedParams {
    seq: u64,
    result: Result<Vec<Conflict>, String>,
}

/// `history.conflictsLoaded`: the job's answer (only a job sends it).
struct ConflictsLoaded;

impl Command for ConflictsLoaded {
    const ID: &'static str = "history.conflictsLoaded";
    type Params = LoadedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            repo_scoped: true,
            ..CommandMeta::basic("history.conflictsLoaded")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: LoadedParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<HistoryState>(id)?;
        // A newer request is on its way: this answer is old.
        if p.seq != state.seq {
            return Ok(());
        }
        // The newest request ended, whether or not it read anything.
        state.listings += 1;
        match p.result {
            Ok(list) => {
                state.conflicts = list;
                state.error = None;
            }
            // A failed read keeps the last good list and says why.
            Err(message) => state.error = Some(message),
        }
        ctx.emit(CONFLICTS_EVENT, Some(id), serde_json::Value::Null);
        Ok(())
    }
}
