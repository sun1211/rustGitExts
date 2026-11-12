/**
 * The registry of repositories the extension knows (G3 "one host, many views", G5 multi-root): it owns
 * discovery results, the *active* repository, the core `RepositorySession` of the active one and its
 * file watcher, and fans change events out to the status bar, trees and webviews.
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

  readonly onDidChangeRepositories = new Emitter<readonly DiscoveredRepository[]>();
  readonly onDidChangeActive = new Emitter<RepositorySession | undefined>();
  readonly onDidChangeRepo = new Emitter<RepoChange>();

  constructor(
    workspace: WorkspaceService,
    store: ActiveRepoStore,
    watch: WatchFactory = watchRepoForChanges,
  ) {
    this.workspace = workspace;
    this.store = store;
    this.watch = watch;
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
      const opened = this.workspace.openRepository(path);
      this.session = opened;
      // Background: git's commit-graph makes every history page ~15× faster on a large repository. Written after the
      // first page was served, and refreshed incrementally after history changes (see `scheduleCommitGraph`)
      this.commitGraph = scheduleCommitGraph(opened, nodeFileSystem);
      this.watcher = this.watch(opened);
      this.stopBus = opened.bus.onChanged((event) =>
        this.onDidChangeRepo.emit({ path: event.repoId, reason: event.reason }),
      );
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
  }

  private releaseSession(): void {
    // The session stays cached in the workspace, but its open `git log` streams (one per query, idle between
    // pages) are stopped: switching between many repositories must not leave a git process behind for each
    this.session?.revisions.dispose();
    this.watcher?.stop();
    this.commitGraph?.dispose();
    this.commitGraph = undefined;
    this.stopBus?.();
    this.watcher = undefined;
    this.stopBus = undefined;
    this.session = undefined;
  }
}
