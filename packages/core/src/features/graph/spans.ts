/**
 * Spreads wide lane changes over several rows.
 *
 * `layoutRevisionGraph` changes lanes in a single row: an edge leaves its commit and reaches the
 * target lane one row further down, and a line joining a commit from beside it (`GraphRow.joinLanes`)
 * bends into the node within that row. When the target is many lanes away that squeezes the whole
 * horizontal distance into one row height — a nearly flat stroke with sharp corners where it meets
 * the vertical lines. This pass lets such a lane change take about one row per `maxLanesPerRow` lanes
 * instead, so it can be drawn as one smooth S-curve from its start to its end (the way the original
 * Git Extensions spreads long diagonals), while short hops keep their single-row bend untouched.
 *
 * A span only takes rows it can have to itself: it stops before any row where its target lane is
 * busy (the parent's node, another line arriving in that lane, a join) and shortens until it passes
 * clear of every node on its way. The renderer may insert rows of its own (the uncommitted pseudo
 * rows above HEAD, `GraphSpanOptions.gap`); spans cross them like any row, measured in drawn rows.
 */
import type { GraphRow } from "./layout.js";

export interface GraphSpan {
  /** `edge`: an edge of the commit at `fromRow`. `join`: a line ending at the commit at `toRow` (one of its `joinLanes`). */
  readonly kind: "edge" | "join";
  readonly fromRow: number;
  readonly fromLane: number;
  readonly toRow: number;
  readonly toLane: number;
  /** Drawn row positions of the start and end (row index, plus the gap rows above it; see `GraphSpanOptions.gap`). */
  readonly fromY: number;
  readonly toY: number;
  /** Color slot of the line. */
  readonly color: number;
  /** `edge`: index in `rows[fromRow].parentLanes`. `join`: index in `rows[toRow].joinLanes`. */
  readonly index: number;
}

/** What one row must draw differently because of the spans crossing it. */
export interface GraphRowSpans {
  /** Spans that cross this row (`fromRow <= row <= toRow`); the row draws its slice of each. */
  readonly spans: readonly GraphSpan[];
  /** This row's own edges (indexes into `parentLanes`) drawn by a span instead of the one-row bend. */
  readonly heldEdges: readonly number[];
  /** Edges of the row above (indexes into its `parentLanes`) whose arrival half is drawn by a span. */
  readonly heldArrivals: readonly number[];
  /** `joinLanes` of this row drawn by a span instead of the in-row join curve. */
  readonly heldJoins: readonly number[];
  /** Lanes with no vertical line at all in this row: a span is carrying the line across instead. */
  readonly hiddenLanes: readonly number[];
  /** Lanes whose vertical line starts at the row's center (a span lands there). */
  readonly topCutLanes: readonly number[];
  /** Lanes whose vertical line stops at the row's center (a span leaves from there). */
  readonly bottomCutLanes: readonly number[];
}

export interface GraphSpanOptions {
  /** Lanes a curve may cross per row; lane changes this short or shorter stay single-row bends. */
  readonly maxLanesPerRow?: number;
  /**
   * Extra rows the renderer draws right above `beforeRow` (the uncommitted pseudo rows, whose dots
   * sit in `lane`). Edges of the row just above them are left to the renderer, which bridges that seam.
   */
  readonly gap?: GraphSpanGap | undefined;
}

export interface GraphSpanGap {
  readonly beforeRow: number;
  readonly rows: number;
  readonly lane: number;
}

export interface GraphSpanLayout {
  /** Per layout row. */
  readonly rows: readonly GraphRowSpans[];
  /** For each of the gap's rows (only `spans` and `hiddenLanes` apply there). */
  readonly gap: GraphRowSpans;
}

export const DEFAULT_MAX_LANES_PER_ROW = 2;

export const NO_ROW_SPANS: GraphRowSpans = { spans: [], heldEdges: [], heldArrivals: [], heldJoins: [], hiddenLanes: [], topCutLanes: [], bottomCutLanes: [] };

