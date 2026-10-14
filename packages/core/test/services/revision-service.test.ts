import { describe, expect, it } from "vitest";
import { RevisionService } from "../../src/services/revision-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";
import type { GitRevision } from "../../src/domain/models/revision.js";
import { parseObjectId } from "../../src/domain/primitives.js";
import type { RevisionStream } from "../../src/git/log-stream.js";

/** A minimal linear-history `GitRevision`, oldest commit last (matching `git log`'s order). */
function makeRevisions(count: number): readonly GitRevision[] {
  const revisions: GitRevision[] = [];
  for (let i = count; i >= 1; i -= 1) {
    const hex = i.toString(16).padStart(40, "0");
    const parentHex = (i - 1).toString(16).padStart(40, "0");
    revisions.push({
      objectId: parseObjectId(hex),
      refs: [],
      parentIds: i > 1 ? [parseObjectId(parentHex)] : [],
      treeId: undefined,
      author: "A",
      authorEmail: "a@example.com",
      authorUnixTime: i,
      committer: "A",
      committerEmail: "a@example.com",
      commitUnixTime: i,
      subject: `commit ${i}`,
      body: undefined,
      hasMultiLineMessage: false,
      notes: undefined,
      isAutostash: false,
      reflogSelector: undefined,
    });
  }
  return revisions;
}

describe("RevisionService (H6: incremental 'load more')", () => {
  it("fetches only the new tail (via skip) when maxCount grows for the same query", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(10)];
    const service = new RevisionService(repository);

    const first = await service.getRevisions({ maxCount: 3 });
    expect(first?.revisions.map((r) => r.subject)).toEqual(["commit 10", "commit 9", "commit 8"]);
    expect(repository.readRevisionCalls).toEqual([{ extraArgs: [], topoOrder: true, maxCount: 3 }]);

    const second = await service.getRevisions({ maxCount: 6 });
    expect(second?.revisions.map((r) => r.subject)).toEqual(["commit 10", "commit 9", "commit 8", "commit 7", "commit 6", "commit 5"]);
    // Only the 3 new rows were requested (skip=3, maxCount=3) — the first 3 were not re-read.
    expect(repository.readRevisionCalls[1]).toEqual({ extraArgs: [], topoOrder: true, skip: 3, maxCount: 3 });
  });

  it("re-fetches nothing at all when maxCount shrinks or repeats (rows already in memory)", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(10)];
    const service = new RevisionService(repository);

    await service.getRevisions({ maxCount: 6 });
    const callsAfterFirst = repository.readRevisionCalls.length;

    const shrunk = await service.getRevisions({ maxCount: 2 });
    expect(shrunk?.revisions.map((r) => r.subject)).toEqual(["commit 10", "commit 9"]);
    expect(repository.readRevisionCalls.length).toBe(callsAfterFirst); // no new git call
  });

  it("invalidates the cache on any repoChanged event, refetching from scratch", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(10)];
    const bus = new RepoChangedBus();
    const service = new RevisionService(repository, bus);

    await service.getRevisions({ maxCount: 3 });
    bus.notify("/repo", "watcher"); // e.g. an external commit landed
    await service.getRevisions({ maxCount: 6 });

    // The second call re-read from the start (skip absent/0), not just the new tail.
    expect(repository.readRevisionCalls[1]).toEqual({ extraArgs: [], topoOrder: true, maxCount: 6 });
  });

  it("a different query (e.g. a new filter) never reuses another query's cache", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(10)];
    const service = new RevisionService(repository);

    await service.getRevisions({ maxCount: 3 });
    await service.getRevisions({ maxCount: 3, allBranches: true });

    expect(repository.readRevisionCalls).toEqual([
      { extraArgs: [], topoOrder: true, maxCount: 3 },
      { extraArgs: ["--all"], topoOrder: true, maxCount: 3 },
    ]);
  });
});

describe("RevisionService: HEAD resolved with the page", () => {
  it("returns HEAD's id from rev-parse, so a detached HEAD (no branch ref) is still found", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(3)];
    const head = (2).toString(16).padStart(40, "0");
    repository.executeResults = [{ kind: "succeeded", stdout: `${head}\n`, stderr: "", exitCode: 0 }];
    const page = await new RevisionService(repository).getRevisions({ maxCount: 3 });
    expect(page?.headId).toBe(head);
    // HEAD's line also takes the first column
    expect(page?.graph[1]?.lane).toBe(0);
  });

  it("leaves headId unset on an unborn branch", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(1)];
    repository.executeResults = [{ kind: "failed", stdout: "", stderr: "", exitCode: 1 }];
    const page = await new RevisionService(repository).getRevisions({ maxCount: 1 });
    expect(page?.headId).toBeUndefined();
  });
});

