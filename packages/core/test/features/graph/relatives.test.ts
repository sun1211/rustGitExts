import { describe, expect, it } from "vitest";
import type { GitRevision } from "../../../src/domain/models/revision.js";
import { layoutRevisionGraph } from "../../../src/features/graph/layout.js";
import { computeGraphHighlight, computeRelatives } from "../../../src/features/graph/relatives.js";
import { computeGraphSpans } from "../../../src/features/graph/spans.js";

function rev(objectId: string, ...parents: string[]): GitRevision {
  return { objectId, parentIds: parents, subject: objectId } as unknown as GitRevision;
}

/**
 * M (HEAD) merges F into B; X is the tip of an unrelated branch off B; A is the root.
 * Order, children first: M, F, X, B, A.
 */
const revisions = [rev("M", "B", "F"), rev("F", "A"), rev("X", "B"), rev("B", "A"), rev("A")];

describe("computeRelatives", () => {
  it("is the head and everything reachable through its parents, merges included", () => {
    expect([...(computeRelatives(revisions, "M") ?? [])].sort()).toEqual(["A", "B", "F", "M"]);
  });

  it("leaves other branches out (X is not an ancestor of the head)", () => {
    expect(computeRelatives(revisions, "M")?.has("X")).toBe(false);
  });

  it("a head on the feature branch only has its own ancestors", () => {
    expect([...(computeRelatives(revisions, "F") ?? [])].sort()).toEqual(["A", "F"]);
  });

  it("does not dim anything when the head is not among the loaded revisions", () => {
    expect(computeRelatives(revisions, "ZZ")).toBeUndefined();
    expect(computeRelatives(revisions, undefined)).toBeUndefined();
  });
});

describe("computeGraphHighlight", () => {
  const rows = layoutRevisionGraph(revisions);

  it("marks each commit by relativity", () => {
    const highlight = computeGraphHighlight(revisions, rows, computeRelatives(revisions, "M"));
    expect(highlight.map((row) => row.isRelative)).toEqual([true, true, false, true, true]);
  });

  it("keeps a lane shared by a relative and a non-relative child highlighted", () => {
    const highlight = computeGraphHighlight(revisions, rows, computeRelatives(revisions, "M"));
    expect(highlight[3]?.isRelative).toBe(true);
    expect(highlight[3]?.incomingRelative).toBe(true);
  });

  it("marks pass-through lines of the active branch as relative", () => {
    const highlight = computeGraphHighlight(revisions, rows, computeRelatives(revisions, "M"));
    expect(highlight[2]?.passThroughRelative.every(Boolean)).toBe(true);
  });

  it("dims a whole side branch when the head is on the other one", () => {
    const linear = [rev("T2", "T1"), rev("T1", "R"), rev("S2", "S1"), rev("S1", "R"), rev("R")];
    const laid = layoutRevisionGraph(linear);
    const highlight = computeGraphHighlight(linear, laid, computeRelatives(linear, "T2"));
    expect(highlight.map((row) => row.isRelative)).toEqual([true, true, false, false, true]);
    // The side branch's own line (S2 to S1) is dim; the active line stays highlighted
    expect(highlight[3]?.incomingRelative).toBe(false);
    expect(highlight[1]?.incomingRelative).toBe(true);
  });

  it("highlights everything when there is no relative set", () => {
    const highlight = computeGraphHighlight(revisions, rows, undefined);
    expect(highlight.every((row) => row.isRelative && row.incomingRelative && row.passThroughRelative.every(Boolean))).toBe(true);
  });
});

describe("computeGraphHighlight with spans", () => {
  /**
   * U1..U3 hold lanes 1..3; Y (unrelated) already waits in lane 4 for Z when the head merge H also
   * takes Z as its second parent. That edge is four lanes wide, so `computeGraphSpans` spreads it
   * over rows H → B, and it only merges into Y's gray line at B.
   */
  const spread = [
    rev("U1", "R1"), rev("U2", "R2"), rev("U3", "R3"), rev("Y", "Z"), rev("H", "A", "Z"),
    rev("A", "B"), rev("B", "C"), rev("C", "Z"), rev("Z", "R"), rev("R1", "R"), rev("R2", "R"), rev("R3", "R"), rev("R"),
  ];
  const rows = layoutRevisionGraph(spread, undefined, { priorityId: "H" });
  const spans = computeGraphSpans(rows);
  const relatives = computeRelatives(spread, "H");
  const lane4At = (highlight: ReturnType<typeof computeGraphHighlight>, id: string): boolean | undefined => {
    const index = spread.findIndex((revision) => revision.objectId === id);
    const row = rows[index];
    return row === undefined ? undefined : highlight[index]?.passThroughRelative[row.passThroughLanes.indexOf(4)];
  };

  it("the fixture spreads H's merge edge into lane 4 down to B", () => {
    const edge = spans.rows[4]?.spans.find((span) => span.kind === "edge");
    expect(edge).toMatchObject({ fromRow: 4, fromLane: 0, toRow: 6, toLane: 4 });
  });

  it("keeps the unrelated line gray until the relative edge's curve lands in it", () => {
    const highlight = computeGraphHighlight(spread, rows, relatives, spans);
    // A: the curve is still on its way; lane 4 is Y's line alone
    expect(lane4At(highlight, "A")).toBe(false);
    // B: the curve merges here, and the line below carries the active branch
    expect(lane4At(highlight, "B")).toBe(true);
    expect(lane4At(highlight, "C")).toBe(true);
  });

  it("changes nothing but those pass-through flags compared with no spans", () => {
    const withSpans = computeGraphHighlight(spread, rows, relatives, spans);
    const withoutSpans = computeGraphHighlight(spread, rows, relatives);
    // Without spans the lane turns relative right below H (the single-row bend behavior)
    expect(lane4At(withoutSpans, "A")).toBe(true);
    withSpans.forEach((flags, index) => {
      expect(flags.isRelative).toBe(withoutSpans[index]?.isRelative);
      expect(flags.incomingRelative).toBe(withoutSpans[index]?.incomingRelative);
      expect(flags.joinRelative).toEqual(withoutSpans[index]?.joinRelative);
    });
  });
});
