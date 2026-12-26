//! Feature `remote`: fetch, pull, push (plain, force-with-lease, force), push all / tags / several refs, delete remote
//! branches, clone, and the remotes list (add, remove, rename, URL, colour, prune), plus the credential answer.
//! Ported: $SRC `remote-service.ts`, `credential-service.ts`, `credential-bridge.ts` and the matching service-map rows.
//!
//! Every command that works on an open repository builds its argv with `libs/git-commands` and hands the run to the
//! `operations` feature (progress, cancel, command log, hooks, `RepoChanged`); only command-id strings connect them (I4).
//! A password prompt raised by git reaches the person through the askpass bridge that `operations` starts for steps that
//! talk to a remote: the prompt becomes `Awaiting{kind: "credential"}` and `remote.answerCredential` ends the wait.
//!
//! Decisions for review: (1) a plain `--force` push overwrites other people's commits, so it needs `confirmed: true`
//! (the usual way to force is `force-with-lease`, which git refuses when the remote moved); (2) `clone` has no
//! repository to run in, so it is its own job with its own cancel token and a state slice (`CloneState`); (3) prompts
//! of a clone use scope 0, a repository's prompts use its session number.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gx_contracts::{CancelToken, Origin};
use gx_git_commands::commands::local::{set_setting, unset_setting};
use gx_git_commands::commands::remote::{
    add_remote, clone, delete_remote_branches, fetch, prune_remote, pull, push, push_all, push_multiple,
    push_tag, remove_remote, rename_remote, set_remote_url, CloneOptions, FetchOptions, ForcePushMode,
    PullOptions, PullStrategy, PushAllOptions, PushOptions, PushRef, PushTagOptions,
};
use gx_git_commands::operation::{Guard, Hooks, OperationSpec};
use gx_git_commands::GitCommand;
use gx_git_engine::{ExecuteOptions, GitModule};
use gx_git_parsers::{find_latest_progress, is_authentication_failure};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InboxHandle, InstallError,
    Installer, JobSpec, Pool, SessionId, Slice,
};
use gx_platform::{AskpassSetup, Notifier, PromptNotice};
use serde::Deserialize;
use serde_json::json;

/// Announced when a clone started / ended (payload `{path}` / `{path, ok}`).
pub const CLONE_STARTED: &str = "Remote.CloneStarted";
/// See [`CLONE_STARTED`].
pub const CLONE_FINISHED: &str = "Remote.CloneFinished";

/// How the last clone ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloneResult {
    /// Where it was cloned to.
    pub path: String,
    /// True when git exited 0.
    pub ok: bool,
    /// True when the person stopped it.
    pub cancelled: bool,
    /// Git's stderr, whether it worked or not (never includes a password: git does not print one); empty when the person stopped it.
    pub message: String,
    /// Git's exit code; `-1` when git did not run or was stopped.
    pub exit_code: i32,
}

/// The clone in flight, if any.
#[derive(Clone, Debug)]
struct CloneRun {
    path: String,
    cancel: CancelToken,
}

/// App-wide clone state (a clone has no repository to hold it).
#[derive(Clone, Debug, Default)]
pub struct CloneState {
    running: Option<CloneRun>,
    awaiting: Option<String>,
    last: Option<CloneResult>,
    /// How many clones ended since the app started: a sheet that opened before a clone tells its result from an older one by this.
    completed: u64,
}

impl Slice for CloneState {}

impl CloneState {
    /// The destination of the clone in flight.
    pub fn running(&self) -> Option<&str> {
        self.running.as_ref().map(|r| r.path.as_str())
    }
    /// The prompt text a running clone waits on.
    pub fn awaiting(&self) -> Option<&str> {
        self.awaiting.as_deref()
    }
    /// The last clone's result.
    pub fn last(&self) -> Option<&CloneResult> {
        self.last.as_ref()
    }
    /// How many clones ended since the app started.
    pub fn completed(&self) -> u64 {
        self.completed
    }
}

