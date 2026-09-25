import { describe, expect, it } from "vitest";
import { isSeparator, normalizeMenu, resolveMenuSource, separator, stripMnemonic, type MenuEntry } from "../src/menu-model.js";

describe("stripMnemonic", () => {
  it("removes the WinForms mnemonic marker", () => {
    expect(stripMnemonic("&Commit...")).toBe("Commit...");
  });

  it("keeps a doubled ampersand as one literal ampersand", () => {
    expect(stripMnemonic("Fetch && merge")).toBe("Fetch & merge");
  });

  it("leaves captions without a marker untouched", () => {
    expect(stripMnemonic("Refresh")).toBe("Refresh");
  });
});

describe("normalizeMenu", () => {
  const item = (id: string, extra: Partial<MenuEntry> = {}): MenuEntry => ({ id, label: id, ...extra }) as MenuEntry;
  const ids = (entries: readonly MenuEntry[]): string[] => entries.map((entry) => (isSeparator(entry) ? "-" : entry.id));

  it("drops hidden items", () => {
    expect(ids(normalizeMenu([item("a"), item("b", { hidden: true }), item("c")]))).toEqual(["a", "c"]);
  });

  it("removes separators that end up leading, trailing or doubled after hiding", () => {
    const entries = [separator(), item("a"), separator(), item("hidden", { hidden: true }), separator(), item("b"), separator()];
    expect(ids(normalizeMenu(entries))).toEqual(["a", "-", "b"]);
  });

  it("normalizes submenus recursively", () => {
    const entries = [item("parent", { children: [separator(), item("x", { hidden: true }), item("y")] })];
    const [parent] = normalizeMenu(entries);
    expect(parent !== undefined && !isSeparator(parent) && ids(parent.children ?? [])).toEqual(["y"]);
  });
});

describe("resolveMenuSource", () => {
  it("accepts a plain array or a lazily evaluated function", () => {
    const entries: readonly MenuEntry[] = [{ id: "a", label: "A" }];
    expect(resolveMenuSource(entries)).toHaveLength(1);
    let calls = 0;
    const lazy = (): readonly MenuEntry[] => {
      calls += 1;
      return entries;
    };
    expect(calls).toBe(0);
    resolveMenuSource(lazy);
    expect(calls).toBe(1);
  });
});
