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
import type { GraphSpanLayout } from "./spans.js";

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
 *
 * `spans` (optional, `computeGraphSpans` over the same `rows`): an edge spread over several rows
 * into a lane that already carries a line only joins that line where its curve lands, so the lane
 * keeps its own relativity until that row instead of changing right below the edge's commit.
 */
export function computeGraphHighlight(
  revisions: readonly GitRevision[],
  rows: readonly GraphRow[],
  relatives: ReadonlySet<ObjectId> | undefined,
  spans?: GraphSpanLayout,
): readonly GraphRowHighlight[] {
  if (relatives === undefined) {
    return rows.map((row) => ({ isRelative: true, incomingRelative: true, passThroughRelative: row.passThroughLanes.map(() => true), joinRelative: row.joinLanes.map(() => true) }));
  }
  const state = createHighlightState();
  return rows.map((row, index) => highlightRow(state, row, index, isRelativeRow(revisions[index], relatives), spans));
}

function isRelativeRow(revision: Pick<GitRevision, "objectId"> | undefined, relatives: ReadonlySet<ObjectId>): boolean {
  return revision !== undefined && relatives.has(revision.objectId);
}

/** What the highlight pass carries from one row to the next (`IncrementalGraphDecorations` saves and restores it). */
export interface HighlightState {
  /** Relativity of the line each occupied lane carries. */
  readonly laneRelative: Map<number, boolean>;
  /** Relativity an edge span hands to its target lane once it lands, keyed by the landing row. */
  readonly deferred: Map<number, { readonly lane: number; readonly isRelative: boolean }[]>;
}

export function createHighlightState(): HighlightState {
  return { laneRelative: new Map(), deferred: new Map() };
}

/** A copy that later rows can advance without changing this one. */
export function copyHighlightState(state: HighlightState): HighlightState {
  return { laneRelative: new Map(state.laneRelative), deferred: new Map([...state.deferred].map(([row, landings]) => [row, [...landings]])) };
}

/** The highlight flags of one row (`isRelative`: its commit belongs to the active branch), advancing `state` past it. */
export function highlightRow(state: HighlightState, row: GraphRow, index: number, isRelative: boolean, spans: GraphSpanLayout | undefined): GraphRowHighlight {
  const { laneRelative, deferred } = state;
  // A span landing in this row merges into its lane here: the line below carries it from now on
  const landings = deferred.get(index);
  if (landings !== undefined) {
    for (const landing of landings) {
      laneRelative.set(landing.lane, landing.isRelative || laneRelative.get(landing.lane) === true);
    }
    deferred.delete(index);
  }
  const landingRows = getDeferredLandings(row, index, spans);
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
    // Spread over rows into a lane that already has a line: that line keeps its relativity until the curve lands
    const landingRow = landingRows.get(parentIndex);
    if (landingRow !== undefined) {
      const pending = deferred.get(landingRow) ?? [];
      pending.push({ lane, isRelative });
      deferred.set(landingRow, pending);
      return;
    }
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
}

/**
 * This row's edges (by `parentLanes` index) that a span carries into a lane already holding a line
 * (one of the row's `passThroughLanes`), mapped to the row where the span lands. Edges opening a
 * fresh lane are left out: nothing is drawn in that lane before the curve gets there.
 */
function getDeferredLandings(row: GraphRow, rowIndex: number, spans: GraphSpanLayout | undefined): ReadonlyMap<number, number> {
  const rowSpans = spans?.rows[rowIndex]?.spans;
  // Most rows have no span at all: no map to build (this runs once per loaded commit)
  if (rowSpans === undefined || rowSpans.length === 0) {
    return NO_LANDINGS;
  }
  const landings = new Map<number, number>();
  for (const span of rowSpans) {
    if (span.kind === "edge" && span.fromRow === rowIndex && row.passThroughLanes.includes(span.toLane)) {
      landings.set(span.index, span.toRow);
    }
  }
  return landings;
}

const NO_LANDINGS: ReadonlyMap<number, number> = new Map();

/**
 * The commit the working tree is on: the local branch ref named `currentBranch`, or (detached HEAD)
 * a `HEAD` ref when the ref listing has one. `undefined` when it cannot be told, in which case the
 * graph is not dimmed at all rather than dimmed wrongly.
 */
export function findHeadObjectId(refs: readonly GitRef[], currentBranch: string | undefined): ObjectId | undefined {
  const headName = currentBranch ?? "HEAD";
  return refs.find((ref) => ref.kind === "head" && ref.name === headName)?.objectId;
}
