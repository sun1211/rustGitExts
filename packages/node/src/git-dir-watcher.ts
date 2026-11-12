/**
 * `GitDirWatcher` (docs/plan/04-performance R2-02): event-driven watching of a repository's `.git`
 * directory, with a REASON for every change.
 *
 * It replaces a 2-second poll that every open repository ran forever: 3 `stat`s, 3 `readdir`s, an index
 * `stat` and a sort, kept running while the window was hidden, which also stopped macOS from putting the
 * app to sleep. The poll was shallow, so it missed real changes: an external `git fetch` (it only listed
 * `refs/remotes`, which just holds `origin`), a branch named `feature/x`, and the stash.
 *
 * `fs.watch` handles (all `persistent: false`, so they never keep the process alive):
 *
 * | Handle                                   | Covers                                                    |
 * |------------------------------------------|-----------------------------------------------------------|
 * | git dir, not recursive                   | `HEAD`, `index`, `MERGE_HEAD`, `REBASE_HEAD`, `rebase-*`… |
 * | common dir, not recursive (if different) | `packed-refs`, `config`, `worktrees`                      |
 * | `<common>/refs`, recursive               | every ref, nested names and the stash included            |
 * | `<common>/logs/refs`, recursive          | branch and stash reflogs (only if it exists)              |
 * | `<common>/info`, not recursive           | `exclude` (git-ignore rules)                              |
 *
 * `checkNow()` is the backstop for window focus and wake from sleep: FSEvents and inotify may coalesce or
 * drop events across a sleep. It compares a cheap stat snapshot with the last one. If a recursive watch
 * cannot be opened (an unsupported platform, or `ENOSPC` on Linux), the watcher falls back to polling that
 * snapshot every 2 s, and says so through `onFallback`.
 */
import { watch as fsWatch, type FSWatcher, type WatchListener } from "node:fs";
import { readdir, readFile, stat } from "node:fs/promises";
import { isAbsolute, join } from "node:path";
import type { RepoChangedReason } from "@gitext/core/features";

/** The two directories a repository's metadata lives in (they are the same unless this is a linked worktree). */
export interface GitDirs {
  /** This checkout's own directory: `HEAD`, `index`, `MERGE_HEAD`, `rebase-*`. */
  readonly gitDir: string;
  /** Where refs, `packed-refs`, `config`, `logs` and `worktrees` live. */
  readonly commonDir: string;
}

/**
 * `workingDir/.git` is a directory for a normal clone. A linked worktree (`git worktree add`) or a submodule
 * has a *file* there containing `gitdir: <path>`, pointing at the real directory (`.git/worktrees/<name>` of the
 * main checkout, or the superproject's `.git/modules/<name>`); `<path>` may be relative to `workingDir`.
 * Without resolving it, every stat and listing silently misses, so changes in such a repository were never seen.
 */
async function resolveGitDir(workingDir: string): Promise<string> {
  const dotGit = join(workingDir, ".git");
  const info = await stat(dotGit).catch(() => undefined);
  if (info?.isDirectory() === true) {
    return dotGit;
  }
  try {
    const contents = await readFile(dotGit, "utf8");
    const match = /^gitdir:\s*(.+)$/m.exec(contents);
    const pointedPath = match?.[1]?.trim();
    if (pointedPath !== undefined && pointedPath.length > 0) {
      return isAbsolute(pointedPath) ? pointedPath : join(workingDir, pointedPath);
    }
  } catch {
    // Fall through to the plain-directory guess below (e.g. `.git` doesn't exist yet).
  }
  return dotGit;
}

/**
 * Both directories of `workingDir`. A linked worktree's git dir holds a `commondir` file naming the main
 * repository's git dir (usually `../..`), where refs, `packed-refs` and the config are: watching refs under
 * the worktree's own git dir, as the poll did, sees none of them.
 */
export async function resolveGitDirs(workingDir: string): Promise<GitDirs> {
  const gitDir = await resolveGitDir(workingDir);
  try {
    const pointed = (await readFile(join(gitDir, "commondir"), "utf8")).trim();
    if (pointed.length > 0) {
      return { gitDir, commonDir: isAbsolute(pointed) ? pointed : join(gitDir, pointed) };
    }
  } catch {
    // No `commondir`: not a linked worktree
  }
  return { gitDir, commonDir: gitDir };
}

