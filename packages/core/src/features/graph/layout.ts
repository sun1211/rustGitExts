/**
 * Revision graph lane layout (architect §4.3 `features/graph`). Assigns each revision a lane
 * (column) and connects it to its parents' lanes, so any renderer (canvas, Skia, ...) can draw the
 * same graph from `GraphRow[]`. Original: `RevisionGrid/Graph/*` (a simplified, from-scratch port —
 * the original's lane-sharing algorithm is considerably more elaborate; this covers the common
 * case: a revision's first parent continues in its lane, later parents (merges) get their own
 * lane, and freed lanes are reused by the next revision that needs one).
 *
 * Colors follow the original's `LaneInfo`: every branch gets its own color slot, taken from a seed
 * derived from the commit ids and moved on until it differs from the lanes on both sides (and, for
 * a merge, from the lane the merge comes from), so neighboring lines are always told apart. A branch
 * tip whose name matches a known family (`feature/*`, `hotfix/*`, ...) instead gets that family's
 * fixed slot (`branch-family.ts`), trading the neighbor-distinctness guarantee for a color that means
 * the same thing everywhere — a deliberate deviation from the original, not a port.
 */
import type { ObjectId } from "../../domain/primitives.js";
import type { GitRevision } from "../../domain/models/revision.js";
import { BRANCH_FAMILIES, classifyBranchFamily } from "./branch-family.js";

export interface GraphRow {
  readonly objectId: ObjectId;
  /** This revision's column. */
  readonly lane: number;
  /** One lane index per parent, in `parentIds` order — where each edge is drawn to. */
  readonly parentLanes: readonly number[];
  /** Lanes actually in use at this row (the highest occupied index + 1, not the array's historic
   *  high-water mark) — drives canvas width. Shrinks back down once branches fully converge (C2),
   *  instead of staying at whatever the widest point in history ever needed. */
  readonly laneCount: number;
  /** True when no earlier row expects this commit as a parent — a branch tip, so its lane has no incoming edge from above. */
  readonly isBranchTip: boolean;
  /** Other lanes with a pending edge passing straight through this row (draw a plain vertical line, no dot). */
  readonly passThroughLanes: readonly number[];
  /** Color slot (0-based, below the layout's color count) of this revision's lane: its dot and the line coming into it. */
  readonly nodeColor: number;
  /** Color slot of each edge to a parent, in `parentIds` order (the first parent continues the node's own color). */
  readonly parentColors: readonly number[];
  /** Color slot of each `passThroughLanes` line. */
  readonly passThroughColors: readonly number[];
}

/** The original's palette has 7 usable `GraphBranch` colors (the 8th slot is left empty). */
export const DEFAULT_GRAPH_COLOR_COUNT = 7;

/**
 * Lays out `revisions` (must already be in the order `git log` produced — children before
 * parents) into lanes. Pure and incremental-friendly: callers append new batches by re-running
 * with the previous batch's tail (Original: "incremental append", architect §4.3).
 */
export function layoutRevisionGraph(revisions: readonly GitRevision[], colorCount: number = DEFAULT_GRAPH_COLOR_COUNT): readonly GraphRow[] {
  // `lanes[i]` holds the id this lane is waiting to see next (its next expected commit), or
  // `undefined` for a free lane a later revision may reuse.
  const lanes: (ObjectId | undefined)[] = [];
  // Color slot of each lane, kept in step with `lanes`
  const laneColors: (number | undefined)[] = [];
  const rows: GraphRow[] = [];

  for (const revision of revisions) {
    const isBranchTip = lanes.indexOf(revision.objectId) === -1;
    const parentIds = revision.parentIds ?? [];
    // A fresh branch tip has no established lane yet, so prefer allocating it right next to where its
    // first parent is already expected (rather than the first free slot / a new column at the far end).
    // Otherwise the edge that joins the two lanes when the parent is reached (`connectParents`' "sibling
    // already expects this parent" case) has to bend across however many lanes happen to sit between an
    // arbitrarily-placed tip and that target, instead of a short hop — the long diagonal this fixes.
    const ownLaneHint = isBranchTip ? getLaneHint(lanes, parentIds[0]) : undefined;
    const ownLane = findOrAllocateLane(lanes, revision.objectId, ownLaneHint);
    // A branch tip starts a new colored line; anything else continues the color of the line above
    if (isBranchTip) {
      laneColors[ownLane] = colorForBranchTip(revision, seedOf(revision.objectId) ^ seedOf(parentIds[0] ?? ""), colorCount, neighborColors(lanes, laneColors, ownLane));
    }
    const nodeColor = laneColors[ownLane] ?? 0;
    // Snapshot which other lanes are occupied *before* this row's own parent-connection mutates
    // them, so the renderer knows which columns need a plain pass-through line at this row.
    const passThroughLanes = lanes.reduce<number[]>((acc, id, index) => {
      if (id !== undefined && index !== ownLane) {
        acc.push(index);
      }
      return acc;
    }, []);

    const passThroughColors = passThroughLanes.map((lane) => laneColors[lane] ?? 0);
    const { parentLanes, parentColors } = connectParents(lanes, laneColors, ownLane, nodeColor, parentIds, colorCount);

    // A root commit (no parents) frees its lane immediately; nothing will ever arrive in it.
    if (parentIds.length === 0) {
      lanes[ownLane] = undefined;
      laneColors[ownLane] = undefined;
    }

    rows.push({ objectId: revision.objectId, lane: ownLane, parentLanes, laneCount: highestActiveLane(lanes), isBranchTip, passThroughLanes, nodeColor, parentColors, passThroughColors });
  }
  return rows;
}

