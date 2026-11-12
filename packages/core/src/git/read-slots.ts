/**
 * The read limiter of one repository (`GitModule.execute`): at most `limit` read-only git processes at a time, with two
 * priorities (docs/plan/04-performance R5-03).
 *
 * - **`normal`** is the user's own work: the history page, the details of the selected commit, a diff. Served first-come
 *   first-served, and always ahead of any waiting background read.
 * - **`background`** is work nobody is waiting for: the commit-graph write, the search index's reads. Served only when
 *   no `normal` read is queued, and at most `maxBackground` at once, so a slow background walk of the history can never
 *   hold more than a couple of the slots (before, it sat in the one FIFO queue and the commit details the user clicked
 *   on waited behind it).
 *
 * A read that already runs is never stopped. Within a priority the order is first come, first served; a workload that
 * is only background still completes, one or two reads at a time.
 */

export type ReadPriority = "normal" | "background";

/** The most background reads that run at once. */
export const MAX_BACKGROUND_READS = 2;

export class ReadSlots {
  private free: number;
  private backgroundRunning = 0;
  private readonly maxBackground: number;
  private readonly waitingNormal: (() => void)[] = [];
  private readonly waitingBackground: (() => void)[] = [];

  constructor(limit: number, maxBackground: number = MAX_BACKGROUND_READS) {
    this.free = limit;
    this.maxBackground = maxBackground;
  }

  /** Waits for a slot. Pass the same priority to `release`. */
  async acquire(priority: ReadPriority = "normal"): Promise<void> {
    if (priority === "normal") {
      if (this.free > 0) {
        this.free -= 1;
        return;
      }
      await new Promise<void>((resolve) => this.waitingNormal.push(resolve));
      return;
    }
    // A background read starts at once only when a slot is free, no user read is waiting, and it is under its own cap
    if (this.free > 0 && this.waitingNormal.length === 0 && this.backgroundRunning < this.maxBackground) {
      this.free -= 1;
      this.backgroundRunning += 1;
      return;
    }
    await new Promise<void>((resolve) => this.waitingBackground.push(resolve));
  }

  release(priority: ReadPriority = "normal"): void {
    if (priority === "background") {
      this.backgroundRunning -= 1;
    }
    this.free += 1;
    this.dispatch();
  }

  /** Hands free slots to waiters: every queued normal read first, then background ones up to their cap. */
  private dispatch(): void {
    while (this.free > 0) {
      const normal = this.waitingNormal.shift();
      if (normal !== undefined) {
        this.free -= 1;
        normal();
        continue;
      }
      if (this.backgroundRunning < this.maxBackground) {
        const background = this.waitingBackground.shift();
        if (background !== undefined) {
          this.free -= 1;
          this.backgroundRunning += 1;
          background();
          continue;
        }
      }
      return;
    }
  }
}