/// The feature.
pub struct RemoteFeature;

impl Feature for RemoteFeature {
    fn id(&self) -> &'static str {
        "remote"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.slice(CloneState::default())?;
        installer.command::<Fetch>()?;
        installer.command::<Pull>()?;
        installer.command::<Push>()?;
        installer.command::<PushAll>()?;
        installer.command::<PushTags>()?;
        installer.command::<PushRefs>()?;
        installer.command::<DeleteBranches>()?;
        installer.command::<AddRemote>()?;
        installer.command::<RemoveRemote>()?;
        installer.command::<RenameRemote>()?;
        installer.command::<SetUrl>()?;
        installer.command::<SetColor>()?;
        installer.command::<PruneRemote>()?;
        installer.command::<SetPullDefault>()?;
        installer.command::<Clone>()?;
        installer.command::<CloneDone>()?;
        installer.command::<CancelClone>()?;
        installer.command::<CloneAwaiting>()?;
        installer.command::<AnswerCredential>()?;
        installer.strings(&[
            ("remote.invalid", "That input is not valid"),
            (
                "remote.confirmForce",
                "A plain force push overwrites commits on the remote. Continue?",
            ),
            ("remote.confirmDelete", "Delete these branches on the remote?"),
            ("remote.cloneBusy", "A clone is already running"),
        ]);
        Ok(())
    }
}

/// Builds the notifier the app gives to `CredentialBroker::set_notifier`: a repository's prompt becomes
/// `operations.awaitUser`, a clone's becomes `remote.cloneAwaiting`. Both are posted from the bridge thread.
pub fn credential_notifier(inbox: InboxHandle) -> Notifier {
    Arc::new(move |notice: &PromptNotice| {
        let request = if notice.scope == 0 {
            CommandRequest::new(CloneAwaiting::ID, Origin::Askpass)
                .with_params(json!({ "prompt": notice.prompt }))
        } else {
            CommandRequest::new("operations.awaitUser", Origin::Askpass)
                .on_repo(SessionId(notice.scope))
                .with_params(json!({
                    "operation": notice.operation,
                    "kind": notice.kind,
                    "detail": notice.prompt,
                }))
        };
        inbox.post(request);
    })
}

// ---------------------------------------------------------------------------------------------------------------
// shared pieces
// ---------------------------------------------------------------------------------------------------------------

const ORIGINS: &[Origin] = &[
    Origin::Ui,
    Origin::Shortcut,
    Origin::Menu,
    Origin::Launch,
    Origin::Control,
    Origin::Event,
];

fn invalid(detail: impl Into<String>) -> CommandError {
    CommandError::Failed {
        key: "remote.invalid".into(),
        detail: detail.into(),
    }
}

/// Maps a refused argument (an option-like name) to a user error that names the field.
fn built(result: Result<GitCommand, gx_git_commands::args::ArgError>) -> Result<GitCommand, CommandError> {
    result.map_err(|e| invalid(e.to_string()))
}

/// A name that is empty, starts with `-` or holds a line break never reaches git.
fn check_name(name: &str) -> Result<(), CommandError> {
    if name.trim().is_empty() || name.starts_with('-') || name.contains(['\n', '\r', '\0']) {
        return Err(invalid(name));
    }
    Ok(())
}

/// A plain `--force` push needs a yes; force-with-lease and no force do not.
fn check_force(mode: ForcePushMode, confirmed: bool) -> Result<(), CommandError> {
    if mode == ForcePushMode::Force && !confirmed {
        return Err(CommandError::NeedsConfirm(gx_contracts::Message::new(
            "remote.confirmForce",
        )));
    }
    Ok(())
}

