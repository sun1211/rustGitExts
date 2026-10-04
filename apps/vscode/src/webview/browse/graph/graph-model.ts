/**
 * Everything the graph column needs beyond a row's own lanes, worked out once per loaded page: which
 * commits belong to the active branch (so every other branch is drawn gray), the wide lane changes
 * spread over rows, and how the "Uncommitted changes" row hangs off the checked-out commit.
 *
 * This is a port of the desktop's revision grid (`apps/desktop/.../revision-grid.tsx`, same core
 * functions, same rules) over the webview's own row type, so both apps draw the same graph. Pure:
 * rows in, `GraphCellProps` out, which is what makes it unit-testable without a DOM.
 */
import {
  computeGraphHighlight,
  computeGraphSpans,
  computeRelatives,
  type GitRevision,
  type GraphRow,
  type GraphRowHighlight,
  type GraphRowSpans,
  type GraphSpan,
  type GraphSpanGap,
  type GraphSpanLayout,
  type ObjectId,
} from "../../../shared/graph-core.js";
import {
  getGraphColumnWidth,
  type GraphBridge,
  type GraphCellProps,
  type GraphPassThroughLane,
  type GraphPrevious,
  type GraphSpanSlice,
  type GraphStyle,
} from "./graph-cell.js";

/** What the graph needs to know of one grid row. */
export interface GraphEntry {
  /** `worktree` is the "Uncommitted changes" row; it has no layout of its own. */
  readonly kind: "commit" | "worktree" | "index";
  /** The commit's object id (the artificial rows carry their kind instead). */
  readonly id: string;
  readonly parentIds: readonly string[];
  /** `undefined` when the rows have no layout (a text filter), which draws a lone dot and dims nothing. */
  readonly graph: GraphRow | undefined;
  /** Carries a branch or tag: the node is a square, as in the desktop. */
  readonly hasRefs: boolean;
}

/** The lane and color slot of the checked-out commit's line, which the uncommitted rows sit on top of. */
export interface HeadLine {
  readonly lane: number;
  readonly color: number;
  /** HEAD's layout row, when loaded: its pass-through lanes are mirrored onto the pseudo rows above it. */
  readonly graph: GraphRow | undefined;
  /** Lane the uncommitted dots sit in (see `getPseudoLane`). */
  readonly pseudoLane: number;
  /** The real commit directly above the pseudo rows; its lane-changing edges are drawn as bridges. */
  readonly above: { readonly graph: GraphRow; readonly rowIndex: number } | undefined;
  /** Grid row index of HEAD (-1 when not loaded). */
  readonly rowIndex: number;
}

interface GraphSpans {
  readonly layout: readonly GraphRow[];
  readonly spans: GraphSpanLayout;
  readonly indexOf: ReadonlyMap<string, number>;
  /** Drawn position of each layout row: its index plus the pseudo rows above it. */
  readonly yOf: (index: number) => number;
}

export interface GraphModel {
  readonly entries: readonly GraphEntry[];
  readonly headId: string | undefined;
  readonly head: HeadLine;
  readonly hasUncommitted: boolean;
  /** The row below the pseudo rows is genuinely the checked-out commit. */
  readonly headAdjacent: boolean;
  readonly spans: GraphSpans | undefined;
  /** `undefined` when there is nothing to dim against (HEAD not loaded, or no layout): everything is drawn colored. */
  readonly highlights: ReadonlyMap<string, GraphRowHighlight> | undefined;
}

/**
 * A `GitRevision` for the core functions that only read ids and parents. The webview holds view
 * models, not revisions, so the rest is left empty.
 */
function toRevision(entry: GraphEntry): GitRevision {
  return {
    objectId: entry.id as ObjectId,
    refs: [],
    parentIds: entry.parentIds as readonly ObjectId[],
    treeId: undefined,
    author: undefined,
    authorEmail: undefined,
    authorUnixTime: 0,
    committer: undefined,
    committerEmail: undefined,
    commitUnixTime: 0,
    subject: "",
    body: undefined,
    hasMultiLineMessage: false,
    notes: undefined,
    isAutostash: false,
    reflogSelector: undefined,
  };
}

