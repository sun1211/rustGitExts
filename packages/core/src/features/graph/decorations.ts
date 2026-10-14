/**
 * Everything the revision grid draws on top of the lane layout, kept up to date incrementally as the
 * history grows: the wide lane changes spread over rows (`computeGraphSpans`), the active-branch
 * highlight (`computeRelatives` + `computeGraphHighlight`), the widest row and each commit's row.
 *
 * Both apps used to recompute all of it over every loaded row whenever the rows changed — on every
 * "load more" page, tens of milliseconds at 50k rows and growing with each page. Rows a new layout
 * keeps (the very same `GraphRow` objects, see `IncrementalGraphLayout`) are not worked out again:
 * only a short stretch before the first changed row is redone, because a span reaches at most a few
 * rows (about one per `maxLanesPerRow` lanes it crosses). The result is always exactly what the full
 * computations give; `incremental.test.ts` checks that row for row.
 */
import type { ObjectId } from "../../domain/primitives.js";
import type { GraphRow } from "./layout.js";
import { copyHighlightState, createHighlightState, highlightRow, type GraphRowHighlight, type HighlightState } from "./relatives.js";
import { computeGraphSpans, DEFAULT_MAX_LANES_PER_ROW, NO_ROW_SPANS, type GraphRowSpans, type GraphSpan, type GraphSpanGap, type GraphSpanLayout } from "./spans.js";

/** What the decorations read of a commit: its id and parents (a `GitRevision` will do). */
export interface GraphCommit {
  readonly objectId: ObjectId;
  readonly parentIds?: readonly ObjectId[] | undefined;
}

export interface GraphDecorationsInput {
  /** The commits of `layout`, row for row. */
  readonly commits: readonly GraphCommit[];
  readonly layout: readonly GraphRow[];
  /** The checked-out commit: it and its ancestors are the highlighted "relatives". */
  readonly headId: ObjectId | undefined;
  /** Work out the highlight at all (the "draw non relatives gray" option). */
  readonly highlight: boolean;
  /** The renderer's own rows above HEAD (see `GraphSpanOptions.gap`). */
  readonly gap?: GraphSpanGap | undefined;
}

export interface GraphDecorations {
  readonly spans: GraphSpanLayout;
  /** Row for row with the layout; `undefined` when not asked for, or HEAD is not loaded (then nothing is dimmed). */
  readonly highlights: readonly GraphRowHighlight[] | undefined;
  /** Lanes the widest row needs: its own lane, every lane it passes, joins or bends to. */
  readonly laneCount: number;
  /** The row of a commit in the layout. Only valid until the next `update`. */
  readonly indexOf: (objectId: string) => number | undefined;
}

/** How often (in rows) the highlight pass saves its state, so an update can resume close to its first changed row. */
const HIGHLIGHT_CHECKPOINT_EVERY = 256;

interface HighlightCheckpoint {
  readonly index: number;
  readonly state: HighlightState;
}

export class IncrementalGraphDecorations {
  private readonly maxLanesPerRow: number;
  private layout: readonly GraphRow[] = [];
  private gap: GraphSpanGap | undefined;
  private spans: GraphSpanLayout = { rows: [], gap: NO_ROW_SPANS };
  /** `laneCountUpTo[i]`: lanes needed by rows `0..i`. */
  private laneCountUpTo: number[] = [];
  private readonly rowOf = new Map<string, number>();
  // ---- highlight ----
  private highlightHead: ObjectId | undefined;
  private highlights: GraphRowHighlight[] | undefined;
  /** How many relative rows (or HEAD itself) made each commit a relative; a commit is one while above 0. */
  private readonly relativeCounts = new Map<ObjectId, number>();
  /** The parents each row made relatives (only rows that are relatives themselves add any). */
  private relativeAdds: (readonly ObjectId[] | undefined)[] = [];
  private checkpoints: HighlightCheckpoint[] = [];
  private isFirst = true;

  constructor(maxLanesPerRow: number = DEFAULT_MAX_LANES_PER_ROW) {
    this.maxLanesPerRow = maxLanesPerRow;
  }

