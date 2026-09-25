/** Default keymaps and binding-matching logic (architect §4.3 `features/hotkeys`). `mod` = Cmd on macOS, Ctrl elsewhere — the same convention the original's `Mod` uses. */
import type { HotkeyCommand, HotkeyScope } from "./commands.js";

export interface HotkeyBinding {
  readonly key: string;
  readonly mod?: boolean;
  readonly shift?: boolean;
  readonly alt?: boolean;
  /**
   * Fire even while a text field has focus. Off by default: a modified key inside a text box
   * usually means text editing (e.g. Cmd+Down = end of text), never an app command.
   */
  readonly allowInTextFields?: boolean;
}

export interface HotkeyDefinition {
  readonly scope: HotkeyScope;
  readonly command: HotkeyCommand;
  readonly binding: HotkeyBinding;
}

/** A minimal `KeyboardEvent`-shaped input — real `KeyboardEvent`s satisfy this structurally. */
export interface KeyInput {
  readonly key: string;
  readonly ctrlKey: boolean;
  readonly metaKey: boolean;
  readonly shiftKey: boolean;
  readonly altKey: boolean;
}

export type HotkeyPlatform = "mac" | "other";

/**
 * The default keymap for Windows/Linux, following the original's browse-window bindings where they
 * are portable: F5 refresh, Ctrl+Down pull, Ctrl+Up push, Ctrl+G go to commit, F12 command log, …
 * `mod` is Ctrl here. (Go to current revision and Checkout revision moved to Ctrl+Shift+H / K: they
 * used to share Ctrl+Shift+C / Ctrl+Shift+O with Cherry pick / File Explorer.)
 */
export const DEFAULT_HOTKEYS: readonly HotkeyDefinition[] = [
  { scope: "Browse", command: "refresh", binding: { key: "F5" } },
  { scope: "Browse", command: "fetch", binding: { key: "F", mod: true, shift: true } },
  { scope: "Browse", command: "pull", binding: { key: "ArrowDown", mod: true } },
  { scope: "Browse", command: "push", binding: { key: "ArrowUp", mod: true } },
  { scope: "Browse", command: "checkoutBranch", binding: { key: ".", mod: true } },
  { scope: "Browse", command: "goToCommit", binding: { key: "G", mod: true } },
  { scope: "Browse", command: "goToCurrentRevision", binding: { key: "H", mod: true, shift: true } },
  { scope: "Browse", command: "findInList", binding: { key: "F", mod: true } },
  { scope: "Browse", command: "commandLog", binding: { key: "F12" } },
  { scope: "Browse", command: "openRepository", binding: { key: "O", mod: true } },
  { scope: "Browse", command: "fileExplorer", binding: { key: "O", mod: true, shift: true } },
  { scope: "Browse", command: "stash", binding: { key: "S", mod: true, shift: true } },
  { scope: "Browse", command: "commit", binding: { key: "Enter", mod: true, allowInTextFields: true } },
  { scope: "Browse", command: "openTools", binding: { key: "T", mod: true, shift: true } },
  { scope: "Browse", command: "openSettings", binding: { key: ",", mod: true } },
  { scope: "RevisionGrid", command: "cherryPick", binding: { key: "C", mod: true, shift: true } },
  { scope: "RevisionGrid", command: "revertCommit", binding: { key: "R", mod: true, shift: true } },
  { scope: "RevisionGrid", command: "checkoutRevision", binding: { key: "K", mod: true, shift: true } },
  { scope: "Commit", command: "commitCurrent", binding: { key: "Enter", mod: true, allowInTextFields: true } },
  { scope: "Commit", command: "amendCommit", binding: { key: "Enter", mod: true, shift: true, allowInTextFields: true } },
  { scope: "FileViewer", command: "nextHunk", binding: { key: "ArrowDown", alt: true } },
  { scope: "FileViewer", command: "previousHunk", binding: { key: "ArrowUp", alt: true } },
];

/**
 * The macOS defaults (menu-spec.md §5). Native menu accelerators fire even inside text fields, so
 * none of these has a text-editing meaning (⌘↑/↓, ⌘., ⌘Z … are avoided; see `isReservedMacBinding`).
 * F5 stays as a second Refresh binding so muscle memory from other platforms keeps working.
 */
