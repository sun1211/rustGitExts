import { describe, expect, it } from "vitest";
import { SettingsService } from "../../src/services/settings-service.js";
import { getDefaultAppSettings } from "../../src/features/settings/index.js";
import { FakeKeyValueStore } from "../../src/testing/fakes.js";

describe("SettingsService", () => {
  it("starts with defaults when nothing is stored", () => {
    const service = new SettingsService(new FakeKeyValueStore());
    expect(service.getSettings()).toEqual(getDefaultAppSettings());
  });

  it("update() merges a patch, persists it, and notifies listeners", () => {
    const store = new FakeKeyValueStore();
    const service = new SettingsService(store);
    const seen: string[] = [];
    service.onSaved((s) => seen.push(s.appearance.theme));

    service.update({ appearance: { ...getDefaultAppSettings().appearance, theme: "dark" } });
    expect(service.getSettings().appearance.theme).toBe("dark");
    expect(seen).toEqual(["dark"]);

    // A second instance reading the same store picks up the persisted value.
    const reloaded = new SettingsService(store);
    expect(reloaded.getSettings().appearance.theme).toBe("dark");
  });
});
