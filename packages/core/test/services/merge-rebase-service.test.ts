import { describe, expect, it } from "vitest";
import { BisectService, CherryPickService, ConflictService, MergeService, RebaseService, RevertService } from "../../src/services/merge-rebase-service.js";
import { OperationService } from "../../src/services/operation-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";
import type { Conflict } from "../../src/domain/models/conflict.js";
import { parseObjectId } from "../../src/domain/primitives.js";
import { toRelativePath } from "../../src/domain/primitives.js";

function makeOperations(repository: FakeGitRepository): OperationService {
  return new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" });
}

describe("MergeService", () => {
  it("merge runs `git merge <branch>`", async () => {
    const repository = new FakeGitRepository();
    const service = new MergeService(makeOperations(repository));
    await service.merge("feature");
    expect(repository.executedCommands[0]?.argv).toEqual(["merge", "feature"]);
  });

  it("abort and continue run the right escape-hatch commands", async () => {
    const repository = new FakeGitRepository();
    const service = new MergeService(makeOperations(repository));
    await service.abort();
    await service.continue();
    expect(repository.executedCommands[0]?.argv).toEqual(["merge", "--abort"]);
    expect(repository.executedCommands[1]?.argv).toEqual(["commit", "--no-edit"]);
  });
});

describe("RebaseService", () => {
  it("rebase, abort, continue, skip, editTodo all issue the matching command", async () => {
    const repository = new FakeGitRepository();
    const service = new RebaseService(makeOperations(repository));
    await service.rebase({ branchName: "main" });
    await service.abort();
    await service.continue();
    await service.skip();
    await service.editTodo();
    expect(repository.executedCommands.map((c) => c.argv)).toEqual([
      ["rebase", "main"],
      ["rebase", "--abort"],
      ["rebase", "--continue"],
      ["rebase", "--skip"],
      ["rebase", "--edit-todo"],
    ]);
  });
});

describe("CherryPickService", () => {
  it("cherryPick runs `git cherry-pick <objectId>`, continue commits like a merge", async () => {
    const repository = new FakeGitRepository();
    const service = new CherryPickService(makeOperations(repository));
    await service.cherryPick("abc123");
    await service.continue();
    expect(repository.executedCommands[0]?.argv).toEqual(["cherry-pick", "abc123"]);
    expect(repository.executedCommands[1]?.argv).toEqual(["commit", "--no-edit"]);
  });
});

describe("RevertService", () => {
  it("revert runs `git revert <objectId>`", async () => {
    const repository = new FakeGitRepository();
    const service = new RevertService(makeOperations(repository));
    await service.revert("abc123");
    expect(repository.executedCommands[0]?.argv).toEqual(["revert", "abc123"]);
  });
});

describe("BisectService", () => {
  it("start/markGood/markBad/skip/stop each issue the matching command", async () => {
    const repository = new FakeGitRepository();
    const service = new BisectService(makeOperations(repository));
    await service.start();
    await service.markGood("good-sha");
    await service.markBad("bad-sha");
    await service.skip();
    await service.stop();
    expect(repository.executedCommands.map((c) => c.argv)).toEqual([
      ["bisect", "start"],
      ["bisect", "good", "good-sha"],
      ["bisect", "bad", "bad-sha"],
      ["bisect", "skip"],
      ["bisect", "reset"],
    ]);
  });

  it("markGood/markBad default to the current commit when no objectId is given", async () => {
    const repository = new FakeGitRepository();
    const service = new BisectService(makeOperations(repository));
    await service.markGood();
    expect(repository.executedCommands[0]?.argv).toEqual(["bisect", "good"]);
  });
});

describe("ConflictService", () => {
  it("list delegates to the repository's getConflicts", async () => {
    const repository = new FakeGitRepository();
    const conflict: Conflict = {
      filename: toRelativePath("a.txt"),
      base: { objectId: parseObjectId("1".repeat(40)), mode: "100644" },
      local: { objectId: parseObjectId("2".repeat(40)), mode: "100644" },
      remote: { objectId: parseObjectId("3".repeat(40)), mode: "100644" },
    };
    repository.conflicts = [conflict];
    const service = new ConflictService(repository, makeOperations(repository));
    expect(await service.list()).toEqual([conflict]);
  });

  it("resolve('ours') checks out --ours then stages the path", async () => {
    const repository = new FakeGitRepository();
    const service = new ConflictService(repository, makeOperations(repository));
    await service.resolve("a.txt", "ours");
    expect(repository.executedCommands[0]?.argv).toEqual(["checkout", "--ours", "--", "a.txt"]);
    expect(repository.executedCommands[1]?.argv).toEqual(["add", "--", "a.txt"]);
  });

  it("resolve('manual') just stages the path", async () => {
    const repository = new FakeGitRepository();
    const service = new ConflictService(repository, makeOperations(repository));
    await service.resolve("a.txt", "manual");
    expect(repository.executedCommands).toHaveLength(1);
    expect(repository.executedCommands[0]?.argv).toEqual(["add", "--", "a.txt"]);
  });

  it("resolve('delete') removes the path instead of staging it", async () => {
    const repository = new FakeGitRepository();
    const service = new ConflictService(repository, makeOperations(repository));
    await service.resolve("a.txt", "delete");
    expect(repository.executedCommands).toHaveLength(1);
    expect(repository.executedCommands[0]?.argv).toEqual(["rm", "--", "a.txt"]);
  });

  it("resolve('ours') never stages when the checkout itself fails", async () => {
    const repository = new FakeGitRepository();
    repository.executeResults = [{ kind: "failed", stdout: "", stderr: "error: pathspec did not match", exitCode: 1 }];
    const service = new ConflictService(repository, makeOperations(repository));
    const result = await service.resolve("a.txt", "ours");
    expect(result.kind).toBe("failed");
    expect(repository.executedCommands).toHaveLength(1);
  });
});
