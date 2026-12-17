//! Running a script: token substitution, then the launcher on an Io job (Ported: `ScriptsService.run`).

use std::path::PathBuf;
use std::sync::Arc;

use gx_contracts::Origin;
use gx_kernel::{
    Command, CommandError, CommandMeta, CommandRequest, Ctx, InstallError, Installer, JobSpec, Pool,
};
use gx_platform::{LaunchKind, LaunchRequest, Launcher};
use gx_scripts_model::{
    answer_with_default, build_script_execution_plan, ScriptContext, ScriptRevisionContext,
};
use serde::{Deserialize, Serialize};

use crate::state::ScriptsState;

/// What the last run did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastRun {
    /// The script that ran.
    pub id: String,
    /// Its exit code; `None` when it did not start or was killed by a signal.
    pub exit_code: Option<i32>,
    /// A catalogue key when the run did not happen (`scripts.unsupported`).
    pub error: Option<String>,
}

/// One revision's token fields.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RevisionParams {
    hash: String,
    tag: Option<String>,
    branch: Option<String>,
    local_branch: Option<String>,
    remote_branch: Option<String>,
    remote_branch_name: Option<String>,
    remote: Option<String>,
    remote_url: Option<String>,
    remote_path_from_url: Option<String>,
    subject: String,
    message: String,
    author: String,
    committer: String,
    author_date: String,
    commit_date: String,
}

impl From<RevisionParams> for ScriptRevisionContext {
    fn from(r: RevisionParams) -> Self {
        Self {
            hash: r.hash,
            tag: r.tag,
            branch: r.branch,
            local_branch: r.local_branch,
            remote_branch: r.remote_branch,
            remote_branch_name: r.remote_branch_name,
            remote: r.remote,
            remote_url: r.remote_url,
            remote_path_from_url: r.remote_path_from_url,
            subject: r.subject,
            message: r.message,
            author: r.author,
            committer: r.committer,
            author_date: r.author_date,
            commit_date: r.commit_date,
        }
    }
}

/// The token context of a run.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ContextParams {
    selected: Option<RevisionParams>,
    selected_hashes: Vec<String>,
    current: Option<RevisionParams>,
    working_dir: String,
    repo_name: String,
    user_files: Vec<String>,
    plugin_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RunParams {
    id: String,
    #[serde(default)]
    context: ContextParams,
}

pub(crate) fn install(installer: &mut Installer<'_>) -> Result<(), InstallError> {
    installer.command::<Run>()?;
    installer.command::<RunFinished>()
}

/// `scripts.run`.
struct Run;

impl Command for Run {
    const ID: &'static str = "scripts.run";
    type Params = RunParams;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("scripts.run")
    }
    fn run(ctx: &mut Ctx<'_>, p: RunParams) -> Result<(), CommandError> {
        // 1. The script must exist.
        let script = ctx
            .slice::<ScriptsState>()?
            .scripts()
            .iter()
            .find(|s| s.id == p.id)
            .cloned()
            .ok_or_else(|| CommandError::Failed {
                key: "scripts.notFound".into(),
                detail: p.id.clone(),
            })?;
        // 2. Build the token context from what the caller gathered (this feature never reads a repository).
        let context = ScriptContext {
            selected: p.context.selected.map(Into::into),
            selected_hashes: p.context.selected_hashes,
            current: p.context.current.map(Into::into),
            working_dir: p.context.working_dir,
            repo_name: p.context.repo_name,
            user_files: p.context.user_files,
            plugin_name: p.context.plugin_name,
        };
        let id = p.id;
        // 3. The launch happens off the dispatcher thread (a script runs attached until it exits).
        ctx.spawn(JobSpec {
            pool: Pool::Io,
            key: None,
            name: "scripts-run",
            run: Box::new(move |env| {
                let result = match env.services.get::<Arc<dyn Launcher>>() {
                    Some(launcher) if launcher.supports(LaunchKind::Script) => {
                        // Tokens that ask a question take their default: nothing can prompt here.
                        let plan = build_script_execution_plan(&script, &context, &mut answer_with_default);
                        let request = LaunchRequest {
                            kind: LaunchKind::Script,
                            command: plan.command,
                            args: plan.args,
                            cwd: Some(PathBuf::from(plan.cwd)),
                        };
                        LastRun {
                            id: id.clone(),
                            exit_code: launcher.launch(&request).exit_code,
                            error: None,
                        }
                    }
                    // No launcher, or one that cannot run scripts: a capability gap, shown as such.
                    _ => LastRun {
                        id: id.clone(),
                        exit_code: None,
                        error: Some("scripts.unsupported".into()),
                    },
                };
                CommandRequest::new(RunFinished::ID, Origin::Job)
                    .with_params(serde_json::to_value(result).unwrap_or_default())
            }),
        });
        Ok(())
    }
}

/// `scripts.runFinished`: the job's answer (only a job sends it).
struct RunFinished;

impl Command for RunFinished {
    const ID: &'static str = "scripts.runFinished";
    type Params = LastRun;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta {
            origins: &[Origin::Job],
            ..CommandMeta::basic("scripts.runFinished")
        }
    }
    fn run(ctx: &mut Ctx<'_>, run: LastRun) -> Result<(), CommandError> {
        ctx.slice_mut::<ScriptsState>()?.set_last_run(run);
        Ok(())
    }
}