export const DEFAULT_HOTKEYS_MAC: readonly HotkeyDefinition[] = [
  { scope: "Browse", command: "refresh", binding: { key: "R", mod: true } },
  { scope: "Browse", command: "refresh", binding: { key: "F5" } },
  { scope: "Browse", command: "newRepository", binding: { key: "N", mod: true } },
  { scope: "Browse", command: "cloneRepository", binding: { key: "N", mod: true, alt: true } },
  { scope: "Browse", command: "openRepository", binding: { key: "O", mod: true } },
  { scope: "Browse", command: "closeRepository", binding: { key: "W", mod: true } },
  { scope: "Browse", command: "showDashboard", binding: { key: "D", mod: true, shift: true } },
  { scope: "Browse", command: "openSettings", binding: { key: ",", mod: true } },
  { scope: "Browse", command: "commit", binding: { key: "C", mod: true, alt: true } },
  { scope: "Browse", command: "stash", binding: { key: "S", mod: true, shift: true } },
  { scope: "Browse", command: "fetch", binding: { key: "F", mod: true, shift: true } },
  { scope: "Browse", command: "pull", binding: { key: "ArrowDown", mod: true, alt: true } },
  { scope: "Browse", command: "push", binding: { key: "ArrowUp", mod: true, alt: true } },
  { scope: "Browse", command: "newBranch", binding: { key: "B", mod: true, shift: true } },
  { scope: "Browse", command: "checkoutBranch", binding: { key: "B", mod: true, alt: true } },
  { scope: "Browse", command: "mergeBranch", binding: { key: "M", mod: true, alt: true } },
  { scope: "Browse", command: "goToCurrentRevision", binding: { key: "H", mod: true, shift: true } },
  { scope: "Browse", command: "goToCommit", binding: { key: "G", mod: true, shift: true } },
  { scope: "Browse", command: "goToParent", binding: { key: "[", mod: true } },
  { scope: "Browse", command: "goToChild", binding: { key: "]", mod: true } },
  { scope: "Browse", command: "findInList", binding: { key: "F", mod: true } },
  { scope: "Browse", command: "filterCommits", binding: { key: "F", mod: true, alt: true } },
  { scope: "Browse", command: "toggleSidebar", binding: { key: "S", mod: true, alt: true } },
  { scope: "Browse", command: "toggleDetails", binding: { key: "J", mod: true, alt: true } },
  { scope: "Browse", command: "fileExplorer", binding: { key: "R", mod: true, alt: true } },
  { scope: "Browse", command: "openTerminal", binding: { key: "T", mod: true, alt: true } },
  { scope: "Browse", command: "commandLog", binding: { key: "L", mod: true, alt: true } },
  { scope: "RevisionGrid", command: "cherryPick", binding: { key: "C", mod: true, shift: true } },
  { scope: "RevisionGrid", command: "revertCommit", binding: { key: "R", mod: true, shift: true } },
  { scope: "RevisionGrid", command: "checkoutRevision", binding: { key: "K", mod: true, shift: true } },
  { scope: "Commit", command: "commitCurrent", binding: { key: "Enter", mod: true, allowInTextFields: true } },
  { scope: "Commit", command: "amendCommit", binding: { key: "Enter", mod: true, shift: true, allowInTextFields: true } },
  { scope: "FileViewer", command: "nextHunk", binding: { key: "ArrowDown", alt: true } },
  { scope: "FileViewer", command: "previousHunk", binding: { key: "ArrowUp", alt: true } },
];

/** The default keymap for `platform`. */
export function defaultHotkeysFor(platform: HotkeyPlatform): readonly HotkeyDefinition[] {
  return platform === "mac" ? DEFAULT_HOTKEYS_MAC : DEFAULT_HOTKEYS;
}

function isModPressed(event: KeyInput, platform: HotkeyPlatform): boolean {
  return platform === "mac" ? event.metaKey : event.ctrlKey;
}

