/**
 * Revision graph lane layout (architect §4.3 `features/graph`). Assigns each revision a lane
 * (column) and connects it to its parents' lanes, so any renderer (canvas, Skia, ...) can draw the
 * same graph from `GraphRow[]`. Original: `RevisionGrid/Graph/*` (a simplified, from-scratch port —
 * the original's lane-sharing/color-slot algorithm is considerably more elaborate; this covers the
 * common case: a revision's first parent continues in its lane, later parents (merges) get their
 * own lane, and freed lanes are reused by the next revision that needs one).
 */
import type { ObjectId } from "../../domain/primitives.js";
import type { GitRevision } from "../../domain/models/revision.js";

export interface GraphRow {
  readonly objectId: ObjectId;
  /** This revision's column. */
  readonly lane: number;
  /** One lane index per parent, in `parentIds` order — where each edge is drawn to. */
  readonly parentLanes: readonly number[];
  /** Lanes in use at this row (including freed-but-not-yet-reclaimed ones); drives canvas width. */
  readonly laneCount: number;
  /** True when no earlier row expects this commit as a parent — a branch tip, so its lane has no incoming edge from above. */
  readonly isBranchTip: boolean;
  /** Other lanes with a pending edge passing straight through this row (draw a plain vertical line, no dot). */
  readonly passThroughLanes: readonly number[];
}

/**
 * Lays out `revisions` (must already be in the order `git log` produced — children before
 * parents) into lanes. Pure and incremental-friendly: callers append new batches by re-running
 * with the previous batch's tail (Original: "incremental append", architect §4.3).
 */
export function layoutRevisionGraph(revisions: readonly GitRevision[]): readonly GraphRow[] {
  // `lanes[i]` holds the id this lane is waiting to see next (its next expected commit), or
  // `undefined` for a free lane a later revision may reuse.
  const lanes: (ObjectId | undefined)[] = [];
  const rows: GraphRow[] = [];

  for (const revision of revisions) {
    const isBranchTip = lanes.indexOf(revision.objectId) === -1;
    const ownLane = findOrAllocateLane(lanes, revision.objectId);
    // Snapshot which other lanes are occupied *before* this row's own parent-connection mutates
    // them, so the renderer knows which columns need a plain pass-through line at this row.
    const passThroughLanes = lanes.reduce<number[]>((acc, id, index) => {
      if (id !== undefined && index !== ownLane) {
        acc.push(index);
      }
      return acc;
    }, []);

    const parentIds = revision.parentIds ?? [];
    const parentLanes = connectParents(lanes, ownLane, parentIds);

    // A root commit (no parents) frees its lane immediately; nothing will ever arrive in it.
    if (parentIds.length === 0) {
      lanes[ownLane] = undefined;
    }

    rows.push({ objectId: revision.objectId, lane: ownLane, parentLanes, laneCount: lanes.length, isBranchTip, passThroughLanes });
  }
  return rows;
}

/** Reuses the lane already waiting for `objectId`, or allocates a free/new one. */
function findOrAllocateLane(lanes: (ObjectId | undefined)[], objectId: ObjectId): number {
  const existing = lanes.indexOf(objectId);
  if (existing !== -1) {
    return existing;
  }
  return allocateLane(lanes);
}

/** First free slot, or a brand-new lane appended at the end. */
function allocateLane(lanes: (ObjectId | undefined)[]): number {
  const free = lanes.indexOf(undefined);
  if (free !== -1) {
    return free;
  }
  lanes.push(undefined);
  return lanes.length - 1;
}

/**
 * The first parent continues straight down in the revision's own lane (a normal, non-merge edge
 * never bends). Every other parent (a merge) gets its own lane, so the merge fans out visibly.
 */
function connectParents(lanes: (ObjectId | undefined)[], ownLane: number, parentIds: readonly ObjectId[]): readonly number[] {
  const parentLanes: number[] = [];
  parentIds.forEach((parentId, index) => {
    if (index === 0) {
      lanes[ownLane] = parentId;
      parentLanes.push(ownLane);
      return;
    }
    const lane = findOrAllocateLane(lanes, parentId);
    lanes[lane] = parentId;
    parentLanes.push(lane);
  });
  return parentLanes;
}
