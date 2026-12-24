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
    // Anything the window asks marks the current tab as in use, so it is not released as idle (`main/index.ts` `onWindowRequest`).
    // A kernel without the workspace feature has no tabs to release: the refusal is of no consequence.
    if !intents.is_empty() {
        let _ = kernel.dispatch(CommandRequest::new("workspace.activity", Origin::Ui));
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use gx_feature_workspace::{WorkspaceFeature, WorkspaceState, IDLE_RELEASE_MS};
    use gx_test_support::{TempRepo, TestKernel};

    // Spec (`$SRC` `main/index.ts`: "Every request the window sends marks the current tab as in use").
    #[test]
    fn a_request_of_the_window_keeps_the_current_tab_from_going_idle() {
        let repo = TempRepo::new().unwrap();
        repo.commit_file("a.txt", "one\n", "First").unwrap();
        let mut k = TestKernel::builder().feature(WorkspaceFeature).build().unwrap();
        k.run("workspace.open", json!({ "path": repo.path().to_string_lossy() }))
            .unwrap();
        let id = k.kernel.view().active_session().unwrap();
        let released = |k: &TestKernel| k.kernel.view().slice::<WorkspaceState>().unwrap().is_released(id);
        let mut no_picker = |_: Option<BrowseField>| None;
        // Each request starts the five minutes again; a frame with nothing to ask does not.
        for _ in 0..3 {
            k.clock.advance(IDLE_RELEASE_MS - 1_000);
            k.settle();
            apply_intents(
                &mut k.kernel,
                vec![Intent::run("status.checkNow", serde_json::Value::Null)],
                &mut no_picker,
            );
            k.settle();
        }
        assert!(!released(&k));
        for _ in 0..3 {
            k.clock.advance(IDLE_RELEASE_MS / 2);
            apply_intents(&mut k.kernel, Vec::new(), &mut no_picker);
            k.settle();
        }
        assert!(released(&k));
    }
}
