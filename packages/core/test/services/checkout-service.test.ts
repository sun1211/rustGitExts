import { describe, expect, it } from "vitest";
import { CheckoutService } from "../../src/services/checkout-service.js";
import { OperationService } from "../../src/services/operation-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";
import type { GitItemStatus } from "../../src/domain/models/status.js";
import { toRelativePath } from "../../src/domain/primitives.js";

function makeOperations(repository: FakeGitRepository): OperationService {
  return new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" });
}

const DIRTY_FILE: GitItemStatus = { path: toRelativePath("a.txt"), staged: "modified", unstaged: "unmodified", isConflicted: false, isNew: false, isRenamed: false, oldPath: undefined, isSubmodule: false };

describe("CheckoutService", () => {
  it("checkoutBranch issues a plain checkout when localChanges is not set", async () => {
    const repository = new FakeGitRepository();
    const service = new CheckoutService(repository, makeOperations(repository));
    await service.checkoutBranch("feature");
    expect(repository.executedCommands.map((c) => c.argv)).toEqual([["checkout", "feature"]]);
  });

  it("checkoutRevision passes --force through for the reset local-changes action", async () => {
    const repository = new FakeGitRepository();
    const service = new CheckoutService(repository, makeOperations(repository));
    await service.checkoutRevision("abc123", "reset");
    expect(repository.executedCommands.map((c) => c.argv)).toEqual([["checkout", "--force", "abc123"]]);
  });

  describe("localChanges: 'stash'", () => {
    it("skips stashing entirely when the working tree is clean", async () => {
      const repository = new FakeGitRepository();
      repository.status = [];
      const service = new CheckoutService(repository, makeOperations(repository));
      const result = await service.checkoutRevision("abc123", "stash");
      expect(result.kind).toBe("succeeded");
      expect(repository.executedCommands.map((c) => c.argv)).toEqual([["checkout", "abc123"]]);
    });

    it("stashes, checks out, then pops the stash back when the working tree is dirty", async () => {
      const repository = new FakeGitRepository();
      repository.status = [DIRTY_FILE];
      const service = new CheckoutService(repository, makeOperations(repository));
      const result = await service.checkoutBranch("feature", { localChanges: "stash" });
      expect(result.kind).toBe("succeeded");
      expect(repository.executedCommands.map((c) => c.argv)).toEqual([["stash", "push"], ["checkout", "feature"], ["stash", "pop"]]);
    });

    it("stops after the stash push and never checks out if the stash itself fails", async () => {
      const repository = new FakeGitRepository();
      repository.status = [DIRTY_FILE];
      repository.executeResults = [{ kind: "failed", stdout: "", stderr: "cannot stash", exitCode: 1 }];
      const service = new CheckoutService(repository, makeOperations(repository));
      const result = await service.checkoutBranch("feature", { localChanges: "stash" });
      expect(result.kind).toBe("failed");
      expect(repository.executedCommands.map((c) => c.argv)).toEqual([["stash", "push"]]);
    });

    it("reports the pop's own failure (e.g. a conflict) as the operation's result, leaving the stash entry in place", async () => {
      const repository = new FakeGitRepository();
      repository.status = [DIRTY_FILE];
      const succeeded = { kind: "succeeded", stdout: "", stderr: "", exitCode: 0 } as const;
      const popConflict = { kind: "failed", stdout: "", stderr: "conflict applying stash", exitCode: 1 } as const;
      repository.executeResults = [succeeded, succeeded, popConflict];
      const service = new CheckoutService(repository, makeOperations(repository));
      const result = await service.checkoutBranch("feature", { localChanges: "stash" });
      expect(result).toEqual(popConflict);
      expect(repository.executedCommands.map((c) => c.argv)).toEqual([["stash", "push"], ["checkout", "feature"], ["stash", "pop"]]);
    });
  });
});