/** True when `event` (on `platform`) satisfies `binding` — every modifier flag must match exactly, not just be a superset. */
export function matchesBinding(event: KeyInput, binding: HotkeyBinding, platform: HotkeyPlatform): boolean {
  if (event.key.toUpperCase() !== binding.key.toUpperCase()) {
    return false;
  }
  const wantsMod = binding.mod === true;
  const wantsShift = binding.shift === true;
  const wantsAlt = binding.alt === true;
  return isModPressed(event, platform) === wantsMod && event.shiftKey === wantsShift && event.altKey === wantsAlt;
}

/** Finds the definition bound to `event` within `scope`, or `undefined` if nothing matches. `keymap` overrides `DEFAULT_HOTKEYS` by (scope, command). */
export function resolveHotkeyDefinition(event: KeyInput, scope: HotkeyScope, platform: HotkeyPlatform, keymap: readonly HotkeyDefinition[] = DEFAULT_HOTKEYS): HotkeyDefinition | undefined {
  return keymap.filter((def) => def.scope === scope).find((def) => matchesBinding(event, def.binding, platform));
}

/** Finds the command bound to `event` within `scope`, or `undefined` if nothing matches. */
export function resolveHotkey(event: KeyInput, scope: HotkeyScope, platform: HotkeyPlatform, keymap: readonly HotkeyDefinition[] = DEFAULT_HOTKEYS): HotkeyCommand | undefined {
  return resolveHotkeyDefinition(event, scope, platform, keymap)?.command;
}

function bindingKey(binding: HotkeyBinding): string {
  return `${binding.key.toUpperCase()}|${binding.mod === true}|${binding.shift === true}|${binding.alt === true}`;
}

/** Bindings must be unique within a scope (architect §4.3: "uniqueness"). Returns the (scope, command) pairs that collide with another entry in the same scope. */
export function findKeymapConflicts(keymap: readonly HotkeyDefinition[]): readonly HotkeyDefinition[] {
  const seenByScope = new Map<HotkeyScope, Map<string, HotkeyDefinition>>();
  const conflicts: HotkeyDefinition[] = [];
  for (const def of keymap) {
    const seen = seenByScope.get(def.scope) ?? new Map<string, HotkeyDefinition>();
    seenByScope.set(def.scope, seen);
    const key = bindingKey(def.binding);
    const existing = seen.get(key);
    if (existing !== undefined && existing.command !== def.command) {
      conflicts.push(existing, def);
    } else if (existing === undefined) {
      seen.set(key, def);
    }
  }
  return conflicts;
}

/**
 * Scopes whose commands can be triggered at the same moment: Browse is always active under the
 * others, and RevisionGrid/Commit/FileViewer are only active in their own window. So a binding
 * reused between two of the narrow scopes is fine, but one shared with Browse is a real collision.
 */
export function findCrossScopeConflicts(keymap: readonly HotkeyDefinition[]): readonly HotkeyDefinition[] {
  const conflicts: HotkeyDefinition[] = [];
  for (const def of keymap) {
    if (def.scope !== "RevisionGrid") {
      continue;
    }
    const clash = keymap.find((other) => other.scope === "Browse" && bindingKey(other.binding) === bindingKey(def.binding));
    if (clash !== undefined) {
      conflicts.push(clash, def);
    }
  }
  return conflicts;
}

/** Replaces the binding for one (scope, command), keeping every other entry (including user overrides already applied). */
export function setHotkeyBinding(keymap: readonly HotkeyDefinition[], scope: HotkeyScope, command: HotkeyCommand, binding: HotkeyBinding): readonly HotkeyDefinition[] {
  const next = keymap.filter((def) => !(def.scope === scope && def.command === command));
  next.push({ scope, command, binding });
  return next;
}

/** Applies user overrides on top of `defaults`: an override replaces every default entry for the same (scope, command). */
export function mergeKeymap(defaults: readonly HotkeyDefinition[], overrides: readonly HotkeyDefinition[]): readonly HotkeyDefinition[] {
  const overridden = new Set(overrides.map((def) => `${def.scope}|${def.command}`));
  return [...defaults.filter((def) => !overridden.has(`${def.scope}|${def.command}`)), ...overrides];
}

