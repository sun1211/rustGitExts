//! Feature `external`: the user's difftool and mergetool (through git), editor / gitk / git gui / terminal (through the
//! launcher), "reveal in file manager" and "open a web link". Ported: $SRC `external-tools-service.ts`,
//! `node-process-launcher.ts` callers and the service-map rows `startDifftool`, `startMergetool`, `openTerminal`,
//! `openPath`, `openExternal`, `showInFolder`.
//!
//! Decisions for review: (1) git tools run as an operation (so the person sees them running and can stop them) after a
//! job read the `-c` overrides that make git honour the generic `difftool.path`/`mergetool.cmd` keys the settings page
//! edits; (2) programs for editor/gitk/git gui/terminal come from the caller (the UI reads the user's settings) and are
//! started as argv, never through a shell, in the repository's working folder; (3) a web link must be `http`, `https` or
//! `mailto` - no `file:` or custom scheme can be opened from here; (4) `openPath` is "show in the file manager": the
//! platform trait has no "open with default app", and running a file the repository contains would run its content.
//! A platform that does not support a surface gives the person nothing to click, not an error dialog.

use std::path::PathBuf;
use std::sync::Arc;

use gx_contracts::{Origin, RepoSessionInfo};
use gx_desktop_model::external_tools::{create_config_lookup, read_tool_config, CustomToolKind};
use gx_git_commands::commands::local::mergetool;
use gx_git_commands::commands::read::{difftool, DifftoolOptions};
use gx_git_commands::operation::OperationSpec;
use gx_git_engine::GitModule;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
    JobSpec, Pool, SessionId,
};
use gx_platform::{LaunchKind, LaunchRequest, Launcher, OsIntegration};
use serde::Deserialize;
use serde_json::json;

mod quick_look;

pub use quick_look::{ExternalState, Preview, PREVIEW_KEPT_MS};

/// The feature.
pub struct ExternalFeature;

impl Feature for ExternalFeature {
    fn id(&self) -> &'static str {
        "external"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.command::<Difftool>()?;
        installer.command::<Mergetool>()?;
        installer.command::<ToolReady>()?;
        installer.command::<Launch>()?;
        installer.command::<OpenTerminal>()?;
        installer.command::<Reveal>()?;
        installer.command::<OpenPath>()?;
        installer.command::<OpenExternal>()?;
        installer.slice(ExternalState::default())?;
        installer.command::<quick_look::QuickLook>()?;
        installer.command::<quick_look::QuickLookReady>()?;
        installer.command::<quick_look::PreviewExpired>()?;
        installer.strings(&[("external.invalid", "That input is not valid")]);
        Ok(())
    }
}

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
        key: "external.invalid".into(),
        detail: detail.into(),
    }
}

fn session(ctx: &Ctx<'_>) -> Result<SessionId, CommandError> {
    ctx.repo()
        .ok_or_else(|| CommandError::Internal("repo-scoped command without a session".into()))
}

/// A revision, path or program that is empty, option-like or holds a line break / NUL never reaches a process.
fn check_plain(value: &str) -> Result<(), CommandError> {
    if value.trim().is_empty() || value.starts_with('-') || value.contains(['\n', '\r', '\0']) {
        return Err(invalid(value));
    }
    Ok(())
}

/// A program name: like [`check_plain`] but a leading `-` cannot happen to a program (it is the argv[0]).
fn check_program(value: &str) -> Result<(), CommandError> {
    if value.trim().is_empty() || value.contains(['\n', '\r', '\0']) {
        return Err(invalid(value));
    }
    Ok(())
}

fn working_dir(ctx: &Ctx<'_>, id: SessionId) -> Result<PathBuf, CommandError> {
    Ok(PathBuf::from(&ctx.session::<RepoSessionInfo>(id)?.working_dir))
}

// ---------------------------------------------------------------------------------------------------------------
// git difftool / mergetool
// ---------------------------------------------------------------------------------------------------------------

/// Which git tool a job prepares.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "tool", rename_all = "camelCase")]
enum ToolRequest {
    Difftool { options: DifftoolOptions },
    Mergetool { path: Option<String> },
}

