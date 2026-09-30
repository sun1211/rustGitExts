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
 *
 * With `priorityId` (the checked-out commit), that commit's first-parent line — the active branch —
 * always takes the first column: lane 0 is reserved for it, so the branch you are working on reads as
 * the graph's straight spine and everything else branches off to its right. Only the active line's
 * own commits ever put anything in lane 0; a branch whose parent is the next commit down lane 0 bends
 * straight into it, while one forking from a commit further down keeps a lane of its own beside the
 * spine and bends into lane 0 exactly at the fork commit's row (`joinLanes`) — never earlier, where it
 * would look like a child of an unrelated commit of the active line.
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
  /**
   * Other lanes that end at this commit: lines that ran straight down beside the active line toward
   * it and bend into its node in this row (see `GraphLayoutOptions.priorityId`). Empty otherwise.
   */
  readonly joinLanes: readonly number[];
  /** Color slot of each `joinLanes` line. */
  readonly joinColors: readonly number[];
}

/** The original's palette has 7 usable `GraphBranch` colors (the 8th slot is left empty). */
export const DEFAULT_GRAPH_COLOR_COUNT = 7;

export interface GraphLayoutOptions {
  /** The checked-out commit: its first-parent chain is kept in lane 0 (see the module doc). */
  readonly priorityId?: ObjectId | undefined;
}

/** The lane reserved for the priority (active) line. */
const PRIORITY_LANE = 0;

/**
 * State of the reserved lane 0. `chain` holds the ids on the active line still to come; while it is
 * non-empty lane 0 belongs to that line alone: only its commits sit there, and only they put their
 * first parent (the next one on the line) there.
 */
interface Priority {
  readonly chain: Set<ObjectId>;
}

/**
 * Lays out `revisions` (must already be in the order `git log` produced — children before
 * parents) into lanes. Pure and incremental-friendly: callers append new batches by re-running
 * with the previous batch's tail (Original: "incremental append", architect §4.3).
 */
export function layoutRevisionGraph(revisions: readonly GitRevision[], colorCount: number = DEFAULT_GRAPH_COLOR_COUNT, options: GraphLayoutOptions = {}): readonly GraphRow[] {
  // `lanes[i]` holds the id this lane is waiting to see next (its next expected commit), or
  // `undefined` for a free lane a later revision may reuse.
  const lanes: (ObjectId | undefined)[] = [];
  // Color slot of each lane, kept in step with `lanes`
  const laneColors: (number | undefined)[] = [];
  const rows: GraphRow[] = [];
  const priority = buildPriority(revisions, options.priorityId);

  for (const revision of revisions) {
    const parentIds = revision.parentIds ?? [];
    const isOnPriorityLine = priority.chain.has(revision.objectId);
    // Lanes that waited beside the active line for this commit end here, bending into its node
    const joinLanes = isOnPriorityLine ? lanes.flatMap((id, lane) => (id === revision.objectId && lane !== PRIORITY_LANE ? [lane] : [])) : [];
    const joinColors = joinLanes.map((lane) => laneColors[lane] ?? 0);
    for (const lane of joinLanes) {
      lanes[lane] = undefined;
      laneColors[lane] = undefined;
    }
    const isBranchTip = isOnPriorityLine ? lanes[PRIORITY_LANE] !== revision.objectId : lanes.indexOf(revision.objectId) === -1;
    // A fresh branch tip has no established lane yet, so prefer allocating it right next to where its
    // first parent is already expected (rather than the first free slot / a new column at the far end).
    // Otherwise the edge that joins the two lanes when the parent is reached (`connectParents`' "sibling
    // already expects this parent" case) has to bend across however many lanes happen to sit between an
    // arbitrarily-placed tip and that target, instead of a short hop — the long diagonal this fixes.
    const ownLaneHint = isBranchTip ? getLaneHint(lanes, parentIds[0]) : undefined;
    // The active line always sits in its reserved lane
    const ownLane = isOnPriorityLine ? PRIORITY_LANE : findOrAllocateLane(lanes, priority, revision.objectId, ownLaneHint);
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
    // Advance the active line before connecting parents, so this commit's first parent is the one
    // lane 0 waits for next. When the line ends here (root, or its parent is beyond the loaded page)
    // lane 0 is an ordinary lane again from now on.
    if (isOnPriorityLine) {
      priority.chain.delete(revision.objectId);
      if (parentIds[0] === undefined || !priority.chain.has(parentIds[0])) {
        priority.chain.clear();
      }
    }
    const { parentLanes, parentColors } = connectParents(lanes, laneColors, priority, ownLane, nodeColor, parentIds, colorCount);

    // A root commit (no parents) frees its lane immediately; nothing will ever arrive in it.
    if (parentIds.length === 0) {
      lanes[ownLane] = undefined;
      laneColors[ownLane] = undefined;
    }

    rows.push({ objectId: revision.objectId, lane: ownLane, parentLanes, laneCount: Math.max(highestActiveLane(lanes), ...joinLanes.map((lane) => lane + 1)), isBranchTip, passThroughLanes, nodeColor, parentColors, passThroughColors, joinLanes, joinColors });
  }
  return rows;
}

