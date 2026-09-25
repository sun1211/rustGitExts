import { describe, expect, it } from "vitest";
import { APP_COMMAND_IDS } from "../../../src/domain/app-command.js";
import {
  MAC_MENU_SPEC,
  WINDOWS_MENU_SPEC,
  buildMenuModel,
  deriveMenuContext,
  emptyMenuContext,
  flattenModel,
  menuContextEquals,
  tidySeparators,
  toMenuRecents,
  type MenuContext,
  type MenuModelNode,
} from "../../../src/features/app-menu/index.js";
import { DEFAULT_HOTKEYS, DEFAULT_HOTKEYS_MAC } from "../../../src/features/hotkeys/keymap.js";

const mac = (patch: Partial<MenuContext> = {}): MenuContext => ({ ...emptyMenuContext("mac"), ...patch });
const win = (patch: Partial<MenuContext> = {}): MenuContext => ({ ...emptyMenuContext("windows"), ...patch });
const repo = (patch: Partial<MenuContext> = {}): Partial<MenuContext> => ({ hasRepo: true, repoStateKind: "clean", ...patch });

function find(model: ReturnType<typeof buildMenuModel>, menuId: string, ...path: string[]): MenuModelNode {
  let nodes: readonly MenuModelNode[] = model.find((menu) => menu.id === menuId)?.items ?? [];
  let node: MenuModelNode | undefined;
  for (const id of path) {
    node = nodes.find((candidate) => candidate.id === id);
    if (node === undefined) {
      throw new Error(`No menu node ${menuId}/${path.join("/")}`);
    }
    nodes = node.children ?? [];
  }
  if (node === undefined) {
    throw new Error("empty path");
  }
  return node;
}

