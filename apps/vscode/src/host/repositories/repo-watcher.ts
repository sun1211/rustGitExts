// Ported from apps/desktop/src/main/repo-watcher.ts (docs/plan/04-performance R2-03, R2-07); keep behaviour in step.
// Differences: the working tree is watched through VS Code's own watcher when the repository is inside a workspace
// folder (working-tree-watcher.ts, R5-06); the git dir is still watched by `GitDirWatcher`. The desktop calls
// `setWindowVisible` from Electron window events; the extension host has no equivalent, so a watcher that fell back
// to polling just keeps polling here.
/**
 * One watcher per open repository session: external changes (an editor, a terminal `git commit`, a `git
 * fetch`) reach the `repoChanged` bus without the user pressing Refresh.
 *
 * - The working tree: `NativeFileWatcher` (the OS's own notifications), batches of paths. A batch is
 *   `worktree`, or `config` when it touches `.gitmodules`.
 * - The git dir: `GitDirWatcher` (docs/plan/04-performance R2-02), also event-driven, which classifies each
 *   change as `watcher` (HEAD, refs, the stash, a merge/rebase marker), `config` or `worktree` (the index).
 *   It replaces a 2-second poll that kept the main process awake forever and missed fetches, nested branch
 *   names and the stash. Only a platform that cannot watch recursively still polls, and that poll is paused
 *   while no window is visible.
 *
 * The working-tree watcher skips folders git ignores (`dist/`, `build/`, `.venv/`): a build writes thousands of
 * files there, and each pause in it used to cost a status of the whole tree for an answer that had not changed.
 * The list comes from one `git ls-files` after the watcher starts (until then nothing is skipped, as before) and is
 * read again, debounced, when `.gitignore` or `.git/info/exclude` changes.
 *
 * Both feed one 400 ms debounce, in which the strongest reason wins (`watcher` > `config` > `worktree`).
 * The handle can be paused (a background tab: events are held and delivered as one on `resume`) and asked
 * to look right now (`checkNow`: window focus, wake from sleep).
 */
import { resolveGitDirs, strongestReason, watchGitDirs, type GitDirWatcher } from "@gitext/node";
import { watchWorkingTree, type WorkingTreeListener } from "./working-tree-watcher.js";
import type { RepoChangedReason, RepositorySession } from "@gitext/core/services";

const DEBOUNCE_MS = 400;
/** After a `.gitignore` edit, the ignored folders are read again once this quiet period has passed. */
const IGNORE_RELOAD_MS = 2000;

export interface WatchRepoOptions {
  /** How often the fallback poll runs on a platform without recursive `fs.watch` (default 2000ms; tests use a much shorter interval). */
  readonly fallbackPollMs?: number;
  /** Quiet period after the last change before notifying (default 400ms). */
  readonly debounceMs?: number;
  /** Replaces how the working tree is watched (tests). Default: VS Code's watcher for a workspace folder, else `NativeFileWatcher`. */
  readonly watchWorkingTree?: (workingDir: string, options: { readonly ignorePaths?: readonly string[] }, listener: WorkingTreeListener) => () => void;
}

export interface RepoWatcher {
  /** Stops both watchers and any pending notification. */
  stop(): void;
  /**
   * Looks at the repository's metadata right now (the backstop for events the OS dropped, e.g. across a
   * sleep) and notifies when something differs. Resolves with whether something did.
   */
  checkNow(): Promise<boolean>;
  /** While paused, changes are remembered instead of notified. */
  pause(): void;
  /** Ends a pause: when something changed meanwhile, notifies once with the strongest reason held. */
  resume(): void;
  /** Tells the watcher whether any window is visible: the fallback poll (if there is one) sleeps while none is. */
  setWindowVisible(isVisible: boolean): void;
}

/** True when a batch of working-tree paths includes the submodule list, whose change is a `config` change. */
function touchesGitmodules(paths: readonly string[]): boolean {
  return paths.some((path) => path === ".gitmodules" || path.endsWith("/.gitmodules") || path.endsWith("\\.gitmodules"));
}

/** True when a batch includes a `.gitignore` (at any depth): the set of ignored folders may have changed. */
function touchesGitignore(paths: readonly string[]): boolean {
  return paths.some((path) => path === ".gitignore" || path.endsWith("/.gitignore") || path.endsWith("\\.gitignore"));
}

/**
 * Starts watching `session`'s working directory and git dir, calling `session.bus.notify(session.repoId,
 * reason)` (debounced) whenever either changes.
 */