interface MutableRowSpans {
  spans: GraphSpan[];
  heldEdges: number[];
  heldArrivals: number[];
  heldJoins: number[];
  hiddenLanes: number[];
  topCutLanes: number[];
  bottomCutLanes: number[];
}

// A span passing closer than this (in lanes) to a node would look like it belongs to it
const NODE_CLEARANCE = 0.7;
// How far above/below a node's center (in rows) the clearance is checked: roughly the dot's size
const NODE_REACH = 0.35;
const CURVE_SAMPLES = 48;

export function computeGraphSpans(rows: readonly GraphRow[], options: GraphSpanOptions = {}): GraphSpanLayout {
  const maxLanesPerRow = options.maxLanesPerRow ?? DEFAULT_MAX_LANES_PER_ROW;
  const gap = options.gap;
  const yOf = (row: number): number => row + (gap !== undefined && row >= gap.beforeRow ? gap.rows : 0);
  const crossesGap = (fromRow: number, toRow: number): boolean => gap !== undefined && fromRow < gap.beforeRow && toRow >= gap.beforeRow;
  const gapEntry: MutableRowSpans = { spans: [], heldEdges: [], heldArrivals: [], heldJoins: [], hiddenLanes: [], topCutLanes: [], bottomCutLanes: [] };
  const context: BlockContext = { rows, yOf, gap };
  const perRow: (MutableRowSpans | undefined)[] = rows.map(() => undefined);
  const at = (row: number): MutableRowSpans => {
    let entry = perRow[row];
    if (entry === undefined) {
      entry = { spans: [], heldEdges: [], heldArrivals: [], heldJoins: [], hiddenLanes: [], topCutLanes: [], bottomCutLanes: [] };
      perRow[row] = entry;
    }
    return entry;
  };
  const addSpan = (span: GraphSpan): void => {
    for (let row = span.fromRow; row <= span.toRow; row += 1) {
      at(row).spans.push(span);
    }
    if (crossesGap(span.fromRow, span.toRow)) {
      gapEntry.spans.push(span);
    }
  };
  // Rows strictly between `fromRow` and `toRow` (the gap included) where `lane` has no line of its own
  const hideBetween = (fromRow: number, toRow: number, lane: number): void => {
    for (let between = fromRow + 1; between < toRow; between += 1) {
      at(between).hiddenLanes.push(lane);
    }
    if (crossesGap(fromRow, toRow)) {
      gapEntry.hiddenLanes.push(lane);
    }
  };
  // Edge spans by source row and target lane, so a join can start where such a span lands
  const edgeSpanEnds = new Map<string, number>();

  rows.forEach((row, fromRow) => {
    row.parentLanes.forEach((toLane, index) => {
      const distance = Math.abs(toLane - row.lane);
      // Short hops keep the single-row bend
      if (distance <= maxLanesPerRow) {
        return;
      }
      // The row right above the gap: the renderer bridges its lane changes across the gap itself
      if (gap !== undefined && fromRow === gap.beforeRow - 1) {
        return;
      }
      const opensLane = !row.passThroughLanes.includes(toLane);
      const desired = Math.ceil(distance / maxLanesPerRow);
      const lastRow = lastEdgeRow(rows, fromRow, toLane, opensLane);
      let toRow = fromRow + 1;
      while (toRow < lastRow && yOf(toRow) - yOf(fromRow) < desired) {
        toRow += 1;
      }
      while (toRow > fromRow + 1 && isBlocked(context, fromRow, row.lane, toRow, toLane)) {
        toRow -= 1;
      }
      if (toRow <= fromRow + 1) {
        return;
      }
      addSpan({ kind: "edge", fromRow, fromLane: row.lane, toRow, toLane, fromY: yOf(fromRow), toY: yOf(toRow), color: row.parentColors[index] ?? row.nodeColor, index });
      edgeSpanEnds.set(`${fromRow}:${toLane}`, toRow);
      at(fromRow).heldEdges.push(index);
      at(fromRow + 1).heldArrivals.push(index);
      // A lane this edge opens has nothing in it until the curve gets there
      if (opensLane) {
        hideBetween(fromRow, toRow, toLane);
        at(toRow).topCutLanes.push(toLane);
      }
    });
  });

  rows.forEach((row, toRow) => {
    row.joinLanes.forEach((fromLane, index) => {
      const distance = Math.abs(fromLane - row.lane);
      const earliest = firstJoinRow(rows, toRow, fromLane, edgeSpanEnds);
      const desired = Math.max(1, Math.ceil(distance / maxLanesPerRow));
      // Nothing to spread over (e.g. the line only arrived in this lane at this row): keep the in-row join
      if (earliest >= toRow) {
        return;
      }
      let fromRow = toRow - 1;
      while (fromRow > earliest && yOf(toRow) - yOf(fromRow) < desired) {
        fromRow -= 1;
      }
      while (fromRow < toRow - 1 && isBlocked(context, fromRow, fromLane, toRow, row.lane)) {
        fromRow += 1;
      }
      addSpan({ kind: "join", fromRow, fromLane, toRow, toLane: row.lane, fromY: yOf(fromRow), toY: yOf(toRow), color: row.joinColors[index] ?? row.nodeColor, index });
      at(toRow).heldJoins.push(fromLane);
      hideBetween(fromRow, toRow, fromLane);
      const start = rows[fromRow];
      // Starting at the lane's own commit: its straight edge down that lane is the span now
      if (start !== undefined && start.lane === fromLane) {
        start.parentLanes.forEach((lane, edge) => {
          if (lane === fromLane) {
            at(fromRow).heldEdges.push(edge);
          }
        });
      } else {
        at(fromRow).bottomCutLanes.push(fromLane);
      }
    });
  });

  return { rows: perRow.map((entry) => entry ?? NO_ROW_SPANS), gap: gapEntry };
}

