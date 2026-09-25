/**
 * The declarative menu description shared by every platform. A spec says *what* the menu is; the
 * model builder turns it plus a `MenuContext` into a serializable tree, and each shell (native
 * macOS menu, in-window strip) renders that tree. Functions in a spec are pure predicates/labels
 * over the context, so a spec never holds a reference to UI code.
 */
import type { AppCommandArg, AppCommandId } from "../../domain/app-command.js";
import type { HotkeyCommand, HotkeyScope } from "../hotkeys/commands.js";
import type { MenuContext } from "./context.js";

/** System roles: the OS supplies the label, shortcut and behavior (macOS native menu). */
export type MenuRole =
  | "about"
  | "services"
  | "hide"
  | "hideOthers"
  | "unhide"
  | "quit"
  | "undo"
  | "redo"
  | "cut"
  | "copy"
  | "paste"
  | "pasteAndMatchStyle"
  | "delete"
  | "selectAll"
  | "resetZoom"
  | "zoomIn"
  | "zoomOut"
  | "togglefullscreen"
  | "minimize"
  | "zoom"
  | "front"
  | "window"
  | "help"
  | "reload"
  | "toggleDevTools";

export type Predicate = (context: MenuContext) => boolean;
export type Label = string | ((context: MenuContext) => string);

export interface MenuSpecItem {
  readonly id: string;
  readonly label?: Label;
  readonly separator?: true;
  readonly icon?: string;
  readonly command?: AppCommandId;
  readonly args?: readonly AppCommandArg[];
  /** Keymap command whose binding is shown (and, natively, becomes the accelerator). */
  readonly hotkey?: HotkeyCommand;
  readonly hotkeyScope?: HotkeyScope;
  /** Display-only shortcut text for items that are not in the keymap. */
  readonly staticShortcut?: string;
  readonly role?: MenuRole;
  readonly enabled?: Predicate;
  readonly hidden?: Predicate;
  readonly checked?: Predicate;
  readonly itemType?: "checkbox" | "radio";
  readonly children?: readonly MenuSpecItem[];
  readonly dynamic?: "recent" | "favorites";
}

export interface MenuSpecMenu {
  readonly id: string;
  readonly label: string;
  /** A top-level system role (`window`, `help`): the OS appends its own entries (window list, search field). */
  readonly role?: "window" | "help";
  readonly items: readonly MenuSpecItem[];
  readonly hidden?: Predicate;
}

export type MenuSpec = readonly MenuSpecMenu[];

/** Named predicates so specs read like sentences and each rule is tested once. */
export const when = {
  always: (): boolean => true,
  hasRepo: (c: MenuContext): boolean => c.hasRepo,
  noRepo: (c: MenuContext): boolean => !c.hasRepo,
  /** Nothing in progress: the repo is clean (or none is open). */
  canOperate: (c: MenuContext): boolean => c.repoStateKind === undefined || c.repoStateKind === "clean",
  repoAndCanOperate: (c: MenuContext): boolean => c.hasRepo && (c.repoStateKind === "clean"),
  isBisecting: (c: MenuContext): boolean => c.repoStateKind === "bisecting",
  canStartBisect: (c: MenuContext): boolean => c.hasRepo && c.repoStateKind !== "bisecting",
  hasConflicts: (c: MenuContext): boolean => c.hasConflicts,
  /** A merge/rebase/cherry-pick/revert/am is in progress (bisect does not count). */
  inOperation: (c: MenuContext): boolean => c.hasRepo && c.repoStateKind !== undefined && c.repoStateKind !== "clean" && c.repoStateKind !== "bisecting",
  canContinue: (c: MenuContext): boolean => when.inOperation(c) && !c.hasConflicts,
  canSkip: (c: MenuContext): boolean => c.repoStateKind === "rebasing" || c.repoStateKind === "rebasing-interactive" || c.repoStateKind === "applying-mailbox",
  selected: (count: number): Predicate => (c) => c.hasRepo && c.selectedCount === count,
  atLeastOneSelected: (c: MenuContext): boolean => c.hasRepo && c.selectedCount >= 1,
  hasFileSelected: (c: MenuContext): boolean => c.hasRepo && c.hasFileSelected,
  notDetached: (c: MenuContext): boolean => c.hasRepo && !c.isDetached,
  not:
    (predicate: Predicate): Predicate =>
    (c) =>
      !predicate(c),
  all:
    (...predicates: readonly Predicate[]): Predicate =>
    (c) =>
      predicates.every((predicate) => predicate(c)),
  isMac: (c: MenuContext): boolean => c.platform === "mac",
  isDev: (c: MenuContext): boolean => c.isDev,
  canCheckForUpdates: (c: MenuContext): boolean => c.canCheckForUpdates,
} as const;

/** Name of the in-progress operation for labels like "Continue Rebase". */
export function operationName(context: MenuContext): string | undefined {
  switch (context.repoStateKind) {
    case "merging":
      return "Merge";
    case "rebasing":
    case "rebasing-interactive":
      return "Rebase";
    case "cherry-picking":
      return "Cherry Pick";
    case "reverting":
      return "Revert";
    case "applying-mailbox":
      return "Patch";
    default:
      return undefined;
  }
}
