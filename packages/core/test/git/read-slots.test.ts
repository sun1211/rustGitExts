import { describe, expect, it } from "vitest";
import { MAX_BACKGROUND_READS, ReadSlots } from "../../src/git/read-slots.js";

/** Starts `acquire`, recording when it is granted; `granted()` says whether it has been, `release()` frees its slot. */
function request(slots: ReadSlots, priority: "normal" | "background", name: string, order: string[]): { granted: () => boolean; release: () => void } {
  let isGranted = false;
  void slots.acquire(priority).then(() => {
    isGranted = true;
    order.push(name);
  });
  return { granted: () => isGranted, release: () => slots.release(priority) };
}

const tick = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 0));

describe("ReadSlots", () => {
  it("grants up to the limit at once and queues the rest in arrival order", async () => {
    const slots = new ReadSlots(2);
    const order: string[] = [];
    const a = request(slots, "normal", "a", order);
    const b = request(slots, "normal", "b", order);
    const c = request(slots, "normal", "c", order);
    const d = request(slots, "normal", "d", order);
    await tick();
    expect(order).toEqual(["a", "b"]);
    a.release();
    await tick();
    expect(order).toEqual(["a", "b", "c"]);
    b.release();
    await tick();
    expect(order).toEqual(["a", "b", "c", "d"]);
    c.release();
    d.release();
  });

  it("with the slots full of background reads and eight of them queued, a normal read starts as soon as one slot frees", async () => {
    const slots = new ReadSlots(8);
    const order: string[] = [];
    // Eight background reads: only MAX_BACKGROUND_READS of them run, the rest wait
    const background = Array.from({ length: 8 }, (_, index) => request(slots, "background", `bg${index}`, order));
    await tick();
    expect(order).toEqual(["bg0", "bg1"]);
    // The user's read does not wait at all: six slots are still free
    const normal = request(slots, "normal", "user", order);
    await tick();
    expect(normal.granted()).toBe(true);
    for (const read of background.slice(0, 2)) {
      read.release();
    }
    normal.release();
    await tick();
  });

  it("a normal read queued behind a full house is served before every queued background read", async () => {
    const slots = new ReadSlots(2);
    const order: string[] = [];
    const first = request(slots, "normal", "n1", order);
    const second = request(slots, "normal", "n2", order);
    const bg1 = request(slots, "background", "bg1", order);
    const bg2 = request(slots, "background", "bg2", order);
    // The user's read arrives last, but overtakes the two background ones
    const late = request(slots, "normal", "late", order);
    await tick();
    expect(order).toEqual(["n1", "n2"]);
    first.release();
    await tick();
    expect(order).toEqual(["n1", "n2", "late"]);
    second.release();
    await tick();
    expect(order).toEqual(["n1", "n2", "late", "bg1"]);
    late.release();
    await tick();
    expect(order).toEqual(["n1", "n2", "late", "bg1", "bg2"]);
    for (const read of [bg1, bg2]) {
      read.release();
    }
  });

  it("never runs more than MAX_BACKGROUND_READS background reads at once, even with many free slots", async () => {
    const slots = new ReadSlots(8);
    const order: string[] = [];
    const reads = Array.from({ length: 6 }, (_, index) => request(slots, "background", `bg${index}`, order));
    await tick();
    expect(reads.filter((read) => read.granted())).toHaveLength(MAX_BACKGROUND_READS);
    reads[0]?.release();
    await tick();
    expect(reads.filter((read) => read.granted())).toHaveLength(MAX_BACKGROUND_READS + 1);
    // Still never more than the cap running together: 2 running now (bg1, bg2)
    expect(order).toEqual(["bg0", "bg1", "bg2"]);
  });

  it("keeps first-come first-served inside each priority", async () => {
    const slots = new ReadSlots(1);
    const order: string[] = [];
    const holder = request(slots, "normal", "holder", order);
    request(slots, "background", "bgA", order);
    request(slots, "background", "bgB", order);
    request(slots, "normal", "nA", order);
    request(slots, "normal", "nB", order);
    await tick();
    holder.release();
    await tick();
    slots.release("normal");
    await tick();
    slots.release("normal");
    await tick();
    slots.release("background");
    await tick();
    expect(order).toEqual(["holder", "nA", "nB", "bgA", "bgB"]);
  });

  it("a workload that is only background still completes, within its cap", async () => {
    const slots = new ReadSlots(8);
    const done: number[] = [];
    let running = 0;
    let peak = 0;
    await Promise.all(
      Array.from({ length: 12 }, async (_, index) => {
        await slots.acquire("background");
        running += 1;
        peak = Math.max(peak, running);
        await tick();
        running -= 1;
        slots.release("background");
        done.push(index);
      }),
    );
    expect(done).toHaveLength(12);
    expect(peak).toBeLessThanOrEqual(MAX_BACKGROUND_READS);
  });

  it("a running background read is never taken away: the slot returns when it releases", async () => {
    const slots = new ReadSlots(1);
    const order: string[] = [];
    const bg = request(slots, "background", "bg", order);
    await tick();
    const user = request(slots, "normal", "user", order);
    await tick();
    // The user waits for the running background read to finish: it is not killed
    expect(user.granted()).toBe(false);
    bg.release();
    await tick();
    expect(user.granted()).toBe(true);
    user.release();
  });
});
