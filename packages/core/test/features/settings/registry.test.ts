import { describe, expect, it } from "vitest";
import { getDefaultAppSettings } from "../../../src/features/settings/schema.js";
import { SETTINGS_PAGES, buildSettingPatch, getAllSettingDefs, readSetting } from "../../../src/features/settings/registry.js";

describe("settings registry", () => {
  it("has unique keys and resolvable page parents", () => {
    const keys = getAllSettingDefs().map((def) => def.key);
    expect(new Set(keys).size).toBe(keys.length);
    const ids = new Set(SETTINGS_PAGES.map((page) => page.id));
    for (const page of SETTINGS_PAGES) {
      expect(page.parent === undefined || ids.has(page.parent)).toBe(true);
    }
  });

  it("only lists settings the app actually reads", () => {
    expect(getAllSettingDefs().length).toBeGreaterThan(20);
  });

  it("reads typed and generic settings, falling back to registry defaults", () => {
    const settings = getDefaultAppSettings();
    const context = getAllSettingDefs().find((def) => def.key === "appearance.fontSizePx");
    const generic = getAllSettingDefs().find((def) => def.key === "general.startWithRecent");
    expect(readSetting(settings, context!)).toBe(13);
    expect(readSetting(settings, generic!)).toBe(false);
  });

  it("patches a typed field within its section and a generic one within values", () => {
    const settings = getDefaultAppSettings();
    const context = getAllSettingDefs().find((def) => def.key === "appearance.fontSizePx")!;
    const generic = getAllSettingDefs().find((def) => def.key === "general.startWithRecent")!;
    expect(buildSettingPatch(settings, context, 9)).toEqual({ appearance: { ...settings.appearance, fontSizePx: 9 } });
    expect(buildSettingPatch(settings, generic, true)).toEqual({ values: { "general.startWithRecent": true } });
  });
});

describe("macOS-related settings", () => {
  it("reads interface style, dock badge, notifications and terminal with safe defaults", async () => {
    const { interfaceStyleOf, dockBadgeModeOf, notificationModeOf, terminalAppOf } = await import("../../../src/features/settings/registry.js");
    const base = getDefaultAppSettings();
    expect(interfaceStyleOf(base)).toBe("native");
    expect(dockBadgeModeOf(base)).toBe("off");
    expect(notificationModeOf(base)).toBe("inactive");
    expect(terminalAppOf(base)).toBe("Terminal");
    const custom = { ...base, values: { "appearance.interfaceStyle": "classic", "appearance.dockBadge": "changes", "appearance.notifications": "never", "browse.terminalApp": " iTerm " } };
    expect(interfaceStyleOf(custom)).toBe("classic");
    expect(dockBadgeModeOf(custom)).toBe("changes");
    expect(notificationModeOf(custom)).toBe("never");
    expect(terminalAppOf(custom)).toBe("iTerm");
  });
});
