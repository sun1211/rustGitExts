import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { IgnoredFolders, topLevelFolderNames } from "../src/ignored-folders.js";

describe("topLevelFolderNames", () => {
  it("names the first segment of every path that lies inside a folder", () => {
    expect(topLevelFolderNames(["dist/a.js", "dist/sub/b.js", "src/x.ts"])).toEqual(["dist", "src"]);
  });

  it("does not count a path of one segment: it could be a file", () => {
    expect(topLevelFolderNames(["README.md", "dist"])).toEqual([]);
  });

  it("reads Windows separators and a leading ./", () => {
    expect(topLevelFolderNames(["target\\debug\\app.exe", "./out/a.js"])).toEqual(["target", "out"]);
  });

  it("never names .git", () => {
    expect(topLevelFolderNames([".git/index", ".git/refs/heads/main"])).toEqual([]);
  });
});

describe("IgnoredFolders", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  /** An `IgnoredFolders` whose git answers `lists[n]` on the n-th read (the last repeats) and whose top level holds `entries`. */
  function setup(lists: readonly (readonly string[])[], entries: string[] | (() => Promise<string[]>)) {
    let reads = 0;
    const ignored = new IgnoredFolders({
      workingDir: "/repo",
      load: async () => lists[Math.min(reads++, lists.length - 1)] ?? [],
      reloadDelayMs: 100,
      listEntries: async () => (typeof entries === "function" ? entries() : entries),
    });
    return { ignored, reads: () => reads, entries: entries as string[] };
  }

  it("reads once at start, and nothing is skipped before that read finishes", async () => {
    const { ignored, reads } = setup([["dist"]], ["src"]);
    expect(ignored.paths).toEqual([]);
    ignored.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(reads()).toBe(1);
    expect(ignored.paths).toEqual(["dist"]);
  });

  it("reads again, after the quiet period, when a batch names a top-level folder that did not exist at the last read", async () => {
    // A build creates `dist/` after the repository was opened: the first read could not list it
    const { ignored, reads } = setup([[], ["dist"]], ["src"]);
    ignored.start();
    await vi.advanceTimersByTimeAsync(0);
    expect(ignored.paths).toEqual([]);
    ignored.noteBatch(["dist/main.js", "dist/vendor.js"]);
    await vi.advanceTimersByTimeAsync(99);
    expect(reads()).toBe(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(reads()).toBe(2);
    expect(ignored.paths).toEqual(["dist"]);
  });

  it("asks for one read per new folder, however many events it writes", async () => {
    // The listing taken by the second read has `dist`, which the build created by then
    const entries = ["src"];
    const { ignored, reads } = setup([[], ["dist"]], async () => [...entries]);
    ignored.start();
    await vi.advanceTimersByTimeAsync(0);
    entries.push("dist");
    for (let index = 0; index < 50; index += 1) {
      ignored.noteBatch([`dist/chunk-${index}.js`]);
      await vi.advanceTimersByTimeAsync(10);
    }
    await vi.advanceTimersByTimeAsync(500);
    // Neither one read per event, nor a read kept waiting for the build to go quiet
    expect(reads()).toBe(2);
  });

  it("does not read again for folders that existed at the last read", async () => {
    const { ignored, reads } = setup([["out"]], ["src", "out"]);
    ignored.start();
    await vi.advanceTimersByTimeAsync(0);
    ignored.noteBatch(["src/a.ts", "out/b.js"]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(reads()).toBe(1);
  });

  it("does not read again for a path of one segment or for .git", async () => {
    const { ignored, reads } = setup([[]], ["src"]);
    ignored.start();
    await vi.advanceTimersByTimeAsync(0);
    ignored.noteBatch(["NEWFILE.md", "dist", ".git/index"]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(reads()).toBe(1);
  });

  it("compares what arrived before the first read finished with its listing", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const { ignored, reads } = setup([[], ["dist"]], async () => {
      await gate;
      return ["src"];
    });
    ignored.start();
    // `src` existed (the listing has it); `dist` did not, and its events came while the first read was still running
    ignored.noteBatch(["src/a.ts", "dist/a.js"]);
    release();
    await vi.advanceTimersByTimeAsync(0);
    expect(reads()).toBe(1);
    await vi.advanceTimersByTimeAsync(100);
    expect(reads()).toBe(2);
    expect(ignored.paths).toEqual(["dist"]);
  });

  it("reads again when the rules change", async () => {
    const { ignored, reads } = setup([[], ["out"]], ["src"]);
    ignored.start();
    await vi.advanceTimersByTimeAsync(0);
    ignored.rulesChanged();
    ignored.rulesChanged();
    await vi.advanceTimersByTimeAsync(100);
    expect(reads()).toBe(2);
    expect(ignored.paths).toEqual(["out"]);
  });

  it("keeps the last list when a read fails, and still works afterwards", async () => {
    let calls = 0;
    const ignored = new IgnoredFolders({
      workingDir: "/repo",
      load: async () => {
        calls += 1;
        if (calls === 2) {
          throw new Error("git failed");
        }
        return calls === 1 ? ["dist"] : ["dist", "out"];
      },
      reloadDelayMs: 100,
      listEntries: async () => ["src"],
    });
    ignored.start();
    await vi.advanceTimersByTimeAsync(0);
    ignored.rulesChanged();
    await vi.advanceTimersByTimeAsync(100);
    expect(ignored.paths).toEqual(["dist"]);
    ignored.rulesChanged();
    await vi.advanceTimersByTimeAsync(100);
    expect(ignored.paths).toEqual(["dist", "out"]);
  });

  it("treats every folder as new once when the top level cannot be listed", async () => {
    const ignored = new IgnoredFolders({
      workingDir: "/repo",
      load: async () => ["dist"],
      reloadDelayMs: 100,
      listEntries: async () => {
        throw new Error("EACCES");
      },
    });
    ignored.start();
    await vi.advanceTimersByTimeAsync(0);
    ignored.noteBatch(["src/a.ts"]);
    await vi.advanceTimersByTimeAsync(100);
    // One extra read for `src`, and from then on it is known
    ignored.noteBatch(["src/b.ts"]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(ignored.paths).toEqual(["dist"]);
  });

  it("runs one read at a time and reads again afterwards when asked meanwhile", async () => {
    let running = 0;
    let maxRunning = 0;
    let reads = 0;
    const ignored = new IgnoredFolders({
      workingDir: "/repo",
      load: async () => {
        reads += 1;
        running += 1;
        maxRunning = Math.max(maxRunning, running);
        await new Promise((resolve) => setTimeout(resolve, 300));
        running -= 1;
        return [];
      },
      reloadDelayMs: 50,
      listEntries: async () => [],
    });
    ignored.start();
    await vi.advanceTimersByTimeAsync(10);
    ignored.rulesChanged();
    await vi.advanceTimersByTimeAsync(60); // the trigger fires while the first read is still running
    await vi.advanceTimersByTimeAsync(1000);
    expect(maxRunning).toBe(1);
    expect(reads).toBe(2);
  });

  it("does nothing after stop", async () => {
    const { ignored, reads } = setup([[], ["dist"]], ["src"]);
    ignored.start();
    await vi.advanceTimersByTimeAsync(0);
    ignored.noteBatch(["dist/a.js"]);
    ignored.stop();
    await vi.advanceTimersByTimeAsync(1000);
    expect(reads()).toBe(1);
    ignored.rulesChanged();
    await vi.advanceTimersByTimeAsync(1000);
    expect(reads()).toBe(1);
  });
});
