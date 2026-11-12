import { describe, expect, it } from "vitest";
import { stateScopeFor, toRepoChangedPayload } from "../../src/host/repositories/repo-change.js";

describe("toRepoChangedPayload", () => {
  it("says history did not change for a save and for a config change", () => {
    expect(toRepoChangedPayload("worktree")).toEqual({ historyChanged: false });
    expect(toRepoChangedPayload("config")).toEqual({ historyChanged: false });
  });

  it("says history changed for every other reason", () => {
    for (const reason of ["watcher", "operation", "focus", "manual"] as const) {
      expect(toRepoChangedPayload(reason)).toEqual({ historyChanged: true });
    }
  });
});

describe("stateScopeFor", () => {
  it("reads only the work state after a save", () => {
    expect(stateScopeFor("worktree")).toBe("work");
  });

  it("reads everything after anything else, a config change included (it can move an upstream)", () => {
    for (const reason of ["config", "watcher", "operation", "focus", "manual"] as const) {
      expect(stateScopeFor(reason)).toBe("all");
    }
  });
});
