//! Feature `stash`: save, apply, pop and drop a stash, and the list the stash panel shows. Ported: $SRC
//! `stash-service.ts` (`list`, `save`, `apply`, `pop`, `drop`) and service-map `stashSave`, `listStashes`,
//! `stashApply`, `stashPop`, `stashDrop`.
//!
//! Commands build their argv with `libs/git-commands` and hand the run to the `operations` feature. The list is a
//! read on the Io pool (latest request wins) that lands in the session slice; once it was asked for, it reloads
//! when the repository changed in a way that can touch the stash.
//!
//! Decisions (for review): (1) `drop` loses the stash entry for good, so it asks first (`NeedsConfirm` until
//! `confirmed: true`); (2) a stash name must look like `stash@{n}`, anything else (an option, a path) never
//! reaches git; (3) `apply` and `pop` keep the stash entry when they conflict (git's own rule), so a conflicted
//! pop loses nothing.

use std::sync::Arc;

use gx_contracts::{Origin, RepoSessionInfo};
use gx_git_commands::commands::local::{stash_apply, stash_drop, stash_pop, stash_save, StashSaveOptions};
use gx_git_commands::operation::{Hooks, OperationSpec};
use gx_git_engine::GitModule;
use gx_git_model::Stash;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobKey, JobSpec, Pool, SessionId, Slice,
};
use gx_repo_model::reasons::{is_history_affecting, to_repo_changed_reason};
use serde::Deserialize;
use serde_json::json;

/// Announced when the list changed (`repo` = the session).
pub const LOADED_EVENT: &str = "Stash.Loaded";

/// Per-session state: the last list and whether it was asked for.
#[derive(Clone, Default)]
pub struct StashState {
    seq: u64,
    asked: bool,
    list: Vec<Stash>,
    error: Option<String>,
}

impl Slice for StashState {}

impl StashState {
    /// The stashes, newest first.
    pub fn list(&self) -> &[Stash] {
        &self.list
    }

    /// Why the last read failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
}

/// The feature.
pub struct StashFeature;

impl Feature for StashFeature {
    fn id(&self) -> &'static str {
        "stash"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.session_slice::<StashState>()?;
        installer.command::<Save>()?;
        installer.command::<Apply>()?;
        installer.command::<Pop>()?;
        installer.command::<Drop>()?;
        installer.command::<Load>()?;
        installer.command::<Loaded>()?;
        installer.subscribe(
            "RepoChanged",
            Arc::new(|view, event| {
                let Some(repo) = event.repo else { return Vec::new() };
                let reason = event.payload.get("reason").and_then(to_repo_changed_reason);
                // An unknown reason cannot be shown to be irrelevant: treat it as affecting the stash.
                if reason.is_some_and(|r| !is_history_affecting(r)) {
                    return Vec::new();
                }
                // Only a list somebody asked for is kept fresh.
                if view.session::<StashState>(repo).is_some_and(|s| s.asked) {
                    vec![CommandRequest::new(Load::ID, Origin::Event).on_repo(repo)]
                } else {
                    Vec::new()
                }
            }),
        );
        installer.strings(&[
            ("stash.save", "Stash"),
            ("stash.badName", "That is not a stash"),
            ("stash.drop", "Drop this stash? It cannot be recovered."),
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

/// Hands the operation to the `operations` feature.
fn run(ctx: &mut Ctx<'_>, spec: &OperationSpec) -> Result<(), CommandError> {
    let id = session(ctx)?;
    ctx.enqueue(
        CommandRequest::new("operations.start", Origin::Event)
            .on_repo(id)
            .with_params(spec.to_params()),
    );
    Ok(())
}

/// `stash@{<digits>}`, or no name (the newest).
fn check_name(name: Option<&str>) -> Result<(), CommandError> {
    let Some(name) = name else { return Ok(()) };
    let inner = name
        .strip_prefix("stash@{")
        .and_then(|rest| rest.strip_suffix('}'));
    if inner.is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())) {
        return Ok(());
    }
    Err(CommandError::Failed {
        key: "stash.badName".into(),
        detail: name.into(),
    })
}

// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct SaveParams {
    #[serde(flatten)]
    options: StashSaveOptions,
    #[serde(default)]
    hooks: Hooks,
}

