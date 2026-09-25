import { describe, expect, it } from "vitest";
import { DEFAULT_HOTKEYS, findKeymapConflicts, matchesBinding, resolveHotkey, setHotkeyBinding, type KeyInput } from "../../../src/features/hotkeys/keymap.js";

function key(overrides: Partial<KeyInput> = {}): KeyInput {
  return { key: "a", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...overrides };
}

describe("matchesBinding", () => {
  it("matches the key case-insensitively", () => {
    expect(matchesBinding(key({ key: "F" }), { key: "f" }, "other")).toBe(true);
  });

  it("uses ctrlKey for mod on 'other' platforms and metaKey on 'mac'", () => {
    expect(matchesBinding(key({ key: "s", ctrlKey: true }), { key: "s", mod: true }, "other")).toBe(true);
    expect(matchesBinding(key({ key: "s", metaKey: true }), { key: "s", mod: true }, "mac")).toBe(true);
    expect(matchesBinding(key({ key: "s", ctrlKey: true }), { key: "s", mod: true }, "mac")).toBe(false);
  });

  it("requires every modifier flag to match exactly, not just be present", () => {
    // binding wants shift; event doesn't have it -> no match.
    expect(matchesBinding(key({ key: "s" }), { key: "s", shift: true }, "other")).toBe(false);
    // event has an extra modifier the binding doesn't want -> no match.
    expect(matchesBinding(key({ key: "s", shiftKey: true }), { key: "s" }, "other")).toBe(false);
  });
});

describe("resolveHotkey", () => {
  it("resolves F5 to refresh in the Browse scope using the default keymap", () => {
    expect(resolveHotkey(key({ key: "F5" }), "Browse", "other")).toBe("refresh");
  });

  it("returns undefined for a scope the key isn't bound in", () => {
    expect(resolveHotkey(key({ key: "F5" }), "Commit", "other")).toBeUndefined();
  });

  it("respects a user-overridden keymap", () => {
    const overridden = setHotkeyBinding(DEFAULT_HOTKEYS, "Browse", "refresh", { key: "F9" });
    expect(resolveHotkey(key({ key: "F9" }), "Browse", "other", overridden)).toBe("refresh");
    expect(resolveHotkey(key({ key: "F5" }), "Browse", "other", overridden)).toBeUndefined();
  });
});

describe("findKeymapConflicts", () => {
  it("finds no conflicts in the default keymap", () => {
    expect(findKeymapConflicts(DEFAULT_HOTKEYS)).toEqual([]);
  });

  it("flags two commands in the same scope bound to the same keys", () => {
    const withConflict = setHotkeyBinding(DEFAULT_HOTKEYS, "Browse", "pull", { key: "F5" });
    const conflicts = findKeymapConflicts(withConflict);
    expect(conflicts.map((c) => c.command).sort()).toEqual(["pull", "refresh"]);
  });

  it("does not flag the same binding reused in a different scope", () => {
    const reused = setHotkeyBinding(DEFAULT_HOTKEYS, "Commit", "commitCurrent", { key: "F5" });
    expect(findKeymapConflicts(reused)).toEqual([]);
  });
});
