//! Bridges the keymap's `HotkeyCommand` ids (stored in users' settings, so they must stay stable) and the menu's app
//! command ids. A key press resolves to a `HotkeyCommand`; running it means running the mapped app command.
//! Ported: $SRC `features/app-menu/hotkey-map.ts`.

use crate::spec::{MenuSpec, MenuSpecItem};
use gx_hotkeys_model::{HotkeyCommand, HotkeyDefinition};
use std::collections::HashSet;

/// The app command a hotkey command runs; `None` for view-local ones (hunk navigation, in-dialog commit).
pub fn hotkey_to_app_command(command: HotkeyCommand) -> Option<&'static str> {
    use HotkeyCommand as C;
    Some(match command {
        C::Refresh => "repo.refresh",
        C::Fetch => "remote.fetch",
        C::Pull => "remote.pull",
        C::Push => "remote.push",
        C::Stash => "stash.save",
        C::PopStash => "stash.pop",
        C::Commit => "changes.commit",
        C::OpenTools | C::OpenSettings => "app.settings",
        C::CheckoutBranch => "branch.checkout",
        C::GoToCommit => "history.goCommit",
        C::GoToCurrentRevision => "history.goHead",
        C::FindInList => "list.find",
        C::CommandLog => "app.commandLog",
        C::OpenRepository => "repo.open",
        C::FileExplorer => "repo.reveal",
        C::NewRepository => "repo.create",
        C::CloneRepository => "repo.clone",
        C::CloseRepository => "repo.close",
        C::ShowDashboard => "window.dashboard",
        C::FilterCommits => "list.focusFilter",
        C::ToggleSidebar => "view.toggleLeftPanel",
        C::ToggleDetails => "view.toggleLowerPane",
        C::OpenTerminal => "repo.openTerminal",
        C::NewBranch => "branch.create",
        C::MergeBranch => "branch.merge",
        C::GoToParent => "history.goParent",
        C::GoToChild => "history.goChild",
        C::CherryPick => "branch.cherryPick",
        C::RevertCommit => "branch.revert",
        C::CheckoutRevision => "branch.checkoutRevision",
        C::CommitCurrent | C::AmendCommit | C::NextHunk | C::PreviousHunk => return None,
    })
}

fn collect_menu_hotkeys(items: &[MenuSpecItem], into: &mut HashSet<HotkeyCommand>) {
    for item in items {
        if let Some(command) = item.hotkey {
            into.insert(command);
        }
        if let Some(children) = &item.children {
            collect_menu_hotkeys(children, into);
        }
    }
}

/// Hotkey commands that appear in a menu with an accelerator: the native menu owns those keys.
pub fn menu_hotkey_commands(spec: &MenuSpec) -> HashSet<HotkeyCommand> {
    let mut commands = HashSet::new();
    for menu in spec {
        collect_menu_hotkeys(&menu.items, &mut commands);
    }
    commands
}

/// True when the native menu already handles this key press: `definition` (an element of `keymap`) is the first
/// binding of a command that has a menu item (extra bindings, like F5 for Refresh, still belong to the page). Without
/// this a key could run its command twice, once from the menu and once from the page.
pub fn is_handled_by_native_menu(
    definition: &HotkeyDefinition,
    keymap: &[HotkeyDefinition],
    menu_commands: &HashSet<HotkeyCommand>,
) -> bool {
    if !menu_commands.contains(&definition.command) {
        return false;
    }
    // 1. The first keymap entry of the same scope + command; identity (not equality) like `first === definition`.
    keymap
        .iter()
        .find(|candidate| candidate.scope == definition.scope && candidate.command == definition.command)
        .is_some_and(|first| std::ptr::eq(first, definition))
}