describe("buildMenuModel: macOS", () => {
  it("has the documented top-level order", () => {
    const model = buildMenuModel(MAC_MENU_SPEC, mac(), DEFAULT_HOTKEYS_MAC);
    expect(model.map((menu) => menu.label)).toEqual(["GitExt", "File", "Edit", "View", "Repository", "Changes", "Branch", "Remote", "History", "Window", "Help"]);
  });

  it("disables repository items and keeps File > Open enabled when no repository is open", () => {
    const model = buildMenuModel(MAC_MENU_SPEC, mac(), DEFAULT_HOTKEYS_MAC);
    expect(find(model, "repository", "refresh").enabled).toBe(false);
    expect(find(model, "branch", "new-branch").enabled).toBe(false);
    expect(find(model, "file", "open").enabled).toBe(true);
    expect(find(model, "file", "new").enabled).toBe(true);
  });

  it("enables repository items with a repository open and shows the keymap accelerator", () => {
    const model = buildMenuModel(MAC_MENU_SPEC, mac(repo()), DEFAULT_HOTKEYS_MAC);
    const refresh = find(model, "repository", "refresh");
    expect(refresh.enabled).toBe(true);
    expect(refresh.shortcutText).toBe("⌘R");
    expect(refresh.accelerator).toBe("CommandOrControl+R");
    expect(refresh.command).toEqual({ id: "repo.refresh", args: undefined });
    expect(find(model, "remote", "pull").shortcutText).toBe("⌥⌘↓");
    expect(find(model, "history", "go-commit").shortcutText).toBe("⇧⌘G");
  });

  it("follows a rebound key", () => {
    const rebound = [...DEFAULT_HOTKEYS_MAC.filter((def) => def.command !== "fetch"), { scope: "Browse" as const, command: "fetch" as const, binding: { key: "U", mod: true, shift: true } }];
    const model = buildMenuModel(MAC_MENU_SPEC, mac(repo()), rebound);
    expect(find(model, "remote", "fetch").accelerator).toBe("CommandOrControl+Shift+U");
  });

  it("lists recent repositories with a Clear Menu entry, and a disabled (none) when empty", () => {
    const empty = buildMenuModel(MAC_MENU_SPEC, mac(), DEFAULT_HOTKEYS_MAC);
    expect(find(empty, "file", "recent").children?.map((c) => [c.label, c.enabled])).toEqual([["(none)", false]]);
    const recents = toMenuRecents([
      { path: "/code/a", isFavorite: true },
      { path: "/code/b", isFavorite: false },
    ]);
    const filled = buildMenuModel(MAC_MENU_SPEC, mac(recents), DEFAULT_HOTKEYS_MAC);
    const children = find(filled, "file", "recent").children ?? [];
    expect(children[0]?.command).toEqual({ id: "repo.openRecent", args: ["/code/a"] });
    expect(children.at(-1)?.label).toBe("Clear Menu");
    expect(find(filled, "file", "favorites").children?.map((c) => c.command?.args?.[0])).toEqual(["/code/a"]);
  });

  it("gates undo-last-commit, go-to-merge-base and compare on state and selection", () => {
    const rebasing = buildMenuModel(MAC_MENU_SPEC, mac(repo({ repoStateKind: "rebasing", hasConflicts: true, selectedCount: 2 })), DEFAULT_HOTKEYS_MAC);
    expect(find(rebasing, "changes", "undo-commit").enabled).toBe(false);
    expect(find(rebasing, "history", "go-merge-base").enabled).toBe(true);
    expect(find(rebasing, "history", "compare-selected").enabled).toBe(true);
    expect(find(rebasing, "history", "compare-current").enabled).toBe(false);
    const clean = buildMenuModel(MAC_MENU_SPEC, mac(repo({ selectedCount: 1 })), DEFAULT_HOTKEYS_MAC);
    expect(find(clean, "changes", "undo-commit").enabled).toBe(true);
    expect(find(clean, "history", "compare-current").enabled).toBe(true);
    expect(find(clean, "history", "go-merge-base").enabled).toBe(false);
  });

  it("enables In Progress items only in the matching state and names the operation", () => {
    const conflicted = buildMenuModel(MAC_MENU_SPEC, mac(repo({ repoStateKind: "rebasing-interactive", hasConflicts: true })), DEFAULT_HOTKEYS_MAC);
    expect(find(conflicted, "branch", "in-progress", "op-continue").label).toBe("Continue Rebase");
    expect(find(conflicted, "branch", "in-progress", "op-continue").enabled).toBe(false); // conflicts remain
    expect(find(conflicted, "branch", "in-progress", "op-resolve").enabled).toBe(true);
    expect(find(conflicted, "branch", "in-progress", "op-skip").enabled).toBe(true);
    expect(find(conflicted, "branch", "in-progress", "op-abort").enabled).toBe(true);
    const merged = buildMenuModel(MAC_MENU_SPEC, mac(repo({ repoStateKind: "merging", hasConflicts: false })), DEFAULT_HOTKEYS_MAC);
    expect(find(merged, "branch", "in-progress", "op-continue").label).toBe("Continue Merge");
    expect(find(merged, "branch", "in-progress", "op-continue").enabled).toBe(true);
    expect(find(merged, "branch", "in-progress", "op-skip").enabled).toBe(false);
    const idle = buildMenuModel(MAC_MENU_SPEC, mac(repo()), DEFAULT_HOTKEYS_MAC);
    expect(find(idle, "branch", "in-progress", "op-abort").enabled).toBe(false);
  });

  it("enables bisect items by state", () => {
    const idle = buildMenuModel(MAC_MENU_SPEC, mac(repo()), DEFAULT_HOTKEYS_MAC);
    expect(find(idle, "history", "bisect", "bisect-start").enabled).toBe(true);
    expect(find(idle, "history", "bisect", "bisect-good").enabled).toBe(false);
    const bisecting = buildMenuModel(MAC_MENU_SPEC, mac(repo({ repoStateKind: "bisecting" })), DEFAULT_HOTKEYS_MAC);
    expect(find(bisecting, "history", "bisect", "bisect-start").enabled).toBe(false);
    expect(find(bisecting, "history", "bisect", "bisect-stop").enabled).toBe(true);
  });

  it("reflects view state: radio branch modes, checkboxes, toggling labels", () => {
    const model = buildMenuModel(MAC_MENU_SPEC, mac(repo({ filterBranches: "current", showLeftPanel: false, showReflog: true })), DEFAULT_HOTKEYS_MAC);
    expect(find(model, "view", "current-branch").checked).toBe(true);
    expect(find(model, "view", "current-branch").itemType).toBe("radio");
    expect(find(model, "view", "all-branches").checked).toBe(false);
    expect(find(model, "view", "reflog").checked).toBe(true);
    expect(find(model, "view", "toggle-left").label).toBe("Show Sidebar");
  });

  it("omits Reload / Developer Tools from packaged builds", () => {
    const prod = flattenModel(buildMenuModel(MAC_MENU_SPEC, mac({ isDev: false }), DEFAULT_HOTKEYS_MAC));
    expect(prod.some((node) => node.role === "reload" || node.role === "toggleDevTools")).toBe(false);
    const dev = flattenModel(buildMenuModel(MAC_MENU_SPEC, mac({ isDev: true }), DEFAULT_HOTKEYS_MAC));
    expect(dev.some((node) => node.role === "toggleDevTools")).toBe(true);
  });

  it("hides Check for Updates until updates are available for this build", () => {
    const off = buildMenuModel(MAC_MENU_SPEC, mac(), DEFAULT_HOTKEYS_MAC);
    expect(off[0]?.items.some((node) => node.id === "updates")).toBe(false);
    const on = buildMenuModel(MAC_MENU_SPEC, mac({ canCheckForUpdates: true }), DEFAULT_HOTKEYS_MAC);
    expect(on[0]?.items.some((node) => node.id === "updates")).toBe(true);
  });

  it("contains no Windows wording or mnemonics", () => {
    const labels = flattenModel(buildMenuModel(MAC_MENU_SPEC, mac(repo({ isDev: true })), DEFAULT_HOTKEYS_MAC)).map((node) => node.label);
    for (const label of labels) {
      expect(label).not.toMatch(/&/);
      expect(label).not.toMatch(/\b(Exit|Explorer|bash)\b/);
    }
  });

  it("is JSON-serializable (it crosses the IPC boundary)", () => {
    const model = buildMenuModel(MAC_MENU_SPEC, mac(repo({ selectedCount: 2, isDev: true })), DEFAULT_HOTKEYS_MAC);
    expect(JSON.parse(JSON.stringify(model))).toEqual(JSON.parse(JSON.stringify(model)));
    expect(() => structuredClone(model)).not.toThrow();
  });

  it("only refers to known command ids", () => {
    const known = new Set<string>(APP_COMMAND_IDS);
    const ids = flattenModel(buildMenuModel(MAC_MENU_SPEC, mac(repo({ isDev: true, canCheckForUpdates: true })), DEFAULT_HOTKEYS_MAC)).flatMap((node) => (node.command === undefined ? [] : [node.command.id]));
    expect(ids.filter((id) => !known.has(id))).toEqual([]);
  });
});

