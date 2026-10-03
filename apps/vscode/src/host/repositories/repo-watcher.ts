// Ported from apps/desktop/src/main/repo-watcher.ts @ 91672f7; keep behaviour in step.
// Unchanged logic: one watcher per open repository (working tree + .git metadata) that notifies the session bus.
/**
 * H1 (2026-09-26 desktop review): a file watcher existed (`@gitext/node`'s `PollingFileWatcher`)
 * but nothing used it, and there was no focus-based refresh either — external changes (an editor,
 * a terminal `git commit`) never showed up until the user pressed Refresh by hand. This wires one
 * watcher per open repository session: the working tree (via the existing polling watcher, which
 * already ignores `.git`/`node_modules`) plus the handful of `.git` metadata paths that change on
 * every commit/checkout/branch move, which the working-tree watcher deliberately skips.
 */
import { readdir, readFile, stat } from "node:fs/promises";
import { isAbsolute, join } from "node:path";
import { NativeFileWatcher } from "@gitext/node";
import type { RepoChangedReason, RepositorySession } from "@gitext/core/services";

/** The pieces of `.git` that change on a commit, checkout, or ref update — deliberately not a
 *  recursive walk of `.git` (that would mean re-stat'ing every loose object on each poll). */
const GIT_METADATA_FILES = ["HEAD", "packed-refs", join("logs", "HEAD")];
/** The index changes on every stage/unstage: it affects status, never history (see `RepoChangedReason`). */
const GIT_INDEX_FILE = "index";
const GIT_METADATA_DIRS = [join("refs", "heads"), join("refs", "tags"), join("refs", "remotes")];
const GIT_DIR_POLL_MS = 2000;
const DEBOUNCE_MS = 400;

/**
 * `workingDir/.git` is only a directory for a normal, non-linked clone. Linked worktrees
 * (`git worktree add`) and submodules instead leave a *file* there containing `gitdir: <path>`
 * pointing at the real metadata directory (e.g. `.git/worktrees/<name>` in the main checkout, or
 * the superproject's `.git/modules/<name>`). Without resolving that pointer, every stat/readdir
 * below silently misses ("-" every poll, forever), so branch switches and commits in such repos
 * were never detected at all. `<path>` may be relative to `workingDir`.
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

/** The index file's mtime, or "-" while it doesn't exist. */
async function snapshotIndex(gitDir: string): Promise<string> {
  const info = await stat(join(gitDir, GIT_INDEX_FILE)).catch(() => undefined);
  return info === undefined ? "-" : String(info.mtimeMs);
}

async function snapshotGitMetadata(gitDir: string): Promise<string> {
  const parts: string[] = [];
  for (const file of GIT_METADATA_FILES) {
    try {
      const info = await stat(join(gitDir, file));
      parts.push(`${file}:${info.mtimeMs}`);
    } catch {
      parts.push(`${file}:-`);
    }
  }
  for (const dir of GIT_METADATA_DIRS) {
    try {
      // Shallow listing only: enough to notice a branch/tag created or deleted, without recursing
      // into however many refs a real repo has (each ref is its own tiny file).
      const entries = await readdir(join(gitDir, dir));
      parts.push(`${dir}:${entries.sort().join(",")}`);
    } catch {
      parts.push(`${dir}:-`);
    }
  }
  return parts.join("|");
}

function watchGitMetadata(
  workingDir: string,
  pollMs: number,
  onChange: (reason: RepoChangedReason) => void,
): () => void {
  let previous: string | undefined;
  let previousIndex: string | undefined;
  let stopped = false;
  let isTicking = false;
  let gitDir: string | undefined;
  async function tick(): Promise<void> {
    // A slow disk can make one snapshot outlast the poll interval: skip rather than pile them up
    if (isTicking) {
      return;
    }
    isTicking = true;
    try {
      // Resolved once and cached: a linked worktree/submodule's pointer file doesn't move mid-session.
      gitDir ??= await resolveGitDir(workingDir);
      const [next, nextIndex] = await Promise.all([snapshotGitMetadata(gitDir), snapshotIndex(gitDir)]);
      if (stopped) {
        return;
      }
      // HEAD, a ref or the reflog moved: history may differ. Only the index: staging, history is the same.
      if (previous !== undefined && previous !== next) {
        onChange("watcher");
      } else if (previousIndex !== undefined && previousIndex !== nextIndex) {
        onChange("worktree");
      }
      previous = next;
      previousIndex = nextIndex;
    } finally {
      isTicking = false;
    }
  }
  void tick();
  const handle = setInterval(() => void tick(), pollMs);
  return () => {
    stopped = true;
    clearInterval(handle);
  };
}

export interface WatchRepoOptions {
  /** How often to re-check `.git` metadata (default 2000ms; tests use a much shorter interval). */
  readonly gitPollMs?: number;
  /** Quiet period after the last change before notifying (default 400ms). */
  readonly debounceMs?: number;
}

/**
 * Starts watching `session`'s working directory and `.git` metadata, calling
 * `session.bus.notify(session.repoId, "watcher")` (debounced) whenever either changes. Returns an
 * unsubscribe that stops both watchers.
 */
export function watchRepoForChanges(session: RepositorySession, options: WatchRepoOptions = {}): () => void {
  const gitPollMs = options.gitPollMs ?? GIT_DIR_POLL_MS;
  const debounceMs = options.debounceMs ?? DEBOUNCE_MS;
  let timer: ReturnType<typeof setTimeout> | undefined;
  // Within one debounce window a ref change outranks a working-tree change: any "watcher" reason
  // in the burst makes the whole burst a "watcher" notification (history must reload then)
  let pendingReason: RepoChangedReason | undefined;
  function notifyChanged(reason: RepoChangedReason): void {
    pendingReason = pendingReason === "watcher" ? "watcher" : reason;
    clearTimeout(timer);
    timer = setTimeout(() => {
      const fired = pendingReason ?? "watcher";
      pendingReason = undefined;
      session.bus.notify(session.repoId, fired);
    }, debounceMs);
  }

  // OS change notifications, not a polling walk: an idle working tree costs the main process nothing
  const stopWorkingTree = new NativeFileWatcher().watch(session.workingDir, {}, () =>
    notifyChanged("worktree"),
  );
  const stopGitDir = watchGitMetadata(session.workingDir, gitPollMs, notifyChanged);

  return () => {
    clearTimeout(timer);
    stopWorkingTree();
    stopGitDir();
  };
}
