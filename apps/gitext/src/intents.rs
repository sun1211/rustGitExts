//! Applies the intents a screen returned: runs commands, answers folder pickers.

use gx_contracts::{Origin, RepoSessionInfo};
use gx_feature_scripts::{hooks_for, ScriptsState};
use gx_kernel::{CommandRequest, Kernel, SessionId};
use gx_screens::{BrowseField, Intent};
use gx_scripts_model::ScriptContext;
use serde_json::json;

/// What happened to one intent (kept for banners and tests).
#[derive(Debug, PartialEq)]
pub enum Applied {
    /// The command ran; its error text when it failed.
    Ran { id: String, error: Option<String> },
    /// The user cancelled the folder picker (or none is available).
    PickCancelled,
    /// A dialog's Browse button asked for a folder: the one chosen, or `None` when the picker was cancelled (or none is available).
    Browsed {
        field: BrowseField,
        path: Option<String>,
    },
    /// The user chose Exit.
    Quit,
}

/// Runs every intent. `pick` answers a picker with a path, or `None` when cancelled; it is told which box asks (`None` for a command's
/// own folder), so that it can offer files where a file is wanted.
pub fn apply_intents(
    kernel: &mut Kernel,
    intents: Vec<Intent>,
    pick: &mut dyn FnMut(Option<BrowseField>) -> Option<String>,
) -> Vec<Applied> {
    let mut results = Vec::new();
    for intent in intents {
        // 1. A folder picker first asks the user, then runs the command with the chosen path.
        let (id, params, repo) = match intent {
            Intent::Run { id, params, repo } => (id, params, repo),
            Intent::Quit => {
                results.push(Applied::Quit);
                continue;
            }
            // A dialog's Browse button: no command runs, the answer goes back to the dialog.
            Intent::Browse { field } => {
                results.push(Applied::Browsed {
                    field,
                    path: pick(Some(field)),
                });
                continue;
            }
            // A question for a file to write is the window's own (it answers the dialog that asked, no command runs).
            Intent::SaveFile { .. } => continue,
            // The window's own dialog; it runs `workspace.open` when it closes.
            Intent::OpenDirectory { .. } => continue,
            Intent::PickFolder { command } => match pick(None) {
                Some(path) => (command, json!({ "path": path }), None),
                None => {
                    results.push(Applied::PickCancelled);
                    continue;
                }
            },
        };
        // 2. The scripts bound to the operation ride along with it (`hooks`); the operation runs them.
        let params = with_scripts(kernel, &id, params, repo);
        // 3. Commands run with origin Ui; a failure is reported, never fatal.
        let mut request = CommandRequest::new(id.clone(), Origin::Ui).with_params(params);
        if let Some(repo) = repo {
            request = request.on_repo(SessionId(repo));
        }
        let error = kernel.dispatch(request).err().map(|e| format!("{e:?}"));
        results.push(Applied::Ran { id, error });
    }
    results
}

/// `params` plus the hooks of the enabled scripts bound to `command`'s events, in the folder of the repository it runs on.
fn with_scripts(
    kernel: &Kernel,
    command: &str,
    mut params: serde_json::Value,
    repo: Option<u64>,
) -> serde_json::Value {
    let view = kernel.view();
    let Some(scripts) = view.slice::<ScriptsState>() else {
        return params;
    };
    let Some(session) = repo.map(SessionId).or_else(|| view.active_session()) else {
        return params;
    };
    let Some(info) = view.session::<RepoSessionInfo>(session) else {
        return params;
    };
    let context = ScriptContext {
        working_dir: info.working_dir.clone(),
        repo_name: std::path::Path::new(&info.working_dir)
            .file_name()
            .map(|part| part.to_string_lossy().into_owned())
            .unwrap_or_default(),
        ..ScriptContext::default()
    };
    if let Some(hooks) = hooks_for(scripts.scripts(), command, &params, &context) {
        if let Some(object) = params.as_object_mut() {
            // Plain strings, bools and lists always have a JSON form.
            object.insert("hooks".into(), serde_json::to_value(hooks).unwrap_or_default());
        }
    }
    params
}