/** The first path segments that mean "history, refs or a repository-state marker changed". */
const WATCHER_ROOTS: ReadonlySet<string> = new Set([
  "HEAD",
  "packed-refs",
  "refs",
  "MERGE_HEAD",
  "CHERRY_PICK_HEAD",
  "REVERT_HEAD",
  "REBASE_HEAD",
  "rebase-merge",
  "rebase-apply",
  "BISECT_LOG",
  "sequencer",
]);

/**
 * What a change at `relativePath` (relative to a git dir or the common dir) means, or `undefined` when it
 * is noise. Pure, and written to be exhaustive about what git writes there:
 *
 * - `*.lock` is ignored: git writes `<file>.lock` and renames it over `<file>`, and that rename is what
 *   produces the event for the real path.
 * - `FETCH_HEAD` is ignored: every fetch rewrites it. When a fetch brings something, `refs/remotes/**` or
 *   `packed-refs` changes too.
 * - `ORIG_HEAD`, `COMMIT_EDITMSG`, `gc.pid`, `objects`, `hooks`, `modules` and everything else are noise.
 * - `info/exclude` is a working-tree change (it decides which files status shows).
 */
export function classifyGitPath(relativePath: string): RepoChangedReason | undefined {
  const segments = relativePath
    .replaceAll("\\", "/")
    .split("/")
    .filter((segment) => segment.length > 0);
  const first = segments[0];
  const last = segments[segments.length - 1];
  if (first === undefined || last === undefined || last.endsWith(".lock")) {
    return undefined;
  }
  if (WATCHER_ROOTS.has(first)) {
    return "watcher";
  }
  if (first === "logs") {
    // Only the reflogs that move with history: HEAD's and every ref's (branches, the stash)
    return segments[1] === "HEAD" || segments[1] === "refs" ? "watcher" : undefined;
  }
  if (first === "index") {
    return "worktree";
  }
  if (first === "config" || first === "config.worktree" || first === "worktrees") {
    return "config";
  }
  if (first === "info" && segments[1] === "exclude") {
    return "worktree";
  }
  return undefined;
}

const STRENGTH: Readonly<Record<string, number>> = { watcher: 3, config: 2, worktree: 1 };

/** The reason that makes a caller reload the most: `watcher` > `config` > `worktree`. */
export function strongestReason(a: RepoChangedReason | undefined, b: RepoChangedReason | undefined): RepoChangedReason | undefined {
  if (a === undefined) {
    return b;
  }
  if (b === undefined) {
    return a;
  }
  return (STRENGTH[a] ?? 0) >= (STRENGTH[b] ?? 0) ? a : b;
}

export interface GitDirWatcherOptions {
  /** How often the fallback poll runs when a recursive watch could not be opened (default 2000 ms). */
  readonly fallbackPollMs?: number;
  /** Events this soon after start-up are dropped: macOS replays recent changes (default 250 ms). */
  readonly settleMs?: number;
  /** Called once per part that fell back to polling (`refs`, `logs`): for diagnostics only. */
  readonly onFallback?: (part: string) => void;
  /** Called when `info/exclude` changed, so the caller can read the ignored folders again. */
  readonly onExcludeChanged?: () => void;
  /** Replaces `fs.watch` (tests make a recursive watch fail). */
  readonly watchFn?: (path: string, options: { readonly recursive: boolean; readonly persistent: false }, listener: WatchListener<string>) => FSWatcher;
}

export interface GitDirWatcher {
  /** Resolves when the handles are open and the start-up settle window has passed: changes after this are seen. */
  readonly ready: Promise<void>;
  /**
   * Compares the repository's metadata with what was last seen, reports a difference through `onChange`
   * (with the strongest reason found) and returns whether there was one. The backstop for focus and wake from sleep.
   */
  checkNow(): Promise<boolean>;
  /** Pauses (`false`) or resumes (`true`) the fallback poll, which is the only timer this watcher can have. */
  setPollingEnabled(enabled: boolean): void;
  /** True while a part is watched by polling instead of by the OS. */
  readonly isPolling: boolean;
  stop(): void;
}

/** A snapshot of everything a change could show up in, as one comparable value per part. */
interface Snapshot {
  readonly history: string;
  readonly config: string;
  readonly worktree: string;
}

