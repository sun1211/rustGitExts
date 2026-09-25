import { describe, expect, it } from "vitest";
import type { GitRevision } from "../../../src/domain/models/revision.js";
import { layoutRevisionGraph } from "../../../src/features/graph/layout.js";
import { computeGraphHighlight, computeRelatives } from "../../../src/features/graph/relatives.js";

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
