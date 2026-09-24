/**
 * A polling `FileWatcher` (architect §4.4 adapter matrix lists `@parcel/watcher`; that native
 * binary dependency is deferred — see `packages/node/README.md`). Polls `mtimeMs` on a shallow
 * walk of the watched root every `intervalMs` and reports changed paths. Good enough to drive
 * `StatusMonitorService.refresh()`; not a substitute for real OS file events at very large scale.
 */
import { readdir, stat } from "node:fs/promises";
import { join, relative } from "node:path";
import type { FileWatcher, FsEvent, Unsubscribe, WatchOptions } from "@gitext/core/interfaces";

async function snapshot(root: string, ignore: readonly string[]): Promise<Map<string, number>> {
  const result = new Map<string, number>();
  async function walk(dir: string): Promise<void> {
    let entries;
    try {
      entries = await readdir(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      if (ignore.includes(entry.name)) {
        continue;
      }
      const fullPath = join(dir, entry.name);
      if (entry.isDirectory()) {
        await walk(fullPath);
        continue;
      }
      try {
        const info = await stat(fullPath);
        result.set(relative(root, fullPath), info.mtimeMs);
      } catch {
        // Deleted between readdir and stat — treat as absent this cycle.
      }
    }
  }
  await walk(root);
  return result;
}

function diff(previous: Map<string, number>, next: Map<string, number>): readonly FsEvent[] {
  const events: FsEvent[] = [];
  for (const [path, mtime] of next) {
    const previousMtime = previous.get(path);
    if (previousMtime === undefined) {
      events.push({ kind: "create", path });
    } else if (previousMtime !== mtime) {
      events.push({ kind: "update", path });
    }
  }
  for (const path of previous.keys()) {
    if (!next.has(path)) {
      events.push({ kind: "delete", path });
    }
  }
  return events;
}

export class PollingFileWatcher implements FileWatcher {
  private readonly intervalMs: number;

  constructor(intervalMs = 2000) {
    this.intervalMs = intervalMs;
  }

  watch(root: string, options: WatchOptions, listener: (events: readonly FsEvent[]) => void): Unsubscribe {
    const ignore = [".git", "node_modules", ...(options.ignore ?? [])];
    let previous = new Map<string, number>();
    let stopped = false;

    async function tick(): Promise<void> {
      const next = await snapshot(root, ignore);
      if (stopped) {
        return;
      }
      const events = diff(previous, next);
      previous = next;
      if (events.length > 0) {
        listener(events);
      }
    }

    // Prime the baseline snapshot before the first diff, then poll on the interval.
    void tick();
    const handle = setInterval(() => void tick(), this.intervalMs);
    return () => {
      stopped = true;
      clearInterval(handle);
    };
  }
}
