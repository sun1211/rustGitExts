//! Feature `commit`: commit, fixup, and the staging commands (stage, unstage, discard, lines, flags).
//! Ported: $SRC `commit-service.ts`, `staging-service.ts` and service-map `commit`, `commitFixup`, `stageFiles`,
//! `unstageFiles`, `stageSelectedLines`, `unstageSelectedLines`, `discardSelectedLines`, `discardChanges`,
//! `assumeUnchanged`, `skipWorktree`, `stopTracking`.
//!
//! Every command builds its argv with `libs/git-commands` and hands the run to the `operations` feature (command id
//! `operations.start`): git runs there, with progress, stop, command log and `RepoChanged`.
//!
//! DEVIATIONS (for review): (1) the message and a patch reach git on stdin (`commit -F -`, `apply -`), so no temp
//! file is written ($SRC wrote one in the caller); (2) `readCommitTemplate` is the command `commit.readTemplate`,
//! its answer is in the session slice (`CommitState::template`); (3) `--no-verify` is only passed when the caller says so;
//! (4) the Amend box's `loadHeadMessage` is the command `commit.readHeadMessage`, its answer is `CommitState::head_message`.

use gx_contracts::Origin;
use gx_contracts::RepoSessionInfo;
use gx_git_commands::commands::local::{
    apply_patch, apply_patch_check, assume_unchanged_files, checkout_files, commit, commit_fixup,
    skip_worktree_files, stage_files, stop_tracking_file, unstage_files, ApplyPatchOptions, CommitOptions,
    FixupKind,
};
use gx_git_commands::commands::read::LogOptions;
use gx_git_commands::operation::{Guard, Hooks, OperationSpec, Step};
use gx_git_engine::GitModule;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
};
use gx_kernel::{JobSpec, Pool, SessionId, Slice};
use gx_platform::FileSystem;
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;

/// Per-session state: what the commit dialog pre-fills.
#[derive(Clone, Default)]
pub struct CommitState {
    seq: u64,
    /// The last answer of `commit.readTemplate`: `None` until it arrived, `Some(None)` when there is no template to read.
    template: Option<Option<String>>,
    /// The number of the ask (`seq`) that `template` answers.
    template_seq: u64,
    /// The last answer of `commit.readHeadMessage`: `None` until it arrived, `Some(None)` when there is no commit to read.
    head: Option<Option<String>>,
}

impl Slice for CommitState {}

impl CommitState {
    /// The text of the configured `commit.template`, when there is one that can be read.
    pub fn template(&self) -> Option<&str> {
        self.template.as_ref().and_then(|t| t.as_deref())
    }

    /// What the last `commit.readTemplate` found and the number of the ask it answers (every ask has a higher number than the one
    /// before, so a dialog that remembers the number it saw when it opened takes only a newer answer): `None` before any answer,
    /// `Some((_, None))` when no template is configured or it cannot be read.
    pub fn template_answer(&self) -> Option<(u64, Option<&str>)> {
        self.template.as_ref().map(|t| (self.template_seq, t.as_deref()))
    }

    /// The full message of the last commit (what Amend fills the box with): `None` before the answer arrived (asking again clears
    /// the old one), `Some(None)` when the repository has no commit.
    pub fn head_message(&self) -> Option<Option<&str>> {
        self.head.as_ref().map(Option::as_deref)
    }
}

/// The feature.
pub struct CommitFeature;

