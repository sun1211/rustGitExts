import { describe, expect, it } from "vitest";
import { ScriptsService } from "../../src/services/scripts-service.js";
import { FakeKeyValueStore } from "../../src/testing/fakes.js";
import type { ProcessLauncher, LaunchRequest, LaunchResult } from "../../src/interfaces/platform.js";

class FakeProcessLauncher implements ProcessLauncher {
  readonly supports: ReadonlySet<"script">;
  readonly launched: LaunchRequest[] = [];
  private readonly result: LaunchResult;

  constructor(supportsScript = true, result: LaunchResult = { exitCode: 0 }) {
    this.supports = supportsScript ? new Set(["script"]) : new Set();
    this.result = result;
  }

  launch(request: LaunchRequest): Promise<LaunchResult> {
    this.launched.push(request);
    return Promise.resolve(this.result);
  }
}

describe("ScriptsService", () => {
  it("adds a script, assigning it an id, and persists it", () => {
    const store = new FakeKeyValueStore();
    const service = new ScriptsService(store, new FakeProcessLauncher());
    const added = service.add({ name: "Notify", command: "notify-send", arguments: "hi", event: undefined, enabled: true, askConfirmation: true, runInBackground: false });
    expect(added.id.length).toBeGreaterThan(0);
    expect(service.list()).toEqual([added]);

    const reloaded = new ScriptsService(store, new FakeProcessLauncher());
    expect(reloaded.list()).toEqual([added]);
  });

  it("update() merges a patch and remove() deletes the script", () => {
    const store = new FakeKeyValueStore();
    const service = new ScriptsService(store, new FakeProcessLauncher());
    const added = service.add({ name: "A", command: "a", arguments: "", event: undefined, enabled: true, askConfirmation: true, runInBackground: false });
    const updated = service.update(added.id, { name: "B" });
    expect(updated?.name).toBe("B");
    expect(service.list()).toHaveLength(1);

    service.remove(added.id);
    expect(service.list()).toHaveLength(0);
  });

  it("listForEvent returns only enabled scripts bound to that event", () => {
    const store = new FakeKeyValueStore();
    const service = new ScriptsService(store, new FakeProcessLauncher());
    service.add({ name: "on-commit", command: "a", arguments: "", event: "BeforeCommit", enabled: true, askConfirmation: true, runInBackground: false });
    service.add({ name: "disabled", command: "b", arguments: "", event: "BeforeCommit", enabled: false, askConfirmation: true, runInBackground: false });
    service.add({ name: "on-push", command: "c", arguments: "", event: "BeforePush", enabled: true, askConfirmation: true, runInBackground: false });
    expect(service.listForEvent("BeforeCommit").map((s) => s.name)).toEqual(["on-commit"]);
  });

  it("run() substitutes tokens and launches through the ProcessLauncher", async () => {
    const store = new FakeKeyValueStore();
    const launcher = new FakeProcessLauncher();
    const service = new ScriptsService(store, launcher);
    const added = service.add({ name: "greet", command: "echo", arguments: "{RepoName}", event: undefined, enabled: true, askConfirmation: true, runInBackground: false });
    const result = await service.run(added.id, { workingDir: "/repo", repoName: "myrepo" });
    expect(result).toEqual({ exitCode: 0 });
    expect(launcher.launched[0]).toEqual({ kind: "script", command: "echo", args: ["myrepo"], cwd: "/repo" });
  });

  it("run() throws when the launcher doesn't support the script kind", async () => {
    const store = new FakeKeyValueStore();
    const service = new ScriptsService(store, new FakeProcessLauncher(false));
    const added = service.add({ name: "x", command: "echo", arguments: "", event: undefined, enabled: true, askConfirmation: true, runInBackground: false });
    await expect(service.run(added.id, { workingDir: "/repo", repoName: "r" })).rejects.toThrow();
  });
});