/** The first binding for `command` in `scope`, used for menu accelerators and tooltips. */
export function findBinding(keymap: readonly HotkeyDefinition[], scope: HotkeyScope, command: HotkeyCommand): HotkeyBinding | undefined {
  return keymap.find((def) => def.scope === scope && def.command === command)?.binding;
}

const MAC_KEY_GLYPHS: Readonly<Record<string, string>> = {
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  Enter: "⏎",
  Escape: "⎋",
  Backspace: "⌫",
  Delete: "⌦",
  Tab: "⇥",
  " ": "Space",
};

const OTHER_KEY_NAMES: Readonly<Record<string, string>> = {
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  " ": "Space",
};

/**
 * Display text for a binding: `⇧⌘G` on macOS (Apple's modifier order ⌃⌥⇧⌘, no separators) and
 * `Ctrl+Shift+G` elsewhere. Used by menus, tooltips and the Hotkeys settings page.
 */
export function formatBinding(binding: HotkeyBinding, platform: HotkeyPlatform): string {
  if (platform === "mac") {
    const key = MAC_KEY_GLYPHS[binding.key] ?? binding.key.toUpperCase();
    return `${binding.alt === true ? "⌥" : ""}${binding.shift === true ? "⇧" : ""}${binding.mod === true ? "⌘" : ""}${key}`;
  }
  const parts = [binding.mod === true ? "Ctrl" : undefined, binding.alt === true ? "Alt" : undefined, binding.shift === true ? "Shift" : undefined].filter((part): part is string => part !== undefined);
  const key = OTHER_KEY_NAMES[binding.key] ?? (binding.key.length === 1 ? binding.key.toUpperCase() : binding.key);
  return [...parts, key].join("+");
}

/** Electron accelerator string (`Shift+CommandOrControl+G`) for a binding, or `undefined` when Electron cannot express the key. */
export function toElectronAccelerator(binding: HotkeyBinding): string | undefined {
  const keyNames: Readonly<Record<string, string>> = { ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right", Enter: "Return", " ": "Space", Escape: "Escape", Backspace: "Backspace", Delete: "Delete", Tab: "Tab" };
  const key = keyNames[binding.key] ?? (/^F\d{1,2}$/i.test(binding.key) ? binding.key.toUpperCase() : binding.key.length === 1 ? binding.key.toUpperCase() : undefined);
  if (key === undefined) {
    return undefined;
  }
  return [binding.mod === true ? "CommandOrControl" : undefined, binding.alt === true ? "Alt" : undefined, binding.shift === true ? "Shift" : undefined, key].filter((part): part is string => part !== undefined).join("+");
}

/**
 * True for macOS bindings that already mean something system-wide or while editing text; a native
 * menu accelerator on them would steal the key from text fields or from the OS.
 */
export function isReservedMacBinding(binding: HotkeyBinding): boolean {
  const key = binding.key.toUpperCase();
  const mod = binding.mod === true;
  const shift = binding.shift === true;
  const alt = binding.alt === true;
  if (["A", "C", "V", "X"].includes(key)) {
    // ⌘A/⌘C/⌘V/⌘X (and ⌥⌘V paste-and-match-style) are text editing
    return mod && !shift && (!alt || key === "V");
  }
  if (key === "Z") {
    return mod && !alt;
  }
  if (key === "H") {
    return mod && !shift;
  }
  if (key === "M") {
    return mod && !shift && !alt;
  }
  if (key === "Q") {
    return mod && !alt;
  }
  if (["ARROWUP", "ARROWDOWN", "ARROWLEFT", "ARROWRIGHT"].includes(key)) {
    // Arrow keys move the caret or scroll: only ⌥⌘+arrow is free
    return !(mod && alt);
  }
  if (["BACKSPACE", "DELETE"].includes(key)) {
    return mod || alt;
  }
  if (key === "." || key === "`") {
    return mod && !shift && !alt;
  }
  if (key === " " || key === "TAB") {
    return mod || binding.key === " ";
  }
  return false;
}
