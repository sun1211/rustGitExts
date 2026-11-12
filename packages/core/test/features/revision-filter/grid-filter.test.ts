import { describe, expect, it } from "vitest";
import { buildLogOptionsFromFilter } from "../../../src/features/revision-filter/filter.js";
import { defaultGridRevisionFilter, GRID_PAGE_SIZE } from "../../../src/features/revision-filter/grid-filter.js";
import { RevisionService } from "../../../src/services/revision-service.js";
import { FakeGitRepository } from "../../../src/testing/fakes.js";
import { parseObjectId } from "../../../src/domain/primitives.js";
import type { GitRevision } from "../../../src/domain/models/revision.js";
import type { RevisionStream } from "../../../src/git/log-stream.js";

describe("defaultGridRevisionFilter", () => {
  it("is every branch, merges included, previews on, one page", () => {
    expect(GRID_PAGE_SIZE).toBe(1000);
    expect(defaultGridRevisionFilter(GRID_PAGE_SIZE)).toEqual({ allBranches: true, firstParentOnly: false, maxCount: 1000, previewBodies: true });
  });

  it("builds the log options the grid has always asked for", () => {
    const options = buildLogOptionsFromFilter(defaultGridRevisionFilter(1000));
    expect(options.maxCount).toBe(1000);
    expect(options.extraArgs).toEqual(["--all"]);
  });
});

function revisions(count: number): readonly GitRevision[] {
  const out: GitRevision[] = [];
  for (let i = count; i >= 1; i -= 1) {
    out.push({
      objectId: parseObjectId(i.toString(16).padStart(40, "0")),
      refs: [],
      parentIds: i > 1 ? [parseObjectId((i - 1).toString(16).padStart(40, "0"))] : [],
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
  return out;
}

class StreamingRepository extends FakeGitRepository {
  opened = 0;
  openRevisionStream(): RevisionStream {
    this.opened += 1;
    const all = this.revisionBatches.flat();
    let position = 0;
    return {
      read: async (count: number) => {
        const page = all.slice(position, position + count);
        position += page.length;
        return page;
      },
      get isExhausted() {
        return position >= all.length;
      },
      close: () => undefined,
    };
  }
}

describe("a warm-up read followed by the renderer's first request", () => {
  it("returns the same rows from the one open git log: the second request reads nothing new", async () => {
    const repository = new StreamingRepository();
    repository.revisionBatches = [revisions(50)];
    const service = new RevisionService(repository);

    // Main warms up the grid's stream while the window loads (no incremental options)...
    const warm = await service.getRevisions(defaultGridRevisionFilter(GRID_PAGE_SIZE));
    // ...then the renderer's first request arrives with the same query and an empty base
    const first = await service.getRevisions(defaultGridRevisionFilter(GRID_PAGE_SIZE), undefined, { base: undefined });
    expect(repository.opened).toBe(1);
    expect(first?.revisions.map((revision) => revision.objectId)).toEqual(warm?.revisions.map((revision) => revision.objectId));
    expect(first?.revisions).toHaveLength(50);
    // A full page with a token, exactly as without the warm-up
    expect(first?.token).toBeDefined();
    expect(first?.reused).toBeUndefined();
  });
});
