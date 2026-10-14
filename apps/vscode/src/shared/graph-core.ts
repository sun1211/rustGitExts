/**
 * The pure graph maths the webview shares with the desktop's revision grid, re-exported from core: lane
 * layout types, the "relatives" highlight (which commits belong to the active branch) and the span layout.
 *
 * This is a deliberate, narrow allow-list. The webview must not import `@gitext/core` in general (it holds
 * no git state and runs no git logic: plan 03 §5.1, enforced by the `vscode-webview-is-browser-only` rule),
 * but drawing the graph exactly as the desktop does means calling these same side-effect-free functions on
 * the rows the host sends. Anything not listed here stays out of the webview.
 */
export {
  BRANCH_FAMILIES,
  DEFAULT_GRAPH_COLOR_COUNT,
  IncrementalGraphDecorations,
  NO_ROW_SPANS,
  computeGraphHighlight,
  computeGraphSpans,
  computeRelatives,
} from "@gitext/core/features";
export type {
  GraphCommit,
  GraphRow,
  GraphRowHighlight,
  GraphRowSpans,
  GraphSpan,
  GraphSpanGap,
  GraphSpanLayout,
} from "@gitext/core/features";
export type { GitRevision, ObjectId } from "@gitext/core/domain";
