import { describe, expect, it } from "vitest";
import { decodeAppSettings, encodeAppSettings, getDefaultAppSettings } from "../../../src/features/settings/schema.js";

describe("app settings", () => {
  it("defaults are safe (destructive confirmations on, telemetry off)", () => {
    const defaults = getDefaultAppSettings();
    expect(defaults.confirmations.resetHard).toBe(true);
    expect(defaults.confirmations.forcePush).toBe(true);
    expect(defaults.telemetryEnabled).toBe(false);
    expect(defaults.appearance.theme).toBe("system");
  });

  it("round-trips through encode/decode", () => {
    const settings = {
      ...getDefaultAppSettings(),
      appearance: { ...getDefaultAppSettings().appearance, theme: "dark" as const },
      git: { ...getDefaultAppSettings().git, defaultPullAction: "rebase" as const },
    };
    const decoded = decodeAppSettings(encodeAppSettings(settings));
    expect(decoded).toEqual(settings);
  });

  it("falls back to defaults for undefined or invalid stored JSON", () => {
    expect(decodeAppSettings(undefined)).toEqual(getDefaultAppSettings());
    expect(decodeAppSettings('{"appearance":{"theme":"not-a-theme"}}')).toEqual(getDefaultAppSettings());
  });

  it("fills in missing nested sections with their own defaults (forward-compatible with new keys)", () => {
    const decoded = decodeAppSettings(JSON.stringify({ diff: { contextLines: 10 } }));
    expect(decoded.diff.contextLines).toBe(10);
    expect(decoded.appearance).toEqual(getDefaultAppSettings().appearance);
  });
});
