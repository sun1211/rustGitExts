//! The browse toolbar (`$SRC` toolbar-*): refresh, branch label, pull, push, commit, search, settings, Dashboard.

use egui::Ui;
use gx_feature_status::StatusState;
use gx_kernel::{ReadView, SessionId};
use gx_ui_kit::widgets::controls::{button, ButtonSpec, ButtonVariant};

use crate::Intent;

/// The toolbar buttons in display order: (test id, label, hover title).
const BUTTONS: [(&str, &str, &str); 6] = [
    ("toolbar-refresh", "Refresh", "Reload history and status"),
    ("toolbar-pull", "Pull", "Pull from origin"),
    ("toolbar-push", "Push", "Push the current branch to origin"),
    ("toolbar-commit", "Commit", "Commit the staged changes"),
    ("toolbar-search", "Search", "Find a commit"),
    ("toolbar-settings", "Settings", "Open the settings"),
];

/// Maps a toolbar test id to the intents it triggers; commands whose dialog is not ported yet give none.
pub fn button_intents(test_id: &str, session: SessionId, branch: Option<&str>) -> Vec<Intent> {
    let on_repo = |id: &str, params: serde_json::Value| Intent::Run {
        id: id.to_owned(),
        params,
        repo: Some(session.0),
    };
    match test_id {
        // 1. Refresh reloads the grid and the status.
        "toolbar-refresh" => vec![
            on_repo("revisions.load", crate::browse::grid_load_params()),
            // Forced: a refresh the person asked for must not answer with a snapshot read under 30 s ago (`getStatus` is `refresh(true)`).
            on_repo("status.refresh", serde_json::json!({ "force": true })),
        ],
        // 2. Pull and push use the default remote; push sends the checked-out branch (HEAD when unknown).
        "toolbar-pull" => vec![on_repo("remote.pull", serde_json::json!({ "remote": "origin" }))],
        "toolbar-push" => vec![on_repo(
            "remote.push",
            serde_json::json!({ "remote": "origin", "fromBranch": branch.unwrap_or("HEAD") }),
        )],
        // 3. The rest open dialogs that arrive with P6.
        _ => Vec::new(),
    }
}

/// Draws the toolbar of `session`.
pub fn toolbar(ui: &mut Ui, view: &ReadView<'_>, session: SessionId, out: &mut Vec<Intent>) {
    // 1. The branch shown is the status slice's, when it was read.
    let branch = view
        .session::<StatusState>(session)
        .and_then(|s| s.branch().map(str::to_owned));
    ui.horizontal(|ui| {
        // 2. Dashboard first, then the operations.
        if button(
            ui,
            &ButtonSpec {
                label: Some("Dashboard"),
                test_id: Some("toolbar-dashboard"),
                ..Default::default()
            },
        ) {
            out.push(Intent::run("workspace.clearCurrent", serde_json::Value::Null));
        }
        let branch_label = branch.clone().unwrap_or_else(|| "(no branch)".into());
        let _ = button(
            ui,
            &ButtonSpec {
                label: Some(&branch_label),
                test_id: Some("toolbar-branch"),
                variant: ButtonVariant::Flat,
                ..Default::default()
            },
        );
        for (id, label, title) in BUTTONS {
            if button(
                ui,
                &ButtonSpec {
                    label: Some(label),
                    title: Some(title),
                    test_id: Some(id),
                    ..Default::default()
                },
            ) {
                out.extend(button_intents(id, session, branch.as_deref()));
            }
        }
    });
}