  update(input: GraphDecorationsInput): GraphDecorations {
    const { layout } = input;
    const isSameGapAsBefore = !this.isFirst && isSameGap(this.gap, input.gap);
    // Rows kept from the last update: the same layout row objects in the same places
    const kept = isSameGapAsBefore ? countSameRows(this.layout, layout) : 0;
    this.updateRowIndex(layout, kept);
    this.updateLaneCounts(layout, kept);
    const spansFrom = this.updateSpans(layout, input.gap, kept);
    this.updateHighlights(input, Math.min(kept, spansFrom));
    this.layout = layout;
    this.gap = input.gap;
    this.isFirst = false;
    const rowOf = this.rowOf;
    return {
      spans: this.spans,
      highlights: this.highlights,
      laneCount: this.laneCountUpTo[layout.length - 1] ?? 0,
      indexOf: (objectId) => rowOf.get(objectId),
    };
  }

  private updateRowIndex(layout: readonly GraphRow[], kept: number): void {
    for (let index = kept; index < this.layout.length; index += 1) {
      const id = (this.layout[index] as GraphRow).objectId;
      // Only if no kept row holds it (ids are unique, so this is the dropped row's own entry)
      if (this.rowOf.get(id) === index) {
        this.rowOf.delete(id);
      }
    }
    for (let index = kept; index < layout.length; index += 1) {
      this.rowOf.set((layout[index] as GraphRow).objectId, index);
    }
  }

  private updateLaneCounts(layout: readonly GraphRow[], kept: number): void {
    const counts = this.laneCountUpTo.slice(0, kept);
    let count = counts[kept - 1] ?? 0;
    for (let index = kept; index < layout.length; index += 1) {
      count = Math.max(count, lanesOf(layout[index] as GraphRow));
      counts.push(count);
    }
    this.laneCountUpTo = counts;
  }

  /**
   * Spans of the rows from a little before the first changed row on, laid out again over a window that
   * starts far enough back that every span reaching those rows is inside it. Returns the first row whose
   * spans may have changed (the highlight pass must be redone from there).
   */
  private updateSpans(layout: readonly GraphRow[], gap: GraphSpanGap | undefined, kept: number): number {
    // A span crosses at most this many rows: one per `maxLanesPerRow` lanes, across the widest row
    const reach = Math.ceil((this.laneCountUpTo[layout.length - 1] ?? 0) / this.maxLanesPerRow) + 1;
    // Rows whose spans can involve a changed row, and the rows a window needs before them to see every
    // span (and the start of every line a join follows back) that reaches them
    const from = Math.max(0, kept - (3 * reach + 8));
    const windowStart = from - (2 * reach + 8);
    // The pseudo rows' gap shifts every drawn position below it: only a window wholly below it (and clear
    // of the spans crossing it) is laid out on its own
    const isGapClear = gap === undefined || gap.beforeRow + gap.rows + 2 * reach + 8 < windowStart;
    if (kept === 0 || windowStart <= 0 || !isGapClear) {
      this.spans = computeGraphSpans(layout, { gap, maxLanesPerRow: this.maxLanesPerRow });
      return 0;
    }
    const window = computeGraphSpans(layout.slice(windowStart), { maxLanesPerRow: this.maxLanesPerRow });
    // Window rows and drawn positions back to the whole layout's (every window row sits below the gap)
    const rowShift = windowStart;
    const yShift = windowStart + (gap?.rows ?? 0);
    const moved = new Map<GraphSpan, GraphSpan>();
    const moveSpan = (span: GraphSpan): GraphSpan => {
      let result = moved.get(span);
      if (result === undefined) {
        result = { ...span, fromRow: span.fromRow + rowShift, toRow: span.toRow + rowShift, fromY: span.fromY + yShift, toY: span.toY + yShift };
        moved.set(span, result);
      }
      return result;
    };
    const rows: GraphRowSpans[] = this.spans.rows.slice(0, from);
    // To the window's own end, which can be one past the last row (an edge out of the last loaded commit
    // into a lane it opens lands there), exactly as the whole computation gives it
    for (let index = from; index < windowStart + window.rows.length; index += 1) {
      rows.push(moveRowSpans(window.rows[index - windowStart] ?? NO_ROW_SPANS, moveSpan));
    }
    this.spans = { rows, gap: this.spans.gap };
    return from;
  }

