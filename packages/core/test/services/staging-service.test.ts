import { describe, expect, it } from "vitest";
import { StagingService } from "../../src/services/staging-service.js";
import { OperationService } from "../../src/services/operation-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";

function makeStagingService(repository: FakeGitRepository): StagingService {
  const operations = new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" });
  return new StagingService(operations);
}

describe("StagingService.stageLines", () => {
  it("runs apply --check then apply --cached, in that order", async () => {
    const repository = new FakeGitRepository();
    const service = makeStagingService(repository);
    await service.stageLines("/tmp/patch.diff");
    expect(repository.executedCommands).toHaveLength(2);
    expect(repository.executedCommands[0]?.argv).toEqual(expect.arrayContaining(["--check"]));
    expect(repository.executedCommands[1]?.argv).not.toEqual(expect.arrayContaining(["--check"]));
    expect(repository.executedCommands[1]?.argv).toEqual(expect.arrayContaining(["--cached"]));
  });

  it("never runs the real apply when --check fails (convention §11.4)", async () => {
    const repository = new FakeGitRepository();
    repository.executeResults = [{ kind: "failed", stdout: "", stderr: "patch does not apply", exitCode: 1 }];
    const service = makeStagingService(repository);
    const result = await service.stageLines("/tmp/patch.diff");
    expect(result.kind).toBe("failed");
    expect(repository.executedCommands).toHaveLength(1); // only the --check call, apply never ran
  });
});

describe("StagingService.unstageLines", () => {
  it("runs apply --check --reverse then apply --cached --reverse", async () => {
    const repository = new FakeGitRepository();
    const service = makeStagingService(repository);
    await service.unstageLines("/tmp/patch.diff");
    expect(repository.executedCommands[0]?.argv).toEqual(expect.arrayContaining(["--check", "--reverse"]));
    expect(repository.executedCommands[1]?.argv).toEqual(expect.arrayContaining(["--cached", "--reverse"]));
  });
});

describe("StagingService.discardLines", () => {
  it("reverse-applies to the working tree only: --check --reverse, then apply --reverse without --cached", async () => {
    const repository = new FakeGitRepository();
    const service = makeStagingService(repository);
    await service.discardLines("/tmp/patch.diff");
    expect(repository.executedCommands).toHaveLength(2);
    expect(repository.executedCommands[0]?.argv).toEqual(expect.arrayContaining(["--check", "--reverse"]));
    expect(repository.executedCommands[1]?.argv).toEqual(expect.arrayContaining(["--reverse"]));
    // Discarding touches the working tree, never the index
    expect(repository.executedCommands[0]?.argv).not.toContain("--cached");
    expect(repository.executedCommands[1]?.argv).not.toContain("--cached");
  });

  it("never runs the real apply when --check fails, so the working tree is left untouched (convention §11.4)", async () => {
    const repository = new FakeGitRepository();
    repository.executeResults = [{ kind: "failed", stdout: "", stderr: "patch does not apply", exitCode: 1 }];
    const service = makeStagingService(repository);
    const result = await service.discardLines("/tmp/patch.diff");
    expect(result.kind).toBe("failed");
    expect(repository.executedCommands).toHaveLength(1);
  });
});
