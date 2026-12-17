/**
 * Exports `$SRC` app-menu results to `fixtures/menu/cases.json` (P2-04).
 * Run from `packages/core`:  pnpm exec vite-node ../../fixtures/menu/export.ts
 * `models`: spec x keymap x random MenuContext -> the real buildMenuModel tree; `labels`: recentLabel over odd paths;
 * `derives`: deriveMenuContext inputs; `tidies`: tidySeparators sequences; `hotkeyMap`: hotkeyToAppCommand for every
 * command, menuHotkeyCommands per spec and isHandledByNativeMenu for every definition of every keymap.
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { HOTKEY_COMMANDS_FOR_EXPORT } from "./commands.js";
import {
  MAC_MENU_SPEC,
  WINDOWS_MENU_SPEC,
  buildMenuModel,
  deriveMenuContext,
  menuHotkeyCommands,
  hotkeyToAppCommand,
  isHandledByNativeMenu,
  recentLabel,
  tidySeparators,
  type MenuContext,
  type MenuContextInput,
  type MenuModelNode,
} from "../../packages/core/src/features/app-menu/index.js";
import { DEFAULT_HOTKEYS, DEFAULT_HOTKEYS_MAC, type HotkeyDefinition } from "../../packages/core/src/features/hotkeys/keymap.js";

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
const random = prng(777);
const int = (n: number): number => Math.floor(random() * n);
const pick = <T>(items: readonly T[]): T => items[int(items.length)] as T;
const flag = (): boolean => random() < 0.5;

const PATHS = ["/a/b/c", "/a/b/c/", "C:\\code\\repo", "C:\\code\\repo\\\\", "repo", "", "/", "//", "a/b\\c", "/x/😀repo", "/😀/😀", "😀", "/é/ü/ñ", "a//b", "/a/b c/d e", "\\\\server\\share\\r", "/trailing/\\/", "name.git/"];
const RECENT = Array.from({ length: 30 }, (_, i) => `/code/repo-${i}`);

const KINDS = ["clean", "merging", "rebasing", "rebasing-interactive", "bisecting", "cherry-picking", "reverting", "applying-mailbox"] as const;

function randomContext(): MenuContext {
  const hasRepo = flag();
  const recent = Array.from({ length: pick([0, 0, 1, 3, 15]) }, (_, i) => ({ path: pick(RECENT), label: `l${i}` }));
  return {
    platform: pick(["mac", "windows", "linux"] as const),
    hasRepo,
    repoStateKind: hasRepo || random() < 0.2 ? pick(KINDS) : undefined,
    hasConflicts: flag(),
    isDetached: flag(),
    selectedCount: pick([0, 1, 2, 3]),
    hasFileSelected: flag(),
    filterBranches: pick(["all", "current", "filtered"] as const),
    showReflog: flag(),
    firstParentOnly: flag(),
    showLeftPanel: flag(),
    showLowerPane: flag(),
    infoPosition: pick(["below", "left", "right"] as const),
    columns: { graph: flag(), author: flag(), date: flag(), id: flag() },
    recent,
    favorites: recent.filter(() => flag()),
    canCheckForUpdates: flag(),
    isDev: flag(),
    isFullScreen: flag(),
  };
}

/** A keymap with some definitions dropped and some rebound / duplicated. */
function rebound(base: readonly HotkeyDefinition[]): HotkeyDefinition[] {
  const kept = base.filter(() => random() < 0.85);
  const extra = Array.from({ length: 6 }, (): HotkeyDefinition => {
    const source = pick(base);
    return { scope: source.scope, command: source.command, binding: { key: pick(["U", "J", "F7", "ArrowLeft", "Enter", "é"]), mod: flag(), shift: flag(), alt: flag() } };
  });
  // Extras go first half the time, so a command's FIRST binding changes too.
  return flag() ? [...extra, ...kept] : [...kept, ...extra];
}

