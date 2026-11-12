import { join } from "node:path";
import { NodeGitRunner } from "@gitext/node";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createHostServices, type HostServices } from "../../src/host/composition/create-services.js";
import { computeBrowseState, StateScopeAccumulator } from "../../src/host/services/browse-state.js";
import { createFixture, type Fixture } from "../support/fixture-repo.js";
import { CountingGitRunner, totalOf } from "../perf/counting-runner.js";

describe("StateScopeAccumulator", () => {
  it("reads everything for the first refresh, then only the work state", () => {
    const scope = new StateScopeAccumulator();
    expect(scope.take()).toBe("all");
    expect(scope.take()).toBe("work");
  });

  it("stays work-only for saves alone", () => {
    const scope = new StateScopeAccumulator();
    scope.take();
    scope.request("work");
    scope.request("work");
    expect(scope.take()).toBe("work");
  });

  it("a work request followed by an all request within one window reads everything, once", () => {
    const scope = new StateScopeAccumulator();
    scope.take();
    scope.request("work");
    scope.request("all");
    expect(scope.take()).toBe("all");
    // The next window starts over
    expect(scope.take()).toBe("work");
  });

  it("an all request then a work request is still all", () => {
    const scope = new StateScopeAccumulator();
    scope.take();
    scope.request("all");
    scope.request("work");
    expect(scope.take()).toBe("all");
  });
});

describe("computeBrowseState scopes (real git, counted processes)", () => {
  let fixture: Fixture;
  let services: HostServices;
  let counter: CountingGitRunner;

  beforeEach(async () => {
    fixture = createFixture();
    counter = new CountingGitRunner(new NodeGitRunner({ gitPath: "git", platform: "linux", gitVersion: "test" }));
    services = await createHostServices({
      storageDir: join(fixture.root, "storage"),
      gitPath: "",
      platform: process.platform,
      nodePath: process.execPath,
      logSink: undefined,
      runnerOverride: counter,
    });
  });
  afterEach(() => {
    fixture.cleanup();
  });

  function input(extra: Partial<Parameters<typeof computeBrowseState>[0]> = {}): Parameters<typeof computeBrowseState>[0] {
    const session = services.workspace.openRepository(fixture.dir);
    return { gitFound: true, repos: [{ path: fixture.dir, name: "demo-repo" }], activeRepo: fixture.dir, session, busy: undefined, ...extra };
  }

  it("an all read runs the five calls: branch, tracking, state, status and the stash list", async () => {
    const state = await computeBrowseState(input({ scope: "all" }));
    expect(state.branch).toBe("main");
    const counts = counter.take();
    // 7 processes: rev-parse, for-each-ref, cat-file + bisect + am (repository state), status, stash
    expect(counts).toMatchObject({ "for-each-ref": 1, status: 1, stash: 1 });
    expect(totalOf(counts)).toBe(7);
  });

  it("a work read on a clean repository runs only the status: 1 process, no branch, tracking, stash or repository-state read", async () => {
    const previous = await computeBrowseState(input({ scope: "all" }));
    expect(previous.repoState).toBe("clean");
    counter.take();
    fixture.write("README.md", "a save\n");
    const next = await computeBrowseState(input({ scope: "work", previous }));
    const counts = counter.take();
    expect(totalOf(counts)).toBe(1);
    expect(counts["status"]).toBe(1);
    // The working state is fresh, the ref state is the previous one
    expect(next.changedCount).toBeGreaterThan(previous.changedCount);
    expect(next.repoState).toBe("clean");
    expect(next.branch).toBe(previous.branch);
    expect(next.upstream).toBe(previous.upstream);
    expect(next.ahead).toBe(previous.ahead);
    expect(next.behind).toBe(previous.behind);
    expect(next.stashCount).toBe(previous.stashCount);
  });

  it("a work read while an operation is in progress still reads the repository state: status plus its 3 probes", async () => {
    const previous = await computeBrowseState(input({ scope: "all" }));
    counter.take();
    const next = await computeBrowseState(input({ scope: "work", previous: { ...previous, repoState: "merging" } }));
    const counts = counter.take();
    expect(totalOf(counts)).toBe(4);
    expect(counts["status"]).toBe(1);
    expect(counts["for-each-ref"]).toBeUndefined();
    expect(counts["stash"]).toBeUndefined();
    expect(counts["rev-parse"]).toBeUndefined();
    // The state is read again, so a finished operation shows as clean
    expect(next.repoState).toBe("clean");
  });

  it("a work read is a full read when there is no previous model", async () => {
    await computeBrowseState(input({ scope: "work" }));
    expect(totalOf(counter.take())).toBe(7);
  });

  it("a work read is a full read when the previous model was for another repository", async () => {
    const previous = await computeBrowseState(input({ scope: "all" }));
    counter.take();
    await computeBrowseState(input({ scope: "work", previous: { ...previous, activeRepo: "/somewhere/else" } }));
    expect(totalOf(counter.take())).toBe(7);
  });

  it("after a ref change an all read sees it (a work read would not)", async () => {
    const previous = await computeBrowseState(input({ scope: "all" }));
    fixture.git("stash", "list");
    fixture.write("scratch.txt", "x\n");
    fixture.git("add", "scratch.txt");
    fixture.git("stash", "push", "-m", "wip");
    const stale = await computeBrowseState(input({ scope: "work", previous }));
    expect(stale.stashCount).toBe(previous.stashCount);
    const fresh = await computeBrowseState(input({ scope: "all", previous }));
    expect(fresh.stashCount).toBe(previous.stashCount + 1);
  });
});
