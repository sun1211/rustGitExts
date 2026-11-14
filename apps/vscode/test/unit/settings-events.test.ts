// Regression: changing `gitext.repositoryScanMaxDepth` or `gitext.repositoryScanIgnoredFolders` did nothing until the next discovery, because the host asked
// `affectsConfiguration("gitext.repositoryScan")`, and VS Code matches a section by whole dotted segments (that name is a prefix of the key, not a section of it).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { REPOSITORY_LIST_SETTINGS, affectsRepositoryList } from "../../src/host/repositories/discovery.js";

/** A configuration change event that matches the way VS Code does: the section is the changed key or a parent segment path of it. */
function changeOf(...keys: string[]): { affectsConfiguration(section: string): boolean } {
  return { affectsConfiguration: (section) => keys.some((key) => key === section || key.startsWith(`${section}.`)) };
}

describe("affectsRepositoryList", () => {
  it("re-runs discovery when the scan depth or the ignored folders change (the bug: a section name that matches neither)", () => {
    // The event VS Code builds for those keys does not "affect" the old section name
    expect(changeOf("gitext.repositoryScanMaxDepth").affectsConfiguration("gitext.repositoryScan")).toBe(false);
    expect(affectsRepositoryList(changeOf("gitext.repositoryScanMaxDepth"))).toBe(true);
    expect(affectsRepositoryList(changeOf("gitext.repositoryScanIgnoredFolders"))).toBe(true);
  });

  it("re-runs discovery for the repository list source and the status bar setting", () => {
    expect(affectsRepositoryList(changeOf("gitext.repositoryListSource"))).toBe(true);
    expect(affectsRepositoryList(changeOf("gitext.statusBar.enabled"))).toBe(true);
  });

  it("ignores settings that do not change the list, and other extensions' settings", () => {
    expect(affectsRepositoryList(changeOf("gitext.git.path"))).toBe(false);
    expect(affectsRepositoryList(changeOf("gitext.outputChannel.showOnError"))).toBe(false);
    expect(affectsRepositoryList(changeOf("editor.fontSize"))).toBe(false);
  });

  it("names only settings that the manifest declares", () => {
    const manifest = JSON.parse(readFileSync(join(__dirname, "../../package.json"), "utf8")) as {
      contributes: { configuration: { properties: Record<string, unknown> } };
    };
    for (const setting of REPOSITORY_LIST_SETTINGS) {
      expect(Object.keys(manifest.contributes.configuration.properties)).toContain(setting);
    }
  });
});
