// Ported from apps/desktop/src/renderer/browse/revision-grid/graph-cell.tsx (I5 @ 09aeede), unchanged except the import of core's graph functions.
/**
 * One row's slice of the commit graph (the original's `RevisionGraphColumnProvider`): lanes as
 * colored lines, the revision as a dot (hollow for the uncommitted rows). Drawn as an inline SVG
 * per visible row — the grid is virtualized, so only ~40 of these exist at a time.
 */
import type { ReactElement } from "react";
import { BRANCH_FAMILIES, DEFAULT_GRAPH_COLOR_COUNT, NO_ROW_SPANS, type GraphRow, type GraphRowHighlight, type GraphRowSpans } from "../../../shared/graph-core.js";

export const LANE_WIDTH = 16;
// Doubled from the original 4px per a later size request; the outline and node-square math below
// scale off this constant, so lanes stay centered even though nodes now nearly fill the lane width.
const DOT_RADIUS = 5.5;

/**
 * The mac skin's graph geometry (docs/design/mac-refresh window.html): lanes 18px apart with the
 * first at x = 16, nodes are circles (only the checked-out commit is larger, with a halo in the
 * row color) except a commit carrying a branch or tag, which is a rounded square as in the
 * original; the uncommitted row is a dashed hollow circle on a solid line.
 */
export const MAC_LANE_WIDTH = 18;
const MAC_LANE_PAD = 8;
const MAC_HEAD_RADIUS = 9;

export type GraphStyle = "classic" | "mac";

/** Width of the graph column for `lanes` lanes. */
export function getGraphColumnWidth(lanes: number, style: GraphStyle): number {
  if (style === "mac") {
    return lanes * MAC_LANE_WIDTH + MAC_LANE_PAD * 2;
  }
  return lanes * LANE_WIDTH + 6;
}

// The original's `AppColor.GraphBranch1..7` (GraphBranch8 is an unused slot), taken from the active
// theme (`--gitext-app-graph-branch-N`, written by theme.ts, from docs/design/design-system.html);
// the hex is the light theme's refined value, only there so the graph is never uncolored before the
// theme is applied.
const LANE_FALLBACKS = ["#0969da", "#8250df", "#d1242f", "#bc4c00", "#1a7f37", "#bf4b8a", "#c4432b"];

// Slots `DEFAULT_GRAPH_COLOR_COUNT..DEFAULT_GRAPH_COLOR_COUNT + BRANCH_FAMILIES.length - 1` are the
// fixed family slots `layoutRevisionGraph` assigns a recognizable branch tip (`colorForBranchTip`);
// same fallbacks as the light theme of docs/design/design-system.html.
const FAMILY_FALLBACKS: Readonly<Record<(typeof BRANCH_FAMILIES)[number], string>> = {
  main: "#1a7f37",
  develop: "#0969da",
  feature: "#8250df",
  release: "#9a6700",
  hotfix: "#d1242f",
  bugfix: "#bc4c00",
  chore: "#57606a",
  refactor: "#c4432b",
  docs: "#bf4b8a",
};

/** CSS color of a color slot from the layout (`GraphRow.nodeColor` and friends). */
export function getLaneColor(slot: number): string {
  const family = BRANCH_FAMILIES[slot - DEFAULT_GRAPH_COLOR_COUNT];
  if (family !== undefined) {
    return `var(--gitext-branch-family-${family}, ${FAMILY_FALLBACKS[family]})`;
  }
  const index = slot % LANE_FALLBACKS.length;
  return `var(--gitext-app-graph-branch-${index + 1}, ${LANE_FALLBACKS[index]})`;
}

/** Lines and dots of other branches: the theme's `GraphNonRelativeBranch`. */
const DIM_COLOR = "var(--gitext-app-graph-non-relative-branch, #d3d3d3)";

/** The active branch (HEAD and everything merged or rebased into it) keeps its lane color; everything else is dimmed. */
function colorFor(slot: number, isRelative: boolean): string {
  if (isRelative) {
    return getLaneColor(slot);
  }
  return DIM_COLOR;
}

/** Relativity of one part of a row; no highlight info at all means everything is highlighted. */
function isPartRelative(highlight: GraphRowHighlight | undefined, part: "node" | "incoming"): boolean {
  if (highlight === undefined) {
    return true;
  }
  if (part === "incoming") {
    return highlight.incomingRelative;
  }
  return highlight.isRelative;
}

function isJoinRelative(highlight: GraphRowHighlight | undefined, index: number): boolean {
  return highlight?.joinRelative[index] !== false;
}

function isPassThroughRelative(highlight: GraphRowHighlight | undefined, index: number): boolean {
  return highlight?.passThroughRelative[index] !== false;
}

export type GraphNodeKind = "commit" | "uncommitted" | "index";