/** The lane already waiting for `parentId` (a merge target to allocate near), if any and if it exists at all. */
function getLaneHint(lanes: readonly (ObjectId | undefined)[], parentId: ObjectId | undefined): number | undefined {
  if (parentId === undefined) {
    return undefined;
  }
  const lane = lanes.indexOf(parentId);
  return lane === -1 ? undefined : lane;
}

/** Reuses the lane already waiting for `objectId`, or allocates a free/new one (optionally near `hint`). */
function findOrAllocateLane(lanes: (ObjectId | undefined)[], objectId: ObjectId, hint?: number): number {
  const existing = lanes.indexOf(objectId);
  if (existing !== -1) {
    return existing;
  }
  return allocateLane(lanes, hint);
}

/** The free slot closest to `hint` (ties favor the lower index), or a brand-new lane appended at the end. */
function allocateLane(lanes: (ObjectId | undefined)[], hint?: number): number {
  const nearest = hint === undefined ? nearestFreeLane(lanes, 0) : nearestFreeLane(lanes, hint);
  if (nearest !== -1) {
    return nearest;
  }
  lanes.push(undefined);
  return lanes.length - 1;
}

/** Closest free (`undefined`) slot to `near`; ties resolve to the lower index (stable with the old leftmost-first pick when `near` is 0). */
function nearestFreeLane(lanes: readonly (ObjectId | undefined)[], near: number): number {
  let best = -1;
  let bestDistance = Infinity;
  for (let index = 0; index < lanes.length; index += 1) {
    if (lanes[index] !== undefined) {
      continue;
    }
    const distance = Math.abs(index - near);
    if (distance < bestDistance) {
      best = index;
      bestDistance = distance;
    }
  }
  return best;
}

/**
 * The width actually needed right now: one past the highest lane index still holding a waiting id.
 * `lanes.length` itself only ever grows (freed slots are marked `undefined` and reused, never
 * popped), so using it directly for `laneCount` would leave the graph permanently as wide as its
 * widest historical point, long after every branch that caused it has fully converged (C2).
 */
function highestActiveLane(lanes: readonly (ObjectId | undefined)[]): number {
  for (let index = lanes.length - 1; index >= 0; index -= 1) {
    if (lanes[index] !== undefined) {
      return index + 1;
    }
  }
  return 0;
}

/**
 * The first parent continues straight down in the revision's own lane (a normal, non-merge edge
 * never bends) and keeps its color, unless that parent is already expected in another lane, in which
 * case the edge joins that lane and this one is freed. Every other parent (a merge) gets its own lane, so the merge
 * fans out visibly: a lane that is new for it gets a new color (different from its neighbors and
 * from the branch it merges into), one already waiting for that parent keeps the color it has.
 */
