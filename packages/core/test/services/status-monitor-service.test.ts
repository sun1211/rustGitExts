import { describe, expect, it } from "vitest";
import { STATUS_MIN_UPDATE_INTERVAL_MS, StatusMonitorService } from "../../src/services/status-monitor-service.js";
import { FakeClock, FakeGitRepository } from "../../src/testing/fakes.js";

describe("StatusMonitorService", () => {
  it("has no snapshot before the first refresh", () => {
    const service = new StatusMonitorService(new FakeGitRepository(), new FakeClock());
    expect(service.getSnapshot()).toBeUndefined();
  });

  it("refresh() reads status and emits the new snapshot", async () => {
    const repository = new FakeGitRepository();
    repository.status = [];
    const clock = new FakeClock(1000);
    const service = new StatusMonitorService(repository, clock);
    const events: number[] = [];
    service.onChanged((s) => events.push(s.refreshedAt));

    const snapshot = await service.refresh();
    expect(snapshot.refreshedAt).toBe(1000);
    expect(events).toEqual([1000]);
  });

  it("skips a refresh within the minimum interval unless forced", async () => {
    const repository = new FakeGitRepository();
    const clock = new FakeClock(0);
    const service = new StatusMonitorService(repository, clock);
    await service.refresh();
    clock.advance(1000);
    const second = await service.refresh(); // too soon, returns the cached snapshot
    expect(second.refreshedAt).toBe(0);

    clock.advance(STATUS_MIN_UPDATE_INTERVAL_MS);
    const third = await service.refresh();
    expect(third.refreshedAt).toBe(1000 + STATUS_MIN_UPDATE_INTERVAL_MS);
  });

  it("force: true always re-reads, regardless of the interval", async () => {
    const repository = new FakeGitRepository();
    const clock = new FakeClock(0);
    const service = new StatusMonitorService(repository, clock);
    await service.refresh();
    clock.advance(1);
    const forced = await service.refresh(true);
    expect(forced.refreshedAt).toBe(1);
  });
});
