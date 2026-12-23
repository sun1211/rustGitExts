//! Git config scopes for the settings dialog (Ported: `$SRC` `ConfigService.set/unset` and the `getConfigEntries`
//! method). Each command starts one Io job that runs git through the module; the job ends in `settings.configResult`.

use std::path::PathBuf;

use gx_contracts::Origin;
use gx_git_commands::commands::local::{set_setting, unset_setting};
use gx_git_commands::commands::read::ConfigScope;
use gx_git_engine::{ExecuteOptions, GitModule};
use gx_git_model::GitExtError;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobKey, JobSpec, Pool,
};
use serde::{Deserialize, Serialize};

use crate::state::SettingsState;

/// One config entry for the dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigEntryView {
    /// Dotted key, such as `user.name`.
    pub key: String,
    /// Value.
    pub value: String,
    /// The file it comes from, when git said.
    pub origin: Option<String>,
}

/// The last loaded config entries of one scope.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConfigView {
    /// `local` or `global`; `None` before the first load.
    pub scope: Option<String>,
    /// Entries of that scope.
    pub entries: Vec<ConfigEntryView>,
    /// Redacted reason when the last change or load failed.
    pub error: Option<String>,
    /// The version of the git that answered (`2.43.0`), read with the effective scope only; `None` when git did not say.
    pub git_version: Option<String>,
    /// How many answers the core has stored. Every answer is a new one, so a dialog that sent a change can tell that its own answer has
    /// arrived even when the entries read back are the same as before.
    pub revision: u64,
}

/// The scopes the dialog reads; the two files it edits are `Local` and `Global`, `Effective` is the merged view git uses and `System` the
/// machine-wide file (both read-only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Scope {
    Effective,
    Local,
    Global,
    System,
}

impl Scope {
    fn name(self) -> &'static str {
        match self {
            Scope::Effective => "effective",
            Scope::Local => "local",
            Scope::Global => "global",
            Scope::System => "system",
        }
    }
    /// The scope flag git is asked with; none for the merged view.
    fn git(self) -> Option<ConfigScope> {
        match self {
            Scope::Effective => None,
            Scope::Local => Some(ConfigScope::Local),
            Scope::Global => Some(ConfigScope::Global),
            Scope::System => Some(ConfigScope::System),
        }
    }
}

/// What `setConfig` and `unsetConfig` take.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigChange {
    key: String,
    #[serde(default)]
    value: Option<String>,
    scope: Scope,
    /// The repository folder for the local scope (the UI passes the open repository).
    #[serde(default)]
    repo_path: Option<String>,
}

/// One key of a batch: a value to set, or none (or an empty one) to remove the key (`save` calls `unsetConfig` for an empty value).
#[derive(Debug, Deserialize)]
struct KeyChange {
    key: String,
    #[serde(default)]
    value: Option<String>,
    /// The words that name this change when git refuses it (the dialog passes the registry key, `git:<key>`); the key itself when absent.
    #[serde(default)]
    label: Option<String>,
}

/// What `applyConfig` takes.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigBatch {
    scope: Scope,
    /// The repository folder for the local scope.
    #[serde(default)]
    repo_path: Option<String>,
    changes: Vec<KeyChange>,
}

/// What `loadConfig` takes.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigLoad {
    scope: Scope,
    #[serde(default)]
    repo_path: Option<String>,
}

/// The job's result.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigResult {
    scope: Scope,
    entries: Vec<ConfigEntryView>,
    error: Option<String>,
    git_version: Option<String>,
}

