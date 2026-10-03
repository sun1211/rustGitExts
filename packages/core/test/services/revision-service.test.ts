import { describe, expect, it } from "vitest";
import { RevisionService } from "../../src/services/revision-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";
import type { GitRevision } from "../../src/domain/models/revision.js";
import { parseObjectId } from "../../src/domain/primitives.js";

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