/// Hands one operation to `operations`.
fn start(ctx: &mut Ctx<'_>, spec: OperationSpec) -> Result<(), CommandError> {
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

/// A spec of one step that talks to a remote (the step's own flag comes from the command).
fn one(label: &str, command: GitCommand) -> OperationSpec {
    OperationSpec::single(label, command)
}

/// A command's own params and the scripts to run around its operation.
#[derive(Debug, Deserialize)]
struct Hooked<P> {
    #[serde(flatten)]
    params: P,
    #[serde(default)]
    hooks: Hooks,
}

/// Declares a repository-scoped command that runs one operation. `$build` gets the params and returns the spec.
macro_rules! operation_command {
    ($name:ident, $id:literal, $params:ty, $changes:expr, |$p:ident| $build:expr) => {
        struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            type Params = Hooked<$params>;
            type Output = ();
            fn metadata() -> CommandMeta {
                CommandMeta {
                    origins: ORIGINS,
                    repo_scoped: true,
                    changes_repo: $changes,
                    ..CommandMeta::basic($id)
                }
            }
            fn run(ctx: &mut Ctx<'_>, hooked: Hooked<$params>) -> Result<(), CommandError> {
                let $p = hooked.params;
                let mut spec: OperationSpec = $build?;
                spec.hooks = hooked.hooks;
                start(ctx, spec)
            }
        }
    };
}

// ---------------------------------------------------------------------------------------------------------------
// fetch, pull, push
// ---------------------------------------------------------------------------------------------------------------

operation_command!(Fetch, "remote.fetch", FetchOptions, true, |p| {
    for name in [&p.remote, &p.branch].into_iter().flatten() {
        check_name(name)?;
    }
    Ok::<_, CommandError>(one("Fetch", built(fetch(&p))?))
});

/// `remote.pull` params: git's options plus the hooks.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullParams {
    #[serde(flatten)]
    options: PullOptions,
}

operation_command!(Pull, "remote.pull", PullParams, true, |p| {
    check_name(&p.options.remote)?;
    if let Some(branch) = &p.options.branch {
        check_name(branch)?;
    }
    let mut spec = one("Pull", built(pull(&p.options))?);
    // A pull can stop in a conflict (merge or rebase): that state must be announced, and a pull cannot start in the
    // middle of another operation. A fetch-only pull changes nothing local, so it has no guard.
    if p.options.strategy != PullStrategy::FetchOnly {
        spec.guard = Some(Guard::CanStartOperation);
        spec.notify_on_failure = true;
    }
    Ok::<_, CommandError>(spec)
});

/// `remote.push` params.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushParams {
    #[serde(flatten)]
    options: PushOptions,
    #[serde(default)]
    confirmed: bool,
}

operation_command!(Push, "remote.push", PushParams, false, |p| {
    check_name(&p.options.remote)?;
    check_force(p.options.force, p.confirmed)?;
    Ok::<_, CommandError>(one("Push", built(push(&p.options))?))
});

/// `remote.pushAll` params.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushAllParams {
    remote: String,
    #[serde(flatten)]
    options: PushAllOptions,
    #[serde(default)]
    confirmed: bool,
}

operation_command!(PushAll, "remote.pushAll", PushAllParams, false, |p| {
    check_name(&p.remote)?;
    check_force(p.options.force, p.confirmed)?;
    Ok::<_, CommandError>(one("Push all", built(push_all(&p.remote, &p.options))?))
});

/// `remote.pushTags` params.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushTagsParams {
    remote: String,
    #[serde(flatten)]
    options: PushTagOptions,
    #[serde(default)]
    confirmed: bool,
}

operation_command!(PushTags, "remote.pushTags", PushTagsParams, false, |p| {
    check_name(&p.remote)?;
    check_force(p.options.force, p.confirmed)?;
    Ok::<_, CommandError>(one("Push tags", built(push_tag(&p.remote, &p.options))?))
});

/// `remote.pushRefs` params: several refs in one push.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushRefsParams {
    remote: String,
    refs: Vec<PushRef>,
    #[serde(default)]
    confirmed: bool,
}