const keymaps: { readonly name: string; readonly defs: readonly HotkeyDefinition[] }[] = [
  { name: "default", defs: DEFAULT_HOTKEYS },
  { name: "mac", defs: DEFAULT_HOTKEYS_MAC },
  { name: "rebound-default", defs: rebound(DEFAULT_HOTKEYS) },
  { name: "rebound-mac", defs: rebound(DEFAULT_HOTKEYS_MAC) },
];
const specs = [
  { name: "mac", spec: MAC_MENU_SPEC },
  { name: "windows", spec: WINDOWS_MENU_SPEC },
] as const;

const models: unknown[] = [];
for (const spec of specs) {
  for (let keymapIndex = 0; keymapIndex < keymaps.length; keymapIndex += 1) {
    const keymap = keymaps[keymapIndex]!;
    for (let i = 0; i < 15; i += 1) {
      const context = randomContext();
      models.push({ spec: spec.name, keymap: keymapIndex, context, model: JSON.parse(JSON.stringify(buildMenuModel(spec.spec, context, keymap.defs))) });
    }
  }
}

const labels = [...PATHS, ...Array.from({ length: 80 }, () => Array.from({ length: int(5) }, () => pick(["a", "bb", "😀", "x y", "é", "", ".git"])).join(pick(["/", "\\", "/", "//", "/\\"])))].map((path) => ({ path, label: recentLabel(path) }));

const derives = Array.from({ length: 120 }, () => {
  const hasRepo = flag();
  const stateKind = pick([...KINDS, undefined]);
  const hasConflicts = flag();
  const repoState = stateKind === undefined ? undefined : stateKind === "clean" || stateKind === "bisecting" ? { kind: stateKind } : stateKind.startsWith("rebasing") ? { kind: stateKind, step: 1, total: 3, hasConflicts } : { kind: stateKind, hasConflicts };
  const input = {
    platform: pick(["mac", "windows", "linux"] as const),
    repoState,
    hasRepo,
    isDetached: flag(),
    selectedCount: int(4),
    hasFileSelected: flag(),
    filter: { branches: pick(["all", "current", "filtered"] as const), showReflog: flag(), firstParentOnly: flag() },
    layout: { showLeftPanel: flag(), showSplitView: flag(), commitInfoPosition: pick(["below", "left", "right"] as const), columns: { graph: flag(), author: flag(), date: flag(), id: flag() } },
    recents: Array.from({ length: pick([0, 1, 5, 15, 16, 25]) }, (_, i) => ({ path: pick([...PATHS, ...RECENT]) + (i % 3 === 0 ? "" : `/${i}`), isFavorite: flag() })),
    canCheckForUpdates: flag(),
    isDev: flag(),
    isFullScreen: flag(),
  };
  return { input, context: JSON.parse(JSON.stringify(deriveMenuContext(input as unknown as MenuContextInput))) };
});

const node = (id: string, separator: boolean): MenuModelNode => (separator ? { kind: "separator", id, label: "", enabled: false } : { kind: "item", id, label: id, enabled: true });
const tidies = Array.from({ length: 150 }, () => {
  const nodes = Array.from({ length: int(10) }, (_, i) => node(`n${i}`, random() < 0.5));
  return { nodes, result: tidySeparators(nodes).map((n) => n.id) };
});

const hotkeyMap = {
  commands: HOTKEY_COMMANDS_FOR_EXPORT.map((command) => ({ command, app: hotkeyToAppCommand(command) ?? null })),
  menuCommands: specs.map((spec) => ({ spec: spec.name, commands: [...menuHotkeyCommands(spec.spec)].sort() })),
  handled: specs.flatMap((spec) =>
    keymaps.map((keymap, keymapIndex) => {
      const commands = menuHotkeyCommands(spec.spec);
      return { spec: spec.name, keymap: keymapIndex, flags: keymap.defs.map((def) => isHandledByNativeMenu(def, keymap.defs, commands)) };
    }),
  ),
};

const out = { keymaps: keymaps.map((k) => k.defs), models, labels, derives, tidies, hotkeyMap };
writeFileSync(join(here, "cases.json"), `${JSON.stringify(out)}\n`);
console.log(`models=${models.length} labels=${labels.length} derives=${derives.length} tidies=${tidies.length}`);
