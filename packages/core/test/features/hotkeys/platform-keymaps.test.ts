import { describe, expect, it } from "vitest";
import {
  DEFAULT_HOTKEYS,
  DEFAULT_HOTKEYS_MAC,
  defaultHotkeysFor,
  findBinding,
  findCrossScopeConflicts,
  findKeymapConflicts,
  formatBinding,
  isReservedMacBinding,
  mergeKeymap,
  resolveHotkeyDefinition,
  toElectronAccelerator,
} from "../../../src/features/hotkeys/keymap.js";

describe("default keymaps", () => {
  it.each([
    ["windows/linux", DEFAULT_HOTKEYS],
    ["macOS", DEFAULT_HOTKEYS_MAC],
  ])("have no conflicts inside a scope (%s)", (_name, keymap) => {
    expect(findKeymapConflicts(keymap)).toEqual([]);
  });

  it.each([
    ["windows/linux", DEFAULT_HOTKEYS],
    ["macOS", DEFAULT_HOTKEYS_MAC],
  ])("have no binding shared between Browse and RevisionGrid (%s)", (_name, keymap) => {
    // Regression: Go to current revision / Cherry pick both used Ctrl+Shift+C, File Explorer / Checkout revision Ctrl+Shift+O
    expect(findCrossScopeConflicts(keymap)).toEqual([]);
  });

  it("uses no reserved macOS binding on macOS (native accelerators would steal text-editing keys)", () => {
    // FileViewer keys (⌥↑/⌥↓) are handled by the renderer only and never become menu accelerators
    const reserved = DEFAULT_HOTKEYS_MAC.filter((def) => def.scope !== "FileViewer" && isReservedMacBinding(def.binding));
    expect(reserved).toEqual([]);
  });

  it("selects the mac map only for mac", () => {
    expect(defaultHotkeysFor("mac")).toBe(DEFAULT_HOTKEYS_MAC);
    expect(defaultHotkeysFor("other")).toBe(DEFAULT_HOTKEYS);
  });

  it("keeps F5 as a second Refresh binding on mac, with Cmd+R first", () => {
    const refresh = DEFAULT_HOTKEYS_MAC.filter((def) => def.command === "refresh").map((def) => def.binding.key);
    expect(refresh).toEqual(["R", "F5"]);
    expect(findBinding(DEFAULT_HOTKEYS_MAC, "Browse", "refresh")?.key).toBe("R");
  });
});

describe("isReservedMacBinding", () => {
  it.each([
    [{ key: "C", mod: true }, true],
    [{ key: "V", mod: true }, true],
    [{ key: "Z", mod: true, shift: true }, true],
    [{ key: "ArrowDown", mod: true }, true],
    [{ key: "ArrowLeft", alt: true }, true],
    [{ key: ".", mod: true }, true],
    [{ key: "Q", mod: true }, true],
    [{ key: "ArrowDown", mod: true, alt: true }, false],
    [{ key: "G", mod: true, shift: true }, false],
    [{ key: "F5" }, false],
    [{ key: "C", mod: true, alt: true }, false],
  ])("%j → %s", (binding, expected) => {
    expect(isReservedMacBinding(binding)).toBe(expected);
  });
});

describe("formatBinding", () => {
  it("writes Apple's modifier order and glyphs on macOS", () => {
    expect(formatBinding({ key: "G", mod: true, shift: true }, "mac")).toBe("⇧⌘G");
    expect(formatBinding({ key: "ArrowDown", mod: true, alt: true }, "mac")).toBe("⌥⌘↓");
    expect(formatBinding({ key: "Enter", mod: true }, "mac")).toBe("⌘⏎");
    expect(formatBinding({ key: ",", mod: true }, "mac")).toBe("⌘,");
    expect(formatBinding({ key: "F5" }, "mac")).toBe("F5");
  });

  it("uses Ctrl+Shift+Key elsewhere", () => {
    expect(formatBinding({ key: "G", mod: true, shift: true }, "other")).toBe("Ctrl+Shift+G");
    expect(formatBinding({ key: "ArrowDown", mod: true }, "other")).toBe("Ctrl+Down");
    expect(formatBinding({ key: "F12" }, "other")).toBe("F12");
  });
});

describe("toElectronAccelerator", () => {
  it("maps modifiers and keys", () => {
    expect(toElectronAccelerator({ key: "G", mod: true, shift: true })).toBe("CommandOrControl+Shift+G");
    expect(toElectronAccelerator({ key: "ArrowDown", mod: true, alt: true })).toBe("CommandOrControl+Alt+Down");
    expect(toElectronAccelerator({ key: "Enter", mod: true })).toBe("CommandOrControl+Return");
    expect(toElectronAccelerator({ key: "F5" })).toBe("F5");
    expect(toElectronAccelerator({ key: "[", mod: true })).toBe("CommandOrControl+[");
  });

  it("returns undefined for keys Electron cannot express", () => {
    expect(toElectronAccelerator({ key: "Dead" })).toBeUndefined();
  });
});

describe("mergeKeymap", () => {
  it("lets an override replace every default entry of the same command", () => {
    const merged = mergeKeymap(DEFAULT_HOTKEYS_MAC, [{ scope: "Browse", command: "refresh", binding: { key: "F9" } }]);
    expect(merged.filter((def) => def.command === "refresh").map((def) => def.binding.key)).toEqual(["F9"]);
    expect(merged.length).toBe(DEFAULT_HOTKEYS_MAC.length - 1);
  });
});

describe("resolveHotkeyDefinition", () => {
  it("returns the definition so callers can read its flags", () => {
    const def = resolveHotkeyDefinition({ key: "Enter", ctrlKey: true, metaKey: false, shiftKey: false, altKey: false }, "Commit", "other", DEFAULT_HOTKEYS);
    expect(def?.command).toBe("commitCurrent");
    expect(def?.binding.allowInTextFields).toBe(true);
  });

  it("does not allow caret-movement combos inside text fields by default", () => {
    const pull = DEFAULT_HOTKEYS.find((def) => def.command === "pull");
    expect(pull?.binding.allowInTextFields).toBeUndefined();
  });
});
