//! Applies the intents a screen returned: runs commands, answers folder pickers.

use gx_contracts::Origin;
use gx_kernel::{CommandRequest, Kernel, SessionId};
use gx_screens::{BrowseField, Intent};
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

/// Runs every intent. `pick_folder` answers a folder picker with a path, or `None` when cancelled.
pub fn apply_intents(
    kernel: &mut Kernel,
    intents: Vec<Intent>,
    pick_folder: &mut dyn FnMut() -> Option<String>,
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
                    path: pick_folder(),
                });
                continue;
            }
            // A question for a file to write is the window's own (it answers the dialog that asked, no command runs).
            Intent::SaveFile { .. } => continue,
            Intent::PickFolder { command } => match pick_folder() {
                Some(path) => (command, json!({ "path": path }), None),
                None => {
                    results.push(Applied::PickCancelled);
                    continue;
                }
            },
        };
        // 2. Commands run with origin Ui; a failure is reported, never fatal.
        let mut request = CommandRequest::new(id.clone(), Origin::Ui).with_params(params);
        if let Some(repo) = repo {
            request = request.on_repo(SessionId(repo));
        }
        let error = kernel.dispatch(request).err().map(|e| format!("{e:?}"));
        results.push(Applied::Ran { id, error });
    }
    results
}
