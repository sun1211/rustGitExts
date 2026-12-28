//! The classic in-window menu strip: built from `menu-model` for the current state, drawn with the ui-kit menu widget,
//! and mapped from the chosen item's app command to an [`Intent`] (`$SRC` menu-strip).

use egui::Ui;
use gx_contracts::{AppCommand, AppCommandArg};
use gx_feature_recent::RecentState;
use gx_git_model::PlatformName;
use gx_kernel::ReadView;
use gx_menu_model::{
    build_menu_model, derive_menu_context, flatten_model, windows_menu_spec, BranchesMode, InfoPosition,
    MenuColumns, MenuContextInput, MenuFilterInput, MenuLayoutInput, MenuModelMenu, RecentSource,
};
use gx_ui_kit::widgets::menu::MenuLook;

use crate::Intent;

/// Builds the menus the classic layout shows for the current state.
pub fn build_menus(view: &ReadView<'_>, platform: PlatformName) -> Vec<MenuModelMenu> {
    // 1. A repository is "open" when a session is active; its state comes from the status slice when one exists.
    let session = view.active_session();
    // 2. Recents feed the Start menu lists (favourites separately).
    let recents = view
        .slice::<RecentState>()
        .map(|r| {
            r.recent(15)
                .into_iter()
                .map(|e| RecentSource {
                    path: e.path,
                    is_favorite: e.is_favorite,
                })
                .collect()
        })
        .unwrap_or_default();
    let input = MenuContextInput {
        platform,
        repo_state: None,
        has_repo: session.is_some(),
        is_detached: false,
        selected_count: 0,
        has_file_selected: false,
        filter: MenuFilterInput {
            branches: BranchesMode::All,
            show_reflog: false,
            first_parent_only: false,
        },
        layout: MenuLayoutInput {
            show_left_panel: true,
            show_split_view: true,
            commit_info_position: InfoPosition::Below,
            columns: MenuColumns {
                graph: true,
                author: true,
                date: true,
                id: false,
            },
        },
        recents,
        can_check_for_updates: false,
        is_dev: false,
        is_full_screen: false,
    };
    let context = derive_menu_context(&input);
    // 3. The classic strip uses the Windows/Linux spec on every platform (the mac native bar is a later step).
    build_menu_model(
        windows_menu_spec(),
        &context,
        gx_hotkeys_model::default_hotkeys_for(gx_hotkeys_model::HotkeyPlatform::Other),
    )
}

/// How the in-window menus are drawn: Windows has the roomy look (owner, 2026-12-28), the other systems keep the compact one.
pub fn menu_look(platform: PlatformName) -> MenuLook {
    match platform {
        PlatformName::Windows => MenuLook::Roomy,
        PlatformName::Mac | PlatformName::Linux => MenuLook::Compact,
    }
}

/// Draws the strip and returns the intents of the chosen item.
pub fn menu_bar(ui: &mut Ui, view: &ReadView<'_>, platform: PlatformName, out: &mut Vec<Intent>) {
    let menus = build_menus(view, platform);
    // 1. The widget returns the chosen node id.
    let Some(chosen) = gx_shell::menu_strip::menu_strip(ui, &menus, &|_| None, menu_look(platform)) else {
        return;
    };
    // 2. Find the node and its command, then map it.
    let command = flatten_model(&menus)
        .into_iter()
        .find(|n| n.id == chosen)
        .and_then(|n| n.command.clone());
    if let Some(command) = command {
        out.extend(command_intents(&command, view.active_session().map(|s| s.0)));
    }
}

/// Maps an app command to what the app does. Commands whose dialogs or operations are not ported yet map to nothing.
pub fn command_intents(command: &AppCommand, repo: Option<u64>) -> Vec<Intent> {
    let text_arg = || {
        command
            .args
            .as_ref()
            .and_then(|a| a.first())
            .and_then(|a| match a {
                AppCommandArg::Text(t) => Some(t.clone()),
                _ => None,
            })
    };
    match command.id.as_str() {
        // 1. Leaving the repository goes back to the Dashboard.
        "window.dashboard" | "repo.close" => {
            vec![Intent::run("workspace.clearCurrent", serde_json::Value::Null)]
        }
        // 2. Open asks for a folder; a recent entry carries its path.
        "repo.open" => vec![crate::hotkey_dispatch::open_repository()],
        "repo.openRecent" | "repo.openFavorite" => text_arg()
            .map(|path| vec![Intent::run("workspace.open", serde_json::json!({ "path": path }))])
            .unwrap_or_default(),
        // 3. Refresh reloads history and status.
        "repo.refresh" if repo.is_some() => vec![
            Intent::Run {
                id: "revisions.load".into(),
                params: crate::browse::grid_load_params(),
                repo,
            },
            // Forced: a refresh the person asked for must not answer with a snapshot read under 30 s ago (`getStatus` is `refresh(true)`).
            Intent::Run {
                id: "status.refresh".into(),
                params: serde_json::json!({ "force": true }),
                repo,
            },
        ],
        "app.quit" => vec![Intent::Quit],
        _ => Vec::new(),
    }
}
