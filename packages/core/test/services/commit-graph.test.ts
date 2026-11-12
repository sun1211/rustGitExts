import { describe, expect, it } from "vitest";
import { afterEach, beforeEach, vi } from "vitest";
import { ensureCommitGraph, MAX_TRACKED_GRAPH_STATES, noteHistoryChange, scheduleCommitGraph, trackedGraphStateCount } from "../../src/services/commit-graph.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import type { RepositorySession } from "../../src/services/workspace-service.js";
import type { FileStat } from "../../src/interfaces/platform.js";

const DAY = 24 * 60 * 60 * 1000;

/** A session that answers `--git-path` and records what git it was asked to run. */
let repoCounter = 0;
let backgroundViews = 0;

function fakeSession(config: readonly { key: string; value: string }[] = [], repoId = `/repo-${(repoCounter += 1)}`): { session: RepositorySession; ran: string[][]; repoId: string } {
  const ran: string[][] = [];
  const repository = {
    execute: async (command: { argv: readonly string[] }) => {
      ran.push([...command.argv]);
      return { kind: "succeeded", stdout: ".git/objects/info/commit-graph\n", stderr: "", exitCode: 0 };
    },
    // The commit-graph work runs at background priority, through the repository's background view
    background: (): unknown => {
      backgroundViews += 1;
      return repository;
    },
  };
  const session = {
    repoId,
    workingDir: "/repo",
    bus: new RepoChangedBus(),
    revisions: { firstPageServed: () => new Promise<void>(() => undefined) },
    info: { getConfigEntries: async () => config },
    repository,
  } as unknown as RepositorySession;
  void backgroundViews;
  return { session, ran, repoId };
}

function fileSystem(files: Readonly<Record<string, number>>): { stat(path: string): Promise<FileStat | undefined>; readonly asked: string[] } {
  const asked: string[] = [];
  return {
    asked,
    stat: async (path) => {
      asked.push(path);
      const mtimeMs = files[path];
      return mtimeMs === undefined ? undefined : { isDirectory: false, isFile: true, size: 1, mtimeMs };
    },
  };
}

const writes = (ran: string[][]): number => ran.filter((argv) => argv.includes("commit-graph")).length;
const splitWrites = (ran: string[][]): number => ran.filter((argv) => argv.includes("commit-graph") && argv.includes("--split")).length;