describe("buildMenuModel: Windows/Linux (classic strip)", () => {
  it("shows Start / Tools / Help only on the Dashboard", () => {
    const model = buildMenuModel(WINDOWS_MENU_SPEC, win(), DEFAULT_HOTKEYS);
    expect(model.map((menu) => menu.label)).toEqual(["&Start", "&Tools", "&Help"]);
    expect(model.find((menu) => menu.id === "tools")?.items.map((node) => node.label)).toEqual(["&Settings…"]);
  });

  it("shows the original menu order with a repository open", () => {
    const model = buildMenuModel(WINDOWS_MENU_SPEC, win(repo()), DEFAULT_HOTKEYS);
    expect(model.map((menu) => menu.label)).toEqual(["&Start", "&Dashboard", "&Repository", "&Commands", "&Navigate", "&View", "&Tools", "&Help"]);
  });

  it("keeps mnemonics, icons and derives shortcut text from the keymap", () => {
    const model = buildMenuModel(WINDOWS_MENU_SPEC, win(repo()), DEFAULT_HOTKEYS);
    const pull = find(model, "commands", "pull");
    expect(pull.label).toBe("Pull&/Fetch…");
    expect(pull.icon).toBe("Pull");
    expect(pull.shortcutText).toBe("Ctrl+Down");
    expect(find(model, "repository", "refresh").shortcutText).toBe("F5");
    expect(find(model, "commands", "commit").shortcutText).toBe("Ctrl+Enter"); // was the wrong "Ctrl+Space"
    expect(find(model, "start", "exit").shortcutText).toBe("Ctrl+Q");
  });

  it("disables Undo last commit while an operation is in progress and Go to merge base without two commits", () => {
    const busy = buildMenuModel(WINDOWS_MENU_SPEC, win(repo({ repoStateKind: "merging" })), DEFAULT_HOTKEYS);
    expect(find(busy, "commands", "undo-commit").enabled).toBe(false);
    const idle = buildMenuModel(WINDOWS_MENU_SPEC, win(repo({ selectedCount: 2 })), DEFAULT_HOTKEYS);
    expect(find(idle, "commands", "undo-commit").enabled).toBe(true);
    expect(find(idle, "navigate", "go-merge-base").enabled).toBe(true);
  });
});