/// Reads the config in a job, builds the git command, and hands it to `operations` via `external.toolReady`.
fn prepare(ctx: &mut Ctx<'_>, request: ToolRequest) -> Result<(), CommandError> {
    let id = session(ctx)?;
    let cwd = working_dir(ctx, id)?;
    ctx.spawn(JobSpec {
        pool: Pool::Io,
        key: None,
        name: "tool-config",
        run: Box::new(move |env| {
            let module = GitModule::new(Arc::clone(env.git), cwd);
            // 1. A config that cannot be read means no overrides: git then uses what it knows by itself.
            let entries: Vec<(String, String)> = module
                .get_config_entries(None)
                .map(|list| list.into_iter().map(|e| (e.key, e.value)).collect())
                .unwrap_or_default();
            let lookup = create_config_lookup(entries);
            let (label, command) = match request {
                ToolRequest::Difftool { options } => {
                    let overrides = read_tool_config(CustomToolKind::Difftool, &lookup).overrides;
                    ("Difftool", difftool(&options, &overrides))
                }
                ToolRequest::Mergetool { path } => {
                    let overrides = read_tool_config(CustomToolKind::Mergetool, &lookup).overrides;
                    ("Mergetool", mergetool(path.as_deref(), &overrides))
                }
            };
            let mut spec = OperationSpec::single(label, command);
            // 2. A tool that fails (not installed) is something the person must see.
            spec.notify_on_failure = true;
            CommandRequest::new(ToolReady::ID, Origin::Job)
                .on_repo(id)
                .with_params(spec.to_params())
        }),
    });
    Ok(())
}

/// `external.difftool` params.
#[derive(Debug, Deserialize)]
struct DifftoolParams {
    #[serde(flatten)]
    options: DifftoolOptions,
}

/// `external.difftool`: zero revisions = working tree vs index, one = vs that commit, two = between them.
struct Difftool;

impl Command for Difftool {
    const ID: &'static str = "external.difftool";
    type Params = DifftoolParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            repo_scoped: true,
            ..CommandMeta::basic("external.difftool")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: DifftoolParams) -> Result<(), CommandError> {
        p.options.revisions.iter().try_for_each(|r| check_plain(r))?;
        if let Some(path) = &p.options.path {
            check_plain(path)?;
        }
        // Two revisions at most: a third would make git read it as a path.
        if p.options.revisions.len() > 2 {
            return Err(invalid("too many revisions"));
        }
        prepare(ctx, ToolRequest::Difftool { options: p.options })
    }
}

/// `external.mergetool` params.
#[derive(Debug, Deserialize)]
struct MergetoolParams {
    #[serde(default)]
    path: Option<String>,
}

/// `external.mergetool`: hands a conflicted file (or all of them) to the merge tool.
struct Mergetool;

impl Command for Mergetool {
    const ID: &'static str = "external.mergetool";
    type Params = MergetoolParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            repo_scoped: true,
            changes_repo: true,
            ..CommandMeta::basic("external.mergetool")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: MergetoolParams) -> Result<(), CommandError> {
        if let Some(path) = &p.path {
            check_plain(path)?;
        }
        prepare(ctx, ToolRequest::Mergetool { path: p.path })
    }
}

/// `external.toolReady`: the job's answer; starts the operation (only a job sends it).
struct ToolReady;

impl Command for ToolReady {
    const ID: &'static str = "external.toolReady";
    type Params = serde_json::Value;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            repo_scoped: true,
            ..CommandMeta::basic("external.toolReady")
        }
    }
    fn run(ctx: &mut Ctx<'_>, spec: serde_json::Value) -> Result<(), CommandError> {
        let id = session(ctx)?;
        ctx.enqueue(
            CommandRequest::new("operations.start", Origin::Event)
                .on_repo(id)
                .with_params(spec),
        );
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// launcher programs
// ---------------------------------------------------------------------------------------------------------------

/// What `external.launch` starts.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Program {
    Editor,
    Gitk,
    GitGui,
}

/// `external.launch` params.
#[derive(Debug, Deserialize)]
struct LaunchParams {
    program: Program,
    command: String,
    #[serde(default)]
    args: Vec<String>,
}

/// `external.launch`: editor, gitk or git gui, started in the working folder.
struct Launch;

impl Command for Launch {
    const ID: &'static str = "external.launch";
    type Params = LaunchParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            repo_scoped: true,
            ..CommandMeta::basic("external.launch")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: LaunchParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        check_program(&p.command)?;
        if p.args.iter().any(|a| a.contains(['\n', '\r', '\0'])) {
            return Err(invalid("argument"));
        }
        let cwd = working_dir(ctx, id)?;
        let kind = match p.program {
            Program::Editor => LaunchKind::Editor,
            Program::Gitk => LaunchKind::Gitk,
            Program::GitGui => LaunchKind::GitGui,
        };
        ctx.effect("launch", move |services| {
            if let Some(launcher) = services.get::<Arc<dyn Launcher>>().filter(|l| l.supports(kind)) {
                launcher.launch(&LaunchRequest {
                    kind,
                    command: p.command,
                    args: p.args,
                    cwd: Some(cwd),
                });
            }
            None
        });
        Ok(())
    }
}

/// `external.openTerminal` params: a named terminal app (macOS) or a program.
#[derive(Debug, Deserialize)]
struct TerminalParams {
    #[serde(default)]
    app: Option<String>,
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    args: Vec<String>,
}

/// `external.openTerminal`: a terminal in the working folder.
struct OpenTerminal;

