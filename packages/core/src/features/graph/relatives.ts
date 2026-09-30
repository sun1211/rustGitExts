/**
 * Branch highlighting for the revision graph (Original: `RevisionGraphRevision.IsRelative` /
 * `MakeRelative`, and the "draw non relatives gray" style). The **relatives** are the checked-out
 * commit and everything reachable from it through parents: the active branch and everything merged
 * or rebased into it. All other commits (other branches) are non-relatives and are drawn dimmed.
 * Pure: revisions in, sets and flags out.
 */
import type { ObjectId } from "../../domain/primitives.js";
import type { GitRevision } from "../../domain/models/revision.js";
import type { GitRef } from "../../domain/models/refs.js";
import type { GraphRow } from "./layout.js";

/**
 * Object ids of the checked-out commit and its ancestors among `revisions` (children before
 * parents, as `git log` prints them, so one pass is enough). Returns `undefined` when the head is
 * not among the loaded revisions (a filtered or paged history): then nothing is dimmed, instead of
 * everything turning gray.
 */
export function computeRelatives(revisions: readonly GitRevision[], headId: ObjectId | undefined): ReadonlySet<ObjectId> | undefined {
  if (headId === undefined || !revisions.some((revision) => revision.objectId === headId)) {
    return undefined;
  }
  const relatives = new Set<ObjectId>([headId]);
  for (const revision of revisions) {
    if (!relatives.has(revision.objectId)) {
      continue;
    }
    for (const parentId of revision.parentIds ?? []) {
      relatives.add(parentId);
    }
  }
  return relatives;
}

export interface GraphRowHighlight {
  /** The commit itself belongs to the active branch. */
  readonly isRelative: boolean;
  /** The line entering the commit from above: it belongs to the child that produced it (like the original, the child decides the color). */
  readonly incomingRelative: boolean;
  /** One flag per `passThroughLanes` entry: does that vertical line belong to the active branch? */
  readonly passThroughRelative: readonly boolean[];
  /** One flag per `joinLanes` entry: does that line, ending at this commit, belong to the active branch? */
  readonly joinRelative: readonly boolean[];
}

/** Everything is highlighted: used when highlighting is off or the head is not loaded. */
export const FULLY_RELATIVE: GraphRowHighlight = { isRelative: true, incomingRelative: true, passThroughRelative: [], joinRelative: [] };

/**
 * Per-row highlight flags for the drawn lines. A lane is a line that continues down the graph;
 * it takes the relativity of the child commit that started it (edges are colored by their child,
 * as in the original), and a lane reached by several children counts as relative if any is.
 * `revisions` and `rows` are parallel (`rows[i]` is the layout of `revisions[i]`).
 */
export function computeGraphHighlight(revisions: readonly GitRevision[], rows: readonly GraphRow[], relatives: ReadonlySet<ObjectId> | undefined): readonly GraphRowHighlight[] {
  if (relatives === undefined) {
    return rows.map((row) => ({ isRelative: true, incomingRelative: true, passThroughRelative: row.passThroughLanes.map(() => true), joinRelative: row.joinLanes.map(() => true) }));
  }
  const laneRelative = new Map<number, boolean>();
  return rows.map((row, index) => {
    const revision = revisions[index];
    const isRelative = revision !== undefined && relatives.has(revision.objectId);
    const incomingRelative = row.isBranchTip ? isRelative : (laneRelative.get(row.lane) ?? isRelative);
    const passThroughRelative = row.passThroughLanes.map((lane) => laneRelative.get(lane) ?? false);
    // Lines joining this commit from beside it end here, so their lanes are free afterwards
    const joinRelative = row.joinLanes.map((lane) => laneRelative.get(lane) ?? false);
    row.joinLanes.forEach((lane) => laneRelative.delete(lane));
    // The commit's edges continue into its parents' lanes carrying this commit's relativity
    row.parentLanes.forEach((lane, parentIndex) => {
      // The first parent normally continues in this row's own lane, so nothing was there to keep; when it
      // joins another lane (the parent was already expected there) that lane's relativity must survive
      const isOwnLane = parentIndex === 0 && lane === row.lane;
      const previous = isOwnLane ? undefined : laneRelative.get(lane);
      laneRelative.set(lane, isRelative || previous === true);
    });
    // The lane this row left to join another one is free now
    if (row.parentLanes[0] !== undefined && row.parentLanes[0] !== row.lane) {
      laneRelative.delete(row.lane);
    }
    if (row.parentLanes.length === 0) {
      laneRelative.delete(row.lane);
    }
    return { isRelative, incomingRelative, passThroughRelative, joinRelative };
  });
}

/**
 * The commit the working tree is on: the local branch ref named `currentBranch`, or (detached HEAD)
 * a `HEAD` ref when the ref listing has one. `undefined` when it cannot be told, in which case the
 * graph is not dimmed at all rather than dimmed wrongly.
 */
export function findHeadObjectId(refs: readonly GitRef[], currentBranch: string | undefined): ObjectId | undefined {
  const headName = currentBranch ?? "HEAD";
  return refs.find((ref) => ref.kind === "head" && ref.name === headName)?.objectId;
}