/// `stash.save`.
struct Save;

impl Command for Save {
    const ID: &'static str = "stash.save";
    type Params = SaveParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        meta("stash.save")
    }
    fn run(ctx: &mut Ctx<'_>, p: SaveParams) -> Result<(), CommandError> {
        // 1. A message that starts with `-` is a value of `-m`, never an option: it follows `-m` as its own word.
        // 2. Files go after `--` (the builder adds it), so a dash-leading name is a path.
        let mut spec = OperationSpec::single("Stash", stash_save(&p.options));
        spec.hooks = p.hooks;
        run(ctx, &spec)
    }
}

#[derive(Debug, Deserialize)]
struct NameParams {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    confirmed: bool,
}

macro_rules! named_command {
    ($type:ident, $id:literal, $label:literal, $build:expr) => {
        #[doc = concat!("`", $id, "`.")]
        struct $type;
        impl Command for $type {
            const ID: &'static str = $id;
            type Params = NameParams;
            type Output = ();
            fn metadata() -> CommandMeta {
                meta($id)
            }
            fn run(ctx: &mut Ctx<'_>, p: NameParams) -> Result<(), CommandError> {
                check_name(p.name.as_deref())?;
                let build: fn(Option<&str>) -> gx_git_commands::GitCommand = $build;
                run(
                    ctx,
                    &OperationSpec::single($label, build(p.name.as_deref())),
                )
            }
        }
    };
}

named_command!(Apply, "stash.apply", "Apply stash", stash_apply);
named_command!(Pop, "stash.pop", "Pop stash", stash_pop);

/// `stash.drop`: the entry is gone for good, so it asks first.
struct Drop;

impl Command for Drop {
    const ID: &'static str = "stash.drop";
    type Params = NameParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..meta("stash.drop")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: NameParams) -> Result<(), CommandError> {
        check_name(p.name.as_deref())?;
        if !p.confirmed {
            return Err(CommandError::NeedsConfirm(gx_contracts::Message::new(
                "stash.drop",
            )));
        }
        run(
            ctx,
            &OperationSpec::single("Drop stash", stash_drop(p.name.as_deref())),
        )
    }
}

// ---------------------------------------------------------------------------------------------------------------

/// `stash.load` (`listStashes`): reads the list; the newest request wins.
struct Load;

impl Command for Load {
    const ID: &'static str = "stash.load";
    type Params = ();
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            repo_scoped: true,
            ..CommandMeta::basic("stash.load")
        }
    }
    fn run(ctx: &mut Ctx<'_>, _p: ()) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = std::path::PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir);
        let state = ctx.session_mut::<StashState>(id)?;
        state.asked = true;
        state.seq += 1;
        let seq = state.seq;
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: Some(JobKey::new(format!("stash/load/{}", id.0))),
            name: "stash-load",
            run: Box::new(move |env| {
                let module = GitModule::new(Arc::clone(env.git), cwd);
                let result = module.get_stashes().map_err(|e| e.to_string());
                CommandRequest::new(Loaded::ID, Origin::Job)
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
    result: Result<Vec<Stash>, String>,
}

/// `stash.loaded`: the job's answer (only a job sends it).
struct Loaded;

impl Command for Loaded {
    const ID: &'static str = "stash.loaded";
    type Params = LoadedParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            repo_scoped: true,
            ..CommandMeta::basic("stash.loaded")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: LoadedParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let state = ctx.session_mut::<StashState>(id)?;
        // 1. A newer request is on its way: this answer is old.
        if p.seq != state.seq {
            return Ok(());
        }
        match p.result {
            Ok(list) => {
                state.list = list;
                state.error = None;
            }
            // 2. A failed read keeps the last good list and says why.
            Err(message) => state.error = Some(message),
        }
        ctx.emit(LOADED_EVENT, Some(id), serde_json::Value::Null);
        Ok(())
    }
}
