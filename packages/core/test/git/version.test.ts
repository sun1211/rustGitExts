import { describe, expect, it } from "vitest";
import {
  LAST_SUPPORTED_GIT_VERSION,
  compareGitVersion,
  isGitVersionAtLeast,
  isUnsupportedGitVersion,
  parseGitVersion,
  supportsGitFeature,
} from "../../src/git/version.js";

describe("parseGitVersion", () => {
  it("strips the 'git version' prefix", () => {
    expect(parseGitVersion("git version 2.43.0")).toEqual(
      expect.objectContaining({ major: 2, minor: 43, patch: 0, build: 0 }),
    );
  });
  it("handles a 4-part Windows build suffix that isn't numeric by ignoring it", () => {
    // "2.43.0.windows.1" → numeric parts are 2, 43, 0; "windows" is skipped, "1" becomes build via index shift avoided
    const v = parseGitVersion("2.43.0.windows.1");
    expect(v.major).toBe(2);
    expect(v.minor).toBe(43);
    expect(v.patch).toBe(0);
  });
  it("handles a bare version string with no prefix", () => {
    expect(parseGitVersion("2.53.0")).toEqual(expect.objectContaining({ major: 2, minor: 53, patch: 0 }));
  });
});

describe("compareGitVersion / isGitVersionAtLeast", () => {
  it("orders by major, then minor, then patch", () => {
    expect(compareGitVersion(parseGitVersion("2.44.0"), parseGitVersion("2.43.0"))).toBeGreaterThan(0);
    expect(compareGitVersion(parseGitVersion("2.43.1"), parseGitVersion("2.43.0"))).toBeGreaterThan(0);
    expect(compareGitVersion(parseGitVersion("2.43.0"), parseGitVersion("2.43.0"))).toBe(0);
  });
  it("isGitVersionAtLeast is inclusive", () => {
    expect(isGitVersionAtLeast(LAST_SUPPORTED_GIT_VERSION, LAST_SUPPORTED_GIT_VERSION)).toBe(true);
  });
});

describe("isUnsupportedGitVersion", () => {
  it("flags a version older than the Contract minimum (2.43.0)", () => {
    expect(isUnsupportedGitVersion(parseGitVersion("2.30.0"))).toBe(true);
    expect(isUnsupportedGitVersion(parseGitVersion("2.43.0"))).toBe(false);
    expect(isUnsupportedGitVersion(parseGitVersion("2.53.0"))).toBe(false);
  });
});

describe("supportsGitFeature", () => {
  it("gates a feature by its introduction version", () => {
    expect(supportsGitFeature(parseGitVersion("2.32.0"), "amendCommits")).toBe(true);
    expect(supportsGitFeature(parseGitVersion("2.31.0"), "amendCommits")).toBe(false);
  });
});