describe("ensureCommitGraph", () => {
  it("writes the file when the repository has none", async () => {
    const { session, ran } = fakeSession();
    const fs = fileSystem({});
    await ensureCommitGraph(session, fs, () => 10 * DAY);
    expect(fs.asked).toContain("/repo/.git/objects/info/commit-graph");
    expect(writes(ran)).toBe(1);
    // A first graph is a full write: there is nothing to append to
    expect(splitWrites(ran)).toBe(0);
  });

  it("at open leaves a fresh file, or a fresh split graph, alone, and brings a stale one up to date with a split write", async () => {
    for (const [files, expected] of [
      [{ "/repo/.git/objects/info/commit-graph": 10 * DAY - 1000 }, 0],
      [{ "/repo/.git/objects/info/commit-graphs/commit-graph-chain": 10 * DAY - 1000 }, 0],
      [{ "/repo/.git/objects/info/commit-graph": 8 * DAY }, 1],
    ] as const) {
      const { session, ran } = fakeSession();
      await ensureCommitGraph(session, fileSystem(files), () => 10 * DAY);
      expect(writes(ran)).toBe(expected);
      // Never a full rewrite of an existing graph: only the new commits are appended
      expect(splitWrites(ran)).toBe(expected);
    }
  });

  it("later in the session writes a split graph only when history changed and the last check was over an hour ago", async () => {
    const HOUR = 60 * 60 * 1000;
    const { session, ran, repoId } = fakeSession();
    const fs = fileSystem({ "/repo/.git/objects/info/commit-graph": 10 * DAY - 1000 });
    let clock = 10 * DAY;
    await ensureCommitGraph(session, fs, () => clock);
    expect(writes(ran)).toBe(0);

    // History changed, but the last check was minutes ago: nothing yet
    noteHistoryChange(repoId);
    clock += 10 * 60 * 1000;
    await ensureCommitGraph(session, fs, () => clock);
    expect(writes(ran)).toBe(0);

    // An hour later, with history changed: a split write
    clock += HOUR;
    await ensureCommitGraph(session, fs, () => clock);
    expect(splitWrites(ran)).toBe(1);

    // Written for that change: another check an hour on with nothing new does nothing
    clock += 2 * HOUR;
    await ensureCommitGraph(session, fs, () => clock);
    expect(writes(ran)).toBe(1);

    // Another change, another hour: another split write
    noteHistoryChange(repoId);
    clock += HOUR;
    await ensureCommitGraph(session, fs, () => clock);
    expect(splitWrites(ran)).toBe(2);
  });

  it("an hour of quiet without history changes writes nothing, however old the file is by then", async () => {
    const { session, ran } = fakeSession();
    const fs = fileSystem({ "/repo/.git/objects/info/commit-graph": 10 * DAY - 1000 });
    let clock = 10 * DAY;
    await ensureCommitGraph(session, fs, () => clock);
    clock += 5 * DAY;
    await ensureCommitGraph(session, fs, () => clock);
    expect(writes(ran)).toBe(0);
  });

  it("does nothing when the user turned commit graphs off", async () => {
    const { session, ran } = fakeSession([{ key: "core.commitgraph", value: "false" }]);
    await ensureCommitGraph(session, fileSystem({}), () => 10 * DAY);
    expect(ran).toEqual([]);
  });

  it("never throws: a failing git or file system leaves everything as it was", async () => {
    const { session } = fakeSession();
    await expect(ensureCommitGraph(session, { stat: () => Promise.reject(new Error("EACCES")) })).resolves.toBeUndefined();
  });
});

describe("scheduleCommitGraph", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  function scheduledSession(): { session: RepositorySession; ran: string[][]; servePage: () => void; bus: RepoChangedBus } {
    const base = fakeSession();
    let servePage: () => void = () => undefined;
    const bus = new RepoChangedBus();
    const session = { ...base.session, bus, revisions: { firstPageServed: () => new Promise<void>((resolve) => (servePage = resolve)) } } as unknown as RepositorySession;
    return { session, ran: base.ran, servePage: () => servePage(), bus };
  }

  it("at open waits for the first page and then a 2 s pause before it looks at the graph", async () => {
    const { session, ran, servePage } = scheduledSession();
    const schedule = scheduleCommitGraph(session, fileSystem({}), () => 10 * DAY);
    await vi.advanceTimersByTimeAsync(4000);
    expect(ran).toEqual([]);
    servePage();
    await vi.advanceTimersByTimeAsync(1900);
    expect(ran).toEqual([]);
    await vi.advanceTimersByTimeAsync(300);
    expect(writes(ran)).toBe(1);
    schedule.dispose();
  });

  it("does not wait longer than 5 s for a first page that never comes", async () => {
    const { session, ran } = scheduledSession();
    const schedule = scheduleCommitGraph(session, fileSystem({}), () => 10 * DAY);
    await vi.advanceTimersByTimeAsync(5000 + 2000 + 100);
    expect(writes(ran)).toBe(1);
    schedule.dispose();
  });

  it("after a history change, considers the graph again once the change has been quiet for 10 s", async () => {
    const HOUR = 60 * 60 * 1000;
    const { session, ran, servePage, bus } = scheduledSession();
    let clock = 10 * DAY;
    const schedule = scheduleCommitGraph(session, fileSystem({ "/repo/.git/objects/info/commit-graph": 10 * DAY - 1000 }), () => clock);
    servePage();
    await vi.advanceTimersByTimeAsync(2100);
    expect(writes(ran)).toBe(0);

    clock += 2 * HOUR;
    bus.notify("repo", "watcher");
    bus.notify("repo", "operation");
    await vi.advanceTimersByTimeAsync(9000);
    expect(writes(ran)).toBe(0);
    await vi.advanceTimersByTimeAsync(2000);
    expect(splitWrites(ran)).toBe(1);
    schedule.dispose();
  });

  it("ignores saves and config changes: they cannot add commits", async () => {
    const { session, ran, servePage, bus } = scheduledSession();
    const schedule = scheduleCommitGraph(session, fileSystem({ "/repo/.git/objects/info/commit-graph": 10 * DAY - 1000 }), () => 10 * DAY);
    servePage();
    await vi.advanceTimersByTimeAsync(2100);
    bus.notify("repo", "worktree");
    bus.notify("repo", "config");
    await vi.advanceTimersByTimeAsync(30_000);
    expect(writes(ran)).toBe(0);
    schedule.dispose();
  });

  it("dispose cancels everything that was pending", async () => {
    const { session, ran, servePage, bus } = scheduledSession();
    const schedule = scheduleCommitGraph(session, fileSystem({}), () => 10 * DAY);
    servePage();
    schedule.dispose();
    bus.notify("repo", "watcher");
    await vi.advanceTimersByTimeAsync(60_000);
    expect(ran).toEqual([]);
  });
});

