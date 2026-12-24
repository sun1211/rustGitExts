//! Feature `integration`: what the OS and the command line ask of the app. Command-line verbs (`gitext commit <path>`),
//! a second launch while the app runs, `gitext://open?path=…&verb=…` links and "open this file with GitExt" become
//! commands: the repository is opened and the verb is announced as `Integration.Intent` for the screen to act on.
//! Ported: $SRC `apps/desktop/src/main/{cli,os-integration}.ts` call sites with the pure parsers in
//! `libs/desktop-model` (`parse_cli_args`, `parse_open_url`).
//!
//! Decisions for review: (1) input from outside is never executed: a path and a known verb are all that is read;
//! (2) a relative path is made absolute with the caller's `cwd` (a second instance has its own folder) and a path with
//! a line break or NUL is refused; (3) the verb is an event, not a direct command, because "commit" means "show the
//! commit dialog", which is the screen's job; (4) the dock-menu data (recent repositories) is a selector over the
//! `recent` feature and moves to the shell (P4-04); (5) as in `$SRC` (owner decision 2026-12-24): every verb's path is opened, `clone`'s
//! too, and a call with no path announces nothing. Each command also answers `{verb, path}` (or null), so the app need not listen.

use std::path::{Path, PathBuf};

use gx_contracts::Origin;
use gx_desktop_model::cli_verbs::{parse_cli_args, CliVerb};
use gx_desktop_model::os_integration::{is_absolute_path, parse_open_url};
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, Feature, FeatureKind, InstallError, Installer,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Announced for every accepted request (payload `{verb, path}`).
pub const INTENT_EVENT: &str = "Integration.Intent";

/// The feature.
pub struct IntegrationFeature;

impl Feature for IntegrationFeature {
    fn id(&self) -> &'static str {
        "integration"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Domain
    }
    fn install(&self, installer: &mut Installer<'_>) -> Result<(), InstallError> {
        installer.command::<Cli>()?;
        installer.command::<SecondInstance>()?;
        installer.command::<OpenUrl>()?;
        installer.command::<OpenFile>()?;
        installer.strings(&[("integration.invalid", "That request is not valid")]);
        Ok(())
    }
}

/// Where outside requests come from.
const ORIGINS: &[Origin] = &[Origin::Launch, Origin::Control, Origin::Event];

fn invalid(detail: impl Into<String>) -> CommandError {
    CommandError::Failed {
        key: "integration.invalid".into(),
        detail: detail.into(),
    }
}

/// Makes `path` absolute against `cwd` and refuses what could confuse a path (NUL, line breaks, empty).
fn absolute(path: &str, cwd: Option<&str>) -> Result<String, CommandError> {
    if path.trim().is_empty() || path.contains(['\0', '\n', '\r']) {
        return Err(invalid("path"));
    }
    if is_absolute_path(path) || Path::new(path).is_absolute() {
        return Ok(path.to_owned());
    }
    // A relative path needs a folder to be relative to.
    let base = cwd
        .filter(|c| !c.contains(['\0', '\n', '\r']) && (is_absolute_path(c) || Path::new(c).is_absolute()))
        .ok_or_else(|| invalid("relative path without a working folder"))?;
    Ok(PathBuf::from(base).join(path).to_string_lossy().into_owned())
}

/// Opens the path and announces what was asked; with no path there is nothing to act on.
fn handle(ctx: &mut Ctx<'_>, verb: CliVerb, path: Option<String>) -> Value {
    let Some(path) = path else {
        return Value::Null;
    };
    ctx.enqueue(CommandRequest::new("workspace.open", Origin::Event).with_params(json!({ "path": path })));
    let asked = json!({ "verb": verb.word(), "path": path });
    ctx.emit(INTENT_EVENT, None, asked.clone());
    asked
}

/// The arguments of one invocation.
#[derive(Debug, Deserialize)]
struct ArgsParams {
    args: Vec<String>,
    #[serde(default)]
    cwd: Option<String>,
}

fn run_args(ctx: &mut Ctx<'_>, p: ArgsParams) -> Result<Value, CommandError> {
    let invocation = parse_cli_args(&p.args);
    let path = invocation
        .path
        .as_deref()
        .map(|path| absolute(path, p.cwd.as_deref()))
        .transpose()?;
    Ok(handle(ctx, invocation.verb, path))
}

/// `integration.cli`: `gitext <verb> [path]`.
struct Cli;

impl Command for Cli {
    const ID: &'static str = "integration.cli";
    type Params = ArgsParams;
    type Output = Value;
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("integration.cli")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ArgsParams) -> Result<Value, CommandError> {
        run_args(ctx, p)
    }
}

/// `integration.secondInstance`: a second launch hands its arguments to the running app.
struct SecondInstance;

impl Command for SecondInstance {
    const ID: &'static str = "integration.secondInstance";
    type Params = ArgsParams;
    type Output = Value;
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("integration.secondInstance")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ArgsParams) -> Result<Value, CommandError> {
        run_args(ctx, p)
    }
}

/// A link.
#[derive(Debug, Deserialize)]
struct UrlParams {
    url: String,
}

/// `integration.openUrl`: `gitext://open?path=/abs/dir&verb=browse`.
struct OpenUrl;

impl Command for OpenUrl {
    const ID: &'static str = "integration.openUrl";
    type Params = UrlParams;
    type Output = Value;
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("integration.openUrl")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: UrlParams) -> Result<Value, CommandError> {
        // The parser accepts only an absolute directory and a known verb; anything else is not a link of ours.
        let request = parse_open_url(&p.url).ok_or_else(|| invalid("link"))?;
        let path = absolute(&request.path, None)?;
        Ok(handle(ctx, request.verb, Some(path)))
    }
}

/// A file the OS wants opened.
#[derive(Debug, Deserialize)]
struct FileParams {
    path: String,
    #[serde(default)]
    cwd: Option<String>,
}

/// `integration.openFile`: "open with GitExt" on a file or a folder; a file opens the folder it is in.
struct OpenFile;

impl Command for OpenFile {
    const ID: &'static str = "integration.openFile";
    type Params = FileParams;
    type Output = Value;
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: ORIGINS,
            ..CommandMeta::basic("integration.openFile")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: FileParams) -> Result<Value, CommandError> {
        let path = absolute(&p.path, p.cwd.as_deref())?;
        // A file is opened through its folder (the workspace finds the repository from any subfolder).
        let target = if Path::new(&path).is_file() {
            Path::new(&path)
                .parent()
                .map_or(path.clone(), |dir| dir.to_string_lossy().into_owned())
        } else {
            path
        };
        Ok(handle(ctx, CliVerb::Browse, Some(target)))
    }
}