describe("RevisionService: what invalidates the loaded rows", () => {
  it("keeps the loaded rows on a working-tree-only change, but re-reads after any other change", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(10)];
    const bus = new RepoChangedBus();
    const service = new RevisionService(repository, bus);

    await service.getRevisions({ maxCount: 3 });
    // An editor save / `git add`: history is unchanged, the same page needs no git call
    bus.notify("repo", "worktree");
    await service.getRevisions({ maxCount: 3 });
    expect(repository.readRevisionCalls).toHaveLength(1);

    // A commit, checkout or fetch (seen by the metadata watcher) must re-read from scratch
    bus.notify("repo", "watcher");
    await service.getRevisions({ maxCount: 3 });
    expect(repository.readRevisionCalls).toHaveLength(2);
    expect(repository.readRevisionCalls[1]).toEqual({ extraArgs: [], topoOrder: true, maxCount: 3 });
  });
});

describe("RevisionService: previewBodies", () => {
  it("sends trimmed bodies when asked, and the full ones otherwise (the cache keeps them whole)", async () => {
    const repository = new FakeGitRepository();
    const long = Array.from({ length: 30 }, (_, index) => `line ${index}`).join("\n");
    repository.revisionBatches = [makeRevisions(2).map((revision) => ({ ...revision, body: long, hasMultiLineMessage: true }))];
    const service = new RevisionService(repository);

    const preview = await service.getRevisions({ maxCount: 2, previewBodies: true });
    expect(preview?.revisions[0]?.isBodyTruncated).toBe(true);
    expect(preview?.revisions[0]?.body?.split("\n")).toHaveLength(8);
    expect(preview?.revisions[0]?.hasMultiLineMessage).toBe(true);

    const full = await service.getRevisions({ maxCount: 2 });
    expect(full?.revisions[0]?.body).toBe(long);
    expect(full?.revisions[0]?.isBodyTruncated).toBeUndefined();
  });
});

describe("RevisionService.locate", () => {
  it("finds a commit's position with one id-only listing (no messages read)", async () => {
    const repository = new FakeGitRepository();
    const revisions = makeRevisions(10);
    repository.executeResults = [{ kind: "succeeded", stdout: `${revisions.map((revision) => revision.objectId).join("\n")}\n`, stderr: "", exitCode: 0 }];
    const service = new RevisionService(repository);
    expect(await service.locate({ allBranches: true }, revisions[6]?.objectId as never, 5000)).toBe(6);
    expect(repository.executedCommands[0]?.argv).toEqual(["rev-list", "--topo-order", "--max-count=5000", "--all"]);
  });

  it("answers undefined for a commit outside the search window", async () => {
    const repository = new FakeGitRepository();
    repository.executeResults = [{ kind: "succeeded", stdout: "a".repeat(40) + "\n", stderr: "", exitCode: 0 }];
    expect(await new RevisionService(repository).locate({}, "b".repeat(40) as never, 100)).toBeUndefined();
  });
});

describe("RevisionService: incremental pages", () => {
  it("sends only the new tail on 'load more' against the page the caller holds", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(10)];
    const service = new RevisionService(repository);

    const first = await service.getRevisions({ maxCount: 3 }, undefined, {});
    expect(first?.token).toBeDefined();
    expect(first?.reused).toBeUndefined();
    expect(first?.revisions).toHaveLength(3);

    const second = await service.getRevisions({ maxCount: 6 }, undefined, { base: { token: first?.token as string, count: 3 } });
    expect(second?.reused).toBe(3);
    expect(second?.revisions.map((r) => r.subject)).toEqual(["commit 7", "commit 6", "commit 5"]);
    expect(second?.graph.map((row) => row.objectId)).toEqual(second?.revisions.map((r) => r.objectId));
    expect(second?.token).not.toBe(first?.token);
  });

  it("sends no rows at all for a refresh that re-read the same history", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(5)];
    const bus = new RepoChangedBus();
    const service = new RevisionService(repository, bus);

    const first = await service.getRevisions({ maxCount: 5 }, undefined, {});
    // The cache is dropped and the history read again from scratch: rows are new objects with the same content
    bus.notify("repo", "focus");
    const refreshed = await service.getRevisions({ maxCount: 5 }, undefined, { base: { token: first?.token as string, count: 5 } });
    expect(repository.readRevisionCalls).toHaveLength(2);
    expect(refreshed?.reused).toBe(5);
    expect(refreshed?.revisions).toEqual([]);
    expect(refreshed?.graph).toEqual([]);
  });

  it("resends from the first changed row: a new commit on top shifts every row", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(4)];
    const bus = new RepoChangedBus();
    const service = new RevisionService(repository, bus);

    const first = await service.getRevisions({ maxCount: 4 }, undefined, {});
    repository.revisionBatches = [makeRevisions(5)];
    bus.notify("repo", "operation");
    const next = await service.getRevisions({ maxCount: 4 }, undefined, { base: { token: first?.token as string, count: 4 } });
    expect(next?.reused).toBeUndefined();
    expect(next?.revisions.map((r) => r.subject)).toEqual(["commit 5", "commit 4", "commit 3", "commit 2"]);
  });

  it("sends the whole page for a base it did not just send (unknown token), and one-off reads never displace the base", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(6)];
    const service = new RevisionService(repository);

    const unknown = await service.getRevisions({ maxCount: 3 }, undefined, { base: { token: "elsewhere-1", count: 3 } });
    expect(unknown?.reused).toBeUndefined();
    expect(unknown?.revisions).toHaveLength(3);

    // A dialog's plain read in between
    await service.getRevisions({ maxCount: 2 });
    const next = await service.getRevisions({ maxCount: 6 }, undefined, { base: { token: unknown?.token as string, count: 3 } });
    expect(next?.reused).toBe(3);
    expect(next?.revisions).toHaveLength(3);
  });

  it("never reuses more rows than the caller says it holds", async () => {
    const repository = new FakeGitRepository();
    repository.revisionBatches = [makeRevisions(6)];
    const service = new RevisionService(repository);

    const first = await service.getRevisions({ maxCount: 6 }, undefined, {});
    const next = await service.getRevisions({ maxCount: 6 }, undefined, { base: { token: first?.token as string, count: 2 } });
    expect(next?.reused).toBe(2);
    expect(next?.revisions.map((r) => r.subject)).toEqual(["commit 4", "commit 3", "commit 2", "commit 1"]);
  });
});

