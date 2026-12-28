//! Menu strip and toolbar mapping (`$SRC` menu-strip / toolbars, model part).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use gx_contracts::{AppCommand, AppCommandArg};
use gx_git_model::PlatformName;
use gx_kernel::SessionId;
use gx_screens::menu::{build_menus, command_intents, menu_look};
use gx_screens::toolbar::button_intents;
use gx_screens::Intent;
use gx_test_support::TestKernel;
use gx_ui_kit::widgets::menu::MenuLook;

fn cmd(id: &str, arg: Option<&str>) -> AppCommand {
    AppCommand {
        id: id.into(),
        args: arg.map(|a| vec![AppCommandArg::Text(a.into())]),
    }
}

// Requirement (owner, 2026-12-28): only Windows gets the roomy menus; macOS and Linux stay as they are.
#[test]
fn only_windows_has_the_roomy_menus() {
    assert_eq!(menu_look(PlatformName::Windows), MenuLook::Roomy);
    assert_eq!(menu_look(PlatformName::Mac), MenuLook::Compact);
    assert_eq!(menu_look(PlatformName::Linux), MenuLook::Compact);
}

#[test]
fn without_a_repository_only_start_tools_and_help_are_listed() {
    let kernel = TestKernel::builder().build().unwrap();
    let ids: Vec<String> = build_menus(&kernel.kernel.view(), PlatformName::Linux)
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids, ["start", "tools", "help"]);
}

#[test]
fn open_asks_for_a_folder_and_a_recent_entry_opens_its_path() {
    assert_eq!(
        command_intents(&cmd("repo.open", None), None),
        // `app-commands.tsx` `repo.open`: the system picker on macOS, "elsewhere the app's own folder browser".
        vec![if cfg!(target_os = "macos") {
            Intent::PickFolder {
                command: "workspace.open".into(),
            }
        } else {
            Intent::OpenDirectory { locate: false }
        }]
    );
    assert_eq!(
        command_intents(&cmd("repo.openRecent", Some("/w/a")), None),
        vec![Intent::run("workspace.open", serde_json::json!({"path": "/w/a"}))]
    );
    assert!(command_intents(&cmd("repo.openRecent", None), None).is_empty());
}

#[test]
fn dashboard_close_quit_and_refresh_map_to_their_intents() {
    assert_eq!(
        command_intents(&cmd("window.dashboard", None), Some(1)),
        vec![Intent::run("workspace.clearCurrent", serde_json::Value::Null)]
    );
    assert_eq!(
        command_intents(&cmd("repo.close", None), Some(1)),
        vec![Intent::run("workspace.clearCurrent", serde_json::Value::Null)]
    );
    assert_eq!(command_intents(&cmd("app.quit", None), None), vec![Intent::Quit]);
    // Refresh needs a repository.
    assert!(command_intents(&cmd("repo.refresh", None), None).is_empty());
    let refresh = command_intents(&cmd("repo.refresh", None), Some(7));
    assert_eq!(refresh.len(), 2);
    assert!(matches!(&refresh[0], Intent::Run { id, repo: Some(7), .. } if id == "revisions.load"));
    assert!(matches!(&refresh[1], Intent::Run { id, repo: Some(7), .. } if id == "status.refresh"));
    // Spec (`getStatus` in `service-map.ts`: `status.refresh(true)`): a refresh the person asked for is forced, so a file that appeared
    // less than 30 s after the last read is not hidden by the cached snapshot. The classic toolbar's button is the same.
    let forced = serde_json::json!({ "force": true });
    assert!(matches!(&refresh[1], Intent::Run { params, .. } if *params == forced));
    let button = button_intents("toolbar-refresh", SessionId(3), Some("main"));
    assert!(
        matches!(&button[1], Intent::Run { id, params, .. } if id == "status.refresh" && *params == forced)
    );
}

#[test]
fn toolbar_pull_and_push_target_origin_and_the_current_branch() {
    let pull = button_intents("toolbar-pull", SessionId(3), Some("main"));
    assert_eq!(
        pull,
        vec![Intent::Run {
            id: "remote.pull".into(),
            params: serde_json::json!({"remote": "origin"}),
            repo: Some(3)
        }]
    );
    let push = button_intents("toolbar-push", SessionId(3), Some("dev"));
    assert!(matches!(&push[0], Intent::Run { params, .. } if params["fromBranch"] == "dev"));
    // Unknown branch falls back to HEAD.
    let push = button_intents("toolbar-push", SessionId(3), None);
    assert!(matches!(&push[0], Intent::Run { params, .. } if params["fromBranch"] == "HEAD"));
    assert!(button_intents("toolbar-commit", SessionId(3), None).is_empty());
}