async function statKey(path: string): Promise<string> {
  const info = await stat(path).catch(() => undefined);
  return info === undefined ? "-" : `${info.size}:${info.mtimeMs}`;
}

/**
 * Every directory under `root` as `path:mtime:sorted-names`. A ref moves by `<ref>.lock` being renamed over
 * `<ref>`, which changes its directory's mtime; a ref created or deleted changes the names. So directories
 * (hundreds) are enough, without a `stat` per ref (thousands).
 */
async function listTree(root: string, relative = ""): Promise<string> {
  const dir = relative === "" ? root : join(root, relative);
  const entries = await readdir(dir, { withFileTypes: true }).catch(() => undefined);
  if (entries === undefined) {
    return "";
  }
  const info = await stat(dir).catch(() => undefined);
  const names = entries.map((entry) => entry.name).sort();
  const parts = [`${relative}/:${info?.mtimeMs ?? "-"}:${names.join(",")}`];
  for (const entry of entries.filter((candidate) => candidate.isDirectory()).sort((a, b) => a.name.localeCompare(b.name))) {
    parts.push(await listTree(root, relative === "" ? entry.name : join(relative, entry.name)));
  }
  return parts.join("|");
}

async function takeSnapshot(dirs: GitDirs): Promise<Snapshot> {
  const [head, packedRefs, refs, headLog, config, index, worktrees, exclude] = await Promise.all([
    statKey(join(dirs.gitDir, "HEAD")),
    statKey(join(dirs.commonDir, "packed-refs")),
    listTree(join(dirs.commonDir, "refs")),
    statKey(join(dirs.gitDir, "logs", "HEAD")),
    statKey(join(dirs.commonDir, "config")),
    statKey(join(dirs.gitDir, "index")),
    listTree(join(dirs.commonDir, "worktrees")),
    statKey(join(dirs.commonDir, "info", "exclude")),
  ]);
  // The stash is a ref and its reflog: `refs/stash` is inside `refs`, `logs/refs/stash` moves with it
  return {
    history: [head, packedRefs, refs, headLog].join("|"),
    config: [config, worktrees].join("|"),
    worktree: [index, exclude].join("|"),
  };
}

function diffSnapshots(before: Snapshot, after: Snapshot): RepoChangedReason | undefined {
  let reason: RepoChangedReason | undefined;
  if (before.history !== after.history) {
    reason = strongestReason(reason, "watcher");
  }
  if (before.config !== after.config) {
    reason = strongestReason(reason, "config");
  }
  if (before.worktree !== after.worktree) {
    reason = strongestReason(reason, "worktree");
  }
  return reason;
}

/** Re-reading the snapshot after an event is deferred this long, so a burst (a fetch writes hundreds of refs) takes one. */
const SNAPSHOT_REFRESH_MS = 300;

