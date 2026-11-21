/**
 * The registry of repositories the extension knows (G3 "one host, many views", G5 multi-root): it owns
 * discovery results, the *active* repository, the core `RepositorySession` of the active one and its
 * file watcher, and fans change events out to the status bar, trees and webviews.
 *
 * It also gives back what the active repository holds once nobody uses it (docs/issues/vscode-resource-use-long-run.md):
 * after `IDLE_RELEASE_MS` with no request from the Browse panel (`noteActivity`), the session's paused `git log`
 * (the whole commit walk, held in git) is stopped, and after `INDEX_IDLE_FACTOR` times as long its search index (up to
 * 20,000 commits) is dropped (rebuilding it costs the next search about a second on 50,000 commits, so it waits longer).
 * The watcher keeps running; the next page or search reopens what it needs. The same idea as the desktop's `SessionParking`
 * (apps/desktop/src/main/session-parking.ts); keep the two in step.
 */
import { nodeFileSystem } from "@gitext/node";
import { scheduleCommitGraph, type CommitGraphSchedule, type RepoChangedReason, type RepositorySession, type WorkspaceService } from "@gitext/core/services";
import { Emitter, type Disposer } from "../events.js";
import type { DiscoveredRepository } from "./discovery.js";
import { watchRepoForChanges, type RepoWatcher } from "./repo-watcher.js";

/** Persists the user's choice across reloads (a `Memento` in production). */
export interface ActiveRepoStore {
  get(): string | undefined;
  set(path: string | undefined): void;
}

export interface RepoChange {
  readonly path: string;
  readonly reason: RepoChangedReason;
}

/** What the registry needs from a repository watcher: stop it, and ask it to look right now. */
export type RepoWatcherHandle = Pick<RepoWatcher, "stop" | "checkNow">;

export type WatchFactory = (session: RepositorySession) => RepoWatcherHandle;

/** How long the active repository may go without a request from the panel before its processes and memory are released. */
export const IDLE_RELEASE_MS = 5 * 60_000;
/** The search index goes after this many times the idle delay without a request (15 minutes by default). */
export const INDEX_IDLE_FACTOR = 3;

/** Timer functions and the clock of the idle release, injectable so tests run without waiting. */
export interface IdleReleaseOptions {
  /** `IDLE_RELEASE_MS` by default; 0 turns the release off. */
  readonly delayMs?: number;
  readonly now?: () => number;
  readonly setTimer?: (callback: () => void, ms: number) => unknown;
  readonly clearTimer?: (handle: unknown) => void;
}

export class RepositoryRegistry {
  private readonly workspace: WorkspaceService;
  private readonly store: ActiveRepoStore;
  private readonly watch: WatchFactory;
  private repositories: readonly DiscoveredRepository[] = [];
  private activePath: string | undefined;
  private session: RepositorySession | undefined;
  private watcher: RepoWatcherHandle | undefined;
  private commitGraph: CommitGraphSchedule | undefined;
  private stopBus: Disposer | undefined;
  private readonly idleDelayMs: number;
  private readonly now: () => number;
  private readonly setTimer: (callback: () => void, ms: number) => unknown;
  private readonly clearTimer: (handle: unknown) => void;
  /** When the panel last asked for something (`now()` clock). */
  private lastActivity = 0;
  private idleTimer: unknown;
  /** What the idle release gave back since the last request: nothing, the `git log` streams, or those and the index. */
  private idleStage: "none" | "streams" | "all" = "none";
  /** Repositories left behind (by path): their search index goes when they stay inactive for the idle delay. */
  private readonly parked = new Map<string, unknown>();

  readonly onDidChangeRepositories = new Emitter<readonly DiscoveredRepository[]>();
  readonly onDidChangeActive = new Emitter<RepositorySession | undefined>();
  readonly onDidChangeRepo = new Emitter<RepoChange>();

  constructor(
    workspace: WorkspaceService,
    store: ActiveRepoStore,
    watch: WatchFactory = watchRepoForChanges,
    idle: IdleReleaseOptions = {},
  ) {
    this.workspace = workspace;
    this.store = store;
    this.watch = watch;
    this.idleDelayMs = idle.delayMs ?? IDLE_RELEASE_MS;
    this.now = idle.now ?? Date.now;
    // Unref'd: a pending release must never keep the extension host alive
    this.setTimer = idle.setTimer ?? ((callback, ms) => setTimeout(callback, ms).unref());
    this.clearTimer = idle.clearTimer ?? ((handle) => clearTimeout(handle as NodeJS.Timeout));
  }

  /** Whether the active session's streams and index are released right now (for tests and diagnostics). */
  get isIdleReleased(): boolean {
    return this.idleStage !== "none";
  }

  /**
   * The panel asked for something: the active repository is in use. Only a time is stored (this runs for every
   * request); the idle timer finds out when it fires.
   */
  noteActivity(): void {
    this.lastActivity = this.now();
    this.idleStage = "none";
    this.armIdle();
  }

  get repos(): readonly DiscoveredRepository[] {
    return this.repositories;
  }

  get activeRepo(): string | undefined {
    return this.activePath;
  }

  get activeSession(): RepositorySession | undefined {
    return this.session;
  }

