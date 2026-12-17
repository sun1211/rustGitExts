/**
 * Exports `$SRC` hotkey results to `fixtures/hotkeys/cases.json` (P2-04).
 * Run from `packages/core`:  pnpm exec vite-node ../../fixtures/hotkeys/export.ts
 * `keymaps`: both default keymaps; `bindings`: many bindings x (formatBinding both platforms, toElectronAccelerator,
 * isReservedMacBinding); `resolves`: key events x scopes x platforms x keymaps; `conflicts`: conflict finders and
 * merge/set over mutated keymaps; `stored`: decodeStored text -> what the service kept (filtered like its constructor).
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { COMMANDS_BY_SCOPE, HOTKEY_SCOPES } from "../../packages/core/src/features/hotkeys/commands.js";
import {
  DEFAULT_HOTKEYS,
  DEFAULT_HOTKEYS_MAC,
  findBinding,
  findCrossScopeConflicts,
  findKeymapConflicts,
  formatBinding,
  isReservedMacBinding,
  matchesBinding,
  mergeKeymap,
  resolveHotkey,
  setHotkeyBinding,
  toElectronAccelerator,
  type HotkeyBinding,
  type HotkeyDefinition,
  type KeyInput,
} from "../../packages/core/src/features/hotkeys/keymap.js";
import { HotkeyService } from "../../packages/core/src/services/hotkey-service.js";

const here = dirname(fileURLToPath(import.meta.url));

function prng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const random = prng(4242);
const int = (n: number): number => Math.floor(random() * n);
const pick = <T>(items: readonly T[]): T => items[int(items.length)] as T;

const KEYS = ["A", "a", "C", "c", "V", "x", "Z", "z", "H", "M", "Q", "G", "g", "F", "S", "R", "K", "T", "O", "B", "J", "N", "D", "W", "L", ".", "`", ",", "[", "]", "/", "-", "=", " ", "Tab", "Enter", "Escape", "Backspace", "Delete", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "F1", "F5", "f5", "F12", "f9", "F123", "FF", "F", "Dead", "Home", "ß", "é", "ǆ", "😀", "ab", "", "Return"];
const MODS = [0, 1, 2, 3, 4, 5, 6, 7];
const bindings: HotkeyBinding[] = KEYS.flatMap((key) =>
  MODS.map((bits): HotkeyBinding => {
    const binding: { key: string; mod?: boolean; shift?: boolean; alt?: boolean } = { key };
    if ((bits & 1) !== 0) binding.mod = true;
    if ((bits & 2) !== 0) binding.shift = true;
    if ((bits & 4) !== 0) binding.alt = true;
    return binding;
  }),
);
const bindingResults = bindings.map((binding) => ({
  binding,
  mac: formatBinding(binding, "mac"),
  other: formatBinding(binding, "other"),
  electron: toElectronAccelerator(binding) ?? null,
  reserved: isReservedMacBinding(binding),
}));

const keymaps = { other: DEFAULT_HOTKEYS, mac: DEFAULT_HOTKEYS_MAC };
const events: KeyInput[] = [];
for (const key of KEYS) {
  for (let bits = 0; bits < 16; bits += 1) {
    events.push({ key, ctrlKey: (bits & 1) !== 0, metaKey: (bits & 2) !== 0, shiftKey: (bits & 4) !== 0, altKey: (bits & 8) !== 0 });
  }
}
const resolves = (["other", "mac"] as const).flatMap((platform) =>
  HOTKEY_SCOPES.flatMap((scope) =>
    events.map((event, index) => ({ platform, scope, event: index, command: resolveHotkey(event, scope, platform, keymaps[platform]) ?? null })),
  ),
);
const matches = events.slice(0, 200).map((event) => bindings.slice(0, 40).map((binding) => [matchesBinding(event, binding, "other"), matchesBinding(event, binding, "mac")]));

// Mutated keymaps: random rebinding of random commands (creating same-scope and cross-scope clashes)
const conflictCases = Array.from({ length: 400 }, () => {
  let keymap: readonly HotkeyDefinition[] = random() < 0.5 ? DEFAULT_HOTKEYS : DEFAULT_HOTKEYS_MAC;
  const edits = int(5);
  const editLog: { scope: string; command: string; binding: HotkeyBinding }[] = [];
  for (let i = 0; i < edits; i += 1) {
    const scope = pick(HOTKEY_SCOPES);
    const command = pick(COMMANDS_BY_SCOPE[scope]);
    const binding: HotkeyBinding = { key: pick(KEYS.slice(0, 40)), ...(random() < 0.5 ? { mod: true } : {}), ...(random() < 0.4 ? { shift: true } : {}), ...(random() < 0.3 ? { alt: true } : {}) };
    keymap = setHotkeyBinding(keymap, scope, command, binding);
    editLog.push({ scope, command, binding });
  }
  const overrides = editLog.map((e) => ({ scope: e.scope, command: e.command, binding: e.binding })) as unknown as HotkeyDefinition[];
  return {
    keymap,
    conflicts: findKeymapConflicts(keymap),
    crossScope: findCrossScopeConflicts(keymap),
    overrides,
    merged: mergeKeymap(DEFAULT_HOTKEYS_MAC, overrides),
    firstBinding: HOTKEY_SCOPES.flatMap((scope) => COMMANDS_BY_SCOPE[scope].map((command) => [scope, command, findBinding(keymap, scope, command) ?? null])),
  };
});

// The stored overrides: what HotkeyService keeps from a persisted text
const STORED = [
  undefined,
  "[]",
  "{",
  "null",
  "{}",
  JSON.stringify(DEFAULT_HOTKEYS),
  JSON.stringify([{ scope: "Browse", command: "refresh", binding: { key: "F9" } }]),
  JSON.stringify([{ scope: "Browse", command: "refresh", binding: { key: "F5" } }, { scope: "Browse", command: "refresh", binding: { key: "F5", shift: true } }]),
  JSON.stringify([{ scope: "Browse", command: "push", binding: { key: "ArrowUp", mod: true, allowInTextFields: true } }]),
  JSON.stringify([{ scope: "Browse", command: "pull", binding: { key: "ArrowDown", mod: false, shift: false, alt: false } }]),
];
const stored = STORED.map((text) => {
  const store = new Map<string, string>();
  if (text !== undefined) store.set("gitext.hotkeys", text);
  const service = new HotkeyService({ get: (key: string) => store.get(key), set: (key: string, value: string) => void store.set(key, value) } as never, "other");
  // The effective keymap shows which overrides survived the constructor's filter
  return { text: text ?? null, keymap: service.getKeymap() };
});

writeFileSync(
  join(here, "cases.json"),
  JSON.stringify({ keymaps, bindings: bindingResults, events, resolves, matches, conflictCases, stored, scopes: HOTKEY_SCOPES, commands: COMMANDS_BY_SCOPE }),
);
console.log(`bindings=${bindingResults.length} events=${events.length} resolves=${resolves.length} conflictCases=${conflictCases.length} stored=${stored.length}`);