export function watchGitDirs(dirs: GitDirs, onChange: (reason: RepoChangedReason) => void, options: GitDirWatcherOptions = {}): GitDirWatcher {
  const watchFn = options.watchFn ?? ((path, watchOptions, listener) => fsWatch(path, watchOptions, listener));
  const settleMs = options.settleMs ?? 250;
  const fallbackPollMs = options.fallbackPollMs ?? 2000;
  const handles: FSWatcher[] = [];
  let stopped = false;
  let polling = false;
  let pollingEnabled = true;
  let pollTimer: ReturnType<typeof setInterval> | undefined;
  let refreshTimer: ReturnType<typeof setTimeout> | undefined;
  let refreshPending = false;
  let inFlight: Promise<boolean> | undefined;
  let snapshot: Promise<Snapshot> = takeSnapshot(dirs);
  const startedAt = Date.now();

  /**
   * Keeps the snapshot current after an event, so a later `checkNow()` reports only what is new since the
   * event (which `onChange` already announced), not the same change again.
   */
  function scheduleSnapshotRefresh(): void {
    clearTimeout(refreshTimer);
    refreshPending = true;
    refreshTimer = setTimeout(() => {
      refreshPending = false;
      snapshot = takeSnapshot(dirs);
    }, SNAPSHOT_REFRESH_MS);
  }

  function handleEvent(reasonOf: (name: string) => RepoChangedReason | undefined, name: string | null, area?: string): void {
    // macOS replays what happened just before the stream opened: nothing is "new" yet
    if (stopped || Date.now() - startedAt < settleMs) {
      return;
    }
    const relative = name === null ? "" : name;
    const reason = relative === "" ? undefined : reasonOf(relative);
    if (area === "info" && relative === "exclude") {
      options.onExcludeChanged?.();
    }
    if (reason !== undefined) {
      scheduleSnapshotRefresh();
      onChange(reason);
    }
  }

  function open(path: string, recursive: boolean, prefix: string, part: string, area?: string): void {
    try {
      const handle = watchFn(path, { recursive, persistent: false }, (_type, filename) => {
        handleEvent(
          // The handle's own folder is part of the path git classifies (`refs/heads/x`, `logs/refs/stash`)
          (name) => classifyGitPath(prefix === "" ? name : `${prefix}/${name}`),
          filename === null || filename === undefined ? null : String(filename),
          area,
        );
      });
      handle.on("error", () => fallBack(part));
      handles.push(handle);
    } catch (error) {
      // A folder that does not exist (no `logs/refs` before the first reflog entry) is not a failure. Anything
      // else on a recursive watch (an unsupported platform, ENOSPC out of inotify watches) is: poll instead
      if (recursive && (error as NodeJS.ErrnoException).code !== "ENOENT") {
        fallBack(part);
      }
    }
  }

  /** Polling the snapshot is slower than events but never goes deaf. One timer covers every part that failed. */
  function fallBack(part: string): void {
    options.onFallback?.(part);
    if (polling || stopped) {
      return;
    }
    polling = true;
    pollTimer = setInterval(() => {
      if (pollingEnabled) {
        void check();
      }
    }, fallbackPollMs);
    // Never keeps the process alive on its own
    pollTimer.unref();
  }

  /** One check at a time: a poll tick and a focus check that overlap share the same answer. */
  function check(): Promise<boolean> {
    inFlight ??= runCheck().finally(() => {
      inFlight = undefined;
    });
    return inFlight;
  }

  async function runCheck(): Promise<boolean> {
    if (refreshPending) {
      // An event just announced a change and its snapshot refresh has not run yet: take it now, so the
      // change is not announced a second time as if it were new
      clearTimeout(refreshTimer);
      refreshPending = false;
      snapshot = takeSnapshot(dirs);
      await snapshot;
      return false;
    }
    const before = await snapshot;
    const nextPromise = takeSnapshot(dirs);
    const after = await nextPromise;
    if (stopped) {
      return false;
    }
    snapshot = nextPromise;
    const reason = diffSnapshots(before, after);
    if (reason === undefined) {
      return false;
    }
    onChange(reason);
    return true;
  }

  // Open the handles
  open(dirs.gitDir, false, "", "gitDir");
  if (dirs.commonDir !== dirs.gitDir) {
    open(dirs.commonDir, false, "", "commonDir");
  }
  open(join(dirs.commonDir, "refs"), true, "refs", "refs");
  open(join(dirs.commonDir, "logs", "refs"), true, "logs/refs", "logs");
  open(join(dirs.commonDir, "info"), false, "info", "info", "info");

  const ready = new Promise<void>((resolve) => {
    // Past the settle window the handles report real changes. Events inside it were dropped (macOS replays what
    // happened just before the stream opened), so a real change made in those first 250 ms would be lost: compare the
    // metadata with the snapshot taken at the start, and report what differs. A replay of an OLD change is in that
    // snapshot already, so it is not reported; a change made after the start is. (The poll this replaces compared against
    // its first snapshot the same way, which is why a commit made right after opening a repository was never missed.)
    setTimeout(
      () => {
        void check().then(
          () => resolve(),
          () => resolve(),
        );
      },
      Math.max(0, settleMs + 20),
    ).unref();
  });

  return {
    ready,
    checkNow: check,
    setPollingEnabled: (enabled) => {
      pollingEnabled = enabled;
    },
    get isPolling() {
      return polling;
    },
    stop: () => {
      stopped = true;
      clearTimeout(refreshTimer);
      if (pollTimer !== undefined) {
        clearInterval(pollTimer);
      }
      for (const handle of handles) {
        handle.close();
      }
      handles.length = 0;
    },
  };
}