  /** Replaces the repository list; keeps the active one when it still exists, else restores the remembered one, else picks the first. */
  setRepositories(repositories: readonly DiscoveredRepository[]): void {
    this.repositories = repositories;
    this.onDidChangeRepositories.emit(repositories);
    const paths = new Set(repositories.map((repo) => repo.path));
    const remembered = this.store.get();
    const wanted = [this.activePath, remembered].find((path) => path !== undefined && paths.has(path));
    this.setActive(wanted ?? repositories[0]?.path);
  }

  /** Makes `path` the active repository (opening its session and watcher); `undefined` clears it. */
  setActive(path: string | undefined): void {
    if (path === this.activePath && (path === undefined || this.session !== undefined)) {
      return;
    }
    this.releaseSession();
    this.activePath = path;
    this.store.set(path);
    if (path !== undefined) {
      // Back before its delay ran out: it keeps its index (switching back and forth costs no rebuild)
      this.unpark(path);
      const opened = this.workspace.openRepository(path);
      this.session = opened;
      // Background: git's commit-graph makes every history page ~15× faster on a large repository. Written after the
      // first page was served, and refreshed incrementally after history changes (see `scheduleCommitGraph`)
      this.commitGraph = scheduleCommitGraph(opened, nodeFileSystem);
      this.watcher = this.watch(opened);
      this.stopBus = opened.bus.onChanged((event) =>
        this.onDidChangeRepo.emit({ path: event.repoId, reason: event.reason }),
      );
      // Becoming active is a use: its idle wait starts now
      this.noteActivity();
    }
    this.onDidChangeActive.emit(this.session);
  }

  /**
   * Asks the active repository's watcher to compare its metadata with what it last saw, and to announce a
   * difference. The backstop for events the OS dropped (the window was in the background). Resolves with
   * whether something changed.
   */
  checkActiveNow(): Promise<boolean> {
    return this.watcher?.checkNow() ?? Promise.resolve(false);
  }

  /** Re-announces the active repository (manual Refresh). */
  notifyManualRefresh(): void {
    if (this.session !== undefined) {
      this.session.bus.notify(this.session.repoId, "manual");
    }
  }

  dispose(): void {
    this.releaseSession();
    // Quitting: no index needs dropping later
    for (const timer of this.parked.values()) this.clearTimer(timer);
    this.parked.clear();
  }

  /** Drops `session`'s search index after the idle delay unless `path` becomes active again (no delay: at once; off: never). */
  private park(path: string | undefined, session: RepositorySession | undefined): void {
    // Nothing was active
    if (path === undefined || session === undefined) {
      return;
    }
    this.unpark(path);
    // The release is off (a delay of 0): the index stays, as before the idle release existed
    if (this.idleDelayMs <= 0) {
      return;
    }
    this.parked.set(
      path,
      this.setTimer(() => {
        this.parked.delete(path);
        session.search.releaseIndex();
      }, this.idleDelayMs),
    );
  }

  /** Cancels a pending index drop for `path`. */
  private unpark(path: string): void {
    const timer = this.parked.get(path);
    // Only a pending drop has something to cancel
    if (timer !== undefined) {
      this.clearTimer(timer);
      this.parked.delete(path);
    }
  }

  /** Starts the idle wait unless one runs already (it re-arms itself for the rest) or the release is off. */
  private armIdle(): void {
    // Off, nothing active, already waiting, or everything given back
    if (this.idleDelayMs <= 0 || this.session === undefined || this.idleTimer !== undefined || this.idleStage === "all") {
      return;
    }
    // The next stage's deadline: the streams first, then the index
    const delay = this.idleStage === "none" ? this.idleDelayMs : this.idleDelayMs * INDEX_IDLE_FACTOR;
    const wait = Math.max(0, this.lastActivity + delay - this.now());
    this.idleTimer = this.setTimer(() => {
      this.idleTimer = undefined;
      this.onIdleTimer();
    }, wait);
  }

  /** The wait ended: release the active session when it really was idle that long, else wait out the rest. */
  private onIdleTimer(): void {
    const session = this.session;
    // Nothing active any more
    if (session === undefined) {
      return;
    }
    const idleFor = this.now() - this.lastActivity;
    // 1. Idle long enough for the first stage: the paused `git log` goes
    if (this.idleStage === "none" && idleFor >= this.idleDelayMs) {
      session.revisions.releaseStreams();
      this.idleStage = "streams";
    }
    // 2. And for the second: the search index too
    if (this.idleStage === "streams" && idleFor >= this.idleDelayMs * INDEX_IDLE_FACTOR) {
      session.search.releaseIndex();
      this.idleStage = "all";
    }
    // A request came in meanwhile, or the index is still to come: wait for the next deadline
    this.armIdle();
  }

  private releaseSession(): void {
    // Its idle wait goes with it
    if (this.idleTimer !== undefined) {
      this.clearTimer(this.idleTimer);
      this.idleTimer = undefined;
    }
    this.idleStage = "none";
    // The session stays cached in the workspace, but its open `git log` streams (one per query, idle between
    // pages) are stopped: switching between many repositories must not leave a git process behind for each.
    // Its search index goes after the idle delay if it is not made active again: every repository ever made active kept
    // up to 20,000 indexed commits otherwise (dropping it at once made every search after switching back rebuild it)
    this.session?.revisions.dispose();
    this.park(this.activePath, this.session);
    this.watcher?.stop();
    this.commitGraph?.dispose();
    this.commitGraph = undefined;
    this.stopBus?.();
    this.watcher = undefined;
    this.stopBus = undefined;
    this.session = undefined;
  }
}
