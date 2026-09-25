/** Default keymaps and binding-matching logic (architect §4.3 `features/hotkeys`). `mod` = Cmd on macOS, Ctrl elsewhere — the same convention the original's `Mod` uses. */
import type { HotkeyCommand, HotkeyScope } from "./commands.js";

export interface HotkeyBinding {
  readonly key: string;
  readonly mod?: boolean;
  readonly shift?: boolean;
  readonly alt?: boolean;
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
 * The default keymap, following the original's browse-window bindings where they are portable:
 * F5 refresh, Ctrl/Cmd+Down pull, Ctrl/Cmd+Up push, Ctrl/Cmd+G go to commit, F12 command log, …
 * `mod` is Cmd on macOS and Ctrl elsewhere.
 */
export const DEFAULT_HOTKEYS: readonly HotkeyDefinition[] = [
  { scope: "Browse", command: "refresh", binding: { key: "F5" } },
  { scope: "Browse", command: "fetch", binding: { key: "F", mod: true, shift: true } },
  { scope: "Browse", command: "pull", binding: { key: "ArrowDown", mod: true } },
  { scope: "Browse", command: "push", binding: { key: "ArrowUp", mod: true } },
  { scope: "Browse", command: "checkoutBranch", binding: { key: ".", mod: true } },
  { scope: "Browse", command: "goToCommit", binding: { key: "G", mod: true } },
  { scope: "Browse", command: "goToCurrentRevision", binding: { key: "C", mod: true, shift: true } },
  { scope: "Browse", command: "findInList", binding: { key: "F", mod: true } },
  { scope: "Browse", command: "commandLog", binding: { key: "F12" } },
  { scope: "Browse", command: "openRepository", binding: { key: "O", mod: true } },
  { scope: "Browse", command: "fileExplorer", binding: { key: "O", mod: true, shift: true } },
  { scope: "Browse", command: "stash", binding: { key: "S", mod: true, shift: true } },
  { scope: "Browse", command: "commit", binding: { key: "Enter", mod: true } },
  { scope: "Browse", command: "openTools", binding: { key: "T", mod: true, shift: true } },
  { scope: "Browse", command: "openSettings", binding: { key: ",", mod: true } },
  { scope: "RevisionGrid", command: "cherryPick", binding: { key: "C", mod: true, shift: true } },
  { scope: "RevisionGrid", command: "revertCommit", binding: { key: "R", mod: true, shift: true } },
  { scope: "RevisionGrid", command: "checkoutRevision", binding: { key: "O", mod: true, shift: true } },
  { scope: "Commit", command: "commitCurrent", binding: { key: "Enter", mod: true } },
  { scope: "Commit", command: "amendCommit", binding: { key: "Enter", mod: true, shift: true } },
  { scope: "FileViewer", command: "nextHunk", binding: { key: "ArrowDown", alt: true } },
  { scope: "FileViewer", command: "previousHunk", binding: { key: "ArrowUp", alt: true } },
];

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

/** Finds the command bound to `event` within `scope`, or `undefined` if nothing matches. `keymap` overrides `DEFAULT_HOTKEYS` by (scope, command). */
export function resolveHotkey(event: KeyInput, scope: HotkeyScope, platform: HotkeyPlatform, keymap: readonly HotkeyDefinition[] = DEFAULT_HOTKEYS): HotkeyCommand | undefined {
  const scoped = keymap.filter((def) => def.scope === scope);
  const match = scoped.find((def) => matchesBinding(event, def.binding, platform));
  return match?.command;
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
    if (existing !== undefined) {
      conflicts.push(existing, def);
    } else {
      seen.set(key, def);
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