export interface GraphCellProps {
  readonly rowHeight: number;
  readonly graph: GraphRow | undefined;
  readonly kind: GraphNodeKind;
  /** Lane the dot sits in when there is no layout row (uncommitted rows). */
  readonly fallbackLane: number;
  /** Color slot of that lane (the checked-out commit's line, which the uncommitted rows sit on). */
  readonly fallbackColor: number;
  /** The commit carries a branch or tag: drawn as a square instead of a circle, as in the original. */
  readonly hasRefs: boolean;
  /** This is the checked-out commit: its dot gets the original's outline. */
  readonly isHead: boolean;
  readonly width: number;
  /** Draw a line into the top of this row even for a branch tip (the row below uncommitted rows). */
  readonly forceIncoming: boolean;
  /** Draw a line out of the bottom (uncommitted rows sit above HEAD). */
  readonly forceOutgoing: boolean;
  /**
   * Lane the forced outgoing line heads to (the next pseudo row's, or HEAD's for the last one); when it
   * differs from this row's lane the line is the first half of an S-curve, finished by the HEAD row's
   * `forcedArrivalLane`. Defaults to this row's own lane (straight down).
   */
  readonly forcedOutgoingLane?: number | undefined;
  /**
   * HEAD row only: lane of the pseudo rows' connector when it sits beside HEAD's lane, whose bending
   * second half lands on this row's node (as the original links "Commit index" into HEAD).
   */
  readonly forcedArrivalLane?: number | undefined;
  /**
   * Which `graph.joinLanes` actually carry a line down into this row, when the row above is not a
   * commit row (HEAD below the pseudo rows). Otherwise worked out from `previous`.
   */
  readonly joinLanesFromAbove?: readonly number[] | undefined;
  readonly isSelected: boolean;
  /** Which of this row's lines and dot belong to the active branch; `undefined` draws everything highlighted. */
  readonly highlight?: GraphRowHighlight | undefined;
  /** `mac` follows docs/design/mac-refresh; `classic` is the original's drawing. */
  readonly style: GraphStyle;
  /**
   * The layout row directly above (with its highlight), if it is a commit row. A merge edge is one S-curve
   * running from the child's dot to the parent's lane one row further down; the child's row draws its first
   * half and this row draws the second half, so it needs to know which edges bend into it.
   */
  readonly previous?: GraphPrevious | undefined;
  /**
   * Straight-through lanes to draw even though this row has no `graph` of its own (the uncommitted
   * pseudo-rows: they are not real commits, so the layout never computes lanes for them). In the
   * original, "Working directory"/"Commit index" are literal revisions in the same graph, so unrelated
   * branches threading past them "just work"; mirroring HEAD's own `passThroughLanes` here (HEAD sits
   * directly below these rows, see `buildGridRows`) reproduces that without teaching the layout about
   * synthetic rows. Ignored when `graph` is set (a real row's own pass-throughs take over instead).
   */
  readonly passThrough?: readonly GraphPassThroughLane[] | undefined;
  /**
   * The commit directly above the working-tree pseudo-rows: skip its lane-changing parent edges, which
   * are drawn as `bridges` instead (straight edges are unaffected).
   */
  readonly holdBends?: boolean;
  /** Slices of direct curves spanning the pseudo rows that this row must draw (see `GraphBridge`). */
  readonly bridges?: readonly GraphBridge[] | undefined;
  /**
   * Wide lane changes spread over several rows (`computeGraphSpans`): which of this row's own bends,
   * joins and lane segments they replace. Defaults to none.
   */
  readonly spans?: GraphRowSpans | undefined;
  /** This row's slices of those spans' curves, resolved to lanes, colors and row offsets. */
  readonly spanSlices?: readonly GraphSpanSlice[] | undefined;
}

/**
 * One wide lane change drawn as a single S-curve from (`fromLane`, center of the row `fromOffset`
 * rows from this one) to (`toLane`, center of the row `toOffset` rows from this one); `fromOffset <= 0 <= toOffset`.
 */
export interface GraphSpanSlice {
  readonly fromLane: number;
  readonly toLane: number;
  readonly fromOffset: number;
  readonly toOffset: number;
  readonly color: number;
  readonly isRelative: boolean;
}

export interface GraphPrevious {
  readonly graph: GraphRow;
  readonly highlight: GraphRowHighlight | undefined;
}

/**
 * One edge drawn as a single smooth curve from a commit's node (`fromLane`, center of the row
 * `offset` rows above this one) to the center of the row `span - offset` rows below, in `toLane`.
 * Used for the commit right above the working-tree pseudo-rows: its edge to HEAD crosses those rows,
 * which have no graph node of their own, so it is linked node-to-node in one visible stroke instead
 * of being bent in one row and hidden behind the pseudo connector for the rest of the way.
 */