impl Serialize for Scope {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

pub(crate) fn install(installer: &mut Installer<'_>) -> Result<(), InstallError> {
    installer.command::<SetConfig>()?;
    installer.command::<UnsetConfig>()?;
    installer.command::<ApplyConfig>()?;
    installer.command::<LoadConfig>()?;
    installer.command::<ConfigResultCommand>()
}

/// A key git can take as a name: not empty, no whitespace, and not an option (`-x`).
fn check_key(key: &str) -> Result<(), CommandError> {
    if key.is_empty() || key.starts_with('-') || key.chars().any(char::is_whitespace) {
        return Err(CommandError::Failed {
            key: "settings.invalidConfigKey".into(),
            detail: String::new(),
        });
    }
    Ok(())
}

/// A change goes to a file: the merged view has none to write back to.
fn check_writable(scope: Scope) -> Result<(), CommandError> {
    match scope {
        Scope::Effective | Scope::System => Err(CommandError::Failed {
            key: "settings.configReadOnly".into(),
            detail: String::new(),
        }),
        Scope::Local | Scope::Global => Ok(()),
    }
}

/// The folder git runs in: the repository for local, the open repository (when there is one) for the merged view, a neutral folder for global.
fn working_dir(scope: Scope, repo_path: Option<&str>) -> Result<PathBuf, CommandError> {
    match (scope, repo_path) {
        (Scope::Effective, Some(path)) if !path.is_empty() => Ok(PathBuf::from(path)),
        (Scope::Effective | Scope::System, _) => Ok(std::env::temp_dir()),
        (Scope::Local, Some(path)) if !path.is_empty() => Ok(PathBuf::from(path)),
        (Scope::Local, _) => Err(CommandError::Failed {
            key: "settings.noRepositoryPath".into(),
            detail: String::new(),
        }),
        (Scope::Global, _) => Ok(std::env::temp_dir()),
    }
}

/// What git said when it refused: its own words (stderr, trimmed) when it printed any, else the error's text.
fn refusal_words(refused: &GitExtError) -> String {
    match refused {
        GitExtError::Git { stderr, .. } if !stderr.trim().is_empty() => stderr.trim().to_owned(),
        other => other.to_string(),
    }
}

/// One change of a job: the words that name it, the command, and the exit codes that count as done (`git config --unset` exits 5 for a key
/// that is not there, which is "already as wanted").
struct Step {
    name: String,
    command: gx_git_commands::GitCommand,
    accept: Vec<i32>,
}

/// The step that sets `key` to `value`.
fn set_step(key: &str, value: &str, global: bool) -> Step {
    Step {
        name: key.to_owned(),
        command: set_setting(key, value, global),
        accept: Vec::new(),
    }
}

/// The step that removes `key`. A batch counts a key that was never set as done (`tolerate_missing`); the single command reports git's
/// exit 5 as the refusal it is.
fn unset_step(key: &str, global: bool, tolerate_missing: bool) -> Step {
    Step {
        name: key.to_owned(),
        command: unset_setting(key, global),
        accept: if tolerate_missing { vec![5] } else { Vec::new() },
    }
}

/// Starts the job: the changes in order, then always read the scope back. `name_key` puts the key before a refusal's words
/// (`<key>: <stderr>`, as `save` words it) and stops at the first refusal; without it a single change reports git's words as they are.
fn start_job(ctx: &mut Ctx<'_>, scope: Scope, cwd: PathBuf, steps: Vec<Step>, name_key: bool) {
    ctx.spawn(JobSpec {
        pool: Pool::Io,
        // Latest wins: a newer config request replaces an older one still running.
        key: Some(JobKey::new("settings/config")),
        name: "settings-config",
        run: Box::new(move |env| {
            let module = GitModule::new(std::sync::Arc::clone(env.git), cwd);
            // 1. The changes in order; the first refusal is reported and ends them, and the entries are still read.
            let mut error: Option<String> = None;
            for step in steps {
                let options = ExecuteOptions {
                    cancel: env.cancel.clone(),
                    accept_exit_codes: step.accept.clone(),
                    ..ExecuteOptions::default()
                };
                if let Err(refused) = module.execute(&step.command, &options) {
                    let words = refusal_words(&refused);
                    error = Some(if name_key {
                        format!("{}: {words}", step.name)
                    } else {
                        words
                    });
                    break;
                }
            }
            // 2. The entries of the scope.
            let entries = match module.get_config_entries(scope.git()) {
                Ok(list) => list
                    .into_iter()
                    .map(|e| ConfigEntryView {
                        key: e.key,
                        value: e.value,
                        origin: e.origin,
                    })
                    .collect(),
                Err(e) => {
                    error.get_or_insert_with(|| e.to_string());
                    Vec::new()
                }
            };
            // 3. The merged view is the checklist's: it also needs the version of the git that answered.
            let git_version = (scope == Scope::Effective)
                .then(|| module.get_version().ok())
                .flatten()
                .map(|v| v.raw)
                .filter(|raw| !raw.is_empty());
            let result = ConfigResult {
                scope,
                entries,
                error,
                git_version,
            };
            CommandRequest::new(ConfigResultCommand::ID, Origin::Job)
                .with_params(serde_json::to_value(result).unwrap_or_default())
        }),
    });
}

/// `settings.setConfig`.
struct SetConfig;

impl Command for SetConfig {
    const ID: &'static str = "settings.setConfig";
    type Params = ConfigChange;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("settings.setConfig")
    }
    fn run(ctx: &mut Ctx<'_>, p: ConfigChange) -> Result<(), CommandError> {
        // 1. Validate before any process starts.
        check_key(&p.key)?;
        check_writable(p.scope)?;
        let value = p
            .value
            .ok_or_else(|| CommandError::InvalidParams("value is required".into()))?;
        let cwd = working_dir(p.scope, p.repo_path.as_deref())?;
        // 2. `git config [--global] <key> <value>` (the argv builder of the commands library).
        start_job(
            ctx,
            p.scope,
            cwd,
            vec![set_step(&p.key, &value, p.scope == Scope::Global)],
            false,
        );
        Ok(())
    }
}

