import { describe, expect, it } from "vitest";
import { HotkeyService } from "../../src/services/hotkey-service.js";
import { FakeKeyValueStore } from "../../src/testing/fakes.js";
import { DEFAULT_HOTKEYS } from "../../src/features/hotkeys/index.js";

describe("HotkeyService", () => {
  it("starts with the default keymap when nothing is stored", () => {
    const service = new HotkeyService(new FakeKeyValueStore());
    expect(service.getKeymap()).toEqual(DEFAULT_HOTKEYS);
  });

  it("resolve() dispatches through the current keymap", () => {
    const service = new HotkeyService(new FakeKeyValueStore());
    const command = service.resolve({ key: "F5", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false }, "Browse", "other");
    expect(command).toBe("refresh");
  });

  it("setBinding() persists an override that a new instance picks up", () => {
    const store = new FakeKeyValueStore();
    const service = new HotkeyService(store);
    service.setBinding("Browse", "refresh", { key: "F9" });

    const reloaded = new HotkeyService(store);
    const command = reloaded.resolve({ key: "F9", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false }, "Browse", "other");
    expect(command).toBe("refresh");
    expect(reloaded.resolve({ key: "F5", ctrlKey: false, metaKey: false, shiftKey: false, altKey: false }, "Browse", "other")).toBeUndefined();
  });

  it("resetToDefaults() discards overrides", () => {
    const store = new FakeKeyValueStore();
    const service = new HotkeyService(store);
    service.setBinding("Browse", "refresh", { key: "F9" });
    service.resetToDefaults();
    expect(service.getKeymap()).toEqual(DEFAULT_HOTKEYS);
  });
});
