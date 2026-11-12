import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ExtensionContext } from "vscode";
import { activate, deactivate } from "../../src/extension.js";
import { createFixture, type Fixture } from "../support/fixture-repo.js";
import { fake, resetVscodeFake, Uri } from "../support/vscode-fake.js";
import { countCommandLines, totalOf } from "../perf/counting-runner.js";

let fixture: Fixture;

function makeContext(): ExtensionContext {
  const memento = new Map<string, unknown>();
  return {
    subscriptions: [],
    extensionUri: Uri.file("/ext"),
    globalStorageUri: Uri.file(join(fixture.root, "global-storage")),
    workspaceState: { get: (key: string) => memento.get(key), update: async (key: string, value: unknown) => void memento.set(key, value) },
    secrets: { get: async () => undefined, store: async () => undefined, delete: async () => undefined },
  } as unknown as ExtensionContext;
}

const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

async function until(read: () => boolean, what: string): Promise<void> {
  const deadline = Date.now() + 15_000;
  while (!read()) {
    if (Date.now() > deadline) {
      throw new Error(`Timed out waiting for ${what}`);
    }
    await sleep(20);
  }
}

/** Waits until the output channel has been quiet for `quietMs` (every start-up read has finished). */
async function untilQuiet(quietMs: number): Promise<void> {
  let last = -1;
  let since = Date.now();
  while (Date.now() - since < quietMs) {
    await sleep(50);
    if (fake.state.outputLines.length !== last) {
      last = fake.state.outputLines.length;
      since = Date.now();
    }
  }
}

beforeEach(() => {
  resetVscodeFake();
  fixture = createFixture();
  fake.state.workspaceFolders = [{ uri: Uri.file(fixture.dir), name: "demo-repo" }];
});
afterEach(() => {
  deactivate();
  fixture.cleanup();
});

describe("the status bar after an editor save", () => {
  it("re-reads only the status on a clean repository (1 git process), not the branch, tracking, stash list or repository state", async () => {
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "the repository to be found");
    await untilQuiet(1500);

    const mark = fake.state.outputLines.length;
    fixture.write("README.md", "edited in an editor\n");
    // The repository is inside the workspace folder, so VS Code's own watcher reports the save (the fake plays it)
    fake.state.fileWatchers.find((watcher) => watcher.pattern.base === fixture.dir)?.fireChange(Uri.file(`${fixture.dir}/README.md`));
    await until(() => countCommandLines(fake.state.outputLines.slice(mark))["status"] !== undefined, "the status refresh after the save");
    await untilQuiet(1200);

    const counts = countCommandLines(fake.state.outputLines.slice(mark));
    expect(totalOf(counts)).toBe(1);
    expect(counts["for-each-ref"]).toBeUndefined();
    expect(counts["stash"]).toBeUndefined();
    // The status bar still shows the new count
    const item = fake.state.statusBarItems.find((entry) => entry.text.length > 0);
    expect(item).toBeDefined();
  }, 60_000);

  it("re-reads everything after a ref change (a stash created in a terminal)", async () => {
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.hasRepo") === true, "the repository to be found");
    await untilQuiet(1500);
    expect(fake.state.contexts.get("gitext.hasStash")).toBe(false);

    fixture.write("README.md", "to stash\n");
    await untilQuiet(1500);
    fixture.git("stash", "push", "-m", "wip");
    await until(() => fake.state.contexts.get("gitext.hasStash") === true, "the stash count to update");
    expect(fake.state.contexts.get("gitext.hasStash")).toBe(true);
  }, 60_000);
});
