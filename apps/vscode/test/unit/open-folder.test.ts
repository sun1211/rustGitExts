import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import type { PickItem } from "../../src/host/workbench/command-ui.js";
import {
  OPEN_FOLDER_PRESELECT_MAX,
  describeFound,
  openFolderAsRepositories,
  type OpenFolderTarget,
  type OpenFolderUi,
} from "../../src/host/repositories/open-folder.js";
import type { DiscoveredRepository } from "../../src/host/repositories/discovery.js";

const made: string[] = [];
function tempDir(): string {
  const dir = mkdtempSync(join(tmpdir(), "gitext-open-folder-"));
  made.push(dir);
  return dir;
}
afterEach(() => {
  made.splice(0).forEach((dir) => rmSync(dir, { recursive: true, force: true }));
});

function makeRepo(root: string, ...parts: string[]): string {
  const path = join(root, ...parts);
  mkdirSync(join(path, ".git"), { recursive: true });
  return path;
}

/** A UI that records what it was asked and answers a pick with `answer` (by repository name; `undefined` = dismissed). */
class FakeUi implements OpenFolderUi {
  readonly errors: string[] = [];
  picks: { title: string; items: readonly PickItem<unknown>[]; placeHolder: string | undefined }[] = [];
  answer: readonly string[] | undefined;

  error(message: string): void {
    this.errors.push(message);
  }

  pickMany<T>(title: string, items: readonly PickItem<T>[], placeHolder?: string): Promise<readonly T[] | undefined> {
    this.picks.push({ title, items, placeHolder });
    const answer = this.answer;
    if (answer === undefined) {
      return Promise.resolve(undefined);
    }
    return Promise.resolve(items.filter((item) => answer.includes(item.label)).map((item) => item.value));
  }
}

class FakeTarget implements OpenFolderTarget {
  added: DiscoveredRepository[] = [];
  activated: string[] = [];
  add(repositories: readonly DiscoveredRepository[]): void {
    this.added.push(...repositories);
  }
  activate(path: string): void {
    this.activated.push(path);
  }
}

describe("openFolderAsRepositories", () => {
  it("opens a folder that is itself a repository without scanning or asking anything", async () => {
    const root = tempDir();
    makeRepo(root);
    // A nested clone must not turn the question into a pick: the folder itself is the answer
    makeRepo(root, "nested");
    const ui = new FakeUi();
    const target = new FakeTarget();
    expect(await openFolderAsRepositories(ui, root, target)).toBe("opened");
    expect(target.added.map((entry) => entry.path)).toEqual([root]);
    expect(target.activated).toEqual([root]);
    expect(ui.picks).toEqual([]);
  });

  it("offers the repositories of a parent folder, clones several levels down included", async () => {
    // Regression: a parent folder used to end in "is not a git repository"
    const root = tempDir();
    makeRepo(root, "alpha");
    makeRepo(root, "client", "team", "beta");
    const ui = new FakeUi();
    ui.answer = ["alpha", "beta"];
    const target = new FakeTarget();
    expect(await openFolderAsRepositories(ui, root, target)).toBe("opened");
    expect(ui.picks[0]?.items.map((item) => item.label)).toEqual(["alpha", "beta"]);
    expect(target.added.map((entry) => entry.name)).toEqual(["alpha", "beta"]);
    // The first listed repository becomes the active one
    expect(target.activated).toEqual([join(root, "alpha")]);
  });

  it("opens only the repositories the user ticked", async () => {
    const root = tempDir();
    makeRepo(root, "alpha");
    makeRepo(root, "beta");
    makeRepo(root, "gamma");
    const ui = new FakeUi();
    ui.answer = ["gamma", "beta"];
    const target = new FakeTarget();
    await openFolderAsRepositories(ui, root, target);
    // List order, not tick order
    expect(target.added.map((entry) => entry.name)).toEqual(["beta", "gamma"]);
    expect(target.activated).toEqual([join(root, "beta")]);
  });

  it("starts a small folder fully selected and a big one empty", async () => {
    const small = tempDir();
    for (let index = 0; index < 3; index += 1) {
      makeRepo(small, `r${index}`);
    }
    const smallUi = new FakeUi();
    await openFolderAsRepositories(smallUi, small, new FakeTarget());
    expect(smallUi.picks[0]?.items.every((item) => item.picked === true)).toBe(true);

    const big = tempDir();
    for (let index = 0; index < OPEN_FOLDER_PRESELECT_MAX + 1; index += 1) {
      makeRepo(big, `r${String(index).padStart(3, "0")}`);
    }
    const bigUi = new FakeUi();
    await openFolderAsRepositories(bigUi, big, new FakeTarget());
    expect(bigUi.picks[0]?.items.some((item) => item.picked === true)).toBe(false);
  });

  it("opens the single repository of a folder without asking", async () => {
    const root = tempDir();
    const only = makeRepo(root, "only");
    const ui = new FakeUi();
    const target = new FakeTarget();
    expect(await openFolderAsRepositories(ui, root, target)).toBe("opened");
    expect(target.activated).toEqual([only]);
    expect(ui.picks).toEqual([]);
  });

  it("does nothing when the pick is dismissed or nothing is ticked", async () => {
    const root = tempDir();
    makeRepo(root, "alpha");
    makeRepo(root, "beta");
    const target = new FakeTarget();
    const dismissed = new FakeUi();
    expect(await openFolderAsRepositories(dismissed, root, target)).toBe("cancelled");
    const none = new FakeUi();
    none.answer = [];
    expect(await openFolderAsRepositories(none, root, target)).toBe("cancelled");
    expect(target.added).toEqual([]);
    expect(target.activated).toEqual([]);
  });

  it("keeps the old message when the folder holds no repository at all", async () => {
    const root = tempDir();
    mkdirSync(join(root, "docs"));
    const ui = new FakeUi();
    const target = new FakeTarget();
    expect(await openFolderAsRepositories(ui, root, target)).toBe("not-a-repository");
    expect(ui.errors).toEqual([`GitExt: "${root}" is not a git repository.`]);
    expect(target.added).toEqual([]);
  });
});

describe("describeFound", () => {
  it("counts a complete search exactly", () => {
    expect(describeFound(4, undefined)).toBe("4 found");
  });

  it("gives a lower bound and a hint when the search stopped early", () => {
    const text = describeFound(1000, "results");
    expect(text).toContain("at least 1000 found");
    expect(text).toContain("more specific folder");
  });
});