interface BlockContext {
  readonly rows: readonly GraphRow[];
  readonly yOf: (row: number) => number;
  readonly gap: GraphSpanGap | undefined;
}

/**
 * The last row an edge from `fromRow` into `lane` may end at: the parent's own node in that lane,
 * the row before the lane closes by joining a commit beside it, and — for a lane the edge opens —
 * the row where another edge arrives in it (from there on the lane has a line of its own).
 */
function lastEdgeRow(rows: readonly GraphRow[], fromRow: number, lane: number, opensLane: boolean): number {
  for (let row = fromRow + 1; row < rows.length; row += 1) {
    const current = rows[row];
    if (current === undefined) {
      break;
    }
    if (current.lane === lane) {
      return row;
    }
    if (current.joinLanes.includes(lane)) {
      return row - 1;
    }
    if (opensLane && current.parentLanes.includes(lane)) {
      return row + 1;
    }
  }
  return rows.length - 1;
}

/**
 * The earliest row a join into the commit at `toRow` may start from along `lane`: the lane's own
 * commit, or the row where its line arrived (where an edge span into it lands) — above that the
 * lane carries other lines, or none.
 */
function firstJoinRow(rows: readonly GraphRow[], toRow: number, lane: number, edgeSpanEnds: ReadonlyMap<string, number>): number {
  for (let row = toRow - 1; row >= 0; row -= 1) {
    const current = rows[row];
    if (current === undefined || current.lane === lane) {
      return row;
    }
    // This row's own edge opened the lane: its line starts where that edge lands
    if (!current.passThroughLanes.includes(lane)) {
      return edgeSpanEnds.get(`${row}:${lane}`) ?? row + 1;
    }
    // Another edge joined the lane from the row above: start no earlier than it lands
    const above = rows[row - 1];
    if (above !== undefined && above.lane !== lane && above.parentLanes.includes(lane)) {
      return Math.max(row, edgeSpanEnds.get(`${row - 1}:${lane}`) ?? row);
    }
  }
  return 0;
}