export interface GraphBridge {
  readonly fromLane: number;
  readonly toLane: number;
  readonly color: number;
  readonly isRelative: boolean;
  /** Rows between the source and target rows (target index − source index). */
  readonly span: number;
  /** This row's distance below the source row (0 = the source row itself, `span` = the target row). */
  readonly offset: number;
}

/** One pass-through lane's color slot and whether it belongs to the active/relative branch. */
export interface GraphPassThroughLane {
  readonly lane: number;
  readonly color: number;
  readonly isRelative: boolean;
}

function laneX(lane: number, style: GraphStyle): number {
  if (style === "mac") {
    return MAC_LANE_PAD + lane * MAC_LANE_WIDTH + MAC_LANE_WIDTH / 2;
  }
  return lane * LANE_WIDTH + LANE_WIDTH / 2;
}

export function GraphCell(props: GraphCellProps): ReactElement {
  const height = props.rowHeight;
  const centerY = height / 2;
  const ownX = laneX(getLane(props), props.style);
  const ownColor = getOwnColor(props);
  return (
    // Each row is its own independent SVG (the grid is virtualized), and an SVG root clips to its
    // viewBox by default. A curve's tangent is vertical at y=0/y=height in theory (the math the
    // outgoing/arrival split relies on), but bezier flattening and anti-aliasing don't quite hit
    // that exactly, so the default clip could shave off part of the 2px stroke right at the row
    // seam, leaving a hairline gap between this row's curve and the next row's continuation.
    // `overflow: visible` lets that sub-pixel sliver bleed into the next/previous row instead.
    <svg className="graph-cell" width={props.width} height={height} viewBox={`0 0 ${props.width} ${height}`} style={{ overflow: "visible" }} aria-hidden="true">
      {renderPassThrough(props, height)}
      {renderIncoming(props, ownX, centerY, ownColor)}
      {renderArrivals(props, centerY, height)}
      {renderJoins(props, ownX, centerY)}
      {renderBridges(props, centerY, height)}
      {renderSpanSlices(props, centerY, height)}
      {renderForcedArrival(props, ownX, centerY, ownColor)}
      {renderOutgoing(props, ownX, centerY, ownColor, height)}
      {renderNode(props, ownX, centerY, ownColor)}
    </svg>
  );
}

function getLane(props: GraphCellProps): number {
  if (props.graph === undefined) {
    return props.fallbackLane;
  }
  return props.graph.lane;
}

/** Color slot of the row's own line: the layout's, or the checked-out commit's for the uncommitted rows. */
function getOwnColor(props: GraphCellProps): number {
  if (props.graph === undefined) {
    return props.fallbackColor;
  }
  return props.graph.nodeColor;
}

/** An edge from the row above that changes lane on its way down (drawn as a curve, not a straight line). */
function isBend(previous: GraphPrevious, parentLane: number): boolean {
  return parentLane !== previous.graph.lane;
}

/**
 * True when a bending edge from the row above lands in `lane` as a mere pass-through (no commit of
 * this row's own sits in `lane` — it is just in transit toward a later row), so the pre-existing
 * line there should start where the curve ends (the row's center) instead of at its top edge: with
 * no real commit at this row, the earlier occupant and the newly-bending edge are the same lane
 * "in flight" toward the same eventual target, not two things to show separately (docs bug report: a
 * merge line's color not blending smoothly with the branch it joins — a full-height line was staying
 * drawn underneath the arrival curve here).
 *
 * This must NOT be used for the row's own node lane (see `renderIncoming`): when the bend's target
 * IS this row's own commit, the row genuinely has two children — the one bending in, and whatever
 * continues straight down from directly above in this same lane — and both are real, distinct edges
 * that need to stay visible, not a single lane merely passing through.
 */
function isBendOnly(previous: GraphPrevious | undefined, lane: number): boolean {
  if (previous === undefined) {
    return false;
  }
  return previous.graph.parentLanes.some((parentLane) => parentLane === lane && isBend(previous, parentLane));
}

/** One straight vertical piece of a pass-through lane. */
interface LaneSegment {
  readonly x: number;
  readonly y1: number;
  readonly y2: number;
  readonly color: string;
}

function renderPassThrough(props: GraphCellProps, height: number): readonly ReactElement[] {
  return renderSegments(getPassThroughSegments(props, height));
}

/**
 * Every pass-through lane's vertical piece(s) for this row. A wide graph has ~100 lanes, and each used
 * to be its own `<line>`: thousands of SVG elements to build, diff and lay out per scroll step. The
 * segments are collected here and `renderSegments` draws all those of one color as a single path.
 */