function connectParents(
  lanes: (ObjectId | undefined)[],
  laneColors: (number | undefined)[],
  ownLane: number,
  nodeColor: number,
  parentIds: readonly ObjectId[],
  colorCount: number,
): { readonly parentLanes: readonly number[]; readonly parentColors: readonly number[] } {
  const parentLanes: number[] = [];
  const parentColors: number[] = [];
  parentIds.forEach((parentId, index) => {
    const waitingLane = lanes.indexOf(parentId);
    if (index === 0 && waitingLane !== -1) {
      // A sibling branch already expects this parent in another lane. Keeping our own lane would leave a
      // second line waiting for the same commit, running down the graph in this branch's color to a dot
      // drawn in the other lane. Instead the edge bends into that lane right here (still in this
      // branch's color, so the line leaving the dot matches the dot) and our lane is freed.
      lanes[ownLane] = undefined;
      laneColors[ownLane] = undefined;
      parentLanes.push(waitingLane);
      parentColors.push(nodeColor);
      return;
    }
    if (index === 0) {
      lanes[ownLane] = parentId;
      parentLanes.push(ownLane);
      parentColors.push(nodeColor);
      return;
    }
    const isWaiting = lanes.indexOf(parentId) !== -1;
    // A newly-allocated merge lane goes right next to the merge commit itself, not wherever the first
    // free slot happens to be, so the fan-out to it stays a short hop.
    const lane = findOrAllocateLane(lanes, parentId, ownLane);
    lanes[lane] = parentId;
    if (!isWaiting) {
      laneColors[lane] = pickLaneColor(seedOf(parentId), colorCount, neighborColors(lanes, laneColors, lane), nodeColor);
    }
    parentLanes.push(lane);
    parentColors.push(laneColors[lane] ?? 0);
  });
  return { parentLanes, parentColors };
}

/** Colors of the nearest occupied lanes on the left and on the right of `lane`. */
function neighborColors(lanes: readonly (ObjectId | undefined)[], laneColors: readonly (number | undefined)[], lane: number): readonly (number | undefined)[] {
  return [nearestColor(lanes, laneColors, lane, -1), nearestColor(lanes, laneColors, lane, 1)];
}

function nearestColor(lanes: readonly (ObjectId | undefined)[], laneColors: readonly (number | undefined)[], from: number, step: -1 | 1): number | undefined {
  for (let index = from + step; index >= 0 && index < lanes.length; index += step) {
    if (lanes[index] !== undefined) {
      return laneColors[index];
    }
  }
  return undefined;
}

/**
 * A branch tip with a recognizable name (`feature/*`, `hotfix/*`, ...) always gets that family's own
 * slot, appended after the `colorCount` hash-picked ones — so e.g. every `feature/*` branch reads the
 * same color everywhere (graph and ref badges), at the cost of occasionally matching a neighboring
 * lane. A tip with no recognizable name (or none at all, e.g. a detached commit) falls back to the
 * original neighbor-avoiding pick.
 */
function colorForBranchTip(revision: GitRevision, seed: number, colorCount: number, neighbors: readonly (number | undefined)[]): number {
  const family = classifyTipFamily(revision);
  if (family !== undefined) {
    return DEFAULT_GRAPH_COLOR_COUNT + BRANCH_FAMILIES.indexOf(family);
  }
  return pickLaneColor(seed, colorCount, neighbors, undefined);
}

/** The first family a local or remote branch ref on this revision classifies to, if any (tags and other ref kinds don't drive lane color). */
function classifyTipFamily(revision: GitRevision) {
  for (const ref of revision.refs ?? []) {
    if (ref.kind !== "head" && ref.kind !== "remote") {
      continue;
    }
    const family = classifyBranchFamily(ref.name);
    if (family !== undefined) {
      return family;
    }
  }
  return undefined;
}

/**
 * The original's `LaneInfo.GetColor`: start at the seed's slot and move on until the color differs
 * from both neighbors (and the lane this one branches off, for a merge). At least four colors
 * exist, so at most three are excluded and the loop always ends.
 */
function pickLaneColor(seed: number, colorCount: number, neighbors: readonly (number | undefined)[], derivedFrom: number | undefined): number {
  for (let candidate = seed; ; candidate += 1) {
    const color = Math.abs(candidate) % colorCount;
    if (!neighbors.includes(color) && color !== derivedFrom) {
      return color;
    }
  }
}

/** A stable 32-bit hash (FNV-1a) of an id: the original seeds from `ObjectId.GetHashCode()`, which is not stable across runs; this one is, so a repository always looks the same. */
function seedOf(text: string): number {
  let hash = 0x811c9dc5;
  for (let index = 0; index < text.length; index += 1) {
    hash = Math.imul(hash ^ text.charCodeAt(index), 0x01000193);
  }
  return hash | 0;
}