operation_command!(PushRefs, "remote.pushRefs", PushRefsParams, false, |p| {
    check_name(&p.remote)?;
    // 1. Nothing to push is a mistake of the caller, not a push of nothing (git would push the matching branches).
    if p.refs.is_empty() {
        return Err(invalid("no refs"));
    }
    for r in &p.refs {
        // 2. A deleting ref has no local side (`git push <remote> :<ref>`; the original sends an empty local name to delete a tag):
        //    it is checked by the name it deletes. Every other ref is checked by its local name.
        if r.delete {
            // A deleting ref names the remote branch, and deleting is as unrecoverable as a force.
            let Some(remote_branch) = r.remote_branch.as_deref() else {
                return Err(invalid("delete without a remote branch"));
            };
            check_name(remote_branch)?;
        } else {
            check_name(&r.local_branch)?;
        }
        check_force(r.force, p.confirmed)?;
    }
    // 3. Deleting is as unrecoverable here as in `remote.deleteBranches`: it needs the same yes.
    if p.refs.iter().any(|r| r.delete) && !p.confirmed {
        return Err(CommandError::NeedsConfirm(gx_contracts::Message::new(
            "remote.confirmDelete",
        )));
    }
    Ok::<_, CommandError>(one("Push", built(push_multiple(&p.remote, &p.refs))?))
});

/// `remote.deleteBranches` params.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteBranchesParams {
    remote: String,
    branches: Vec<String>,
    #[serde(default)]
    confirmed: bool,
}

operation_command!(
    DeleteBranches,
    "remote.deleteBranches",
    DeleteBranchesParams,
    false,
    |p| {
        check_name(&p.remote)?;
        if p.branches.is_empty() {
            return Err(invalid("no branches"));
        }
        p.branches.iter().try_for_each(|b| check_name(b))?;
        // A deleted remote branch is gone for everyone: ask first.
        if !p.confirmed {
            return Err(CommandError::NeedsConfirm(gx_contracts::Message::new(
                "remote.confirmDelete",
            )));
        }
        Ok::<_, CommandError>(one(
            "Delete remote branches",
            built(delete_remote_branches(&p.remote, &p.branches))?,
        ))
    }
);

// ---------------------------------------------------------------------------------------------------------------
// the remotes list
// ---------------------------------------------------------------------------------------------------------------

/// Name and URL.
#[derive(Debug, Deserialize)]
struct NameUrl {
    name: String,
    url: String,
}

operation_command!(AddRemote, "remote.add", NameUrl, false, |p| {
    check_name(&p.name)?;
    check_name(&p.url)?;
    Ok::<_, CommandError>(one("Add remote", built(add_remote(&p.name, &p.url))?))
});

/// One remote name.
#[derive(Debug, Deserialize)]
struct NameOnly {
    name: String,
}

operation_command!(RemoveRemote, "remote.remove", NameOnly, false, |p| {
    check_name(&p.name)?;
    Ok::<_, CommandError>(one("Remove remote", built(remove_remote(&p.name))?))
});

/// Old and new name.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rename {
    name: String,
    new_name: String,
}

operation_command!(RenameRemote, "remote.rename", Rename, false, |p| {
    check_name(&p.name)?;
    check_name(&p.new_name)?;
    Ok::<_, CommandError>(one("Rename remote", built(rename_remote(&p.name, &p.new_name))?))
});

/// `remote.setUrl` params.
#[derive(Debug, Deserialize)]
struct SetUrlParams {
    name: String,
    url: String,
    #[serde(default)]
    push: bool,
}

operation_command!(SetUrl, "remote.setUrl", SetUrlParams, false, |p| {
    check_name(&p.name)?;
    check_name(&p.url)?;
    Ok::<_, CommandError>(one(
        "Set remote URL",
        built(set_remote_url(&p.name, &p.url, p.push))?,
    ))
});

/// `remote.setColor` params: `color` absent clears it.
#[derive(Debug, Deserialize)]
struct SetColorParams {
    name: String,
    #[serde(default)]
    color: Option<String>,
}

