import { describe, expect, it } from "vitest";
import { CommitService } from "../../src/services/commit-service.js";
import { OperationService } from "../../src/services/operation-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { ValidationError } from "../../src/errors/index.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";

function makeCommitService(repository: FakeGitRepository): CommitService {
  const operations = new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" });
  return new CommitService(repository, operations);
}

describe("CommitService.commit", () => {
  it("refuses to commit while there are unresolved merge conflicts", async () => {
    const repository = new FakeGitRepository();
    repository.state = { kind: "merging", hasConflicts: true };
    const service = makeCommitService(repository);
    await expect(service.commit({ message: "fix" })).rejects.toThrow(ValidationError);
    expect(repository.executedCommands).toHaveLength(0);
  });

  it("refuses an empty message unless allowEmptyMessage is set", async () => {
    const repository = new FakeGitRepository();
    const service = makeCommitService(repository);
    await expect(service.commit({ message: "   " })).rejects.toThrow(ValidationError);
  });

  it("allows an empty message when explicitly permitted", async () => {
    const repository = new FakeGitRepository();
    const service = makeCommitService(repository);
    await service.commit({ message: "", allowEmptyMessage: true });
    expect(repository.executedCommands).toHaveLength(1);
  });

  it("commits successfully with a clean state and a real message", async () => {
    const repository = new FakeGitRepository();
    const service = makeCommitService(repository);
    const result = await service.commit({ message: "fix bug" });
    expect(result.kind).toBe("succeeded");
    expect(repository.executedCommands[0]?.argv).toContain("commit");
  });

  it("commit while merging is allowed once conflicts are resolved (hasConflicts: false)", async () => {
    const repository = new FakeGitRepository();
    repository.state = { kind: "merging", hasConflicts: false };
    const service = makeCommitService(repository);
    await expect(service.commit({ message: "merge" })).resolves.toBeDefined();
  });
});