describe("every original command has a home on macOS", () => {
  it("offers every command the classic menus offer", () => {
    const ctx = repo({ isDev: false, canCheckForUpdates: true, selectedCount: 1, hasFileSelected: true });
    const classic = flattenModel(buildMenuModel(WINDOWS_MENU_SPEC, win(ctx), DEFAULT_HOTKEYS));
    const macCommands = new Set(flattenModel(buildMenuModel(MAC_MENU_SPEC, mac(ctx), DEFAULT_HOTKEYS_MAC)).map((node) => node.command?.id));
    // Dynamic recents and the Windows-only "Tools" duplicates aside, nothing may be lost
    // (app.quit is the system Quit role in the macOS menu, so it has no command there)
    const missing = classic.flatMap((node) => (node.command === undefined || node.command.id === "app.quit" || macCommands.has(node.command.id) ? [] : [node.command.id]));
    expect(missing).toEqual([]);
  });
});

describe("tidySeparators", () => {
  const item = (id: string): MenuModelNode => ({ kind: "item", id, label: id, enabled: true });
  const sep = (id: string): MenuModelNode => ({ kind: "separator", id, label: "", enabled: false });
  it("drops leading, trailing and doubled separators", () => {
    expect(tidySeparators([sep("a"), item("x"), sep("b"), sep("c"), item("y"), sep("d")]).map((n) => n.id)).toEqual(["x", "b", "y"]);
  });
});

describe("menu context", () => {
  it("derives from renderer state", () => {
    const context = deriveMenuContext({
      platform: "mac",
      hasRepo: true,
      repoState: { kind: "merging", hasConflicts: true },
      isDetached: false,
      selectedCount: 1,
      hasFileSelected: false,
      filter: { branches: "all", showReflog: false, firstParentOnly: false },
      layout: { showLeftPanel: true, showSplitView: true, commitInfoPosition: "below", columns: { graph: true, author: true, date: true, id: true, avatar: false } },
      recents: [{ path: "/code/repo", isFavorite: false }],
      canCheckForUpdates: false,
      isDev: false,
      isFullScreen: false,
    });
    expect(context.repoStateKind).toBe("merging");
    expect(context.hasConflicts).toBe(true);
    expect(context.recent[0]?.label).toBe("repo  —  /code");
  });

  it("reports a clean state when a repo is open but no state was read yet, and none without a repo", () => {
    const base = { platform: "mac" as const, isDetached: false, selectedCount: 0, hasFileSelected: false, filter: { branches: "all" as const, showReflog: false, firstParentOnly: false }, layout: emptyLayout(), recents: [], canCheckForUpdates: false, isDev: false, isFullScreen: false };
    expect(deriveMenuContext({ ...base, hasRepo: true, repoState: undefined }).repoStateKind).toBe("clean");
    expect(deriveMenuContext({ ...base, hasRepo: false, repoState: undefined }).repoStateKind).toBeUndefined();
  });

  it("compares snapshots structurally", () => {
    expect(menuContextEquals(emptyMenuContext("mac"), emptyMenuContext("mac"))).toBe(true);
    expect(menuContextEquals(emptyMenuContext("mac"), { ...emptyMenuContext("mac"), hasRepo: true })).toBe(false);
  });
});