impl Feature for CommitFeature {
    fn id(&self) -> &'static str {
        "commit"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.command::<Create>()?;
        installer.command::<Fixup>()?;
        installer.command::<StageFiles>()?;
        installer.command::<UnstageFiles>()?;
        installer.command::<DiscardChanges>()?;
        installer.command::<AssumeUnchanged>()?;
        installer.command::<SkipWorktree>()?;
        installer.command::<StopTracking>()?;
        installer.command::<Lines>()?;
        installer.session_slice::<CommitState>()?;
        installer.command::<ReadTemplate>()?;
        installer.command::<TemplateRead>()?;
        installer.command::<ReadHeadMessage>()?;
        installer.command::<HeadMessageRead>()?;
        installer.strings(&[
            ("commit.create", "Commit"),
            ("commit.emptyMessage", "The commit message is empty"),
            ("commit.badRevision", "That is not a revision"),
            ("commit.badPaths", "Give at least one file"),
            (
                "commit.notUtf8",
                "This change holds text that is not UTF-8, so single lines cannot be applied. Stage or discard the whole file.",
            ),
            ("commit.badPatch", "The patch is empty"),
            (
                "commit.discard",
                "Discard these changes? They cannot be recovered.",
            ),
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

/// Hands the operation to the `operations` feature.
fn run(ctx: &mut Ctx<'_>, spec: &OperationSpec) -> Result<(), CommandError> {
    let id = ctx
        .repo()
        .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))?;
    ctx.enqueue(
        CommandRequest::new("operations.start", Origin::Event)
            .on_repo(id)
            .with_params(spec.to_params()),
    );
    Ok(())
}

fn failed(key: &str, detail: impl Into<String>) -> CommandError {
    CommandError::Failed {
        key: key.into(),
        detail: detail.into(),
    }
}

/// A revision that is empty or looks like an option never reaches git.
fn check_revision(revision: &str) -> Result<(), CommandError> {
    if revision.is_empty() || revision.starts_with('-') {
        return Err(failed("commit.badRevision", revision));
    }
    Ok(())
}

/// At least one path, none empty.
fn check_paths(paths: &[String]) -> Result<(), CommandError> {
    if paths.is_empty() || paths.iter().any(String::is_empty) {
        return Err(failed("commit.badPaths", ""));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateParams {
    message: String,
    #[serde(default)]
    allow_empty_message: bool,
    #[serde(flatten)]
    options: CommitOptions,
    #[serde(default)]
    hooks: Hooks,
}

/// `commit.create`.
struct Create;

impl Command for Create {
    const ID: &'static str = "commit.create";
    type Params = CreateParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("commit.create")
    }
    fn run(ctx: &mut Ctx<'_>, p: CreateParams) -> Result<(), CommandError> {
        // 1. An empty message is refused unless the caller allows it (git would open an editor or abort).
        if p.message.trim().is_empty() && !p.allow_empty_message {
            return Err(failed("commit.emptyMessage", ""));
        }
        // 2. The message goes in on stdin: `-F -`. Whatever the caller put in `messageFile` is not used.
        let mut options = p.options;
        options.message_file = Some("-".into());
        let step = Step::from(commit(&options)).with_stdin(p.message);
        // 3. Refused while conflicts are unresolved (checked in the job, from git's own state).
        let mut spec = OperationSpec {
            label: "Commit".into(),
            steps: vec![step],
            guard: Some(Guard::CanCommit),
            hooks: p.hooks,
            ..OperationSpec::default()
        };
        spec.notify_on_failure = false;
        run(ctx, &spec)
    }
}

#[derive(Debug, Deserialize)]
struct FixupParams {
    revision: String,
    kind: FixupKind,
    #[serde(default)]
    hooks: Hooks,
}

/// `commit.fixup`: a fixup, squash or amend commit that targets `revision`.
struct Fixup;

impl Command for Fixup {
    const ID: &'static str = "commit.fixup";
    type Params = FixupParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("commit.fixup")
    }
    fn run(ctx: &mut Ctx<'_>, p: FixupParams) -> Result<(), CommandError> {
        check_revision(&p.revision)?;
        let mut spec = OperationSpec::single("Fixup", commit_fixup(&p.revision, p.kind));
        spec.guard = Some(Guard::CanCommit);
        spec.hooks = p.hooks;
        run(ctx, &spec)
    }
}

#[derive(Debug, Deserialize)]
struct PathsParams {
    paths: Vec<String>,
}

macro_rules! paths_command {
    ($name:ident, $id:literal, $label:literal, $build:expr) => {
        #[doc = concat!("`", $id, "`.")]
        struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            type Params = PathsParams;
            type Output = ();
            fn metadata() -> CommandMeta {
                meta($id)
            }
            fn run(ctx: &mut Ctx<'_>, p: PathsParams) -> Result<(), CommandError> {
                check_paths(&p.paths)?;
                let build: fn(&[String]) -> gx_git_commands::GitCommand = $build;
                run(ctx, &OperationSpec::single($label, build(&p.paths)))
            }
        }
    };
}

paths_command!(StageFiles, "commit.stageFiles", "Stage", stage_files);
paths_command!(UnstageFiles, "commit.unstageFiles", "Unstage", unstage_files);

#[derive(Debug, Deserialize)]
struct DiscardParams {
    paths: Vec<String>,
    /// The person said yes to losing the changes.
    #[serde(default)]
    confirmed: bool,
}

/// `commit.discardChanges`: throws working-tree changes away; cannot be undone, so it asks first.
struct DiscardChanges;

impl Command for DiscardChanges {
    const ID: &'static str = "commit.discardChanges";
    type Params = DiscardParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..meta("commit.discardChanges")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: DiscardParams) -> Result<(), CommandError> {
        check_paths(&p.paths)?;
        // 1. Never lose user work without a yes (convention §11.4).
        if !p.confirmed {
            return Err(CommandError::NeedsConfirm(gx_contracts::Message::new(
                "commit.discard",
            )));
        }
        run(
            ctx,
            &OperationSpec::single("Discard", checkout_files(&p.paths, None)),
        )
    }
}

