import { describe, expect, it } from "vitest";
import { RemoteService } from "../../src/services/remote-service.js";
import { OperationService } from "../../src/services/operation-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";

describe("RemoteService", () => {
  it("push defaults to --force-with-lease", async () => {
    const repository = new FakeGitRepository();
    const service = new RemoteService(new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" }));
    await service.push({ remote: "origin", fromBranch: "main" });
    expect(repository.executedCommands[0]?.argv).toContain("--force-with-lease");
  });

  it("fetch/pull/clone all mark accessesRemote", async () => {
    const repository = new FakeGitRepository();
    const service = new RemoteService(new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" }));
    await service.fetch();
    await service.pull({ remote: "origin", strategy: "merge" });
    await service.clone("u", "d");
    expect(repository.executedCommands.every((c) => c.accessesRemote)).toBe(true);
  });
});