  /** The highlight from row `changedFrom` on (earlier rows and their flags are unchanged). */
  private updateHighlights(input: GraphDecorationsInput, changedFrom: number): void {
    const { layout, commits, headId } = input;
    const headRow = headId === undefined ? undefined : this.rowOf.get(headId);
    // Off, or HEAD not loaded: nothing to dim against
    if (!input.highlight || headId === undefined || headRow === undefined) {
      this.resetHighlights(undefined);
      return;
    }
    // Another HEAD (or none before): the relatives are other commits from the start
    let from = changedFrom;
    if (this.highlights === undefined || this.highlightHead !== headId) {
      this.resetHighlights(headId);
      from = 0;
    }
    const resume = this.resumeHighlights(from);
    const state = resume.state;
    const highlights = (this.highlights ?? []).slice(0, resume.index);
    for (let index = resume.index; index < layout.length; index += 1) {
      if (index % HIGHLIGHT_CHECKPOINT_EVERY === 0) {
        this.checkpoints.push({ index, state: copyHighlightState(state) });
      }
      const commit = commits[index];
      const isRelative = commit !== undefined && (this.relativeCounts.get(commit.objectId) ?? 0) > 0;
      // A relative's parents are relatives too (children come before parents, so one pass finds them all)
      const added = isRelative ? (commit?.parentIds ?? []) : undefined;
      for (const parent of added ?? []) {
        this.relativeCounts.set(parent, (this.relativeCounts.get(parent) ?? 0) + 1);
      }
      this.relativeAdds[index] = added;
      highlights.push(highlightRow(state, layout[index] as GraphRow, index, isRelative, this.spans));
    }
    this.highlights = highlights;
  }

  /** Drops what rows from `from` on contributed, and returns the latest saved state at or before it. */
  private resumeHighlights(from: number): HighlightCheckpoint {
    const checkpoints = this.checkpoints.filter((checkpoint) => checkpoint.index <= from);
    const resume = checkpoints[checkpoints.length - 1];
    const index = resume?.index ?? 0;
    // Forget the relatives the dropped rows made
    for (let row = index; row < this.relativeAdds.length; row += 1) {
      for (const parent of this.relativeAdds[row] ?? []) {
        const count = (this.relativeCounts.get(parent) ?? 0) - 1;
        if (count > 0) {
          this.relativeCounts.set(parent, count);
        } else {
          this.relativeCounts.delete(parent);
        }
      }
    }
    this.relativeAdds.length = index;
    this.checkpoints = checkpoints.filter((checkpoint) => checkpoint.index < index);
    return { index, state: resume === undefined ? createHighlightState() : copyHighlightState(resume.state) };
  }

  private resetHighlights(headId: ObjectId | undefined): void {
    this.highlightHead = headId;
    this.highlights = headId === undefined ? undefined : [];
    this.relativeCounts.clear();
    this.relativeAdds = [];
    this.checkpoints = [];
    if (headId !== undefined) {
      // HEAD is a relative by definition, whatever row it sits in
      this.relativeCounts.set(headId, 1);
    }
  }
}

/** How many leading rows of `next` are the very same objects as `previous`'s. */
function countSameRows(previous: readonly GraphRow[], next: readonly GraphRow[]): number {
  const end = Math.min(previous.length, next.length);
  let index = 0;
  while (index < end && previous[index] === next[index]) {
    index += 1;
  }
  return index;
}

/** Lanes one row needs: its own, the ones it passes or joins, and the ones its edges go to. */
function lanesOf(row: GraphRow): number {
  let count = Math.max(row.laneCount, row.lane + 1);
  for (const lane of row.parentLanes) {
    count = Math.max(count, lane + 1);
  }
  for (const lane of row.joinLanes) {
    count = Math.max(count, lane + 1);
  }
  return count;
}

function moveRowSpans(entry: GraphRowSpans, moveSpan: (span: GraphSpan) => GraphSpan): GraphRowSpans {
  if (entry === NO_ROW_SPANS || entry.spans.length === 0) {
    return entry;
  }
  return { ...entry, spans: entry.spans.map(moveSpan) };
}

function isSameGap(a: GraphSpanGap | undefined, b: GraphSpanGap | undefined): boolean {
  if (a === undefined || b === undefined) {
    return a === b;
  }
  return a.beforeRow === b.beforeRow && a.rows === b.rows && a.lane === b.lane;
}