/** The active line's ids (first parents from `priorityId`, as far as they are loaded). */
function buildPriority(revisions: readonly GitRevision[], priorityId: ObjectId | undefined): Priority {
  const chain = new Set<ObjectId>();
  if (priorityId === undefined) {
    return { chain };
  }
  const byId = new Map(revisions.map((revision) => [revision.objectId, revision]));
  // Walk first parents only: that is the branch's own line, merged-in branches stay beside it
  let current = byId.get(priorityId);
  while (current !== undefined && !chain.has(current.objectId)) {
    chain.add(current.objectId);
    const firstParent = current.parentIds?.[0];
    current = firstParent === undefined ? undefined : byId.get(firstParent);
  }
  return { chain };
}

/** Whether lane 0 is still reserved for the active line (see `Priority`). */
function isPriorityReserved(priority: Priority): boolean {
  return priority.chain.size > 0;
}

/**
 * The lane another branch can join to reach `objectId`, or -1. Lane 0 counts too: only the active
 * line ever writes it, so when it holds `objectId` that commit is the very next node down lane 0 and
 * joining there is unambiguous. A branch forking from a commit further down the active line finds
 * nothing (lane 0 waits for an earlier commit), keeps a lane of its own and joins at the fork row.
 */
function waitingLaneOf(lanes: readonly (ObjectId | undefined)[], objectId: ObjectId): number {
  return lanes.indexOf(objectId);
}

/** The lane already waiting for `parentId` (a merge target to allocate near), if any and if it exists at all. */
function getLaneHint(lanes: readonly (ObjectId | undefined)[], parentId: ObjectId | undefined): number | undefined {
  if (parentId === undefined) {
    return undefined;
  }
  const lane = waitingLaneOf(lanes, parentId);
  return lane === -1 ? undefined : lane;
}

/** Reuses the lane already waiting for `objectId`, or allocates a free/new one (optionally near `hint`). */
function findOrAllocateLane(lanes: (ObjectId | undefined)[], priority: Priority, objectId: ObjectId, hint?: number): number {
  const existing = waitingLaneOf(lanes, objectId);
  if (existing !== -1) {
    return existing;
  }
  return allocateLane(lanes, priority, hint);
}

/** The free slot closest to `hint` (ties favor the lower index), or a brand-new lane appended at the end. */
function allocateLane(lanes: (ObjectId | undefined)[], priority: Priority, hint?: number): number {
  // Other branches never take the reserved lane, even while it is still empty above the active line
  const minLane = isPriorityReserved(priority) ? PRIORITY_LANE + 1 : 0;
  const nearest = nearestFreeLane(lanes, hint ?? minLane, minLane);
  if (nearest !== -1) {
    return nearest;
  }
  // Pad up to the first usable lane so the new one is never the reserved slot
  do {
    lanes.push(undefined);
  } while (lanes.length <= minLane);
  return lanes.length - 1;
}

/** Closest free (`undefined`) slot to `near` from `minLane` on; ties resolve to the lower index (stable with the old leftmost-first pick when `near` is 0). */
function nearestFreeLane(lanes: readonly (ObjectId | undefined)[], near: number, minLane: number): number {
  let best = -1;
  let bestDistance = Infinity;
  for (let index = minLane; index < lanes.length; index += 1) {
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
  priority: Priority,
  ownLane: number,
  nodeColor: number,
  parentIds: readonly ObjectId[],
  colorCount: number,
): { readonly parentLanes: readonly number[]; readonly parentColors: readonly number[] } {
  const parentLanes: number[] = [];
  const parentColors: number[] = [];
  parentIds.forEach((parentId, index) => {
    // The active line runs straight down its reserved lane: a sibling branch also waiting for the
    // parent is not joined here, it bends into the parent's node at the parent's own row
    if (index === 0 && ownLane === PRIORITY_LANE && isPriorityReserved(priority)) {
      lanes[PRIORITY_LANE] = parentId;
      parentLanes.push(PRIORITY_LANE);
      parentColors.push(nodeColor);
      return;
    }
    const waitingLane = waitingLaneOf(lanes, parentId);
    if (index === 0 && waitingLane !== -1 && waitingLane !== ownLane) {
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
    const isWaiting = waitingLaneOf(lanes, parentId) !== -1;
    // A newly-allocated merge lane goes right next to the merge commit itself, not wherever the first
    // free slot happens to be, so the fan-out to it stays a short hop.
    const lane = findOrAllocateLane(lanes, priority, parentId, ownLane);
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