/** A repository whose history is read through one open stream per query, recording what was opened and read. */
class StreamingRepository extends FakeGitRepository {
  readonly opened: { readonly closed: () => boolean; readonly reads: number[] }[] = [];

  openRevisionStream(): RevisionStream {
    const all = this.revisionBatches.flat();
    let position = 0;
    let closed = false;
    const record = { closed: () => closed, reads: [] as number[] };
    this.opened.push(record);
    return {
      read: async (count: number) => {
        record.reads.push(count);
        if (closed) {
          return [];
        }
        const page = all.slice(position, position + count);
        position += page.length;
        return page;
      },
      get isExhausted() {
        return closed || position >= all.length;
      },
      close: () => {
        closed = true;
      },
    };
  }
}

describe("RevisionService: one open git log per query", () => {
  it("reads each 'load more' from the same stream, only the rows it adds, and never re-reads with skip", async () => {
    const repository = new StreamingRepository();
    repository.revisionBatches = [makeRevisions(10)];
    const service = new RevisionService(repository);

    expect((await service.getRevisions({ maxCount: 3 }))?.revisions.map((r) => r.subject)).toEqual(["commit 10", "commit 9", "commit 8"]);
    const more = await service.getRevisions({ maxCount: 6 });
    expect(more?.revisions.map((r) => r.subject)).toEqual(["commit 10", "commit 9", "commit 8", "commit 7", "commit 6", "commit 5"]);
    expect(repository.opened).toHaveLength(1);
    expect(repository.opened[0]?.reads).toEqual([3, 3]);
    expect(repository.readRevisionCalls).toEqual([]);
    // A smaller page needs no read at all
    expect((await service.getRevisions({ maxCount: 2 }))?.revisions).toHaveLength(2);
    expect(repository.opened[0]?.reads).toEqual([3, 3]);
  });

  it("stops at the end of the history", async () => {
    const repository = new StreamingRepository();
    repository.revisionBatches = [makeRevisions(4)];
    const service = new RevisionService(repository);
    expect((await service.getRevisions({ maxCount: 10 }))?.revisions).toHaveLength(4);
    expect((await service.getRevisions({ maxCount: 20 }))?.revisions).toHaveLength(4);
  });

  it("closes the stream on a repository event and reads the new history from a fresh one", async () => {
    const repository = new StreamingRepository();
    repository.revisionBatches = [makeRevisions(5)];
    const bus = new RepoChangedBus();
    const service = new RevisionService(repository, bus);
    await service.getRevisions({ maxCount: 3 });

    repository.revisionBatches = [makeRevisions(6)];
    bus.notify("repo", "watcher");
    expect(repository.opened[0]?.closed()).toBe(true);
    expect((await service.getRevisions({ maxCount: 3 }))?.revisions[0]?.subject).toBe("commit 6");
    expect(repository.opened).toHaveLength(2);

    // A working-tree-only change keeps it open
    bus.notify("repo", "worktree");
    expect(repository.opened[1]?.closed()).toBe(false);
  });

  it("keeps a few queries open, so a dialog's read in between does not restart the grid's", async () => {
    const repository = new StreamingRepository();
    repository.revisionBatches = [makeRevisions(10)];
    const service = new RevisionService(repository);
    await service.getRevisions({ maxCount: 3, allBranches: true });
    await service.getRevisions({ maxCount: 2 });
    await service.getRevisions({ maxCount: 6, allBranches: true });
    expect(repository.opened).toHaveLength(2);
    expect(repository.opened[0]?.reads).toEqual([3, 3]);
  });

  it("stops every open git log on dispose", async () => {
    const repository = new StreamingRepository();
    repository.revisionBatches = [makeRevisions(3)];
    const service = new RevisionService(repository);
    await service.getRevisions({ maxCount: 1 });
    service.dispose();
    expect(repository.opened[0]?.closed()).toBe(true);
  });
});
