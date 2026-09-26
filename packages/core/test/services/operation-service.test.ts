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

  it("relays a running command's live progress text, tagged with the repository", async () => {
    const repository = new FakeGitRepository();
    repository.progressChunks = ["Compressing objects:  50% (1/2)\r", "Writing objects: 100% (3/3), done.\n"];
    const operations = new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" });
    const seen: { repoId: string; text: string }[] = [];
    const off = operations.onProgress((event) => seen.push({ repoId: event.repoId, text: event.text }));

    await operations.execute({ argv: ["push", "--progress"], accessesRemote: true, changesRepoState: true, kind: "mutate" });
    off();
    expect(seen).toEqual([
      { repoId: "/repo", text: "Compressing objects:  50% (1/2)\r" },
      { repoId: "/repo", text: "Writing objects: 100% (3/3), done.\n" },
    ]);
  });

  it("also hands progress to the caller's own sink", async () => {
    const repository = new FakeGitRepository();
    repository.progressChunks = ["Receiving objects: 10% (1/10)\r"];
    const operations = new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" });
    const chunks: string[] = [];
    await operations.execute({ argv: ["fetch"], accessesRemote: true, changesRepoState: true, kind: "mutate" }, { onProgress: (text) => chunks.push(text) });
    expect(chunks).toEqual(["Receiving objects: 10% (1/10)\r"]);
  });

  it("cancelRunning() aborts a command in flight, which settles as cancelled (Stop in the process window)", async () => {
    const repository = new FakeGitRepository();
    let release: () => void = () => undefined;
    repository.executeGate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const operations = new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" });

    const pending = operations.execute({ argv: ["clone"], accessesRemote: true, changesRepoState: true, kind: "mutate" });
    // Let execute() reach the gate before stopping it
    await Promise.resolve();
    expect(operations.cancelRunning()).toBe(1);
    expect((await pending).kind).toBe("cancelled");
    // Nothing is left running afterwards, so a second Stop is a no-op
    expect(operations.cancelRunning()).toBe(0);
    release();
  });

  it("does not announce repoChanged for a command that was stopped", async () => {
    const repository = new FakeGitRepository();
    repository.executeGate = new Promise<void>(() => undefined);
    const bus = new RepoChangedBus();
    const events: string[] = [];
    bus.onChanged((event) => events.push(event.reason));
    const operations = new OperationService({ repository, bus, repoId: "/repo" });
    const pending = operations.execute({ argv: ["pull"], accessesRemote: true, changesRepoState: true, kind: "mutate" });
    await Promise.resolve();
    operations.cancelRunning();
    await pending;
    expect(events).toEqual([]);
  });

  it("aborts when the caller's own signal aborts", async () => {
    const repository = new FakeGitRepository();
    repository.executeGate = new Promise<void>(() => undefined);
    const operations = new OperationService({ repository, bus: new RepoChangedBus(), repoId: "/repo" });
    const controller = new AbortController();
    const pending = operations.execute({ argv: ["fetch"], accessesRemote: true, changesRepoState: true, kind: "mutate" }, undefined, controller.signal);
    await Promise.resolve();
    controller.abort();
    expect((await pending).kind).toBe("cancelled");
  });
});
