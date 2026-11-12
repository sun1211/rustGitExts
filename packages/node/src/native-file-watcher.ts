/**
 * A `FileWatcher` on the OS's own change notifications (`fs.watch` with `recursive: true`:
 * FSEvents on macOS, ReadDirectoryChangesW on Windows, inotify on Linux with Node ≥ 20).
 *
 * Replaces `PollingFileWatcher` for the working tree: polling re-read every directory and stat'ed
 * every file every 2 s (17k awaited stats ≈ 400 ms of main-process time per pass on a large
 * checkout), which kept Electron's main thread — the one that also routes input — busy for good.
 * The OS pushes only what changed, so an idle repository costs nothing.
 *
 * Falls back to `PollingFileWatcher` when the platform can't watch recursively, so the app still
 * notices changes everywhere, just less cheaply.
 */
import { watch, type FSWatcher } from "node:fs";
import { sep } from "node:path";
import type { FileWatcher, FsEvent, Unsubscribe, WatchOptions } from "@gitext/core/interfaces";
import { PollingFileWatcher } from "./polling-file-watcher.js";

/** Changes arriving within this window are reported as one batch (a checkout touches thousands of files). */
const BATCH_MS = 50;

/**
 * Events delivered this soon after starting are dropped: macOS's FSEvents replays changes made just
 * before the stream opened (even the watched folder's own creation), which would make every freshly
 * opened repository look changed. The repository's state is read when it opens anyway, so nothing
 * that happened before (or within) this window is missed.
 */
const SETTLE_MS = 250;

/** True when any segment of `relativePath` is an ignored name (`.git`, `node_modules`, ...). */
function isIgnored(relativePath: string, ignore: ReadonlySet<string>): boolean {
  // fs.watch reports paths with the platform separator; normalize so one split covers both
  for (const segment of relativePath.split(sep === "\\" ? /[\\/]/ : "/")) {
    if (ignore.has(segment)) {
      return true;
    }
  }
  return false;
}

/**
 * True when `relativePath` is one of `ignorePaths` or inside one, matched on whole path segments: `dist` covers
 * `dist` and `dist/a.js` but not `distribution/x`. Both `/` and `\` separate segments, whichever the platform reports.
 */
export function isUnderIgnoredPath(relativePath: string, ignorePaths: readonly string[]): boolean {
  if (ignorePaths.length === 0) {
    return false;
  }
  const normalized = relativePath.replaceAll("\\", "/");
  return ignorePaths.some((ignored) => normalized === ignored || normalized.startsWith(`${ignored}/`));
}

export class NativeFileWatcher implements FileWatcher {
  private readonly fallbackIntervalMs: number;

  constructor(fallbackIntervalMs = 2000) {
    this.fallbackIntervalMs = fallbackIntervalMs;
  }

  watch(root: string, options: WatchOptions, listener: (events: readonly FsEvent[]) => void): Unsubscribe {
    const ignore = new Set([".git", "node_modules", ...(options.ignore ?? [])]);
    let pending: FsEvent[] = [];
    let timer: ReturnType<typeof setTimeout> | undefined;
    let stopFallback: Unsubscribe | undefined;
    let watcher: FSWatcher | undefined;

    const flush = (): void => {
      timer = undefined;
      const events = pending;
      pending = [];
      if (events.length > 0) {
        listener(events);
      }
    };
    // Recursive watching unsupported or the watcher died (e.g. the folder was removed): keep
    // noticing changes the slow way rather than silently going deaf
    const fallBack = (): void => {
      watcher?.close();
      watcher = undefined;
      stopFallback ??= new PollingFileWatcher(this.fallbackIntervalMs).watch(root, options, listener);
    };

    const startedAt = Date.now();
    try {
      watcher = watch(root, { recursive: true, persistent: false }, (_type, filename) => {
        if (Date.now() - startedAt < SETTLE_MS) {
          return;
        }
        // No name means "something in the tree changed" (some platforms omit it): report the root
        const path = filename === null ? "" : filename.toString();
        if (path.length > 0 && isIgnored(path, ignore)) {
          return;
        }
        // Folders git ignores (a build's `dist/`): read on every event, as the caller may fill the list in later.
        // Linux note: a recursive `fs.watch` still registers these folders with inotify; this drops what they
        // report, which is what triggered a status of the whole tree per build pause
        if (path.length > 0 && isUnderIgnoredPath(path, options.ignorePaths ?? [])) {
          return;
        }
        // fs.watch can't tell create/update/delete apart reliably; callers only need "it changed"
        pending.push({ kind: "update", path });
        timer ??= setTimeout(flush, BATCH_MS);
      });
      watcher.on("error", fallBack);
    } catch {
      fallBack();
    }

    return () => {
      clearTimeout(timer);
      watcher?.close();
      stopFallback?.();
    };
  }
}
