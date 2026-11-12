import { describe, expect, it } from "vitest";
import { isSameRepoId, normalizeRepoId } from "../../src/features/repo-id.js";

describe("normalizeRepoId", () => {
  it("drops trailing separators of either kind", () => {
    expect(normalizeRepoId("/work/repo/")).toBe("/work/repo");
    expect(normalizeRepoId("/work/repo//")).toBe("/work/repo");
    expect(normalizeRepoId("C:\\work\\repo\\")).toBe("C:\\work\\repo");
  });

  it("keeps a path without one, and the roots", () => {
    expect(normalizeRepoId("/work/repo")).toBe("/work/repo");
    expect(normalizeRepoId("/")).toBe("/");
    expect(normalizeRepoId("C:\\")).toBe("C:\\");
    expect(normalizeRepoId("")).toBe("");
  });
});

describe("isSameRepoId", () => {
  it("matches the same folder spelled with and without a trailing separator", () => {
    expect(isSameRepoId("/work/repo", "/work/repo/")).toBe(true);
  });

  it("does not match different folders, nor a folder and its prefix", () => {
    expect(isSameRepoId("/work/repo", "/work/other")).toBe(false);
    expect(isSameRepoId("/work/repo", "/work/repo2")).toBe(false);
  });

  it("is case-sensitive (a case-insensitive file system is not assumed)", () => {
    expect(isSameRepoId("/Work/Repo", "/work/repo")).toBe(false);
  });
});