function getPassThroughSegments(props: GraphCellProps, height: number): readonly LaneSegment[] {
  const segments: LaneSegment[] = [];
  if (props.graph !== undefined) {
    const graph = props.graph;
    const spans = getSpans(props);
    graph.passThroughLanes.forEach((lane, index) => {
      const y1 = getPassThroughStartY(props.previous, spans, lane, height);
      const y2 = getPassThroughEndY(spans, lane, height);
      // A span is carrying this lane's line across the row instead
      if (spans.hiddenLanes.includes(lane) || y1 >= y2) {
        return;
      }
      const x = laneX(lane, props.style);
      const color = getPassThroughColor(graph, index, props.highlight);
      const colorAbove = getLandingColorAbove(props, lane, color);
      // A span merges into this lane's line at the row's center: above that point the line is still
      // the one that came down the lane, in its own color (e.g. gray, not the merged-in branch's)
      if (colorAbove !== undefined && y1 < height / 2 && y2 > height / 2) {
        segments.push({ x, y1, y2: height / 2, color: colorAbove }, { x, y1: height / 2, y2, color });
        return;
      }
      segments.push({ x, y1, y2, color });
    });
    return segments;
  }
  // Pseudo rows (no `graph`): draw the borrowed lanes as plain straight lines, full height — there is
  // no bend/arrival to account for since these are never a bend's actual target, only lines "in
  // transit" past a row that isn't part of the layout.
  const hidden = getSpans(props).hiddenLanes;
  for (const entry of props.passThrough ?? []) {
    if (!hidden.includes(entry.lane)) {
      segments.push({ x: laneX(entry.lane, props.style), y1: 0, y2: height, color: colorFor(entry.color, entry.isRelative) });
    }
  }
  return segments;
}

/**
 * One `<path>` per color, each segment a `M x y1 V y2` subpath. Pixel-identical to one `<line>` per
 * segment (same 2px butt-capped stroke; lanes never overlap since each has its own x), with a
 * handful of elements per row instead of one per lane.
 */
function renderSegments(segments: readonly LaneSegment[]): readonly ReactElement[] {
  const byColor = new Map<string, string[]>();
  for (const segment of segments) {
    let parts = byColor.get(segment.color);
    if (parts === undefined) {
      parts = [];
      byColor.set(segment.color, parts);
    }
    parts.push(`M ${segment.x} ${segment.y1} V ${segment.y2}`);
  }
  return [...byColor].map(([color, parts]) => <path key={`pass-${color}`} d={parts.join(" ")} fill="none" style={{ stroke: color }} strokeWidth={2} />);
}

function getSpans(props: GraphCellProps): GraphRowSpans {
  return props.spans ?? NO_ROW_SPANS;
}

/** A span landing in the lane at this row's center starts the line there. */
function getPassThroughStartY(previous: GraphPrevious | undefined, spans: GraphRowSpans, lane: number, height: number): number {
  if (spans.topCutLanes.includes(lane)) {
    return height / 2;
  }
  return getLineStartY(previous, lane, height);
}

/** A span leaving the lane from this row's center ends the line there. */
function getPassThroughEndY(spans: GraphRowSpans, lane: number, height: number): number {
  if (spans.bottomCutLanes.includes(lane)) {
    return height / 2;
  }
  return height;
}

function getLineStartY(previous: GraphPrevious | undefined, lane: number, height: number): number {
  // Only a lane that the bend itself opens starts where the curve lands; a lane already carrying a
  // line from above must stay full height, or a gap shows between the rows (the arriving half-curve
  // starts between the two lanes, so it never covers this lane's top half)
  if (isBendOnly(previous, lane) && !hasStraightFromAbove(previous, lane)) {
    return height / 2;
  }
  return 0;
}

/**
 * Whether a line runs straight down into `lane` from the row above: a lane passing through that row,
 * or that row's own node continuing straight to a first parent in the same lane. Unknown (no commit
 * row above, e.g. the top of the list or the pseudo rows) counts as yes, so a line is never cut.
 */
function hasStraightFromAbove(previous: GraphPrevious | undefined, lane: number): boolean {
  if (previous === undefined) {
    return true;
  }
  const above = previous.graph;
  return above.passThroughLanes.includes(lane) || (above.lane === lane && above.parentLanes.includes(lane));
}

function getPassThroughColor(graph: GraphRow, index: number, highlight: GraphRowHighlight | undefined): string {
  return colorFor(graph.passThroughColors[index] ?? 0, isPassThroughRelative(highlight, index));
}

/**
 * When a span curve lands in `lane` at this row's center, the color the lane's line had just above
 * (the row above's pass-through of that lane), if it differs from `color`; `undefined` otherwise,
 * so the line is drawn whole as usual.
 */
function getLandingColorAbove(props: GraphCellProps, lane: number, color: string): string | undefined {
  // Only a span that started in an earlier row ends here (`toOffset` 0) in this lane
  const isLanding = (props.spanSlices ?? []).some((slice) => slice.toLane === lane && slice.toOffset === 0 && slice.fromOffset < 0);
  const above = props.previous;
  if (!isLanding || above === undefined) {
    return undefined;
  }
  const index = above.graph.passThroughLanes.indexOf(lane);
  if (index === -1) {
    return undefined;
  }
  const colorAbove = getPassThroughColor(above.graph, index, above.highlight);
  if (colorAbove === color) {
    return undefined;
  }
  return colorAbove;
}

