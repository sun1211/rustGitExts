import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { isNoise, relativeTo, watchWorkingTree } from "../../src/host/repositories/working-tree-watcher.js";
import { fake, resetVscodeFake, Uri } from "../support/vscode-fake.js";

beforeEach(() => {
  resetVscodeFake();
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

const ROOT = "/work/projects/app";

function insideWorkspace(): void {
  fake.state.workspaceFolders = [{ uri: Uri.file("/work/projects"), name: "projects" }];
}

describe("watchWorkingTree: a repository inside a workspace folder", () => {
  it("asks VS Code's watcher for the whole tree (one watcher, no NativeFileWatcher)", () => {
    insideWorkspace();
    const nativeWatch = vi.fn(() => () => undefined);
    watchWorkingTree(ROOT, {}, () => undefined, { nativeWatch });
    expect(fake.state.fileWatchers).toHaveLength(1);
    expect(fake.state.fileWatchers[0]?.pattern.base).toBe(ROOT);
    expect(fake.state.fileWatchers[0]?.pattern.pattern).toBe("**/*");
    expect(nativeWatch).not.toHaveBeenCalled();
  });

  it("reports creates, changes and deletes as one batch of relative paths", async () => {
    insideWorkspace();
    const batches: (readonly string[])[] = [];
    watchWorkingTree(ROOT, {}, (paths) => batches.push(paths));
    await vi.advanceTimersByTimeAsync(300);
    const watcher = fake.state.fileWatchers[0];
    watcher?.fireChange(Uri.file(`${ROOT}/src/a.ts`));
    watcher?.fireCreate(Uri.file(`${ROOT}/src/b.ts`));
    watcher?.fireDelete(Uri.file(`${ROOT}/README.md`));
    expect(batches).toEqual([]);
    await vi.advanceTimersByTimeAsync(60);
    expect(batches).toEqual([["src/a.ts", "src/b.ts", "README.md"]]);
  });

  it("ignores the git dir and node_modules, which VS Code reports for some files", async () => {
    insideWorkspace();
    const batches: (readonly string[])[] = [];
    watchWorkingTree(ROOT, {}, (paths) => batches.push(paths));
    await vi.advanceTimersByTimeAsync(300);
    const watcher = fake.state.fileWatchers[0];
    watcher?.fireChange(Uri.file(`${ROOT}/.git/index`));
    watcher?.fireChange(Uri.file(`${ROOT}/.git/refs/heads/main`));
    watcher?.fireCreate(Uri.file(`${ROOT}/node_modules/pkg/index.js`));
    watcher?.fireChange(Uri.file(`${ROOT}/packages/x/node_modules/y.js`));
    await vi.advanceTimersByTimeAsync(100);
    expect(batches).toEqual([]);
    // A tracked file still comes through
    watcher?.fireChange(Uri.file(`${ROOT}/src/a.ts`));
    await vi.advanceTimersByTimeAsync(100);
    expect(batches).toEqual([["src/a.ts"]]);
  });

  it("skips git-ignored folders, reading the list on every event so one filled in later applies", async () => {
    insideWorkspace();
    const batches: (readonly string[])[] = [];
    let ignored: readonly string[] = [];
    watchWorkingTree(
      ROOT,
      {
        get ignorePaths() {
          return ignored;
        },
      },
      (paths) => batches.push(paths),
    );
    await vi.advanceTimersByTimeAsync(300);
    const watcher = fake.state.fileWatchers[0];
    watcher?.fireChange(Uri.file(`${ROOT}/dist/early.js`));
    await vi.advanceTimersByTimeAsync(100);
    expect(batches).toEqual([["dist/early.js"]]);
    ignored = ["dist"];
    watcher?.fireChange(Uri.file(`${ROOT}/dist/late.js`));
    watcher?.fireChange(Uri.file(`${ROOT}/distribution/kept.js`));
    await vi.advanceTimersByTimeAsync(100);
    expect(batches).toEqual([["dist/early.js"], ["distribution/kept.js"]]);
  });

  it("drops what arrives in the first 250 ms, like the native watcher", async () => {
    insideWorkspace();
    const batches: (readonly string[])[] = [];
    watchWorkingTree(ROOT, {}, (paths) => batches.push(paths));
    fake.state.fileWatchers[0]?.fireChange(Uri.file(`${ROOT}/early.txt`));
    await vi.advanceTimersByTimeAsync(100);
    expect(batches).toEqual([]);
  });

  it("dispose disposes VS Code's watcher and cancels a pending batch", async () => {
    insideWorkspace();
    const batches: (readonly string[])[] = [];
    const stop = watchWorkingTree(ROOT, {}, (paths) => batches.push(paths));
    await vi.advanceTimersByTimeAsync(300);
    fake.state.fileWatchers[0]?.fireChange(Uri.file(`${ROOT}/src/a.ts`));
    stop();
    expect(fake.state.fileWatchers[0]?.disposed).toBe(true);
    await vi.advanceTimersByTimeAsync(200);
    expect(batches).toEqual([]);
  });
});

describe("watchWorkingTree: a repository outside every workspace folder", () => {
  it("keeps the native watcher and starts no VS Code watcher", () => {
    fake.state.workspaceFolders = [{ uri: Uri.file("/somewhere/else"), name: "else" }];
    const stopNative = vi.fn();
    const nativeWatch = vi.fn(() => stopNative);
    const listener = vi.fn();
    const options = { ignorePaths: ["dist"] };
    const stop = watchWorkingTree(ROOT, options, listener, { nativeWatch });
    expect(nativeWatch).toHaveBeenCalledWith(ROOT, options, listener);
    expect(fake.state.fileWatchers).toHaveLength(0);
    stop();
    expect(stopNative).toHaveBeenCalledTimes(1);
  });

  it("also when there is no workspace folder at all", () => {
    fake.state.workspaceFolders = undefined;
    const nativeWatch = vi.fn(() => () => undefined);
    watchWorkingTree(ROOT, {}, () => undefined, { nativeWatch });
    expect(nativeWatch).toHaveBeenCalledTimes(1);
    expect(fake.state.fileWatchers).toHaveLength(0);
  });
});

describe("relativeTo and isNoise", () => {
  it("makes a path relative to the root with / separators, or undefined outside it", () => {
    expect(relativeTo("/work/app", "/work/app/src/a.ts")).toBe("src/a.ts");
    expect(relativeTo("/work/app/", "/work/app/src/a.ts")).toBe("src/a.ts");
    expect(relativeTo("C:\\work\\app", "C:\\work\\app\\src\\a.ts")).toBe("src/a.ts");
    expect(relativeTo("/work/app", "/work/app")).toBeUndefined();
    expect(relativeTo("/work/app", "/work/application/x")).toBeUndefined();
    expect(relativeTo("/work/app", "/elsewhere/a.ts")).toBeUndefined();
  });

  it("calls the git dir and node_modules noise, wherever they sit", () => {
    expect(isNoise(".git/index")).toBe(true);
    expect(isNoise("sub/.git/HEAD")).toBe(true);
    expect(isNoise("node_modules/x/y.js")).toBe(true);
    expect(isNoise("src/node_modules_like/a.ts")).toBe(false);
    expect(isNoise(".gitignore")).toBe(false);
    expect(isNoise(".gitmodules")).toBe(false);
  });
});
