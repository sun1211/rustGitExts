/**
 * `RepoChangedBus` (architect §4.6): fired after every `changesRepoState` operation, watcher
 * event, or focus refresh; drives store/UI invalidation. One instance per open repository.
 */
import { EventBus, type Unsubscribe } from "./event-bus.js";

export type RepoChangedReason = "operation" | "watcher" | "focus" | "manual";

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