export function buildGraphModel(
  entries: readonly GraphEntry[],
  headId: string | undefined,
  dimGraph: boolean,
): GraphModel {
  const head = findHeadLine(entries, headId);
  const hasUncommitted = entries.some((entry) => entry.kind !== "commit");
  // The pseudo rows sit directly above HEAD (or at the very top when HEAD is not loaded); only when
  // HEAD is really below them is their connector continuous with the active branch
  const headAdjacent =
    hasUncommitted && entries.some((entry) => entry.kind === "commit" && entry.id === headId);
  const spans = buildGraphSpans(entries, head, headAdjacent);
  const highlights = pickHighlights(dimGraph, entries, headId, spans?.spans);
  return { entries, headId, head, hasUncommitted, headAdjacent, spans, highlights };
}

function pickHighlights(
  dimGraph: boolean,
  entries: readonly GraphEntry[],
  headId: string | undefined,
  spans: GraphSpanLayout | undefined,
): ReadonlyMap<string, GraphRowHighlight> | undefined {
  // "Draw non relatives gray" is off: draw every lane in its own color
  if (!dimGraph) {
    return undefined;
  }
  return buildHighlights(entries, headId, spans);
}

/**
 * Per-commit highlight flags keyed by object id: the active branch (HEAD and all its ancestors, merges
 * included) stays highlighted, everything else is flagged for dimming.
 */
function buildHighlights(
  entries: readonly GraphEntry[],
  headId: string | undefined,
  spans: GraphSpanLayout | undefined,
): ReadonlyMap<string, GraphRowHighlight> | undefined {
  const revisions: GitRevision[] = [];
  const layout: GraphRow[] = [];
  for (const entry of entries) {
    if (entry.kind !== "commit") {
      continue;
    }
    // No layout (filtered list): there are no lanes to dim
    if (entry.graph === undefined) {
      return undefined;
    }
    revisions.push(toRevision(entry));
    layout.push(entry.graph);
  }
  const relatives = computeRelatives(revisions, headId as ObjectId | undefined);
  // HEAD is not among the loaded rows: dimming everything would be wrong, so dim nothing
  if (relatives === undefined) {
    return undefined;
  }
  // The spans tell where a wide edge actually merges into a lane, so the lane's color switches there
  const flags = computeGraphHighlight(revisions, layout, relatives, spans);
  return new Map(revisions.map((revision, index) => [revision.objectId, flags[index] as GraphRowHighlight]));
}

function buildGraphSpans(
  entries: readonly GraphEntry[],
  head: HeadLine,
  headAdjacent: boolean,
): GraphSpans | undefined {
  const layout: GraphRow[] = [];
  for (const entry of entries) {
    if (entry.kind !== "commit") {
      continue;
    }
    if (entry.graph === undefined) {
      return undefined;
    }
    layout.push(entry.graph);
  }
  const gap = getSpanGap(entries, layout, head, headAdjacent);
  const indexOf = new Map(layout.map((graph, index) => [graph.objectId as string, index]));
  const yOf = (index: number): number => index + (gap !== undefined && index >= gap.beforeRow ? gap.rows : 0);
  return { layout, spans: computeGraphSpans(layout, { gap }), indexOf, yOf };
}

/** The pseudo rows as extra rows right above HEAD, which spans cross like any other row. */
function getSpanGap(
  entries: readonly GraphEntry[],
  layout: readonly GraphRow[],
  head: HeadLine,
  headAdjacent: boolean,
): GraphSpanGap | undefined {
  const beforeRow = layout.indexOf(head.graph as GraphRow);
  if (!headAdjacent || head.graph === undefined || beforeRow === -1) {
    return undefined;
  }
  return {
    beforeRow,
    rows: entries.filter((entry) => entry.kind !== "commit").length,
    lane: head.pseudoLane,
  };
}

function findHeadLine(entries: readonly GraphEntry[], headId: string | undefined): HeadLine {
  const headIndex = entries.findIndex((entry) => entry.kind === "commit" && entry.id === headId);
  const headEntry = entries[headIndex];
  if (headEntry === undefined) {
    return { lane: 0, color: 0, graph: undefined, pseudoLane: 0, above: undefined, rowIndex: -1 };
  }
  const graph = headEntry.graph;
  const above = findCommitAbovePseudoRows(entries, headIndex);
  return {
    lane: graph?.lane ?? 0,
    color: graph?.nodeColor ?? 0,
    graph,
    pseudoLane: getPseudoLane(graph, above?.graph),
    above,
    rowIndex: headIndex,
  };
}