function renderIncoming(props: GraphCellProps, ownX: number, centerY: number, ownColor: number): ReactElement | undefined {
  // A lane that the row above only opened with a bend (e.g. a merge's new lane for its second
  // parent) has nothing coming straight down it: the arriving curve alone ends on the node, and a
  // straight stub from the top would stick out past it
  // A span landing on the node brings the line itself (`topCutLanes`)
  const hasIncoming = props.graph !== undefined && !props.graph.isBranchTip && hasStraightFromAbove(props.previous, props.graph.lane) && !getSpans(props).topCutLanes.includes(props.graph.lane);
  if (!hasIncoming && !props.forceIncoming) {
    return undefined;
  }
  // Unlike a pass-through lane (`isBendOnly`), this row's own node is never suppressed here even when
  // a sibling's edge is ALSO bending into it (renderArrivals draws that curve separately): a commit
  // that is the parent of two children needs both edges visible — this straight line for whichever
  // child continues straight down from directly above in this same lane, and the sibling's curve for
  // the one that had to change lanes. A real fork point, not a lane merely in transit.
  return <line x1={ownX} y1={0} x2={ownX} y2={centerY} style={{ stroke: colorFor(ownColor, isPartRelative(props.highlight, "incoming")) }} strokeWidth={2} />;
}

function renderOutgoing(props: GraphCellProps, ownX: number, centerY: number, ownColor: number, height: number): readonly ReactElement[] {
  if (props.graph === undefined) {
    const targetX = laneX(props.forcedOutgoingLane ?? getLane(props), props.style);
    return renderForcedOutgoing(props.forceOutgoing, ownX, targetX, centerY, ownColor, height, props.style);
  }
  return props.graph.parentLanes.map((parentLane, index) => {
    const parentX = laneX(parentLane, props.style);
    // Each edge has its own branch color; it is dimmed with the commit it leaves
    const color = colorFor(props.graph?.parentColors[index] ?? ownColor, isPartRelative(props.highlight, "node"));
    // Lane changes of the commit above the pseudo rows are drawn by `renderBridges` instead
    if (props.holdBends === true && parentLane !== props.graph?.lane) {
      return undefined;
    }
    // A wide lane change spread over several rows is drawn by `renderSpanSlices` instead
    if (getSpans(props).heldEdges.includes(index)) {
      return undefined;
    }
    return <path key={`out-${index}`} d={getOutgoingPath(ownX, parentX, centerY, height)} fill="none" style={{ stroke: color }} strokeWidth={2} />;
  }).filter((element) => element !== undefined);
}

/**
 * This row's slice of each bridge curve: the whole curve is laid out in this row's coordinates (its
 * start `offset` rows up, its end `span - offset` rows down) and clipped to the row box by a nested
 * SVG, so the slices drawn by consecutive rows join into one stroke. Clip box overlaps half a pixel
 * into the neighbors so anti-aliasing leaves no hairline seam.
 */
function renderBridges(props: GraphCellProps, centerY: number, height: number): ReactElement | undefined {
  const bridges = props.bridges ?? [];
  if (bridges.length === 0) {
    return undefined;
  }
  return (
    <svg x={0} y={-0.5} width={props.width} height={height + 1} viewBox={`0 -0.5 ${props.width} ${height + 1}`} overflow="hidden">
      {bridges.map((bridge, index) => (
        <path key={`bridge-${index}`} d={getBridgePath(bridge, props.style, centerY, height)} fill="none" style={{ stroke: colorFor(bridge.color, bridge.isRelative) }} strokeWidth={2} />
      ))}
    </svg>
  );
}

/** This row's slice of each span curve, clipped to the row box like `renderBridges`. */
function renderSpanSlices(props: GraphCellProps, centerY: number, height: number): ReactElement | undefined {
  const slices = props.spanSlices ?? [];
  if (slices.length === 0) {
    return undefined;
  }
  return (
    <svg x={0} y={-0.5} width={props.width} height={height + 1} viewBox={`0 -0.5 ${props.width} ${height + 1}`} overflow="hidden">
      {slices.map((slice, index) => (
        <path key={`span-${index}`} d={getSpanPath(slice, props.style, centerY, height)} fill="none" style={{ stroke: colorFor(slice.color, slice.isRelative) }} strokeWidth={2} />
      ))}
    </svg>
  );
}

/**
 * One S-curve over the whole span: vertical tangents at both ends (it leaves and lands like every
 * other edge) and control points halfway down, so the turn is spread evenly over all its rows and
 * never folds into a sharp corner. Must match `computeGraphSpans`' clearance sampling.
 */
