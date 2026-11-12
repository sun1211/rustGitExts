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
 * read again, debounced, when `.gitignore` or `.git/info/exclude` changes, and when a batch names a top-level folder
 * that did not exist at the last read (a build creating `dist/` after the repository was opened: `ls-files` only
 * lists folders that exist). It is read at background priority, so it never competes with the first history page.
 *
 * Both feed one 400 ms debounce, in which the strongest reason wins (`watcher` > `config` > `worktree`).
 * The handle can be paused (a background tab: events are held and delivered as one on `resume`) and asked
 * to look right now (`checkNow`: window focus, wake from sleep). Looking compares the git dir's metadata (a few `stat`
 * calls) and raises one `worktree` event for the working tree, which has no snapshot to compare: a file the OS
 * watcher missed (a network drive, a shared folder, the polling fallback) shows up after one status, not never.
 */
import { IgnoredFolders, resolveGitDirs, strongestReason, watchGitDirs, type GitDirWatcher } from "@gitext/node";
import { watchWorkingTree, type WorkingTreeListener } from "./working-tree-watcher.js";
import type { RepoChangedReason, RepositorySession } from "@gitext/core/services";

const DEBOUNCE_MS = 400;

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
   * Looks at the repository right now (the backstop for events the OS dropped, e.g. across a sleep): the git dir's
   * metadata is compared with what was last seen and a difference is announced with its own reason; the working
   * tree is announced once as `worktree` (one status) when the git dir had nothing, since a saved file leaves no
   * snapshot to compare. Resolves with whether the GIT DIR differed. While paused the working-tree event is held.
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

  // Folders git ignores, filled in after start-up and read again when the rules change or a new top-level folder
  // appears. The watcher reads `ignorePaths` on every event (a getter), so a new list takes effect at once. The read
  // is `background()`: nobody waits for it, and at open it must not queue ahead of the first history page
  const ignored = new IgnoredFolders({
    workingDir: session.workingDir,
    load: () => session.repository.background().getIgnoredDirectories(),
  });

  // OS change notifications, not a polling walk: an idle working tree costs the main process nothing
  const watchTree = options.watchWorkingTree ?? watchWorkingTree;
  const stopWorkingTree = watchTree(
    session.workingDir,
    {
      get ignorePaths() {
        return ignored.paths;
      },
    },
    (paths) => {
      if (touchesGitignore(paths)) {
        ignored.rulesChanged();
      }
      // A folder the last read could not list (`dist/` made by a build that started after open) asks for another read
      ignored.noteBatch(paths);
      notifyChanged(touchesGitmodules(paths) ? "config" : "worktree");
    },
  );
  ignored.start();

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
        onExcludeChanged: () => ignored.rulesChanged(),
      },
    );
    gitDirWatcher.setPollingEnabled(windowVisible);
  });

  return {
    stop: () => {
      stopped = true;
      clearTimeout(timer);
      ignored.stop();
      stopWorkingTree();
      gitDirWatcher?.stop();
    },
    checkNow: async () => {
      await started;
      if (stopped) {
        return false;
      }
      isChecking = true;
      try {
        const gitDirDiffered = gitDirWatcher === undefined ? false : await gitDirWatcher.checkNow();
        // The git dir has a snapshot to compare, the working tree has none: a file saved while the OS watcher was not
        // looking (a network or shared drive, the polling fallback, a sleep) is only found by asking git. One status
        // per check. When the git dir differed, its own event (any reason reloads the status) already covers this one
        if (!gitDirDiffered) {
          if (paused) {
            // A parked repository wakes nothing: the check is held with the rest and delivered on `resume`
            heldReason = strongestReason(heldReason, "worktree");
          } else {
            notifyNow("worktree");
          }
        }
        return gitDirDiffered;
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