impl Command for OpenTerminal {
    const ID: &'static str = "external.openTerminal";
    type Params = TerminalParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            repo_scoped: true,
            ..CommandMeta::basic("external.openTerminal")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: TerminalParams) -> Result<(), CommandError> {
        let id = session(ctx)?;
        let cwd = working_dir(ctx, id)?;
        // Exactly one of the two ways must be named.
        match (&p.app, &p.command) {
            (Some(app), None) => check_program(app)?,
            (None, Some(command)) => check_program(command)?,
            _ => return Err(invalid("name an app or a command")),
        }
        ctx.effect("terminal", move |services| {
            if let Some(app) = p.app {
                // The platform validates the app name again (option-like names, non-`.app` paths).
                if let Some(os) = services.get::<Arc<dyn OsIntegration>>() {
                    // A terminal that cannot be opened (a misspelt name) falls back to Terminal rather than doing nothing.
                    if os.open_in_terminal(&app, &cwd) == Ok(false) && app != "Terminal" {
                        let _ = os.open_in_terminal("Terminal", &cwd);
                    }
                }
            } else if let (Some(command), Some(launcher)) = (p.command, services.get::<Arc<dyn Launcher>>()) {
                if launcher.supports(LaunchKind::Terminal) {
                    launcher.launch(&LaunchRequest {
                        kind: LaunchKind::Terminal,
                        command,
                        args: p.args,
                        cwd: Some(cwd),
                    });
                }
            }
            None
        });
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------
// file manager and links
// ---------------------------------------------------------------------------------------------------------------

/// A path to show.
#[derive(Debug, Deserialize)]
struct PathParams {
    path: String,
}

/// The file or folder a path names: a relative one is inside the open repository and cannot climb out of it.
fn target_path(ctx: &Ctx<'_>, path: &str) -> Result<PathBuf, CommandError> {
    check_program(path)?;
    let target = PathBuf::from(path);
    if !target.is_relative() {
        return Ok(target);
    }
    let id = ctx
        .repo()
        .ok_or_else(|| invalid("a relative path needs an open repository"))?;
    // Why: on Windows `\x`, `/etc/x` (no drive) and `C:x` (no root) count as relative, yet `join` leaves the repository with them.
    let climbs = target.components().any(|c| {
        use std::path::Component;
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    });
    if climbs {
        return Err(invalid(path));
    }
    Ok(working_dir(ctx, id)?.join(target))
}

/// `external.openPath`: a file of the open repository in the application the system has for it (`openPath`).
struct OpenPath;

impl Command for OpenPath {
    const ID: &'static str = "external.openPath";
    type Params = PathParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("external.openPath")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: PathParams) -> Result<(), CommandError> {
        // Only the repository's own files are opened from here.
        if std::path::Path::new(&p.path).is_absolute() {
            return Err(invalid(&p.path));
        }
        let target = target_path(ctx, &p.path)?;
        ctx.effect("open-path", move |services| {
            if let Some(os) = services.get::<Arc<dyn OsIntegration>>() {
                let _ = os.open_external(&target.to_string_lossy());
            }
            None
        });
        Ok(())
    }
}

/// `external.reveal`: shows a path in the file manager. A relative path is relative to the working folder and must not
/// leave it.
struct Reveal;

impl Command for Reveal {
    const ID: &'static str = "external.reveal";
    type Params = PathParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("external.reveal")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: PathParams) -> Result<(), CommandError> {
        let target = target_path(ctx, &p.path)?;
        ctx.effect("reveal", move |services| {
            if let Some(os) = services.get::<Arc<dyn OsIntegration>>() {
                let _ = os.reveal_in_file_manager(&target);
            }
            None
        });
        Ok(())
    }
}

/// `external.openExternal` params.
#[derive(Debug, Deserialize)]
struct UrlParams {
    url: String,
}

/// Only these schemes may be opened from here.
fn is_allowed_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let scheme_ok = ["http://", "https://", "mailto:"]
        .iter()
        .any(|s| lower.starts_with(s));
    scheme_ok && !url.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// `external.openExternal`: a web or mail link in the default application.
struct OpenExternal;

impl Command for OpenExternal {
    const ID: &'static str = "external.openExternal";
    type Params = UrlParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("external.openExternal")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: UrlParams) -> Result<(), CommandError> {
        if !is_allowed_url(&p.url) {
            return Err(invalid(&p.url));
        }
        let url = p.url;
        ctx.effect("open-external", move |services| {
            if let Some(os) = services.get::<Arc<dyn OsIntegration>>() {
                let _ = os.open_external(&url);
            }
            None
        });
        // The event lets the UI show "opened in your browser" without knowing the OS answer.
        ctx.emit("External.Opened", None, json!({}));
        Ok(())
    }
}