/** Whether the curve from (`fromLane`, `fromRow`) to (`toLane`, `toRow`) would pass too close to a node in between. */
function isBlocked(context: BlockContext, fromRow: number, fromLane: number, toRow: number, toLane: number): boolean {
  const { rows, yOf, gap } = context;
  const startY = yOf(fromRow);
  const height = yOf(toRow) - startY;
  // Lane of the node drawn at each row offset along the curve (`undefined`: none to keep clear of).
  // Every drawn row sits at its own whole offset, so one slot per offset holds all of them.
  const nodeLanes: (number | undefined)[] = new Array<number | undefined>(height + 1);
  for (let row = fromRow + 1; row < toRow; row += 1) {
    nodeLanes[yOf(row) - startY] = rows[row]?.lane;
  }
  // The gap's own dots, when the curve crosses it
  if (gap !== undefined && fromRow < gap.beforeRow && toRow >= gap.beforeRow) {
    for (let offset = 0; offset < gap.rows; offset += 1) {
      nodeLanes[gap.beforeRow + offset - startY] = gap.lane;
    }
  }
  // The end row's own node is the target when it sits in `toLane`; any other node there is in the way
  const end = rows[toRow]?.lane;
  if (end !== toLane) {
    nodeLanes[height] = end;
  }
  return isNearAnyNode(fromLane, toLane, height, nodeLanes);
}

/**
 * Whether a sample of the curve comes within the clearance of a node. A sample can only be within
 * `NODE_REACH` (< half a row) of the one row offset nearest to it, so each sample is checked against
 * that row's node alone instead of against every row in between (this check runs for every candidate
 * length of every wide lane change, which made it most of the time spent laying out a long history).
 */
function isNearAnyNode(fromLane: number, toLane: number, height: number, nodeLanes: readonly (number | undefined)[]): boolean {
  const ys = getCurveYs(height);
  for (let step = 0; step <= CURVE_SAMPLES; step += 1) {
    const y = ys[step] as number;
    const offset = Math.round(y);
    // Between two rows: too far from either node
    if (Math.abs(y - offset) > NODE_REACH) {
      continue;
    }
    const lane = nodeLanes[offset];
    if (lane === undefined) {
      continue;
    }
    const x = fromLane + (toLane - fromLane) * (CURVE_EASE[step] as number);
    if (Math.abs(x - lane) < NODE_CLEARANCE) {
      return true;
    }
  }
  return false;
}

/**
 * The curve's samples, split into what depends on its shape alone: a cubic Bézier with vertical
 * tangents at both ends and its control points halfway down — the exact shape the renderer draws. At
 * sample `t` the lane is `fromLane + (toLane - fromLane) * CURVE_EASE[t]` and the row offset is
 * `getCurveYs(rows)[t]`; both use the same arithmetic as when they were computed per point, so the
 * clearance decisions (and with them the spans) are bit-for-bit the same.
 */
const CURVE_EASE: readonly number[] = Array.from({ length: CURVE_SAMPLES + 1 }, (_, step) => {
  const t = step / CURVE_SAMPLES;
  const u = 1 - t;
  return 3 * u * t * t + t * t * t;
});

/** Row offsets of the samples of a curve `rows` rows tall, by height (a handful of heights ever occur). */
const curveYsByHeight = new Map<number, readonly number[]>();

function getCurveYs(rows: number): readonly number[] {
  let ys = curveYsByHeight.get(rows);
  if (ys === undefined) {
    ys = Array.from({ length: CURVE_SAMPLES + 1 }, (_, step) => {
      const t = step / CURVE_SAMPLES;
      const u = 1 - t;
      return 3 * u * u * t * (rows / 2) + 3 * u * t * t * (rows / 2) + t * t * t * rows;
    });
    curveYsByHeight.set(rows, ys);
  }
  return ys;
}
