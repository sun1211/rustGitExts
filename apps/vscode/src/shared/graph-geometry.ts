/**
 * Pure geometry for the graph column, reproducing the design's cell: a 40×30 viewBox stretched to
 * the row (`preserveAspectRatio="none"`), lane 0 at x=14 and 14px between lanes. Kept free of React
 * so the exact coordinates are unit-tested.
 */
import type { GraphRowModel } from "./service-contract.js";

export const GRAPH_LANE_X0 = 14;
export const GRAPH_LANE_STEP = 14;
export const GRAPH_ROW_HEIGHT = 30;
export const GRAPH_MID_Y = 15;
/** Width of the design's graph column; widened when more lanes are in use. */
export const GRAPH_MIN_WIDTH = 40;

export function laneX(lane: number): number {
  return GRAPH_LANE_X0 + lane * GRAPH_LANE_STEP;
}

/** Space right of the last lane (the design's 40px column holds two lanes: 28 + 12). */
const GRAPH_RIGHT_MARGIN = 12;

/** Column width: the design's 40px, or room for `maxLanes` lanes plus the right margin. */
export function graphWidth(maxLanes: number): number {
  return Math.max(GRAPH_MIN_WIDTH, laneX(Math.max(maxLanes, 1) - 1) + GRAPH_RIGHT_MARGIN);
}

export type GraphSegment =
  | {
      readonly kind: "line";
      readonly x1: number;
      readonly y1: number;
      readonly x2: number;
      readonly y2: number;
      readonly color: number;
    }
  | { readonly kind: "curve"; readonly d: string; readonly color: number };

/** Color slots are 0-based in core; the design's tokens are `--lane-1..8`. */
export function laneColorVar(slot: number): string {
  return `var(--lane-${(slot % 8) + 1})`;
}

/**
 * Segments of one row, in draw order (back to front):
 *  - pass-through lanes: a full-height vertical line,
 *  - the incoming edge into the node (from above) unless this row is a branch tip,
 *  - join lanes: a curve from the top of another lane into the node,
 *  - one edge per parent: straight down when the parent stays in the node's lane, otherwise a
 *    curve from the node to the parent's lane at the bottom of the row.
 */
export function graphSegments(row: GraphRowModel): readonly GraphSegment[] {
  const segments: GraphSegment[] = [];
  const nodeX = laneX(row.lane);

  row.passThroughLanes.forEach((lane, index) => {
    const x = laneX(lane);
    segments.push({
      kind: "line",
      x1: x,
      y1: 0,
      x2: x,
      y2: GRAPH_ROW_HEIGHT,
      color: row.passThroughColors[index] ?? 0,
    });
  });

  if (!row.isBranchTip) {
    segments.push({ kind: "line", x1: nodeX, y1: 0, x2: nodeX, y2: GRAPH_MID_Y, color: row.nodeColor });
  }

  row.joinLanes.forEach((lane, index) => {
    const x = laneX(lane);
    segments.push({
      kind: "curve",
      d: `M${x},0 C${x},7.5 ${nodeX},7.5 ${nodeX},${GRAPH_MID_Y}`,
      color: row.joinColors[index] ?? 0,
    });
  });

  row.parentLanes.forEach((lane, index) => {
    const color = row.parentColors[index] ?? row.nodeColor;
    const x = laneX(lane);
    if (x === nodeX) {
      segments.push({ kind: "line", x1: nodeX, y1: GRAPH_MID_Y, x2: nodeX, y2: GRAPH_ROW_HEIGHT, color });
    } else {
      segments.push({
        kind: "curve",
        d: `M${nodeX},${GRAPH_MID_Y} C${nodeX},22.5 ${x},22.5 ${x},${GRAPH_ROW_HEIGHT}`,
        color,
      });
    }
  });

  return segments;
}
