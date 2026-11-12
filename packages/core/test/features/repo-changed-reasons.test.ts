import { describe, expect, it } from "vitest";
import { dependencyOf, isHistoryAffecting, toRepoChangedReason, type RepoChangedReason } from "../../src/features/repo-changed/reasons.js";
import * as bus from "../../src/services/repo-changed-bus.js";

const ALL: readonly RepoChangedReason[] = ["operation", "watcher", "worktree", "config", "focus", "manual"];

describe("dependencyOf", () => {
  it.each([
    ["worktree", "worktree"],
    ["config", "config"],
    ["watcher", "history"],
    ["operation", "explicit"],
    ["focus", "explicit"],
    ["manual", "explicit"],
  ] as const)("%s depends on %s", (reason, dependency) => {
    expect(dependencyOf(reason)).toBe(dependency);
  });
});

describe("isHistoryAffecting", () => {
  it("is false for working-tree and config changes and true for every other reason", () => {
    expect(ALL.filter((reason) => !isHistoryAffecting(reason))).toEqual(["worktree", "config"]);
  });
});

describe("toRepoChangedReason", () => {
  it("accepts every known reason and nothing else", () => {
    for (const reason of ALL) {
      expect(toRepoChangedReason(reason)).toBe(reason);
    }
    expect(toRepoChangedReason("nope")).toBeUndefined();
    expect(toRepoChangedReason(undefined)).toBeUndefined();
    expect(toRepoChangedReason(3)).toBeUndefined();
  });
});

describe("the bus module", () => {
  it("re-exports the same functions, so services and hooks agree", () => {
    expect(bus.dependencyOf).toBe(dependencyOf);
    expect(bus.isHistoryAffecting).toBe(isHistoryAffecting);
  });
});
