import { describe, expect, it } from "vitest";
import type { GitRevision } from "../../../src/domain/models/revision.js";
import type { ObjectId } from "../../../src/domain/primitives.js";
import {
  IncrementalGraphDecorations,
  IncrementalGraphLayout,
  computeGraphHighlight,
  computeGraphSpans,
  computeRelatives,
  layoutRevisionGraph,
  type GraphSpanGap,
} from "../../../src/features/graph/index.js";

/**
 * A history with a main line and up to `branches` open feature branches forking from it and merging
 * back (deterministic for a seed), newest first as `git log` prints it.
 */
function history(total: number, branches: number, seed: number): GitRevision[] {
  let state = seed;
  const random = (): number => {
    state = (state * 1103515245 + 12345) & 0x7fffffff;
    return state / 0x7fffffff;
  };
  const created: GitRevision[] = [];
  const commit = (parentIds: readonly ObjectId[]): ObjectId => {
    const objectId = `${seed.toString(16)}${created.length.toString(16)}`.padStart(40, "0") as ObjectId;
    created.push({ objectId, parentIds, refs: [], treeId: undefined, author: undefined, authorEmail: undefined, authorUnixTime: 0, committer: undefined, committerEmail: undefined, commitUnixTime: 0, subject: "", body: undefined, hasMultiLineMessage: false, notes: undefined, isAutostash: false, reflogSelector: undefined });
    return objectId;
  };
  let main = commit([]);
  const open: ObjectId[] = [];
  while (created.length < total) {
    const roll = random();
    if (open.length < branches && roll < 0.15) {
      open.push(main);
    } else if (open.length > 0 && roll < 0.3) {
      const index = Math.floor(random() * open.length);
      main = commit([main, open[index] as ObjectId]);
      open.splice(index, 1);
    } else if (open.length > 0 && roll < 0.8) {
      const index = Math.floor(random() * open.length);
      open[index] = commit([open[index] as ObjectId]);
    } else {
      main = commit([main]);
    }
  }
  return created.reverse();
}

const CASES = [
  { total: 900, branches: 3, seed: 1 },
  { total: 1400, branches: 12, seed: 2 },
  { total: 1600, branches: 40, seed: 3 },
];

describe("IncrementalGraphLayout", () => {
  for (const { total, branches, seed } of CASES) {
    it(`lays out a growing history exactly like a full layout (${branches} branches)`, () => {
      const revisions = history(total, branches, seed);
      // HEAD on top, deep in the history (not loaded by the first pages), and none
      for (const priorityId of [revisions[0]?.objectId, revisions[Math.floor(total * 0.7)]?.objectId, undefined]) {
        const layout = new IncrementalGraphLayout();
        let previous: readonly unknown[] = [];
        for (let count = 200; count <= total; count += 200) {
          const page = revisions.slice(0, count);
          const rows = layout.layout(page, { priorityId });
          expect(rows).toEqual(layoutRevisionGraph(page, undefined, { priorityId }));
          // Rows kept from the previous page are the very same objects
          if (priorityId === revisions[0]?.objectId && previous.length > 0) {
            expect(rows[0]).toBe(previous[0]);
          }
          previous = rows;
        }
      }
    });
  }

  it("lays out again from scratch for another history, a shorter one, or another HEAD", () => {
    const revisions = history(600, 6, 4);
    const layout = new IncrementalGraphLayout();
    layout.layout(revisions, { priorityId: revisions[0]?.objectId });
    const other = history(300, 6, 5);
    expect(layout.layout(other, { priorityId: other[0]?.objectId })).toEqual(layoutRevisionGraph(other, undefined, { priorityId: other[0]?.objectId }));
    expect(layout.layout(other.slice(0, 100), { priorityId: other[0]?.objectId })).toEqual(layoutRevisionGraph(other.slice(0, 100), undefined, { priorityId: other[0]?.objectId }));
    expect(layout.layout(other, { priorityId: other[50]?.objectId })).toEqual(layoutRevisionGraph(other, undefined, { priorityId: other[50]?.objectId }));
  });
});

describe("IncrementalGraphDecorations", () => {
  for (const { total, branches, seed } of CASES) {
    it(`matches the full spans, highlight and widths on every page (${branches} branches)`, () => {
      const revisions = history(total, branches, seed);
      const headId = revisions[3]?.objectId;
      for (const withGap of [false, true]) {
        const layout = new IncrementalGraphLayout();
        const decorations = new IncrementalGraphDecorations();
        for (let count = 150; count <= total; count += 150) {
          const page = revisions.slice(0, count);
          const rows = layout.layout(page, { priorityId: headId });
          const gap: GraphSpanGap | undefined = withGap ? { beforeRow: 3, rows: 2, lane: (rows[3]?.lane ?? 0) + 1 } : undefined;
          const result = decorations.update({ commits: page, layout: rows, headId, highlight: true, gap });
          const spans = computeGraphSpans(rows, { gap });
          expect(result.spans).toEqual(spans);
          expect(result.highlights).toEqual(computeGraphHighlight(page, rows, computeRelatives(page, headId), spans));
          const lanes = Math.max(...rows.map((row) => Math.max(row.laneCount, row.lane + 1, ...row.parentLanes.map((lane) => lane + 1))));
          expect(result.laneCount).toBe(lanes);
          expect(result.indexOf(rows[count - 1]?.objectId ?? "")).toBe(count - 1);
        }
      }
    });
  }

  it("dims nothing while HEAD is not loaded or the highlight is off", () => {
    const revisions = history(500, 5, 6);
    const rows = layoutRevisionGraph(revisions);
    const decorations = new IncrementalGraphDecorations();
    expect(decorations.update({ commits: revisions, layout: rows, headId: "f".repeat(40) as ObjectId, highlight: true }).highlights).toBeUndefined();
    expect(decorations.update({ commits: revisions, layout: rows, headId: revisions[0]?.objectId, highlight: false }).highlights).toBeUndefined();
  });
});
