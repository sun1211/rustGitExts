/**
 * The revision grid's default query, defined once (docs/plan/04-performance R4-02). The desktop's main process
 * reads the first page of history while the window and its bundle are still loading, and the renderer's first
 * request must reach that same open `git log`: both ask `RevisionService` for the same query, so they must build the
 * same filter. The renderer starts from this function; main calls it as it is.
 */
import type { RevisionFilter } from "./filter.js";

/** Rows per page of the grid: the first request asks for this many, and "load more" adds this many. */
export const GRID_PAGE_SIZE = 1000;

/**
 * What the grid asks for before the user has filtered anything: every branch, merges included, previews of the
 * messages (the full message is read for the selected commit only).
 */
export function defaultGridRevisionFilter(pageSize: number): RevisionFilter {
  return { allBranches: true, firstParentOnly: false, maxCount: pageSize, previewBodies: true };
}