export function watchRepoForChanges(session: RepositorySession, options: WatchRepoOptions = {}): RepoWatcher {
  const debounceMs = options.debounceMs ?? DEBOUNCE_MS;
  let timer: ReturnType<typeof setTimeout> | undefined;
  // Within one debounce window the strongest reason wins: a ref change makes the whole burst a "watcher"
  // notification (history must reload then), a config change outranks a plain save
  let pendingReason: RepoChangedReason | undefined;
  let paused = false;
  let heldReason: RepoChangedReason | undefined;
  let stopped = false;

  function notifyNow(reason: RepoChangedReason): void {
    if (!stopped) {
      session.bus.notify(session.repoId, reason);
    }
  }

  function notifyChanged(reason: RepoChangedReason): void {
    if (paused) {
      // A parked (background) repository must not wake anything: remember the strongest change for `resume`
      heldReason = strongestReason(heldReason, reason);
      return;
    }
    pendingReason = strongestReason(pendingReason, reason);
    clearTimeout(timer);
    timer = setTimeout(() => {
      const fired = pendingReason ?? "watcher";
      pendingReason = undefined;
      notifyNow(fired);
    }, debounceMs);
  }

  // Folders git ignores, filled in after start-up and replaced when the rules change. The watcher reads
  // `ignorePaths` on every event (a getter), so a new list takes effect at once
  let ignoredFolders: readonly string[] = [];
  let ignoreReloadTimer: ReturnType<typeof setTimeout> | undefined;
  async function loadIgnoredFolders(): Promise<void> {
    try {
      const folders = await session.repository.getIgnoredDirectories();
      if (!stopped) {
        ignoredFolders = folders;
      }
    } catch {
      // The list is an optimization: without it nothing is skipped, exactly as before
    }
  }
  function scheduleIgnoreReload(): void {
    clearTimeout(ignoreReloadTimer);
    ignoreReloadTimer = setTimeout(() => void loadIgnoredFolders(), IGNORE_RELOAD_MS);
  }

  // OS change notifications, not a polling walk: an idle working tree costs the main process nothing
  const watchTree = options.watchWorkingTree ?? watchWorkingTree;
  const stopWorkingTree = watchTree(
    session.workingDir,
    {
      get ignorePaths() {
        return ignoredFolders;
      },
    },
    (paths) => {
      if (touchesGitignore(paths)) {
        scheduleIgnoreReload();
      }
      notifyChanged(touchesGitmodules(paths) ? "config" : "worktree");
    },
  );
  void loadIgnoredFolders();

  // The git dirs are found asynchronously (a linked worktree's `.git` is a pointer file): everything that
  // needs the watcher goes through `started`
  let gitDirWatcher: GitDirWatcher | undefined;
  // True while a `checkNow()` is running: what it finds is announced at once, not after the debounce
  let isChecking = false;
  let windowVisible = true;
  const started: Promise<void> = resolveGitDirs(session.workingDir).then((dirs) => {
    if (stopped) {
      return;
    }
    gitDirWatcher = watchGitDirs(
      dirs,
      (reason) => {
        if (isChecking && !paused) {
          notifyNow(reason);
        } else {
          notifyChanged(reason);
        }
      },
      {
        ...(options.fallbackPollMs === undefined ? {} : { fallbackPollMs: options.fallbackPollMs }),
        // `.git/info/exclude` is the other place ignore rules live
        onExcludeChanged: scheduleIgnoreReload,
      },
    );
    gitDirWatcher.setPollingEnabled(windowVisible);
  });

  return {
    stop: () => {
      stopped = true;
      clearTimeout(timer);
      clearTimeout(ignoreReloadTimer);
      stopWorkingTree();
      gitDirWatcher?.stop();
    },
    checkNow: async () => {
      await started;
      if (gitDirWatcher === undefined || stopped) {
        return false;
      }
      isChecking = true;
      try {
        return await gitDirWatcher.checkNow();
      } finally {
        isChecking = false;
      }
    },
    pause: () => {
      if (paused) {
        return;
      }
      paused = true;
      // What was waiting for its debounce is held too, not lost and not sent
      heldReason = strongestReason(heldReason, pendingReason);
      pendingReason = undefined;
      clearTimeout(timer);
    },
    resume: () => {
      if (!paused) {
        return;
      }
      paused = false;
      const held = heldReason;
      heldReason = undefined;
      if (held !== undefined) {
        notifyNow(held);
      }
    },
    setWindowVisible: (isVisible) => {
      windowVisible = isVisible;
      gitDirWatcher?.setPollingEnabled(isVisible);
    },
  };
}
