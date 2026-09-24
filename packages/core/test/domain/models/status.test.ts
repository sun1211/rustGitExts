import { describe, expect, it } from "vitest";
import {
  compareItemStatusName,
  computeItemStatusPath,
  invertItemStatus,
  isItemAdded,
  isItemUncommitted,
  isItemUncommittedAdded,
  type GitItemStatus,
} from "../../../src/domain/models/status.js";
import { toRelativePath } from "../../../src/domain/primitives.js";

function makeStatus(overrides: Partial<GitItemStatus> = {}): GitItemStatus {
  return {
    name: "src/file.ts",
    oldName: undefined,
    path: toRelativePath("src"),
    errorMessage: undefined,
    treeId: undefined,
    renameCopyPercentage: undefined,
    staged: "none",
    isTracked: true,
    isDeleted: false,
    isChanged: false,
    isNew: false,
    isIgnored: false,
    isRenamed: false,
    isCopied: false,
    isUnmerged: false,
    isAssumeUnchanged: false,
    isSkipWorktree: false,
    isSubmodule: false,
    isDirty: false,
    isStatusOnly: false,
    isRangeDiff: false,
    ...overrides,
  };
}

describe("computeItemStatusPath", () => {
  it("returns the parent directory of a nested file", () => {
    expect(computeItemStatusPath("src/domain/file.ts")).toBe("src/domain");
  });
  it("returns the empty path for a root-level file", () => {
    expect(computeItemStatusPath("file.ts")).toBe("");
  });
  it("returns the empty path for an empty name", () => {
    expect(computeItemStatusPath("")).toBe("");
  });
  it("handles a trailing slash (directory entry)", () => {
    expect(computeItemStatusPath("src/domain/")).toBe("src");
  });
});

describe("derived flags", () => {
  it("isAdded is true for new or copied", () => {
    expect(isItemAdded(makeStatus({ isNew: true }))).toBe(true);
    expect(isItemAdded(makeStatus({ isCopied: true }))).toBe(true);
    expect(isItemAdded(makeStatus())).toBe(false);
  });

  it("isUncommitted is true for work-tree/index staging", () => {
    expect(isItemUncommitted(makeStatus({ staged: "work-tree" }))).toBe(true);
    expect(isItemUncommitted(makeStatus({ staged: "index" }))).toBe(true);
    expect(isItemUncommitted(makeStatus({ staged: "none" }))).toBe(false);
  });

  it("isUncommittedAdded requires both", () => {
    expect(isItemUncommittedAdded(makeStatus({ staged: "index", isNew: true }))).toBe(true);
    expect(isItemUncommittedAdded(makeStatus({ staged: "none", isNew: true }))).toBe(false);
  });
});

describe("invertItemStatus", () => {
  it("swaps new/deleted and name/oldName for a rename", () => {
    const status = makeStatus({ isRenamed: true, name: "new.ts", oldName: "old.ts", isNew: true, isDeleted: false });
    const inverted = invertItemStatus(status);
    expect(inverted.name).toBe("old.ts");
    expect(inverted.oldName).toBe("new.ts");
    expect(inverted.isNew).toBe(false);
    expect(inverted.isDeleted).toBe(true);
  });

  it("swaps new/deleted without touching name for a non-rename", () => {
    const status = makeStatus({ isNew: true });
    const inverted = invertItemStatus(status);
    expect(inverted.name).toBe(status.name);
    expect(inverted.isNew).toBe(false);
    expect(inverted.isDeleted).toBe(true);
  });
});

describe("compareItemStatusName", () => {
  it("orders by name, then oldName", () => {
    expect(compareItemStatusName(makeStatus({ name: "a" }), makeStatus({ name: "b" }))).toBeLessThan(0);
    expect(
      compareItemStatusName(
        makeStatus({ name: "same", oldName: "a" }),
        makeStatus({ name: "same", oldName: "b" }),
      ),
    ).toBeLessThan(0);
  });
});