/** The commit row right before the pseudo block that sits on top of HEAD (at `headIndex`), if both exist. */
function findCommitAbovePseudoRows(entries: readonly GraphEntry[], headIndex: number): HeadLine["above"] {
  let index = headIndex - 1;
  while (index >= 0 && entries[index]?.kind !== "commit") {
    index -= 1;
  }
  // No pseudo rows between them: the ordinary row-to-row drawing already links the two
  if (index === headIndex - 1) {
    return undefined;
  }
  const graph = entries[index]?.graph;
  if (graph === undefined) {
    return undefined;
  }
  return { graph, rowIndex: index };
}

/**
 * Lane of the pseudo rows' dots: a short branch hanging off HEAD, right next to it.
 * - HEAD is a branch tip: its lane is free above it, so the pseudo rows simply extend it upward.
 * - otherwise take a free neighbor lane (right first) and let the connector curve into HEAD's node,
 *   but not on the side a bridge curve comes in from.
 * - both neighbors busy: share HEAD's column rather than jumping across the graph.
 */
function getPseudoLane(graph: GraphRow | undefined, above: GraphRow | undefined): number {
  if (graph === undefined) {
    return 0;
  }
  if (graph.isBranchTip) {
    return graph.lane;
  }
  // HEAD's pass-through lanes, the lanes joining its node and its own lane are the lines crossing the pseudo rows
  const occupied = new Set([...graph.passThroughLanes, ...graph.joinLanes, graph.lane]);
  const bridgeSide = getBridgeSide(graph.lane, above);
  const candidates = [graph.lane + 1, graph.lane - 1].filter(
    (lane) => lane >= 0 && !occupied.has(lane) && Math.sign(lane - graph.lane) !== bridgeSide,
  );
  return candidates[0] ?? graph.lane;
}

/** Which side of HEAD's lane (-1 left, 1 right, 0 none) the commit above the pseudo rows bends in from. */
function getBridgeSide(headLane: number, above: GraphRow | undefined): number {
  if (above === undefined || above.parentLanes.every((lane) => lane === above.lane)) {
    return 0;
  }
  return Math.sign(above.lane - headLane);
}

/** Pixel width of the graph column: wide enough for every lane the loaded rows use, plus the pseudo rows' own lane. */
export function getGraphWidth(model: GraphModel, style: GraphStyle): number {
  let lanes = 1;
  // The pseudo rows may sit in their own lane beside HEAD, which the layout itself never reserves
  if (model.hasUncommitted) {
    lanes = model.head.pseudoLane + 1;
  }
  for (const entry of model.entries) {
    const graph = entry.graph;
    if (entry.kind === "commit" && graph !== undefined) {
      lanes = Math.max(lanes, graph.laneCount, graph.lane + 1, ...graph.parentLanes.map((lane) => lane + 1));
    }
  }
  return getGraphColumnWidth(lanes, style);
}

export interface CellOptions {
  readonly style: GraphStyle;
  readonly rowHeight: number;
  readonly width: number;
  readonly isSelected: boolean;
}

/** The props of the graph cell for grid row `rowIndex`. */
export function getCellProps(model: GraphModel, rowIndex: number, options: CellOptions): GraphCellProps {
  const entry = model.entries[rowIndex] as GraphEntry;
  if (entry.kind === "commit") {
    return getCommitCellProps(model, rowIndex, entry, options);
  }
  return getPseudoCellProps(model, rowIndex, entry, options);
}

function getCommitCellProps(
  model: GraphModel,
  rowIndex: number,
  entry: GraphEntry,
  options: CellOptions,
): GraphCellProps {
  const isHead = entry.id === model.headId;
  // The pseudo rows sit directly above whichever commit row is genuinely HEAD, so a line coming into
  // this row's top is only needed when it truly is HEAD
  const isBelowUncommitted = model.hasUncommitted && isHead;
  return {
    style: options.style,
    rowHeight: options.rowHeight,
    graph: entry.graph,
    kind: "commit",
    fallbackLane: 0,
    fallbackColor: 0,
    hasRefs: entry.hasRefs,
    isHead,
    width: options.width,
    // Straight in from the pseudo rows only when they share HEAD's lane; otherwise their connector
    // arrives as a curve from their own lane and HEAD's own incoming line is the real child's edge
    forceIncoming: isBelowUncommitted && model.head.pseudoLane === model.head.lane,
    forcedArrivalLane: getForcedArrivalLane(model, isBelowUncommitted),
    forceOutgoing: false,
    isSelected: options.isSelected,
    highlight: getRowHighlight(model, entry.id),
    previous: getPreviousGraph(model, rowIndex),
    // The commit right above the pseudo rows leaves its lane-changing edges to the bridge curve
    holdBends: model.head.above?.rowIndex === rowIndex,
    bridges: getBridges(model, rowIndex),
    joinLanesFromAbove: getJoinLanesFromAbove(model, isBelowUncommitted),
    spans: getRowSpans(model, entry.id),
    spanSlices: getSpanSlices(model, entry.id),
  };
}