#[derive(Debug, Deserialize)]
struct FlagParams {
    paths: Vec<String>,
    value: bool,
}

/// `commit.assumeUnchanged`.
struct AssumeUnchanged;

impl Command for AssumeUnchanged {
    const ID: &'static str = "commit.assumeUnchanged";
    type Params = FlagParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("commit.assumeUnchanged")
    }
    fn run(ctx: &mut Ctx<'_>, p: FlagParams) -> Result<(), CommandError> {
        check_paths(&p.paths)?;
        run(
            ctx,
            &OperationSpec::single("Assume unchanged", assume_unchanged_files(&p.paths, p.value)),
        )
    }
}

/// `commit.skipWorktree`.
struct SkipWorktree;

impl Command for SkipWorktree {
    const ID: &'static str = "commit.skipWorktree";
    type Params = FlagParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("commit.skipWorktree")
    }
    fn run(ctx: &mut Ctx<'_>, p: FlagParams) -> Result<(), CommandError> {
        check_paths(&p.paths)?;
        run(
            ctx,
            &OperationSpec::single("Skip worktree", skip_worktree_files(&p.paths, p.value)),
        )
    }
}

#[derive(Debug, Deserialize)]
struct StopParams {
    path: String,
}

/// `commit.stopTracking`: `git rm --cached`; the file stays on disk.
struct StopTracking;

impl Command for StopTracking {
    const ID: &'static str = "commit.stopTracking";
    type Params = StopParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("commit.stopTracking")
    }
    fn run(ctx: &mut Ctx<'_>, p: StopParams) -> Result<(), CommandError> {
        check_paths(std::slice::from_ref(&p.path))?;
        run(
            ctx,
            &OperationSpec::single("Stop tracking", stop_tracking_file(&p.path)),
        )
    }
}

/// What a line operation does with its patch.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum LineAction {
    /// Worktree patch → index.
    Stage,
    /// Index patch, reversed → index.
    Unstage,
    /// Worktree patch, reversed → worktree (the "discard hunk" action).
    Discard,
}

#[derive(Debug, Deserialize)]
struct LinesParams {
    action: LineAction,
    /// The patch text built by the diff view for the selected lines.
    patch: String,
    #[serde(default)]
    confirmed: bool,
}

/// `commit.lines`: stage, unstage or discard only the lines in a patch. `git apply --check` runs first; when the
/// patch no longer fits, the real apply never runs and nothing changes (convention §11.4).
struct Lines;

impl Command for Lines {
    const ID: &'static str = "commit.lines";
    type Params = LinesParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("commit.lines")
    }
    fn run(ctx: &mut Ctx<'_>, p: LinesParams) -> Result<(), CommandError> {
        if p.patch.trim().is_empty() {
            return Err(failed("commit.badPatch", ""));
        }
        // 0. A diff reaches the screen as text: a byte that is not UTF-8 is U+FFFD there, and applying the patch would write that
        //    instead of the byte. A file that really holds U+FFFD is refused too; its whole-file actions still work.
        if p.patch.contains(char::REPLACEMENT_CHARACTER) {
            return Err(failed("commit.notUtf8", ""));
        }
        // 1. Discarding lines loses work: it asks first, the other two only move changes between index and tree.
        if p.action == LineAction::Discard && !p.confirmed {
            return Err(CommandError::NeedsConfirm(gx_contracts::Message::new(
                "commit.discard",
            )));
        }
        let options = ApplyPatchOptions {
            cached: p.action != LineAction::Discard,
            reverse: p.action != LineAction::Stage,
        };
        // 2. The patch is read from stdin (`-`); check, then apply.
        let check = Step::from(apply_patch_check("-", &options)).with_stdin(p.patch.clone());
        let apply = Step::from(apply_patch("-", &options)).with_stdin(p.patch);
        let label = match p.action {
            LineAction::Stage => "Stage lines",
            LineAction::Unstage => "Unstage lines",
            LineAction::Discard => "Discard lines",
        };
        run(
            ctx,
            &OperationSpec {
                label: label.into(),
                steps: vec![check, apply],
                ..OperationSpec::default()
            },
        )
    }
}

// ---------------------------------------------------------------------------------------------------------------
// the last commit's message (Amend)
// ---------------------------------------------------------------------------------------------------------------

/// `commit.readHeadMessage` (`loadHeadMessage`): reads the full message of the last commit, for the Amend box. Asking again clears the
/// old answer at once, so a screen never fills the box with the answer to an earlier question.
struct ReadHeadMessage;