function getSpanPath(slice: GraphSpanSlice, style: GraphStyle, centerY: number, height: number): string {
  const fromX = laneX(slice.fromLane, style);
  const toX = laneX(slice.toLane, style);
  const startY = centerY + slice.fromOffset * height;
  const endY = centerY + slice.toOffset * height;
  const midY = (startY + endY) / 2;
  return `M ${fromX} ${startY} C ${fromX} ${midY}, ${toX} ${midY}, ${toX} ${endY}`;
}

/**
 * From the source node to the target lane's row center: straight down the source lane, then one
 * S-curve into the target (the original's style — a child runs down its own lane and bends into its
 * parent's node). The bend takes about one row per row-height of horizontal distance, so a short hop
 * bends only in the last row (clear of the pseudo dots next to HEAD) while a jump across many lanes
 * spreads over the whole span instead of flattening into a near-horizontal stroke. Tangents stay
 * vertical at both ends — the same S-curve `getSpanPath` draws for wide lane changes elsewhere, so a
 * long bridge doesn't read as a straight diagonal next to its curved neighbors.
 */
function getBridgePath(bridge: GraphBridge, style: GraphStyle, centerY: number, height: number): string {
  const fromX = laneX(bridge.fromLane, style);
  const toX = laneX(bridge.toLane, style);
  const startY = centerY - bridge.offset * height;
  const endY = startY + bridge.span * height;
  const dx = toX - fromX;
  const bendRows = Math.min(bridge.span, Math.max(1, Math.ceil(Math.abs(dx) / height)));
  const bendY = endY - bendRows * height;
  const bendHeight = endY - bendY;
  const midY = bendY + bendHeight / 2;
  return `M ${fromX} ${startY} L ${fromX} ${bendY} C ${fromX} ${midY}, ${toX} ${midY}, ${toX} ${endY}`;
}

/**
 * How far a control point's X should slide from a purely vertical tangent (0 = leave/arrive at the
 * dot going straight up/down, the original behavior) toward the curve's horizontal midpoint (up to
 * 0.5 = a fully diagonal tangent) as the lane change spans many more lanes than the row is tall.
 *
 * A pure vertical tangent only looks smooth when the lane shift is modest relative to the row's
 * height (the common case: adjacent or near-adjacent lanes) — that's the flowing S-curve this repo
 * already had. When many branches are open at once, a bend can jump across dozens of lanes within
 * the same single row of vertical room; forcing a vertical tangent there makes the curve run almost
 * flat for most of its width and then snap sharply vertical right at the very end, next to the dot
 * (the "long diagonal with a sharp hook" look). Sliding the tangent toward the midpoint for wide
 * bends trades a little of that leave/arrive verticality for a gentler, more even diagonal — no
 * discontinuity at ratio = 1, and it never fully collapses to a straight line (always keeps some
 * curvature into/out of the dot).
 */
function tangentSlide(dxFull: number, height: number): number {
  const ratio = Math.abs(dxFull) / height;
  if (ratio <= 1) {
    return 0;
  }
  return 0.5 * (1 - 1 / ratio);
}

/**
 * Bottom half of an edge's S-curve. The whole curve is one cubic Bézier from this dot (ownX, centerY)
 * to the parent's lane one row further down (parentX, centerY + height); the vertical placement of
 * both control points stays at the row's bottom edge (the same as ever, see `tangentSlide`'s doc),
 * only their X slides for wide lane shifts — so the split point (de Casteljau, t = 0.5) is always
 * exactly the same (midX, height) regardless of the slide, and the two rows' halves never lose their
 * shared seam. The next row draws the other half (`getArrivalPath`).
 */
function getOutgoingPath(ownX: number, parentX: number, centerY: number, height: number): string {
  if (ownX === parentX) {
    return `M ${ownX} ${centerY} L ${ownX} ${height}`;
  }
  const dxFull = parentX - ownX;
  const slide = tangentSlide(dxFull, height);
  const midX = (ownX + parentX) / 2;
  const cp1X = ownX + (dxFull * slide) / 2;
  const cp2X = (3 * ownX + parentX) / 4 + (dxFull * slide) / 4;
  return `M ${ownX} ${centerY} C ${cp1X} ${centerY + height / 4}, ${cp2X} ${centerY + (3 * height) / 8}, ${midX} ${height}`;
}

/** Top half of the same S-curve, in this (next) row's coordinates: from its top edge down to the parent's dot or lane at the row's center. */
function getArrivalPath(fromX: number, parentX: number, centerY: number, height: number): string {
  const dxFull = parentX - fromX;
  const slide = tangentSlide(dxFull, height);
  const midX = (fromX + parentX) / 2;
  const cp1X = (fromX + 3 * parentX) / 4 - (dxFull * slide) / 4;
  const cp2X = parentX - (dxFull * slide) / 2;
  return `M ${midX} 0 C ${cp1X} ${centerY / 4}, ${cp2X} ${centerY / 2}, ${parentX} ${centerY}`;
}