function getPseudoCellProps(
  model: GraphModel,
  rowIndex: number,
  entry: GraphEntry,
  options: CellOptions,
): GraphCellProps {
  return {
    style: options.style,
    rowHeight: options.rowHeight,
    graph: undefined,
    kind: entry.kind === "index" ? "index" : "uncommitted",
    fallbackLane: model.head.pseudoLane,
    fallbackColor: model.head.color,
    hasRefs: false,
    isHead: false,
    width: options.width,
    // The index row is linked from above only by the working-tree row
    forceIncoming: model.entries[rowIndex - 1]?.kind === "worktree",
    forceOutgoing: model.headAdjacent,
    forcedOutgoingLane: getPseudoOutgoingLane(model, rowIndex),
    isSelected: options.isSelected,
    passThrough: getHeadPassThrough(model),
    bridges: getBridges(model, rowIndex),
    spans: getPseudoRowSpans(model),
    spanSlices: getPseudoSpanSlices(model, rowIndex),
  };
}

/** Where the connector leaving a pseudo row heads: the next pseudo row's lane, or HEAD's own lane for the last one. */
function getPseudoOutgoingLane(model: GraphModel, rowIndex: number): number {
  const next = model.entries[rowIndex + 1];
  if (next !== undefined && next.kind !== "commit") {
    return model.head.pseudoLane;
  }
  return model.head.lane;
}

/** The pseudo connector's lane when it curves into HEAD's node from beside it (see `HeadLine.pseudoLane`). */
function getForcedArrivalLane(model: GraphModel, isBelowUncommitted: boolean): number | undefined {
  if (!isBelowUncommitted || model.head.pseudoLane === model.head.lane) {
    return undefined;
  }
  return model.head.pseudoLane;
}

function getRowHighlight(model: GraphModel, id: string): GraphRowHighlight | undefined {
  return model.highlights?.get(id);
}

/** The commit row directly above, whose bending edges finish in this row (see `GraphCellProps.previous`). */
function getPreviousGraph(model: GraphModel, rowIndex: number): GraphPrevious | undefined {
  const previous = model.entries[rowIndex - 1];
  if (previous === undefined || previous.kind !== "commit" || previous.graph === undefined) {
    return undefined;
  }
  return { graph: previous.graph, highlight: getRowHighlight(model, previous.id) };
}

/**
 * The lane-changing edges of the commit just above the pseudo rows (it is HEAD's predecessor in the
 * layout, so they land on HEAD's row). Each is one direct curve from that commit's node down to HEAD's
 * row, spanning the pseudo rows in between; every row it crosses draws its own slice.
 */
function getBridges(model: GraphModel, rowIndex: number): readonly GraphBridge[] {
  const above = model.head.above;
  if (above === undefined || rowIndex < above.rowIndex || rowIndex > model.head.rowIndex) {
    return [];
  }
  const { graph } = above;
  const isRelative = getRowHighlight(model, graph.objectId)?.isRelative !== false;
  const headJoinLanes = model.head.graph?.joinLanes ?? [];
  return graph.parentLanes.flatMap((parentLane, index) => {
    // Straight edges keep running down their lane (drawn as pass-throughs), only bends need a bridge
    if (parentLane === graph.lane) {
      return [];
    }
    return [
      {
        fromLane: graph.lane,
        // A lane that closes at HEAD's row by joining its node: land on the node itself
        toLane: headJoinLanes.includes(parentLane) ? model.head.lane : parentLane,
        color: graph.parentColors[index] ?? graph.nodeColor,
        isRelative,
        span: model.head.rowIndex - above.rowIndex,
        offset: rowIndex - above.rowIndex,
      },
    ];
  });
}

/**
 * Lanes of branches unrelated to HEAD that keep threading straight through the pseudo rows: borrowed
 * from HEAD's own row, since HEAD sits in the exact same set of lanes directly below these rows.
 */
