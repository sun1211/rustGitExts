import { mkdirSync, mkdtempSync, realpathSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { ExtensionContext } from "vscode";
import { activate, deactivate } from "../../src/extension.js";
import { planSourceControlOpens, SOURCE_CONTROL_OPEN_LIMIT } from "../../src/host/repositories/source-control.js";
import { createFakeGitApi, fake, resetVscodeFake, Uri } from "../support/vscode-fake.js";

describe("planSourceControlOpens", () => {
  const paths = Array.from({ length: 30 }, (_, index) => `/work/repo-${String(index).padStart(2, "0")}`);

  it("opens at most the limit and counts the rest as skipped", () => {
    const plan = planSourceControlOpens(paths, [], new Set());
    expect(plan.toOpen).toHaveLength(SOURCE_CONTROL_OPEN_LIMIT);
    expect(plan.skipped).toBe(20);
    expect(plan.toOpen[0]).toBe("/work/repo-00");
  });

  it("puts the preferred repositories first (the active one, then the ones opened by hand)", () => {
    const plan = planSourceControlOpens(paths, ["/work/repo-25", "/work/repo-07"], new Set());
    expect(plan.toOpen.slice(0, 3)).toEqual(["/work/repo-25", "/work/repo-07", "/work/repo-00"]);
  });

  it("ignores a preferred path that is not a candidate", () => {
    const plan = planSourceControlOpens(["/a", "/b"], ["/elsewhere"], new Set());
    expect(plan.toOpen).toEqual(["/a", "/b"]);
  });

  it("does not open again what was opened earlier, and what was opened counts against the limit", () => {
    const opened = new Set(paths.slice(0, 4));
    const plan = planSourceControlOpens(paths, [], opened);
    expect(plan.toOpen).toEqual(paths.slice(4, SOURCE_CONTROL_OPEN_LIMIT));
    expect(plan.skipped).toBe(20);
  });

  it("opens nothing once the limit is used up", () => {
    const plan = planSourceControlOpens(paths, [], new Set(paths.slice(0, SOURCE_CONTROL_OPEN_LIMIT)));
    expect(plan.toOpen).toEqual([]);
    expect(plan.skipped).toBe(20);
  });

  it("skips nothing for a short list", () => {
    expect(planSourceControlOpens(["/a", "/b"], [], new Set())).toEqual({ toOpen: ["/a", "/b"], skipped: 0 });
  });
});

describe("mirroring the repository list into Source Control", () => {
  let root: string;
  let workspace: string;

  function makeContext(): ExtensionContext {
    const memento = new Map<string, unknown>();
    return {
      subscriptions: [],
      extensionUri: Uri.file("/ext"),
      globalStorageUri: Uri.file(join(root, "global-storage")),
      workspaceState: { get: (key: string) => memento.get(key), update: async (key: string, value: unknown) => void memento.set(key, value) },
      secrets: { get: async () => undefined, store: async () => undefined, delete: async () => undefined },
    } as unknown as ExtensionContext;
  }

  async function until(read: () => boolean, what: string): Promise<void> {
    const deadline = Date.now() + 10_000;
    while (!read()) {
      if (Date.now() > deadline) {
        throw new Error(`Timed out waiting for ${what}`);
      }
      await new Promise((resolve) => setTimeout(resolve, 20));
    }
  }

  beforeEach(() => {
    resetVscodeFake();
    root = realpathSync(mkdtempSync(join(tmpdir(), "gitext-scm-")));
    workspace = join(root, "projects");
    // 30 folders that look like repositories to the discovery (a `.git` folder is enough to list them)
    for (let index = 0; index < 30; index += 1) {
      mkdirSync(join(workspace, `repo-${String(index).padStart(2, "0")}`, ".git"), { recursive: true });
    }
    fake.state.workspaceFolders = [{ uri: Uri.file(workspace), name: "projects" }];
  });

  afterEach(() => {
    deactivate();
    rmSync(root, { recursive: true, force: true });
  });

  it("opens nothing in Source Control with the default settings", async () => {
    const api = createFakeGitApi();
    fake.state.gitApi = api;
    await activate(makeContext());
    await until(() => fake.state.contexts.get("gitext.repoCount") === 30, "30 repositories");
    // Give a late discovery pass the chance to open something, if it were going to
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(api.openedPaths).toEqual([]);
  });

  it("with the setting on opens at most 10, says what it left out, and opens nothing more on a second discovery", async () => {
    const api = createFakeGitApi();
    fake.state.gitApi = api;
    fake.state.config["gitext.showAllRepositoriesInSourceControl"] = true;
    await activate(makeContext());
    await until(() => api.openedPaths.length === SOURCE_CONTROL_OPEN_LIMIT, "10 repositories in Source Control");
    expect(api.openedPaths).toHaveLength(SOURCE_CONTROL_OPEN_LIMIT);
    const skippedLines = fake.state.outputLines.filter((line) => line.includes("skipped 20 more"));
    expect(skippedLines).toHaveLength(1);
    expect(skippedLines[0]).toContain("gitext.showAllRepositoriesInSourceControl");

    // A workspace folder change re-runs discovery: nothing is opened a second time, and the same number is not logged again
    const callsBefore = api.openedPaths.length;
    fake.state.foldersListeners.fire();
    await new Promise((resolve) => setTimeout(resolve, 600));
    expect(api.openedPaths).toHaveLength(callsBefore);
    expect(fake.state.outputLines.filter((line) => line.includes("skipped 20 more"))).toHaveLength(1);
  });

  it("opens the active repository first, even when it sorts last", async () => {
    const api = createFakeGitApi();
    fake.state.gitApi = api;
    fake.state.config["gitext.showAllRepositoriesInSourceControl"] = true;
    const context = makeContext();
    // The repository remembered from the last session
    const last = join(workspace, "repo-29");
    await context.workspaceState.update("gitext.activeRepository", last);
    await activate(context);
    await until(() => api.openedPaths.length === SOURCE_CONTROL_OPEN_LIMIT, "10 repositories in Source Control");
    expect(api.openedPaths[0]).toBe(last);
  });

  it("leaves repositories Source Control already shows alone and does not count them", async () => {
    const shown = Array.from({ length: 3 }, (_, index) => join(workspace, `repo-${String(index).padStart(2, "0")}`));
    const api = createFakeGitApi(shown);
    fake.state.gitApi = api;
    fake.state.config["gitext.showAllRepositoriesInSourceControl"] = true;
    await activate(makeContext());
    await until(() => api.openedPaths.length === SOURCE_CONTROL_OPEN_LIMIT, "10 repositories opened by GitExt");
    for (const path of shown) {
      expect(api.openedPaths).not.toContain(path);
    }
  });
});