operation_command!(SetColor, "remote.setColor", SetColorParams, false, |p| {
    check_name(&p.name)?;
    // 1. The key is built from the name, so a name with a dot or a space could reach another section: refuse it.
    if p.name.contains(['.', ' ', '\t']) {
        return Err(invalid(&p.name));
    }
    let key = format!("remote.{}.color", p.name);
    let command = match p.color.as_deref() {
        // 2. `#rrggbb` only: the value is stored in the config file and read back by the UI.
        Some(color) if is_hex_color(color) => set_setting(&key, color, false),
        Some(color) => return Err(invalid(color)),
        None => unset_setting(&key, false),
    };
    Ok::<_, CommandError>(one("Remote colour", command))
});

fn is_hex_color(text: &str) -> bool {
    text.len() == 7 && text.starts_with('#') && text[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

operation_command!(PruneRemote, "remote.prune", NameOnly, false, |p| {
    check_name(&p.name)?;
    Ok::<_, CommandError>(one("Prune remote", built(prune_remote(&p.name))?))
});

/// `remote.setPullDefault` params: the branch and what a plain `git pull` on it should follow.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PullDefaultParams {
    branch: String,
    remote: String,
    merge_with: String,
}

/// A value that goes to `git config <key> <value>`: it may be empty (the original writes what is typed) but it must not read as an
/// option or break the config file's lines.
fn check_config_value(value: &str) -> Result<(), CommandError> {
    if value.starts_with('-') || value.contains(['\n', '\r', '\0']) {
        return Err(invalid(value));
    }
    Ok(())
}

// 1. The two keys go in one operation. `settings.setConfig` is a job where a newer request replaces an older one still running, so
//    two of them back to back could drop the first; here the second step runs only when the first worked, and git's own words come
//    back on the operation.
operation_command!(
    SetPullDefault,
    "remote.setPullDefault",
    PullDefaultParams,
    false,
    |p| {
        check_name(&p.branch)?;
        check_config_value(&p.remote)?;
        check_config_value(&p.merge_with)?;
        let remote_key = format!("branch.{}.remote", p.branch);
        let merge_key = format!("branch.{}.merge", p.branch);
        let mut spec = one(
            "Default pull behavior",
            set_setting(&remote_key, &p.remote, false),
        );
        spec.steps
            .push(set_setting(&merge_key, &format!("refs/heads/{}", p.merge_with), false).into());
        Ok::<_, CommandError>(spec)
    }
);

// ---------------------------------------------------------------------------------------------------------------
// clone
// ---------------------------------------------------------------------------------------------------------------

/// `remote.clone` params.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CloneParams {
    from: String,
    to: String,
    #[serde(flatten)]
    options: CloneOptions,
    /// Open the new repository when the clone worked.
    #[serde(default)]
    open: bool,
}

/// `remote.clone`: clones into `to` (a folder that does not exist yet or is empty).
struct Clone;

impl Command for Clone {
    const ID: &'static str = "remote.clone";
    type Params = CloneParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("remote.clone")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: CloneParams) -> Result<(), CommandError> {
        check_name(&p.from)?;
        check_name(&p.to)?;
        let command = built(clone(&p.from, &p.to, &p.options))?;
        // 1. One clone at a time: a second would share the single prompt dialog.
        if ctx.slice::<CloneState>()?.running.is_some() {
            return Err(CommandError::Failed {
                key: "remote.cloneBusy".into(),
                detail: String::new(),
            });
        }
        // 2. Remember it with a token the cancel command shares with the job.
        let cancel = CancelToken::new();
        let state = ctx.slice_mut::<CloneState>()?;
        state.running = Some(CloneRun {
            path: p.to.clone(),
            cancel: cancel.clone(),
        });
        state.awaiting = None;
        ctx.emit(CLONE_STARTED, None, json!({ "path": p.to }));
        let (to, open) = (p.to, p.open);
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: None,
            name: "clone",
            run: Box::new(move |env| {
                let result = run_clone(
                    env.git,
                    env.services.get::<AskpassSetup>(),
                    &command,
                    &to,
                    &cancel,
                );
                CommandRequest::new(CloneDone::ID, Origin::Job).with_params(json!({
                    "path": to,
                    "ok": result.ok,
                    "cancelled": result.cancelled,
                    "message": result.message,
                    "exitCode": result.exit_code,
                    "open": open,
                }))
            }),
        });
        Ok(())
    }
}

