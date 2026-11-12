/**
 * `RepoChangedBus` (architect §4.6): fired after every `changesRepoState` operation, watcher
 * event, or focus refresh; drives store/UI invalidation. One instance per open repository.
 */
import { EventBus, type Unsubscribe } from "./event-bus.js";
import type { RepoChangedReason } from "../features/repo-changed/reasons.js";

// The reasons and what each can affect are defined once, in `features` (the React hooks use them too)
export { dependencyOf, isHistoryAffecting, toRepoChangedReason } from "../features/repo-changed/reasons.js";
export type { RepoChangedReason, RepoDependency } from "../features/repo-changed/reasons.js";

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
