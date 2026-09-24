import { describe, expect, it } from "vitest";
import {
  canAbortOperation,
  canCommit,
  canContinueOperation,
  canStartNewOperation,
} from "../../../src/domain/rules/repo-state-gating.js";

describe("repo-state gating (convention §11.4: RepoState gates other operations)", () => {
  it("commit is blocked only while conflicts are unresolved", () => {
    expect(canCommit({ kind: "merging", hasConflicts: true })).toBe(false);
    expect(canCommit({ kind: "merging", hasConflicts: false })).toBe(true);
    expect(canCommit({ kind: "clean" })).toBe(true);
  });

  it("a new operation can only start from clean", () => {
    expect(canStartNewOperation({ kind: "clean" })).toBe(true);
    expect(canStartNewOperation({ kind: "rebasing", step: 1, total: 2, hasConflicts: false })).toBe(false);
  });

  it("continue is offered for any in-progress operation except bisect", () => {
    expect(canContinueOperation({ kind: "cherry-picking", hasConflicts: true })).toBe(true);
    expect(canContinueOperation({ kind: "bisecting" })).toBe(false);
    expect(canContinueOperation({ kind: "clean" })).toBe(false);
  });

  it("abort is always available for any in-progress operation (safety rule)", () => {
    expect(canAbortOperation({ kind: "rebasing-interactive", step: 1, total: 5, hasConflicts: true })).toBe(true);
    expect(canAbortOperation({ kind: "bisecting" })).toBe(true);
    expect(canAbortOperation({ kind: "clean" })).toBe(false);
  });
});
