import { describe, expect, it } from "vitest";
import { RemoteService } from "../../src/services/remote-service.js";
import { OperationService } from "../../src/services/operation-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";

describe("RemoteService", () => {
  it("push defaults to no force flag (a colleague's commits are never silently overwritten)", async () => {
    const repository = new FakeGitRepository();
    const service = new RemoteService(new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" }));
    await service.push({ remote: "origin", fromBranch: "main" });
    expect(repository.executedCommands[0]?.argv).not.toContain("--force-with-lease");
    expect(repository.executedCommands[0]?.argv).not.toContain("--force");
  });

  it("fetch/pull/clone all mark accessesRemote", async () => {
    const repository = new FakeGitRepository();
    const service = new RemoteService(new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" }));
    await service.fetch();
    await service.pull({ remote: "origin", strategy: "merge" });
    await service.clone("u", "d");
    expect(repository.executedCommands.every((c) => c.accessesRemote)).toBe(true);
  });

  it("threads interactive hooks through to the repository for fetch/pull/push (the askpass bridge, convention §7.6)", async () => {
    const repository = new FakeGitRepository();
    const service = new RemoteService(new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" }));
    const onCredentialPrompt = async () => "answer";
    await service.fetch({}, undefined, { onCredentialPrompt });
    await service.pull({ remote: "origin", strategy: "merge" }, undefined, { onCredentialPrompt });
    await service.push({ remote: "origin", fromBranch: "main" }, undefined, { onCredentialPrompt });
    expect(repository.interactiveHooks).toEqual([{ onCredentialPrompt }, { onCredentialPrompt }, { onCredentialPrompt }]);
  });

  it("passes no interactive hooks when the caller doesn't supply any", async () => {
    const repository = new FakeGitRepository();
    const service = new RemoteService(new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" }));
    await service.fetch();
    expect(repository.interactiveHooks).toEqual([undefined]);
  });
});