function emptyLayout() {
  return { showLeftPanel: true, showSplitView: true, commitInfoPosition: "below" as const, columns: { graph: true, author: true, date: true, id: true, avatar: false } };
}

describe("hotkeyToAppCommand", () => {
  it("maps every Browse and RevisionGrid hotkey to a known app command", async () => {
    const { hotkeyToAppCommand } = await import("../../../src/features/app-menu/hotkey-map.js");
    const { BROWSE_COMMANDS, REVISION_GRID_COMMANDS } = await import("../../../src/features/hotkeys/commands.js");
    const known = new Set<string>(APP_COMMAND_IDS);
    for (const command of [...BROWSE_COMMANDS, ...REVISION_GRID_COMMANDS]) {
      const mapped = hotkeyToAppCommand(command);
      expect(mapped, command).toBeDefined();
      expect(known.has(mapped ?? "")).toBe(true);
    }
  });

  it("leaves view-local hotkeys unmapped", async () => {
    const { hotkeyToAppCommand } = await import("../../../src/features/app-menu/hotkey-map.js");
    expect(hotkeyToAppCommand("nextHunk")).toBeUndefined();
    expect(hotkeyToAppCommand("commitCurrent")).toBeUndefined();
  });
});

describe("native menu key ownership", () => {
  it("assigns the first binding of a menu command to the native menu, and leaves extra bindings to the page", async () => {
    const { menuHotkeyCommands, isHandledByNativeMenu } = await import("../../../src/features/app-menu/hotkey-map.js");
    const commands = menuHotkeyCommands(MAC_MENU_SPEC);
    expect(commands.has("refresh")).toBe(true);
    const refresh = DEFAULT_HOTKEYS_MAC.filter((def) => def.command === "refresh");
    expect(isHandledByNativeMenu(refresh[0]!, DEFAULT_HOTKEYS_MAC, commands)).toBe(true); // ⌘R
    expect(isHandledByNativeMenu(refresh[1]!, DEFAULT_HOTKEYS_MAC, commands)).toBe(false); // F5
  });

  it("never claims keys of commands that have no menu item", async () => {
    const { menuHotkeyCommands, isHandledByNativeMenu } = await import("../../../src/features/app-menu/hotkey-map.js");
    const commands = menuHotkeyCommands(MAC_MENU_SPEC);
    const hunk = DEFAULT_HOTKEYS_MAC.find((def) => def.command === "nextHunk")!;
    expect(isHandledByNativeMenu(hunk, DEFAULT_HOTKEYS_MAC, commands)).toBe(false);
  });
});

describe("graph column toggle", () => {
  it("is on by default and offered in the View menu on both platforms", () => {
    const macModel = buildMenuModel(MAC_MENU_SPEC, mac(repo()), DEFAULT_HOTKEYS_MAC);
    expect(find(macModel, "view", "columns", "col-graph").checked).toBe(true);
    const winModel = buildMenuModel(WINDOWS_MENU_SPEC, win(repo()), DEFAULT_HOTKEYS);
    expect(find(winModel, "view", "col-graph").checked).toBe(true);
    expect(find(winModel, "view", "col-graph").command).toEqual({ id: "view.column", args: ["graph"] });
  });

  it("shows the unchecked state when the column is hidden", () => {
    const hidden = mac(repo({ columns: { graph: false, author: true, date: true, id: true, avatar: false } }));
    expect(find(buildMenuModel(MAC_MENU_SPEC, hidden, DEFAULT_HOTKEYS_MAC), "view", "columns", "col-graph").checked).toBe(false);
  });
});
