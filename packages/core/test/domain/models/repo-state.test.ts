import { describe, expect, it } from "vitest";
import { getRepoStateLabel, hasUnresolvedConflicts, isRepoBusy, type RepoState } from "../../../src/domain/models/repo-state.js";

describe("isRepoBusy", () => {
  it("is false only for clean", () => {
    expect(isRepoBusy({ kind: "clean" })).toBe(false);
    expect(isRepoBusy({ kind: "bisecting" })).toBe(true);
  });
});

describe("hasUnresolvedConflicts", () => {
  it("reads the hasConflicts field for operation states", () => {
    const merging: RepoState = { kind: "merging", hasConflicts: true };
    expect(hasUnresolvedConflicts(merging)).toBe(true);
    expect(hasUnresolvedConflicts({ kind: "merging", hasConflicts: false })).toBe(false);
  });
  it("is false for clean and bisecting (no conflict concept)", () => {
    expect(hasUnresolvedConflicts({ kind: "clean" })).toBe(false);
    expect(hasUnresolvedConflicts({ kind: "bisecting" })).toBe(false);
  });
});

describe("getRepoStateLabel", () => {
  it("returns a stable label per kind", () => {
    expect(getRepoStateLabel({ kind: "rebasing-interactive", step: 1, total: 3, hasConflicts: false })).toBe(
      "rebasing (interactive)",
    );
  });
});
