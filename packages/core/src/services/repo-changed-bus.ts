/**
 * `RepoChangedBus` (architect §4.6): fired after every `changesRepoState` operation, watcher
 * event, or focus refresh; drives store/UI invalidation. One instance per open repository.
 */
import { EventBus, type Unsubscribe } from "./event-bus.js";

/**
 * Why the repository may have changed. `worktree`: only working-tree files or the index changed
 * (an editor save, `git add` in a terminal) — history and refs are untouched, so listeners that
 * only depend on commits/refs (the revision list) can skip their reload.
 */
export type RepoChangedReason = "operation" | "watcher" | "worktree" | "focus" | "manual";

export interface RepoChangedEvent {
  readonly repoId: string;
  readonly reason: RepoChangedReason;
}

export class RepoChangedBus {
  private readonly bus = new EventBus<RepoChangedEvent>();

  notify(repoId: string, reason: RepoChangedReason): void {
    this.bus.emit({ repoId, reason });
  }

  onChanged(listener: (event: RepoChangedEvent) => void): Unsubscribe {
    return this.bus.subscribe(listener);
  }
}
