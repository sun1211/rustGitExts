import { describe, expect, it } from "vitest";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { PollingFileWatcher } from "../src/polling-file-watcher.js";
import type { FsEvent } from "@gitext/core/interfaces";

describe("PollingFileWatcher", () => {
  it("reports a created file on the next poll", async () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-watch-"));
    const watcher = new PollingFileWatcher(20);
    const events: FsEvent[] = [];
    const unsubscribe = watcher.watch(dir, {}, (batch) => events.push(...batch));

    await new Promise((resolve) => setTimeout(resolve, 30));
    writeFileSync(join(dir, "new.txt"), "hi");
    await new Promise((resolve) => setTimeout(resolve, 60));

    unsubscribe();
    expect(events.some((e) => e.kind === "create" && e.path === "new.txt")).toBe(true);
  });

  it("treats the first walk as the baseline: existing files are not reported as created", async () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-watch-"));
    writeFileSync(join(dir, "existing.txt"), "already here");
    const watcher = new PollingFileWatcher(20);
    const events: FsEvent[] = [];
    const unsubscribe = watcher.watch(dir, {}, (batch) => events.push(...batch));

    await new Promise((resolve) => setTimeout(resolve, 80));

    unsubscribe();
    expect(events).toEqual([]);
  });
});
