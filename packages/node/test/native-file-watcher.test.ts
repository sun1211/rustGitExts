import { describe, expect, it } from "vitest";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { isUnderIgnoredPath, NativeFileWatcher } from "../src/native-file-watcher.js";
import type { FsEvent } from "@gitext/core/interfaces";

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe("NativeFileWatcher", () => {
  it("reports a changed file, batched", async () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-native-watch-"));
    const batches: (readonly FsEvent[])[] = [];
    const stop = new NativeFileWatcher(20).watch(dir, {}, (batch) => batches.push(batch));
    try {
      // Past the start-up settle window, so the change is a real one
      await wait(400);
      writeFileSync(join(dir, "a.txt"), "1");
      writeFileSync(join(dir, "b.txt"), "2");
      await wait(600);
      const paths = batches.flat().map((event) => event.path);
      expect(paths.some((path) => path.endsWith("a.txt"))).toBe(true);
    } finally {
      stop();
    }
  });

  it("ignores .git and node_modules", async () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-native-watch-"));
    mkdirSync(join(dir, ".git"));
    mkdirSync(join(dir, "node_modules"));
    const events: FsEvent[] = [];
    const stop = new NativeFileWatcher(20).watch(dir, {}, (batch) => events.push(...batch));
    try {
      await wait(400);
      writeFileSync(join(dir, ".git", "index"), "x");
      writeFileSync(join(dir, "node_modules", "pkg.js"), "x");
      await wait(600);
      // Nothing inside either folder reaches the listener
      expect(events.some((event) => event.path.includes("index") || event.path.includes("pkg.js"))).toBe(false);
    } finally {
      stop();
    }
  });

  it("does not report what happened before it started (macOS replays recent changes)", async () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-native-watch-"));
    writeFileSync(join(dir, "existing.txt"), "already here");
    const events: FsEvent[] = [];
    const stop = new NativeFileWatcher(20).watch(dir, {}, (batch) => events.push(...batch));
    try {
      await wait(500);
      expect(events).toEqual([]);
    } finally {
      stop();
    }
  });
});

describe("isUnderIgnoredPath", () => {
  it("matches the folder itself and anything inside, on whole segments", () => {
    expect(isUnderIgnoredPath("dist", ["dist"])).toBe(true);
    expect(isUnderIgnoredPath("dist/a.js", ["dist"])).toBe(true);
    expect(isUnderIgnoredPath("dist/deep/er/a.js", ["dist"])).toBe(true);
    expect(isUnderIgnoredPath("distribution/x", ["dist"])).toBe(false);
    expect(isUnderIgnoredPath("src/dist/a.js", ["dist"])).toBe(false);
    expect(isUnderIgnoredPath("packages/app/build/x.js", ["packages/app/build"])).toBe(true);
    expect(isUnderIgnoredPath("packages/app/buildings/x.js", ["packages/app/build"])).toBe(false);
  });

  it("understands Windows separators and an empty list", () => {
    expect(isUnderIgnoredPath("dist\\a.js", ["dist"])).toBe(true);
    expect(isUnderIgnoredPath("dist/a.js", [])).toBe(false);
  });
});

describe("NativeFileWatcher ignorePaths", () => {
  it("drops events under an ignored folder, reports a tracked file, and follows a list filled in later", async () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-native-watch-"));
    mkdirSync(join(dir, "dist"));
    mkdirSync(join(dir, "distribution"));
    const events: FsEvent[] = [];
    let ignored: readonly string[] = [];
    // A getter, like the repository watcher uses: the list is only known after the first `git ls-files`
    const options = { get ignorePaths() { return ignored; } };
    const stop = new NativeFileWatcher(20).watch(dir, options, (batch) => events.push(...batch));
    try {
      await wait(400);
      // Nothing is ignored yet: behavior as before
      writeFileSync(join(dir, "dist", "early.js"), "x");
      await wait(300);
      expect(events.some((event) => event.path.includes("early.js"))).toBe(true);
      events.length = 0;
      ignored = ["dist"];
      writeFileSync(join(dir, "dist", "late.js"), "x");
      writeFileSync(join(dir, "distribution", "kept.js"), "x");
      writeFileSync(join(dir, "tracked.txt"), "x");
      await wait(500);
      const paths = events.map((event) => event.path);
      expect(paths.some((path) => path.includes("late.js"))).toBe(false);
      expect(paths.some((path) => path.includes("kept.js"))).toBe(true);
      expect(paths.some((path) => path.includes("tracked.txt"))).toBe(true);
    } finally {
      stop();
    }
  });
});