/// Runs git clone with the askpass bridge; never panics, always returns what happened.
fn run_clone(
    git: &Arc<dyn gx_contracts::GitRunner>,
    askpass: Option<AskpassSetup>,
    command: &GitCommand,
    to: &str,
    cancel: &CancelToken,
) -> CloneResult {
    // 0. A failure keeps git's words and its exit code; `-1` stands for "git did not run".
    let fail = |message: String, exit_code: i32| CloneResult {
        path: to.to_owned(),
        ok: false,
        cancelled: false,
        message,
        exit_code,
    };
    // 1. Git runs in the folder that will hold the clone; it is created when missing (git creates only the last part).
    let parent: PathBuf = Path::new(to)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    if let Err(error) = std::fs::create_dir_all(&parent) {
        return fail(error.to_string(), -1);
    }
    // 2. The bridge for prompts; without a setup git simply cannot ask.
    let bridge = askpass.as_ref().and_then(|setup| {
        let broker = Arc::clone(&setup.broker);
        let token = cancel.clone();
        gx_platform::start_askpass_session(
            &setup.executable,
            Arc::new(move |prompt: &str| broker.prompt(0, "clone", prompt, &|| token.is_cancelled())),
        )
        .ok()
    });
    let env: Vec<(std::ffi::OsString, std::ffi::OsString)> = bridge
        .as_ref()
        .map(|s| s.env().iter().map(|(k, v)| (k.into(), v.into())).collect())
        .unwrap_or_default();
    // 3. Progress is not kept for a clone in this slice; the stderr text is the failure message.
    let module = GitModule::new(Arc::clone(git), parent);
    let result = module.execute(
        command,
        &ExecuteOptions {
            cancel: cancel.clone(),
            env,
            on_stderr: Some(Arc::new(|text: &str| {
                let _ = find_latest_progress(text.as_bytes());
            })),
            ..ExecuteOptions::default()
        },
    );
    drop(bridge);
    if let Some(setup) = &askpass {
        if let Err(gx_git_model::GitExtError::Git { stderr, .. }) = &result {
            if is_authentication_failure(stderr) {
                setup.broker.forget_saved(0, "clone");
            }
        }
        setup.broker.cancel(0, "clone");
    }
    match result {
        // The sheet shows git's output also after a clone that worked ("Cloning into ...", the transfer lines).
        Ok(done) => CloneResult {
            path: to.to_owned(),
            ok: true,
            cancelled: false,
            message: done.stderr_text().into_owned(),
            exit_code: done.exit_code,
        },
        // 4. A stop is not a failure to show; git may have left a half-written folder, which git itself removes.
        Err(_) if cancel.is_cancelled() => CloneResult {
            path: to.to_owned(),
            ok: false,
            cancelled: true,
            message: String::new(),
            exit_code: -1,
        },
        // 5. Git's own words (stderr) are what the person needs; other errors (git missing) have their own text.
        Err(gx_git_model::GitExtError::Git {
            stderr,
            exit_code,
            message,
            ..
        }) => fail(if stderr.trim().is_empty() { message } else { stderr }, exit_code),
        Err(error) => fail(error.to_string(), -1),
    }
}

/// What the clone job reports.
#[derive(Debug, Deserialize)]
struct CloneDoneParams {
    path: String,
    ok: bool,
    cancelled: bool,
    message: String,
    /// Git's exit code (`-1`: git did not run or was stopped).
    #[serde(rename = "exitCode", default)]
    exit_code: i32,
    open: bool,
}