describe("ensureCommitGraph runs at background priority", () => {
  it("takes the repository's background view for its git reads", async () => {
    const before = backgroundViews;
    const { session } = fakeSession();
    await ensureCommitGraph(session, fileSystem({}), () => 10 * DAY);
    expect(backgroundViews).toBeGreaterThan(before);
  });
});

describe("the remembered state of repositories is bounded", () => {
  const HOUR = 60 * 60 * 1000;

  /** Opens a repository whose graph is fresh at `T`, so its state records that it was checked then. */
  async function checkedAt(repoId: string, time: number) {
    const { session, ran } = fakeSession([], repoId);
    const fs = fileSystem({ "/repo/.git/objects/info/commit-graph": time });
    await ensureCommitGraph(session, fs, () => time);
    return { session, ran, fs };
  }

  it("never holds more than the limit, however many repositories were opened", () => {
    for (let index = 0; index < MAX_TRACKED_GRAPH_STATES + 100; index += 1) {
      noteHistoryChange(`/bounded-${index}`);
    }
    expect(trackedGraphStateCount()).toBe(MAX_TRACKED_GRAPH_STATES);
  });

  it("forgets the least recently used repository first: a forgotten one is judged by the file's age again", async () => {
    const T = 100 * DAY;
    const first = await checkedAt("/lru-forgotten", T);
    // The checked repository would write a split graph after an hour with new history; once forgotten it is judged
    // like a repository opened in a new session, by the age of its file (2 h: not stale)
    for (let index = 0; index < MAX_TRACKED_GRAPH_STATES + 10; index += 1) {
      noteHistoryChange(`/lru-other-${index}`);
    }
    noteHistoryChange("/lru-forgotten");
    first.ran.length = 0;
    await ensureCommitGraph(first.session, first.fs, () => T + 2 * HOUR);
    expect(writes(first.ran)).toBe(0);
  });

  it("keeps a repository that was used recently over older ones", async () => {
    const T = 200 * DAY;
    const kept = await checkedAt("/lru-kept", T);
    for (let index = 0; index < MAX_TRACKED_GRAPH_STATES - 50; index += 1) {
      noteHistoryChange(`/lru-older-${index}`);
    }
    // Used again: it moves to the newest end, so the repositories opened after this push out older ones, not it
    noteHistoryChange("/lru-kept");
    for (let index = 0; index < MAX_TRACKED_GRAPH_STATES - 50; index += 1) {
      noteHistoryChange(`/lru-newer-${index}`);
    }
    kept.ran.length = 0;
    await ensureCommitGraph(kept.session, kept.fs, () => T + 2 * HOUR);
    // Its remembered check is an hour old and history changed since: the split write runs
    expect(splitWrites(kept.ran)).toBe(1);
  });
});
