import { describe, expect, it } from "vitest";
import { decodeAppSettings, encodeAppSettings, getDefaultAppSettings } from "../../../src/features/settings/schema.js";

describe("app settings", () => {
  it("defaults are safe (destructive confirmations on, telemetry off)", () => {
    const defaults = getDefaultAppSettings();
    expect(defaults.confirmations.resetHard).toBe(true);
    expect(defaults.telemetryEnabled).toBe(false);
    expect(defaults.theme).toBe("system");
  });

  it("round-trips through encode/decode", () => {
    const settings = { ...getDefaultAppSettings(), theme: "dark" as const, defaultPullAction: "rebase" as const };
    const decoded = decodeAppSettings(encodeAppSettings(settings));
    expect(decoded).toEqual(settings);
  });

  it("falls back to defaults for undefined or invalid stored JSON", () => {
    expect(decodeAppSettings(undefined)).toEqual(getDefaultAppSettings());
    expect(decodeAppSettings('{"theme":"not-a-theme"}')).toEqual(getDefaultAppSettings());
  });
});