/// `settings.unsetConfig`.
struct UnsetConfig;

impl Command for UnsetConfig {
    const ID: &'static str = "settings.unsetConfig";
    type Params = ConfigChange;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..CommandMeta::basic("settings.unsetConfig")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ConfigChange) -> Result<(), CommandError> {
        check_key(&p.key)?;
        check_writable(p.scope)?;
        let cwd = working_dir(p.scope, p.repo_path.as_deref())?;
        start_job(
            ctx,
            p.scope,
            cwd,
            vec![unset_step(&p.key, p.scope == Scope::Global, false)],
            false,
        );
        Ok(())
    }
}

/// `settings.applyConfig`: a batch of changes to one scope, in order (what the Settings dialog's OK and Apply write for the git pages).
struct ApplyConfig;

impl Command for ApplyConfig {
    const ID: &'static str = "settings.applyConfig";
    type Params = ConfigBatch;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            destructive: true,
            ..CommandMeta::basic("settings.applyConfig")
        }
    }
    fn run(ctx: &mut Ctx<'_>, p: ConfigBatch) -> Result<(), CommandError> {
        // 1. Everything is checked before any process starts, so a bad key writes none of the batch.
        check_writable(p.scope)?;
        for change in &p.changes {
            check_key(&change.key)?;
        }
        let cwd = working_dir(p.scope, p.repo_path.as_deref())?;
        // 2. A value sets the key; no value, or an empty one, removes it.
        let global = p.scope == Scope::Global;
        let steps = p
            .changes
            .iter()
            .map(|change| {
                let mut step = match change.value.as_deref() {
                    Some(value) if !value.is_empty() => set_step(&change.key, value, global),
                    _ => unset_step(&change.key, global, true),
                };
                // The refusal names the change by its label when it has one.
                if let Some(label) = &change.label {
                    step.name.clone_from(label);
                }
                step
            })
            .collect();
        start_job(ctx, p.scope, cwd, steps, true);
        Ok(())
    }
}

/// `settings.loadConfig`: reads the entries of a scope.
struct LoadConfig;

impl Command for LoadConfig {
    const ID: &'static str = "settings.loadConfig";
    type Params = ConfigLoad;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("settings.loadConfig")
    }
    fn run(ctx: &mut Ctx<'_>, p: ConfigLoad) -> Result<(), CommandError> {
        let cwd = working_dir(p.scope, p.repo_path.as_deref())?;
        start_job(ctx, p.scope, cwd, Vec::new(), false);
        Ok(())
    }
}

/// `settings.configResult`: the job's answer (only a job sends it).
struct ConfigResultCommand;

impl Command for ConfigResultCommand {
    const ID: &'static str = "settings.configResult";
    type Params = ConfigResult;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..CommandMeta::basic("settings.configResult")
        }
    }
    fn run(ctx: &mut Ctx<'_>, result: ConfigResult) -> Result<(), CommandError> {
        // Every answer is a new one: the revision grows by one.
        let revision = ctx.slice::<SettingsState>()?.config().revision + 1;
        ctx.slice_mut::<SettingsState>()?.set_config(ConfigView {
            scope: Some(result.scope.name().to_owned()),
            entries: result.entries,
            error: result.error,
            git_version: result.git_version,
            revision,
        });
        Ok(())
    }
}
