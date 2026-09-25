import { describe, expect, it } from "vitest";
import {
  ArchiveService,
  MaintenanceService,
  PatchService,
  SparseCheckoutService,
  SubmoduleService,
  WorktreeService,
} from "../../src/services/repo-tools-service.js";
import { OperationService } from "../../src/services/operation-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";
import type { Submodule, Worktree } from "../../src/domain/models/submodule.js";
import { parseObjectId, toRelativePath } from "../../src/domain/primitives.js";

function makeOperations(repository: FakeGitRepository): OperationService {
  return new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" });
}

describe("SubmoduleService", () => {
  it("list delegates to the repository", async () => {
    const repository = new FakeGitRepository();
    const submodule: Submodule = {
      name: "lib",
      path: toRelativePath("lib"),
      url: "https://example.com/lib.git",
      state: "up-to-date",
      commitId: parseObjectId("1".repeat(40)),
      expectedCommitId: undefined,
      isDirty: false,
    };
    repository.submodules = [submodule];
    const service = new SubmoduleService(repository, makeOperations(repository));
    expect(await service.list()).toEqual([submodule]);
  });

  it("add/update/sync issue the matching commands", async () => {
    const repository = new FakeGitRepository();
    const service = new SubmoduleService(repository, makeOperations(repository));
    await service.add("https://example.com/lib.git", "lib");
    await service.update(["lib"]);
    await service.sync("lib");
    expect(repository.executedCommands[0]?.argv).toEqual(["submodule", "add", "https://example.com/lib.git", "lib"]);
    expect(repository.executedCommands[1]?.argv).toEqual(expect.arrayContaining(["submodule", "update", "--init", "--recursive", "--", "lib"]));
    expect(repository.executedCommands[2]?.argv).toEqual(["submodule", "sync", "lib"]);
  });
});

describe("WorktreeService", () => {
  it("list delegates to the repository", async () => {
    const repository = new FakeGitRepository();
    const worktree: Worktree = {
      path: "/repo-wt",
      headObjectId: parseObjectId("1".repeat(40)),
      branch: "feature",
      isBare: false,
      isDetached: false,
      isLocked: false,
      lockReason: undefined,
      isPrunable: false,
      pruneReason: undefined,
    };
    repository.worktrees = [worktree];
    const service = new WorktreeService(repository, makeOperations(repository));
    expect(await service.list()).toEqual([worktree]);
  });

  it("add/remove/prune issue the matching commands", async () => {
    const repository = new FakeGitRepository();
    const service = new WorktreeService(repository, makeOperations(repository));
    await service.add("/repo-wt", "feature");
    await service.remove("/repo-wt", true);
    await service.prune();
    expect(repository.executedCommands[0]?.argv).toEqual(["worktree", "add", "/repo-wt", "feature"]);
    expect(repository.executedCommands[1]?.argv).toEqual(["worktree", "remove", "--force", "/repo-wt"]);
    expect(repository.executedCommands[2]?.argv).toEqual(["worktree", "prune"]);
  });
});

describe("SparseCheckoutService", () => {
  it("init defaults to cone mode", async () => {
    const repository = new FakeGitRepository();
    const service = new SparseCheckoutService(makeOperations(repository));
    await service.init();
    expect(repository.executedCommands[0]?.argv).toEqual(["sparse-checkout", "init", "--cone"]);
  });

  it("set replaces the pattern list", async () => {
    const repository = new FakeGitRepository();
    const service = new SparseCheckoutService(makeOperations(repository));
    await service.set(["src", "docs"]);
    expect(repository.executedCommands[0]?.argv).toEqual(["sparse-checkout", "set", "src", "docs"]);
  });

  it("list parses non-empty lines from stdout", async () => {
    const repository = new FakeGitRepository();
    repository.defaultExecuteResult = { kind: "succeeded", stdout: "src\ndocs\n", stderr: "", exitCode: 0 };
    const service = new SparseCheckoutService(makeOperations(repository));
    expect(await service.list()).toEqual(["src", "docs"]);
  });

  it("list returns empty on failure", async () => {
    const repository = new FakeGitRepository();
    repository.defaultExecuteResult = { kind: "failed", stdout: "", stderr: "not enabled", exitCode: 1 };
    const service = new SparseCheckoutService(makeOperations(repository));
    expect(await service.list()).toEqual([]);
  });
});

describe("ArchiveService", () => {
  it("create issues the archive command", async () => {
    const repository = new FakeGitRepository();
    const service = new ArchiveService(makeOperations(repository));
    await service.create("HEAD", "/tmp/out.zip");
    expect(repository.executedCommands[0]?.argv).toEqual(["archive", "--format=zip", "-o", "/tmp/out.zip", "HEAD"]);
  });
});

describe("PatchService", () => {
  it("formatPatch issues the format-patch command", async () => {
    const repository = new FakeGitRepository();
    const service = new PatchService(makeOperations(repository));
    await service.formatPatch("main..feature", "/tmp/patches");
    expect(repository.executedCommands[0]?.argv).toEqual(["format-patch", "-o", "/tmp/patches", "main..feature"]);
  });
});

describe("MaintenanceService", () => {
  it("gc/fsck issue the matching commands", async () => {
    const repository = new FakeGitRepository();
    const service = new MaintenanceService(makeOperations(repository));
    await service.gc();
    await service.fsck();
    expect(repository.executedCommands[0]?.argv).toEqual(["gc"]);
    expect(repository.executedCommands[1]?.argv).toEqual(["fsck", "--full"]);
  });
});
