import { describe, expect, it } from "vitest";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { NativeFileWatcher } from "../src/native-file-watcher.js";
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
