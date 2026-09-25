import { describe, expect, it } from "vitest";
import { OperationService } from "../../src/services/operation-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { readCommand } from "../../src/git/commands/types.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";

describe("OperationService", () => {
  it("fires repoChanged only for a succeeded, state-changing command", async () => {
    const repository = new FakeGitRepository();
    const bus = new RepoChangedBus();
    const events: string[] = [];
    bus.onChanged((e) => events.push(e.reason));
    const operations = new OperationService({ repository, bus, repoId: "/repo" });

    await operations.execute({ argv: ["commit"], accessesRemote: false, changesRepoState: true, kind: "mutate" });
    expect(events).toEqual(["operation"]);
  });

  it("does not fire repoChanged for a read command", async () => {
    const repository = new FakeGitRepository();
    const bus = new RepoChangedBus();
    const events: string[] = [];
    bus.onChanged((e) => events.push(e.reason));
    const operations = new OperationService({ repository, bus, repoId: "/repo" });

    await operations.execute(readCommand(["status"]));
    expect(events).toEqual([]);
  });

  it("does not fire repoChanged when the command failed", async () => {
    const repository = new FakeGitRepository();
    repository.defaultExecuteResult = { kind: "failed", stdout: "", stderr: "err", exitCode: 1 };
    const bus = new RepoChangedBus();
    const events: string[] = [];
    bus.onChanged((e) => events.push(e.reason));
    const operations = new OperationService({ repository, bus, repoId: "/repo" });

    await operations.execute({ argv: ["commit"], accessesRemote: false, changesRepoState: true, kind: "mutate" });
    expect(events).toEqual([]);
  });

  it("fires repoChanged for a failed command when notifyOnFailure is set (e.g. a conflicted merge)", async () => {
    const repository = new FakeGitRepository();
    repository.defaultExecuteResult = { kind: "failed", stdout: "", stderr: "CONFLICT", exitCode: 1 };
    const bus = new RepoChangedBus();
    const events: string[] = [];
    bus.onChanged((e) => events.push(e.reason));
    const operations = new OperationService({ repository, bus, repoId: "/repo" });

    await operations.execute({ argv: ["merge", "feature"], accessesRemote: false, changesRepoState: true, kind: "mutate" }, undefined, undefined, {
      notifyOnFailure: true,
    });
    expect(events).toEqual(["operation"]);
  });
});
