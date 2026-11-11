import { afterEach, describe, expect, it } from "vitest";
import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DEFAULT_IGNORED_FOLDERS, SCAN_DEFAULT_MAX_DEPTH, scanRepositories } from "../src/repository-scanner.js";

const made: string[] = [];
function tempDir(): string {
  const dir = mkdtempSync(join(tmpdir(), "gitext-scanner-"));
  made.push(dir);
  return dir;
}
afterEach(() => {
  made.splice(0).forEach((dir) => rmSync(dir, { recursive: true, force: true }));
});

/** A repository: a folder holding a `.git` directory. */
function makeRepo(root: string, ...parts: string[]): string {
  const path = join(root, ...parts);
  mkdirSync(join(path, ".git"), { recursive: true });
  return path;
}

async function pathsOf(root: string, options = {}): Promise<string[]> {
  return (await scanRepositories(root, options)).repositories.map((repo) => repo.path);
}

describe("scanRepositories: what it finds", () => {
  it("finds repositories in child folders, sorted by name", async () => {
    const root = tempDir();
    const b = makeRepo(root, "beta");
    const a = makeRepo(root, "alpha");
    mkdirSync(join(root, "docs"));
    expect(await pathsOf(root)).toEqual([a, b]);
  });

  it("finds repositories far below the folder, well past the old depth limit of three", async () => {
    // Regression: a parent folder with clones five and six levels down used to list nothing
    const root = tempDir();
    const five = makeRepo(root, "org", "team", "group", "sub", "repo");
    const six = makeRepo(root, "a", "b", "c", "d", "e", "repo2");
    expect((await pathsOf(root)).sort()).toEqual([five, six].sort());
  });

  it("finds every repository of a folder with hundreds of them", async () => {
    // Regression: the old scan stopped silently after 200 results
    const root = tempDir();
    const expected: string[] = [];
    for (let index = 0; index < 350; index += 1) {
      expected.push(makeRepo(root, `group-${index % 7}`, `repo-${String(index).padStart(3, "0")}`));
    }
    const result = await scanRepositories(root);
    expect(result.repositories).toHaveLength(350);
    expect(result.truncatedBy).toBeUndefined();
    expect(result.repositories.map((repo) => repo.path).sort()).toEqual(expected.sort());
  });

  it("accepts a .git pointer file (a worktree or submodule) as a repository", async () => {
    const root = tempDir();
    mkdirSync(join(root, "wt"));
    writeFileSync(join(root, "wt", ".git"), "gitdir: /elsewhere");
    expect(await pathsOf(root)).toEqual([join(root, "wt")]);
  });

  it("reports the folder's name and path", async () => {
    const root = tempDir();
    const repo = makeRepo(root, "client", "app");
    expect((await scanRepositories(root)).repositories).toEqual([{ path: repo, name: "app" }]);
  });

  it("includes the root itself when it is a repository", async () => {
    const root = tempDir();
    mkdirSync(join(root, ".git"));
    expect(await pathsOf(root)).toEqual([root]);
  });

  it("returns nothing for a folder without repositories, or one that does not exist", async () => {
    expect((await scanRepositories(tempDir())).repositories).toEqual([]);
    const missing = await scanRepositories(join(tempDir(), "missing"));
    expect(missing.repositories).toEqual([]);
    expect(missing.truncatedBy).toBeUndefined();
  });

  it("returns the same list whatever the concurrency (the order never depends on which read finished first)", async () => {
    const root = tempDir();
    for (let index = 0; index < 60; index += 1) {
      makeRepo(root, `g${index % 5}`, `r${index}`, "nested");
    }
    const serial = await pathsOf(root, { concurrency: 1 });
    const parallel = await pathsOf(root, { concurrency: 16 });
    expect(parallel).toEqual(serial);
    expect(serial).toHaveLength(60);
  });
});

describe("scanRepositories: nested repositories and ignored folders", () => {
  it("does not search inside a repository by default", async () => {
    const root = tempDir();
    const outer = makeRepo(root, "outer");
    makeRepo(outer, "vendored");
    expect(await pathsOf(root)).toEqual([outer]);
  });

  it("searches inside repositories when asked (a monorepo of nested clones)", async () => {
    const root = tempDir();
    const outer = makeRepo(root, "outer");
    const inner = makeRepo(outer, "packages", "api");
    expect((await pathsOf(root, { descendIntoRepositories: true })).sort()).toEqual([outer, inner].sort());
  });

  it("never searches inside the default ignored folders", async () => {
    const root = tempDir();
    makeRepo(root, "node_modules", "pkg");
    makeRepo(root, ".cache", "thing");
    const kept = makeRepo(root, "app");
    expect(await pathsOf(root)).toEqual([kept]);
  });

  it("still finds a repository whose own name is on the ignore list", async () => {
    // A clone called `build` or `vendor` is the user's repository, not build output; only its contents are skipped
    const root = tempDir();
    const build = makeRepo(root, "build");
    const vendor = makeRepo(root, "vendor");
    makeRepo(root, "build", "inner");
    expect((await pathsOf(root)).sort()).toEqual([build, vendor].sort());
  });

  it("skips a folder that merely carries an ignored name and is not a repository", async () => {
    const root = tempDir();
    makeRepo(root, "build", "hidden");
    expect(await pathsOf(root)).toEqual([]);
  });

  it("honours a caller's own ignore list instead of the default", async () => {
    const root = tempDir();
    const inNodeModules = makeRepo(root, "node_modules", "pkg");
    makeRepo(root, "secret", "repo");
    expect(await pathsOf(root, { ignoredFolders: ["secret"] })).toEqual([inNodeModules]);
  });

  it("exports an ignore list made of dependency, output and cache folders", () => {
    expect(DEFAULT_IGNORED_FOLDERS).toEqual(expect.arrayContaining(["node_modules", "dist", "target", ".cache"]));
    expect(DEFAULT_IGNORED_FOLDERS).not.toContain(".git");
  });
});

