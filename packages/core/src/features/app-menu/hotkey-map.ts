/**
 * Bridges the keymap's `HotkeyCommand` ids (stored in users' settings, so they must stay stable)
 * and the menu's `AppCommandId`s. A key press resolves to a `HotkeyCommand`; running it means
 * running the mapped app command.
 */
import type { AppCommandId } from "../../domain/app-command.js";
import type { HotkeyCommand } from "../hotkeys/commands.js";

const HOTKEY_TO_APP_COMMAND: Readonly<Partial<Record<HotkeyCommand, AppCommandId>>> = {
  refresh: "repo.refresh",
  fetch: "remote.fetch",
  pull: "remote.pull",
  push: "remote.push",
  stash: "stash.save",
  popStash: "stash.pop",
  commit: "changes.commit",
  openTools: "app.settings",
  openSettings: "app.settings",
  checkoutBranch: "branch.checkout",
  goToCommit: "history.goCommit",
  goToCurrentRevision: "history.goHead",
  findInList: "list.find",
  commandLog: "app.commandLog",
  openRepository: "repo.open",
  fileExplorer: "repo.reveal",
  newRepository: "repo.create",
  cloneRepository: "repo.clone",
  closeRepository: "repo.close",
  showDashboard: "window.dashboard",
  filterCommits: "list.focusFilter",
  toggleSidebar: "view.toggleLeftPanel",
  toggleDetails: "view.toggleLowerPane",
  openTerminal: "repo.openTerminal",
  newBranch: "branch.create",
  mergeBranch: "branch.merge",
  goToParent: "history.goParent",
  goToChild: "history.goChild",
  cherryPick: "branch.cherryPick",
  revertCommit: "branch.revert",
  checkoutRevision: "branch.checkoutRevision",
};

/** The app command a hotkey command runs; `undefined` for view-local ones (hunk navigation, in-dialog commit). */
export function hotkeyToAppCommand(command: HotkeyCommand): AppCommandId | undefined {
  return HOTKEY_TO_APP_COMMAND[command];
}

import type { HotkeyDefinition } from "../hotkeys/keymap.js";
import type { MenuSpec, MenuSpecItem } from "./spec.js";

function collectMenuHotkeys(items: readonly MenuSpecItem[], into: Set<HotkeyCommand>): void {
  for (const item of items) {
    if (item.hotkey !== undefined) {
      into.add(item.hotkey);
    }
    if (item.children !== undefined) {
      collectMenuHotkeys(item.children, into);
    }
  }
}

/** Hotkey commands that appear in a menu with an accelerator: the native menu owns those keys. */
export function menuHotkeyCommands(spec: MenuSpec): ReadonlySet<HotkeyCommand> {
  const commands = new Set<HotkeyCommand>();
  for (const menu of spec) {
    collectMenuHotkeys(menu.items, commands);
  }
  return commands;
}

/**
 * True when the native menu already handles this key press: the definition is the first binding of
 * a command that has a menu item (extra bindings, like F5 for Refresh, still belong to the page).
 * Without this a key could run its command twice, once from the menu and once from the page.
 */
export function isHandledByNativeMenu(definition: HotkeyDefinition, keymap: readonly HotkeyDefinition[], menuCommands: ReadonlySet<HotkeyCommand>): boolean {
  if (!menuCommands.has(definition.command)) {
    return false;
  }
  const first = keymap.find((candidate) => candidate.scope === definition.scope && candidate.command === definition.command);
  return first === definition;
}