/**
 * The arrival half toward `parentLane`, unless that lane ends at this very row by joining the node
 * (`GraphRow.joinLanes`): then the curve leaves the seam exactly like the normal arrival (same
 * position and tangent, so the row above's half still meets it) but lands on the node instead of in
 * the lane that is closing — otherwise it would end in empty space beside the node.
 */
function getArrivalOrJoinPath(props: GraphCellProps, fromX: number, parentLane: number, centerY: number, height: number): string {
  const parentX = laneX(parentLane, props.style);
  const graph = props.graph;
  if (graph === undefined || !graph.joinLanes.includes(parentLane)) {
    return getArrivalPath(fromX, parentX, centerY, height);
  }
  const ownX = laneX(graph.lane, props.style);
  const dxFull = parentX - fromX;
  const midX = (fromX + parentX) / 2;
  const cp1X = (fromX + 3 * parentX) / 4 - (dxFull * tangentSlide(dxFull, height)) / 4;
  return `M ${midX} 0 C ${cp1X} ${centerY / 4}, ${ownX} ${centerY / 2}, ${ownX} ${centerY}`;
}

/** Second halves of the bending edges of the row above. */
function renderArrivals(props: GraphCellProps, centerY: number, height: number): readonly ReactElement[] {
  // Pseudo rows ("Uncommitted changes"/"Staged changes") never receive an arrival: bends of the real
  // commit row directly above them are drawn as `bridges` down to HEAD's row instead.
  if (props.graph === undefined) {
    return [];
  }
  const previous = props.previous;
  if (previous === undefined) {
    return [];
  }
  const fromX = laneX(previous.graph.lane, props.style);
  const isRelative = isPartRelative(previous.highlight, "node");
  return previous.graph.parentLanes.flatMap((parentLane, index) => {
    if (!isBend(previous, parentLane) || getSpans(props).heldArrivals.includes(index)) {
      return [];
    }
    const color = colorFor(previous.graph.parentColors[index] ?? previous.graph.nodeColor, isRelative);
    const d = getArrivalOrJoinPath(props, fromX, parentLane, centerY, height);
    return [<path key={`in-${index}`} d={d} fill="none" style={{ stroke: color }} strokeWidth={2} />];
  });
}

/**
 * Lines that ran straight down beside the active line and end at this commit (`GraphRow.joinLanes`):
 * each bends from its lane at the row's top edge into this node, so a branch forking from the active
 * line visibly starts at its fork commit instead of merging into the line rows earlier.
 */
function renderJoins(props: GraphCellProps, ownX: number, centerY: number): readonly ReactElement[] {
  const graph = props.graph;
  if (graph === undefined) {
    return [];
  }
  return graph.joinLanes.flatMap((lane, index) => {
    // A lane the row above only just bent into has no line at this row's top: its arrival curve
    // already lands on the node (`getArrivalOrJoinPath`). A span may carry the join from higher up.
    if (!isJoinFromAbove(props, lane) || getSpans(props).heldJoins.includes(lane)) {
      return [];
    }
    const fromX = laneX(lane, props.style);
    // Vertical tangents at both ends: continues the straight line above, lands on the node like an arrival
    const d = `M ${fromX} 0 C ${fromX} ${centerY * 0.6}, ${ownX} ${centerY * 0.4}, ${ownX} ${centerY}`;
    const color = colorFor(graph.joinColors[index] ?? 0, isJoinRelative(props.highlight, index));
    return [<path key={`join-${lane}`} d={d} fill="none" style={{ stroke: color }} strokeWidth={2} />];
  });
}

function isJoinFromAbove(props: GraphCellProps, lane: number): boolean {
  if (props.joinLanesFromAbove !== undefined) {
    return props.joinLanesFromAbove.includes(lane);
  }
  return hasStraightFromAbove(props.previous, lane);
}

function renderForcedOutgoing(force: boolean, ownX: number, targetX: number, centerY: number, ownColor: number, height: number, style: GraphStyle): readonly ReactElement[] {
  if (!force) {
    return [];
  }
  // The design draws the line under the uncommitted node solid; the original dashes it. Toward a
  // different lane (the last pseudo row beside HEAD) it is the first half of the same S-curve every
  // lane change uses, so the HEAD row's `renderForcedArrival` continues it seamlessly.
  return [<path key="forced" d={getOutgoingPath(ownX, targetX, centerY, height)} fill="none" style={{ stroke: getLaneColor(ownColor) }} strokeWidth={2} strokeDasharray={getForcedDash(style)} />];
}