describe("scanRepositories: limits", () => {
  it("stops below maxDepth, and depth 0 means only the root", async () => {
    const root = tempDir();
    const shallow = makeRepo(root, "a", "b");
    makeRepo(root, "a", "b2", "c", "d");
    expect(await pathsOf(root, { maxDepth: 2 })).toEqual([shallow]);
    mkdirSync(join(root, ".git"));
    expect(await pathsOf(root, { maxDepth: 0 })).toEqual([root]);
  });

  it("has a default depth deep enough for real project trees", () => {
    expect(SCAN_DEFAULT_MAX_DEPTH).toBeGreaterThanOrEqual(8);
  });

  it("cuts the list at maxResults, says so, and keeps the shallow repositories (breadth-first)", async () => {
    const root = tempDir();
    const top = [makeRepo(root, "a"), makeRepo(root, "b"), makeRepo(root, "c")];
    makeRepo(root, "x", "y", "z", "deep1");
    makeRepo(root, "x", "y", "z", "deep2");
    const result = await scanRepositories(root, { maxResults: 3 });
    expect(result.truncatedBy).toBe("results");
    expect(result.repositories.map((repo) => repo.path)).toEqual(top);
  });

  it("does not claim truncation when the list is exactly at the limit and nothing was left unread", async () => {
    const root = tempDir();
    makeRepo(root, "a");
    makeRepo(root, "b");
    const result = await scanRepositories(root, { maxResults: 2 });
    expect(result.repositories).toHaveLength(2);
    expect(result.truncatedBy).toBeUndefined();
  });

  it("returns exactly maxResults repositories when more exist", async () => {
    const root = tempDir();
    ["a", "b", "c", "d"].forEach((name) => makeRepo(root, name));
    const result = await scanRepositories(root, { maxResults: 2 });
    expect(result.repositories).toHaveLength(2);
    expect(result.truncatedBy).toBe("results");
  });

  it("gives up after maxFolders and says so", async () => {
    const root = tempDir();
    for (let index = 0; index < 40; index += 1) {
      mkdirSync(join(root, `dir-${index}`, "inner"), { recursive: true });
    }
    const result = await scanRepositories(root, { maxFolders: 10, concurrency: 4 });
    expect(result.truncatedBy).toBe("folders");
    expect(result.foldersVisited).toBeLessThan(40);
  });

  it("gives up when the time budget is spent and says so", async () => {
    const root = tempDir();
    for (let index = 0; index < 10; index += 1) {
      mkdirSync(join(root, `dir-${index}`, "inner"), { recursive: true });
    }
    // A clock that advances a second per reading: the 1-second budget is gone after the first batch
    let ticks = 0;
    const result = await scanRepositories(root, { maxDurationMs: 1000, concurrency: 2, now: () => (ticks += 1000) });
    expect(result.truncatedBy).toBe("time");
  });

  it("is not truncated when it simply finished", async () => {
    const root = tempDir();
    makeRepo(root, "a", "b");
    const result = await scanRepositories(root);
    expect(result.truncatedBy).toBeUndefined();
    expect(result.foldersVisited).toBeGreaterThan(0);
  });

  it("rejects when the signal is already aborted", async () => {
    const controller = new AbortController();
    controller.abort(new Error("stop"));
    await expect(scanRepositories(tempDir(), { signal: controller.signal })).rejects.toThrow("stop");
  });
});

// Creating symbolic links needs a privilege on Windows, where this scenario is covered by the plain-folder cases
describe.skipIf(process.platform === "win32")("scanRepositories: symbolic links", () => {
  it("follows a link to a folder of repositories", async () => {
    const root = tempDir();
    const elsewhere = tempDir();
    makeRepo(elsewhere, "linked-repo");
    symlinkSync(elsewhere, join(root, "projects"), "dir");
    const found = await pathsOf(root);
    expect(found).toEqual([join(root, "projects", "linked-repo")]);
  });

  it("does not loop forever on a link that points at one of its own ancestors", async () => {
    const root = tempDir();
    const repo = makeRepo(root, "a", "repo");
    symlinkSync(root, join(root, "a", "back-to-root"), "dir");
    const result = await scanRepositories(root);
    expect(result.repositories.map((entry) => entry.path)).toEqual([repo]);
    expect(result.truncatedBy).toBeUndefined();
  });

  it("lists a repository once when two routes lead to it", async () => {
    const root = tempDir();
    makeRepo(root, "real", "repo");
    symlinkSync(join(root, "real"), join(root, "alias"), "dir");
    const found = await pathsOf(root);
    expect(found).toHaveLength(1);
  });

  it("skips links when asked not to follow them", async () => {
    const root = tempDir();
    const elsewhere = tempDir();
    makeRepo(elsewhere, "linked-repo");
    symlinkSync(elsewhere, join(root, "projects"), "dir");
    expect(await pathsOf(root, { followSymlinks: false })).toEqual([]);
  });

  it("ignores a broken link and a link to a file", async () => {
    const root = tempDir();
    symlinkSync(join(root, "nowhere"), join(root, "broken"));
    writeFileSync(join(root, "file.txt"), "x");
    symlinkSync(join(root, "file.txt"), join(root, "to-file"));
    const kept = makeRepo(root, "real");
    expect(await pathsOf(root)).toEqual([kept]);
  });
});
