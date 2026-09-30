import { describe, expect, it } from "vitest";
import type { GraphRow } from "../../../src/features/graph/layout.js";
import { computeGraphSpans } from "../../../src/features/graph/spans.js";
import { parseObjectId } from "../../../src/domain/primitives.js";

interface RowSpec {
  readonly lane: number;
  readonly parents?: readonly number[];
  readonly through?: readonly number[];
  readonly joins?: readonly number[];
}

function row(index: number, spec: RowSpec): GraphRow {
  const parents = spec.parents ?? [];
  const through = spec.through ?? [];
  const joins = spec.joins ?? [];
  return {
    objectId: parseObjectId(index.toString(16).padStart(40, "0")),
    lane: spec.lane,
    parentLanes: parents,
    laneCount: 16,
    isBranchTip: false,
    passThroughLanes: through,
    nodeColor: 0,
    parentColors: parents.map(() => 1),
    passThroughColors: through.map(() => 2),
    joinLanes: joins,
    joinColors: joins.map(() => 3),
  };
}

function rows(specs: readonly RowSpec[]): readonly GraphRow[] {
  return specs.map((spec, index) => row(index, spec));
}

describe("computeGraphSpans", () => {
  it("keeps short lane changes as single-row bends", () => {
    // A merge whose second parent opens lane 2: a two-lane hop
    const graph = rows([{ lane: 0, parents: [0, 2] }, { lane: 0, parents: [0], through: [2] }, { lane: 2, parents: [0], through: [0] }]);
    const layout = computeGraphSpans(graph);
    expect(layout.rows.every((entry) => entry.spans.length === 0)).toBe(true);
  });

  it("spreads a wide merge edge over several rows and hides the lane it opens until it lands", () => {
    // Row 0 merges a second parent into new lane 6; lane 0 keeps running straight below
    const graph = rows([
      { lane: 0, parents: [0, 6] },
      { lane: 0, parents: [0], through: [6] },
      { lane: 0, parents: [0], through: [6] },
      { lane: 0, parents: [0], through: [6] },
      { lane: 0, parents: [0], through: [6] },
      { lane: 6, parents: [0], through: [0] },
    ]);
    const layout = computeGraphSpans(graph);
    const span = layout.rows[0]?.spans[0];
    // Six lanes want three rows, but a three-row curve would still graze row 2's node in lane 0
    expect(span).toMatchObject({ kind: "edge", fromRow: 0, fromLane: 0, toRow: 2, toLane: 6, index: 1 });
    expect(layout.rows[0]?.heldEdges).toEqual([1]);
    expect(layout.rows[1]?.heldArrivals).toEqual([1]);
    expect(layout.rows[1]?.hiddenLanes).toEqual([6]);
    expect(layout.rows[2]?.topCutLanes).toEqual([6]);
    expect(layout.rows[3]?.spans).toEqual([]);
  });

  it("spreads a wide edge over the full distance when no node is in its way", () => {
    const graph = rows([
      { lane: 0, parents: [6], through: [8] },
      { lane: 8, parents: [8], through: [6] },
      { lane: 8, parents: [8], through: [6] },
      { lane: 6, parents: [6], through: [8] },
    ]);
    expect(computeGraphSpans(graph).rows[0]?.spans[0]).toMatchObject({ fromRow: 0, toRow: 3, toLane: 6 });
  });

  it("keeps the single-row bend when any spread curve would run through a node", () => {
    // Row 1's node in lane 1 sits where every longer curve from lane 0 to lane 6 passes
    const graph = rows([
      { lane: 0, parents: [0, 6], through: [1] },
      { lane: 1, parents: [1], through: [0, 6] },
      { lane: 0, parents: [0], through: [1, 6] },
      { lane: 0, parents: [0], through: [1, 6] },
    ]);
    expect(computeGraphSpans(graph).rows[0]?.spans).toEqual([]);
  });

  it("bends a join smoothly into the node over several rows", () => {
    // Row 0 in lane 5 continues down lane 5 and closes by joining the lane-0 commit at row 3
    const graph = rows([
      { lane: 5, parents: [5], through: [0] },
      { lane: 0, parents: [0], through: [5] },
      { lane: 0, parents: [0], through: [5] },
      { lane: 0, parents: [0], joins: [5] },
    ]);
    const layout = computeGraphSpans(graph);
    const span = layout.rows[3]?.spans[0];
    // Starting at row 0 would graze row 2's node in lane 0, so the curve leaves lane 5 at row 1
    expect(span).toMatchObject({ kind: "join", fromRow: 1, fromLane: 5, toRow: 3, toLane: 0 });
    expect(layout.rows[3]?.heldJoins).toEqual([5]);
    expect(layout.rows[1]?.bottomCutLanes).toEqual([5]);
    expect(layout.rows[2]?.hiddenLanes).toEqual([5]);
  });

  it("takes over a lane's own straight edge when the join starts at that commit", () => {
    const graph = rows([
      { lane: 5, parents: [5], through: [0] },
      { lane: 0, parents: [0], through: [5] },
      { lane: 0, parents: [0], joins: [5] },
    ]);
    const layout = computeGraphSpans(graph);
    expect(layout.rows[2]?.spans[0]).toMatchObject({ kind: "join", fromRow: 0, toRow: 2 });
    expect(layout.rows[0]?.heldEdges).toEqual([0]);
  });

  it("measures spans in drawn rows across the renderer's gap", () => {
    const graph = rows([
      { lane: 5, parents: [5], through: [0] },
      { lane: 0, parents: [0], through: [5] },
      { lane: 0, parents: [0], joins: [5] },
    ]);
    const layout = computeGraphSpans(graph, { gap: { beforeRow: 2, rows: 2, lane: 0 } });
    const span = layout.rows[2]?.spans[0];
    // Two gap rows above row 2 already give the curve room: it starts one row up instead of two
    expect(span).toMatchObject({ kind: "join", fromRow: 1, toRow: 2, fromY: 1, toY: 4 });
    expect(layout.gap.spans).toContain(span);
    expect(layout.gap.hiddenLanes).toEqual([5]);
  });
});
