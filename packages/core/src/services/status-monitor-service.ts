/**
 * `StatusMonitorService` (architect §4.6): working-tree change count + state, refreshed on a
 * timer and on demand. Original ties this to a `FileWatcher`; that adapter lands with
 * `@gitext/node` (Phase 2 in the plan). This version exposes `refresh()` for callers (a watcher
 * event, a focus event, or a plain interval) to drive — the polling policy itself is unchanged
 * from the Contract timings (convention §4.6): minimum 30s between refreshes.
 */
import type { GitItemStatus } from "../domain/models/status.js";
import type { Clock } from "../interfaces/platform.js";
import type { GitRepository } from "../engines/git-repository.js";
import { EventBus, type Unsubscribe } from "./event-bus.js";

/** Contract minimum interval between two status refreshes (convention §4.6). */
export const STATUS_MIN_UPDATE_INTERVAL_MS = 30_000;

export interface StatusSnapshot {
  readonly files: readonly GitItemStatus[];
  readonly refreshedAt: number;
}

export class StatusMonitorService {
  private readonly repository: GitRepository;
  private readonly clock: Clock;
  private readonly changed = new EventBus<StatusSnapshot>();
  private snapshot: StatusSnapshot | undefined;

  constructor(repository: GitRepository, clock: Clock) {
    this.repository = repository;
    this.clock = clock;
  }

  getSnapshot(): StatusSnapshot | undefined {
    return this.snapshot;
  }

  onChanged(listener: (snapshot: StatusSnapshot) => void): Unsubscribe {
    return this.changed.subscribe(listener);
  }

  /** Re-reads status unless `force` is false and the minimum interval hasn't elapsed. */
  async refresh(force = false): Promise<StatusSnapshot> {
    const now = this.clock.now();
    if (!force && this.snapshot !== undefined && now - this.snapshot.refreshedAt < STATUS_MIN_UPDATE_INTERVAL_MS) {
      return this.snapshot;
    }
    // Background reads never block on index.lock (convention §11.3).
    const files = await this.repository.getStatus({ noOptionalLocks: true });
    const next: StatusSnapshot = { files, refreshedAt: now };
    this.snapshot = next;
    this.changed.emit(next);
    return next;
  }
}