/** Second half of the pseudo connector's curve, landing on HEAD's node (see `GraphCellProps.forcedArrivalLane`). */
function renderForcedArrival(props: GraphCellProps, ownX: number, centerY: number, ownColor: number): ReactElement | undefined {
  if (props.forcedArrivalLane === undefined) {
    return undefined;
  }
  const d = getArrivalPath(laneX(props.forcedArrivalLane, props.style), ownX, centerY, props.rowHeight);
  return <path d={d} fill="none" style={{ stroke: getLaneColor(ownColor) }} strokeWidth={2} strokeDasharray={getForcedDash(props.style)} />;
}

function getForcedDash(style: GraphStyle): string | undefined {
  if (style === "mac") {
    return undefined;
  }
  return "3 2";
}

/** The node's side length; the original draws a `NodeDimension` square or circle. */
const NODE_SIZE = DOT_RADIUS * 2;

function renderNode(props: GraphCellProps, ownX: number, centerY: number, ownColor: number): ReactElement {
  const color = colorFor(ownColor, isPartRelative(props.highlight, "node"));
  if (props.style === "mac") {
    return renderMacNode(props, ownX, centerY, color);
  }
  if (props.kind === "commit") {
    return (
      <g>
        {renderHeadOutline(props, ownX, centerY)}
        {renderShape(props.hasRefs, ownX, centerY, { fill: color, stroke: getNodeStroke(props.isSelected), strokeWidth: 1.5 })}
      </g>
    );
  }
  // Uncommitted work: hollow (working tree) or half-filled (index) so it never reads as a commit.
  return renderShape(false, ownX, centerY, { fill: getUncommittedFill(props.kind, color), stroke: color, strokeWidth: 1.5 });
}

/** Design nodes: a filled circle; the checked-out commit is larger with a halo; uncommitted rows are dashed circles. */
function renderMacNode(props: GraphCellProps, x: number, y: number, color: string): ReactElement {
  if (props.kind !== "commit") {
    // The index (staged) row is a solid dot, the working tree a hollow dashed one
    return <circle cx={x} cy={y} r={DOT_RADIUS} style={{ fill: getMacUncommittedFill(props.kind, color), stroke: color, strokeWidth: 2 }} strokeDasharray={getMacUncommittedDash(props.kind)} />;
  }
  // Only the checked-out commit (not merges) gets the larger, haloed treatment
  if (!props.isHead) {
    return renderMacShape(props.hasRefs, x, y, DOT_RADIUS, { fill: color });
  }
  return renderMacShape(props.hasRefs, x, y, MAC_HEAD_RADIUS, { fill: color, stroke: "var(--c-content, #ffffff)", strokeWidth: 1.6 });
}

/** A commit carrying a branch or tag is a rounded square, as in the original (`renderShape` below); anything else stays the design's circle. */
function renderMacShape(hasRefs: boolean, x: number, y: number, radius: number, style: ShapeStyle | { readonly fill: string }): ReactElement {
  if (hasRefs) {
    const size = radius * 2;
    return <rect x={x - radius} y={y - radius} width={size} height={size} rx={radius / 2.5} style={style} />;
  }
  return <circle cx={x} cy={y} r={radius} style={style} />;
}

function getMacUncommittedFill(kind: GraphNodeKind, color: string): string {
  if (kind === "index") {
    return color;
  }
  return "var(--c-window, #f6f8fa)";
}

function getMacUncommittedDash(kind: GraphNodeKind): string | undefined {
  if (kind === "index") {
    return undefined;
  }
  return "1.6 2";
}

interface ShapeStyle {
  readonly fill: string;
  readonly stroke: string;
  readonly strokeWidth: number;
}

/** A commit with a branch or tag is a square, any other a circle (the original's `GraphRenderer`). */
function renderShape(isSquare: boolean, x: number, y: number, style: ShapeStyle): ReactElement {
  if (isSquare) {
    return <rect x={x - DOT_RADIUS} y={y - DOT_RADIUS} width={NODE_SIZE} height={NODE_SIZE} style={style} />;
  }
  return <circle cx={x} cy={y} r={DOT_RADIUS} style={style} />;
}

/** The checked-out commit gets a 2px outline in the text color, one pixel outside its node. */
function renderHeadOutline(props: GraphCellProps, x: number, y: number): ReactElement | undefined {
  if (!props.isHead) {
    return undefined;
  }
  const outline = DOT_RADIUS + 1;
  const style = { fill: "none", stroke: "var(--gitext-foreground, #000000)", strokeWidth: 2 };
  if (props.hasRefs) {
    return <rect x={x - outline} y={y - outline} width={outline * 2} height={outline * 2} style={style} />;
  }
  return <circle cx={x} cy={y} r={outline} style={style} />;
}

function getNodeStroke(isSelected: boolean): string {
  if (isSelected) {
    return "#ffffff";
  }
  return "transparent";
}

function getUncommittedFill(kind: GraphNodeKind, color: string): string {
  if (kind === "index") {
    return color;
  }
  return "transparent";
}