impl Command for ReadHeadMessage {
    const ID: &'static str = "commit.readHeadMessage";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            repo_scoped: true,
            ..CommandMeta::basic("commit.readHeadMessage")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = ctx
            .repo()
            .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))?;
        let cwd = PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
        // 1. A new question: the old answer is gone and an older job's answer will be ignored.
        let state = ctx.session_mut::<CommitState>(id)?;
        state.seq += 1;
        state.head = None;
        let seq = state.seq;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(gx_kernel::JobKey::new(format!("commit/head-message/{}", id.0))),
            name: "commit-head-message",
            run: Box::new(move |env| {
                // 2. `git log -1 HEAD`: a repository without a commit, or a failure, has no message to give.
                let options = LogOptions {
                    extra_args: vec!["HEAD".to_owned()],
                    max_count: Some(1),
                    ..LogOptions::default()
                };
                let text = GitModule::new(Arc::clone(env.git), cwd)
                    .get_revisions(&options)
                    .ok()
                    .and_then(|revisions| revisions.into_iter().next())
                    // 3. The body is the whole message when it has several lines; a one-line message has the subject only.
                    .map(|revision| revision.body.unwrap_or(revision.subject));
                CommandRequest::new(HeadMessageRead::ID, Origin::Job)
                    .on_repo(id)
                    .with_params(json!({ "seq": seq, "text": text }))
            }),
        });
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
struct HeadMessageParams {
    seq: u64,
    text: Option<String>,
}

/// `commit.headMessageRead`: the job's answer (only a job sends it).
struct HeadMessageRead;

impl Command for HeadMessageRead {
    const ID: &'static str = "commit.headMessageRead";
    type Params = HeadMessageParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            repo_scoped: true,
            ..CommandMeta::basic("commit.headMessageRead")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: HeadMessageParams) -> Result<(), CommandError> {
        let id: SessionId = ctx
            .repo()
            .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))?;
        let state = ctx.session_mut::<CommitState>(id)?;
        // A newer question is on its way: this answer is old.
        if p.seq == state.seq {
            state.head = Some(p.text);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// commit template
// ---------------------------------------------------------------------------------------------------------------

/// `commit.readTemplate` (`readCommitTemplate`): reads the file `commit.template` names, like git would.
struct ReadTemplate;

impl Command for ReadTemplate {
    const ID: &'static str = "commit.readTemplate";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            repo_scoped: true,
            ..CommandMeta::basic("commit.readTemplate")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = ctx
            .repo()
            .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))?;
        let cwd = PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
        let state = ctx.session_mut::<CommitState>(id)?;
        state.seq += 1;
        let seq = state.seq;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(gx_kernel::JobKey::new(format!("commit/template/{}", id.0))),
            name: "commit-template",
            run: Box::new(move |env| {
                let text = read_template(env.services.get::<Arc<dyn FileSystem>>(), env.git, &cwd);
                CommandRequest::new(TemplateRead::ID, Origin::Job)
                    .on_repo(id)
                    .with_params(json!({ "seq": seq, "text": text }))
            }),
        });
        Ok(())
    }
}

/// The template text, or `None` when none is configured or it cannot be read (a missing template never blocks
/// committing).
fn read_template(
    fs: Option<Arc<dyn FileSystem>>,
    git: &Arc<dyn gx_contracts::GitRunner>,
    cwd: &std::path::Path,
) -> Option<String> {
    let fs = fs?;
    // 1. The last (most specific) `commit.template` of the layered config wins.
    let entries = GitModule::new(Arc::clone(git), cwd)
        .get_config_entries(None)
        .ok()?;
    let configured = entries
        .iter()
        .rev()
        .find(|e| e.key == "commit.template")?
        .value
        .clone();
    if configured.trim().is_empty() {
        return None;
    }
    // 2. Git expands `~/` and reads a relative path from the working tree root.
    let path = match configured.strip_prefix("~/") {
        Some(rest) => PathBuf::from(std::env::var_os("HOME")?).join(rest),
        None => cwd.join(&configured),
    };
    let bytes = fs.read_file(&path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[derive(Debug, Deserialize)]
struct TemplateParams {
    seq: u64,
    text: Option<String>,
}

/// `commit.templateRead`: the job's answer (only a job sends it).
struct TemplateRead;

impl Command for TemplateRead {
    const ID: &'static str = "commit.templateRead";
    type Params = TemplateParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            repo_scoped: true,
            ..CommandMeta::basic("commit.templateRead")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: TemplateParams) -> Result<(), CommandError> {
        let id: SessionId = ctx
            .repo()
            .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))?;
        let state = ctx.session_mut::<CommitState>(id)?;
        // A newer request is on its way: this answer is old.
        if p.seq == state.seq {
            state.template = Some(p.text);
            state.template_seq = p.seq;
        }
        Ok(())
    }
}