/// `remote.cloneDone`: the clone job's answer (only a job sends it).
struct CloneDone;

impl Command for CloneDone {
    const ID: &'static str = "remote.cloneDone";
    type Params = CloneDoneParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..CommandMeta::basic("remote.cloneDone")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: CloneDoneParams) -> Result<(), CommandError> {
        let state = ctx.slice_mut::<CloneState>()?;
        state.running = None;
        state.awaiting = None;
        state.last = Some(CloneResult {
            path: p.path.clone(),
            ok: p.ok,
            cancelled: p.cancelled,
            message: p.message,
            exit_code: p.exit_code,
        });
        state.completed += 1;
        ctx.emit(CLONE_FINISHED, None, json!({ "path": p.path, "ok": p.ok }));
        // A cloned repository is opened only when asked and only when it worked.
        if p.ok && p.open {
            ctx.enqueue(
                CommandRequest::new("workspace.open", Origin::Event).with_params(json!({ "path": p.path })),
            );
        }
        Ok(())
    }
}

/// `remote.cancelClone`: stops the clone in flight (kills git and its children).
struct CancelClone;

impl Command for CancelClone {
    const ID: &'static str = "remote.cancelClone";
    type Params = ();
    type Output = bool;
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("remote.cancelClone")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<bool, CommandError> {
        let state = ctx.slice::<CloneState>()?;
        match &state.running {
            Some(run) => {
                run.cancel.cancel();
                Ok(true)
            }
            None => Ok(false),
        }
    }
}

/// What a clone's prompt reports.
#[derive(Debug, Deserialize)]
struct CloneAwaitingParams {
    prompt: String,
}

/// `remote.cloneAwaiting`: the running clone needs a credential (sent by the askpass bridge).
struct CloneAwaiting;

impl Command for CloneAwaiting {
    const ID: &'static str = "remote.cloneAwaiting";
    type Params = CloneAwaitingParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Askpass],
            ..CommandMeta::basic("remote.cloneAwaiting")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: CloneAwaitingParams) -> Result<(), CommandError> {
        let state = ctx.slice_mut::<CloneState>()?;
        // Only a running clone can wait; a late prompt of a finished one is dropped.
        if state.running.is_some() {
            state.awaiting = Some(p.prompt);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// credentials
// ---------------------------------------------------------------------------------------------------------------

/// `remote.answerCredential` params. `session` absent means the clone.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnswerParams {
    #[serde(default)]
    session: Option<u64>,
    operation: String,
    /// Absent = the person cancelled.
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    remember: bool,
}

/// `remote.answerCredential`: the dialog's answer (or cancel) for a waiting prompt.
struct AnswerCredential;

impl Command for AnswerCredential {
    const ID: &'static str = "remote.answerCredential";
    type Params = AnswerParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            // A dialog or a script (control) may answer; never a job or the bridge itself.
            origins: &[Origin::Ui, Origin::Control],
            ..CommandMeta::basic("remote.answerCredential")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: AnswerParams) -> Result<(), CommandError> {
        // 1. Clear the waiting marker in the state now; the wake-up of the git process follows in the effect.
        match p.session {
            None => ctx.slice_mut::<CloneState>()?.awaiting = None,
            Some(n) => {
                ctx.enqueue(
                    CommandRequest::new("operations.answered", Origin::Event)
                        .on_repo(SessionId(n))
                        .with_params(json!({ "operation": p.operation })),
                );
            }
        }
        // 2. The broker wakes the bridge thread; the value goes to git and nowhere else (not to a log or the state).
        let scope = p.session.unwrap_or(0);
        let operation = if p.session.is_none() {
            "clone".to_owned()
        } else {
            p.operation
        };
        ctx.effect("credential-answer", move |services| {
            if let Some(setup) = services.get::<AskpassSetup>() {
                setup.broker.answer(scope, &operation, p.value, p.remember);
            }
            None
        });
        Ok(())
    }
}