function getHeadPassThrough(model: GraphModel): readonly GraphPassThroughLane[] {
  const graph = model.head.graph;
  if (graph === undefined) {
    return [];
  }
  const highlight = getRowHighlight(model, model.headId ?? "");
  const lanes = graph.passThroughLanes.map((lane, index) => ({
    lane,
    color: graph.passThroughColors[index] ?? 0,
    isRelative: highlight?.passThroughRelative[index] !== false,
  }));
  // Lines beside HEAD that end by joining its node also cross the pseudo rows on their way down
  const joins = (getJoinLanesFromAbove(model, true) ?? []).map((lane) => {
    const index = graph.joinLanes.indexOf(lane);
    return {
      lane,
      color: graph.joinColors[index] ?? 0,
      isRelative: highlight?.joinRelative[index] !== false,
    };
  });
  // HEAD is not a branch tip: some child's line runs straight down HEAD's lane from above the pseudo
  // rows and must keep going to HEAD's node, behind the pseudo dots when they share that lane
  if (graph.isBranchTip) {
    return [...lanes, ...joins];
  }
  return [
    ...lanes,
    ...joins,
    { lane: graph.lane, color: graph.nodeColor, isRelative: highlight?.incomingRelative !== false },
  ];
}

/**
 * For HEAD's row below the pseudo rows (which hide the real commit row above from `previous`): the
 * lanes joining HEAD's node that carry a straight line down from the commit above the pseudo rows.
 * `undefined` elsewhere: the cell works it out from `previous`.
 */
function getJoinLanesFromAbove(
  model: GraphModel,
  isBelowUncommitted: boolean,
): readonly number[] | undefined {
  const graph = model.head.graph;
  if (!isBelowUncommitted || graph === undefined) {
    return undefined;
  }
  const above = model.head.above?.graph;
  if (above === undefined) {
    return [];
  }
  return graph.joinLanes.filter(
    (lane) => above.passThroughLanes.includes(lane) || (above.lane === lane && above.parentLanes[0] === lane),
  );
}

function getRowSpans(model: GraphModel, id: string): GraphRowSpans | undefined {
  const index = model.spans?.indexOf.get(id);
  if (model.spans === undefined || index === undefined) {
    return undefined;
  }
  return model.spans.spans.rows[index];
}

/** This row's slices of the spans crossing it, with the dimming of the line each one continues. */
function getSpanSlices(model: GraphModel, id: string): readonly GraphSpanSlice[] {
  const index = model.spans?.indexOf.get(id);
  if (model.spans === undefined || index === undefined) {
    return [];
  }
  return toSpanSlices(model, model.spans.spans.rows[index]?.spans ?? [], model.spans.yOf(index));
}

/** A pseudo row's drawn position: counted up from HEAD's, since they sit directly above it. */
function getPseudoSpanSlices(model: GraphModel, rowIndex: number): readonly GraphSpanSlice[] {
  const headIndex = model.spans?.indexOf.get(model.headId ?? "");
  if (model.spans === undefined || headIndex === undefined || !model.headAdjacent) {
    return [];
  }
  const y = model.spans.yOf(headIndex) - (model.head.rowIndex - rowIndex);
  return toSpanSlices(model, model.spans.spans.gap.spans, y);
}

function getPseudoRowSpans(model: GraphModel): GraphRowSpans | undefined {
  if (!model.headAdjacent) {
    return undefined;
  }
  return model.spans?.spans.gap;
}

function toSpanSlices(model: GraphModel, spans: readonly GraphSpan[], y: number): readonly GraphSpanSlice[] {
  return spans.map((span) => ({
    fromLane: span.fromLane,
    toLane: span.toLane,
    fromOffset: span.fromY - y,
    toOffset: span.toY - y,
    color: span.color,
    isRelative: isSpanRelative(model, span),
  }));
}

/** An edge is dimmed with the commit it leaves; a join with the line it ends (like the in-row drawing). */
function isSpanRelative(model: GraphModel, span: GraphSpan): boolean {
  const layout = model.spans?.layout ?? [];
  if (span.kind === "edge") {
    return getRowHighlight(model, layout[span.fromRow]?.objectId ?? "")?.isRelative !== false;
  }
  return getRowHighlight(model, layout[span.toRow]?.objectId ?? "")?.joinRelative[span.index] !== false;
}
