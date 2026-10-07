/**
 * The revision grid (desktop `revision-grid.tsx`, mac skin): the graph, the message with its ref labels, the
 * author with an avatar, the date and the id, for every loaded commit plus the "Uncommitted changes" and
 * "Staged changes" rows above HEAD. Rows are a fixed 32px, so only the visible window (plus overscan) is in
 * the DOM and 100k-commit histories scroll smoothly; scrolling near the end asks the host for the next page.
 *
 * Selection (click, Ctrl/Cmd, Shift, arrows) and find are the desktop's; context menus are VS Code's own
 * (`data-vscode-context` on each row), so every entry is a `gitext.*` command.
 */
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type ReactElement,
  type UIEvent,
  type WheelEvent as ReactWheelEvent,
} from "react";
import { formatGridDate } from "../../shared/date-format.js";
import { authorInitials, avatarColor } from "../../shared/initials.js";
import type { AppearanceModel, GridRowModel } from "../../shared/service-contract.js";
import type { ColumnId, ColumnLayout } from "../view-state.js";
import { GraphCell, getGraphColumnWidth, type GraphStyle } from "./graph/graph-cell.js";
import {
  buildGraphModel,
  getCellProps,
  getGraphWidth,
  type GraphEntry,
  type GraphModel,
} from "./graph/graph-model.js";
import { FindBar } from "./grid/FindBar.js";
import {
  buildEntries,
  clickSelection,
  contextData,
  entryId,
  findNext,
  keyTarget,
  INDEX_ID,
  WORKTREE_ID,
  type GridEntry,
} from "./grid/grid-entries.js";
import { GridHeader, visibleColumns } from "./grid/GridHeader.js";
import { HoverCard } from "./grid/HoverCard.js";
import { RefBadges } from "./RefBadges.js";

export { INDEX_ID, WORKTREE_ID, keyTarget };

export const ROW_HEIGHT = 32;
/** The desktop's macOS graph drawing (18px lanes, round nodes, square for a commit carrying a ref). */
const GRAPH_STYLE: GraphStyle = "mac";
/** Rows rendered above and below the viewport so fast scrolling never shows blank space. */
const OVERSCAN = 12;
/** Distance from the end (in rows) at which the next page is requested. */
const LOAD_MORE_THRESHOLD = 40;
/** Viewport height assumed before layout is known (first render, tests without layout). */
const FALLBACK_VIEWPORT = 600;
/** Viewport width assumed before layout is known. */
const FALLBACK_VIEWPORT_WIDTH = 1200;
/** The desktop's hover delay: sweeping the pointer across the grid shows no card. */
const HOVER_DELAY_MS = 500;
/**
 * Most of the panel the graph column takes by default. The desktop sizes it to every lane and lets the whole
 * grid scroll sideways; a webview panel is narrower and has no sideways grid scroll, so a repository with
 * dozens of open branches would push the messages off-screen. Wider lanes stay reachable by scrolling the
 * graph sideways (wheel / Shift+wheel) or dragging the column wider, both as in the desktop.
 */
const MAX_DEFAULT_GRAPH_SHARE = 0.4;

export interface RevisionGridProps {
  readonly rows: readonly GridRowModel[];
  readonly headId: string | undefined;
  readonly currentBranch: string | undefined;
  readonly unstagedCount: number;
  readonly stagedCount: number;
  /** The working-tree rows are left out for the reflog (its entries are not the checked-out history). */
  readonly showWorkingRows: boolean;
  /** The selected rows, primary first. */
  readonly selectedIds: readonly string[];
  readonly appearance: AppearanceModel;
  readonly hasMore: boolean;
  readonly isLoading: boolean;
  readonly now: Date;
  /** A filter narrows the list: an empty grid then says so and offers "Clear filter". */
  readonly isFilterActive: boolean;
  readonly filterText: string;
  /** Bumped by `gitext.findInList` (Ctrl/Cmd+F through VS Code): opens the find bar. */
  readonly findRequest: number;
  /** The user's graph column width (dragged in the header); `undefined` sizes it to the lanes. */
  readonly graphWidth?: number | undefined;
  readonly columns: ColumnLayout;
  onGraphWidthChange?(width: number | undefined): void;
  onColumnsChange(columns: ColumnLayout): void;
  onSelectionChange(ids: readonly string[]): void;
  onLoadMore(): void;
  /** Double-click: a working-tree row opens the commit flow. */
  onActivate(id: string): void;
  onResetFilters(): void;
}

/** The visible index range for a scroll position. */
export function visibleRange(
  scrollTop: number,
  viewportHeight: number,
  total: number,
): { readonly start: number; readonly end: number } {
  const first = Math.floor(scrollTop / ROW_HEIGHT);
  const count = Math.ceil(viewportHeight / ROW_HEIGHT);
  return { start: Math.max(0, first - OVERSCAN), end: Math.min(total, first + count + OVERSCAN) };
}

/** The column's width: the user's, or the lanes' natural width capped to a share of the panel. */
export function getColumnWidth(
  override: number | undefined,
  natural: number,
  minimum: number,
  viewportWidth: number,
): number {
  if (override !== undefined) {
    return Math.max(minimum, Math.round(override));
  }
  return Math.max(minimum, Math.min(natural, Math.floor(viewportWidth * MAX_DEFAULT_GRAPH_SHARE)));
}

export function formatFileCount(count: number): string {
  return count === 1 ? "1 file" : `${count} files`;
}

function toGraphEntry(entry: GridEntry): GraphEntry {
  if (entry.kind !== "commit") {
    return { kind: entry.kind, id: entryId(entry), parentIds: [], graph: undefined, hasRefs: false };
  }
  return {
    kind: "commit",
    id: entry.row.id,
    parentIds: entry.row.parentIds,
    graph: entry.row.graph,
    hasRefs: entry.row.refs.length > 0,
  };
}

export interface RowStyle {
  readonly isSelected: boolean;
  readonly isNonRelative: boolean;
  readonly isAlternate: boolean;
  readonly isAuthored: boolean;
  readonly isUncommitted: boolean;
}

/** The row's classes (desktop `getRowClassName`): selection, faded other branches, zebra, "authored by me". */
export function rowClass(style: RowStyle): string {
  const classes = ["grid-row"];
  if (style.isSelected) {
    classes.push("grid-row-selected");
  }
  // Every other row is a shade darker/lighter, as the original's "Draw alternate background"
  if (style.isAlternate) {
    classes.push("grid-row-alt");
  }
  if (style.isUncommitted) {
    classes.push("grid-row-uncommitted");
  }
  // Commits outside the active branch fade with their graph (the original's "draw non relatives text gray")
  if (style.isNonRelative) {
    classes.push("grid-row-nonrelative");
  }
  if (style.isAuthored) {
    classes.push("grid-row-authored");
  }
  return classes.join(" ");
}

interface GridContext {
  readonly props: RevisionGridProps;
  readonly model: GraphModel;
  readonly selected: ReadonlySet<string>;
  /** Width every lane needs: the SVG is always drawn this wide. */
  readonly width: number;
  /** Width of the column showing it (narrower → the rest is reached by scrolling the graph sideways). */
  readonly columnWidth: number;
  readonly graphScroll: number;
  readonly graphMaxScroll: number;
  readonly onGraphWheel: (event: ReactWheelEvent<HTMLDivElement>) => void;
  readonly onRowClick: (id: string, event: ReactMouseEvent<HTMLDivElement>) => void;
  readonly onRowContextMenu: (id: string) => void;
  readonly onHoverStart: (row: GridRowModel, element: HTMLElement) => void;
  readonly onHoverEnd: () => void;
}

/**
 * Fades the graph toward whichever edge still hides lanes (desktop `getGraphContentMask`), so a clipped line
 * reads as "continues offscreen" instead of cut.
 */
function getGraphContentMask(hasHiddenLeft: boolean, hasHiddenRight: boolean): string | undefined {
  if (!hasHiddenLeft && !hasHiddenRight) {
    return undefined;
  }
  const start = hasHiddenLeft ? "transparent 0, black 18px" : "black 0";
  const end = hasHiddenRight ? "black calc(100% - 18px), transparent 100%" : "black 100%";
  return `linear-gradient(to right, ${start}, ${end})`;
}

function renderGraphEdgeFade(isVisible: boolean, className: string): ReactElement | undefined {
  if (!isVisible) {
    return undefined;
  }
  return <div className={className} aria-hidden="true" />;
}

function renderGraph(context: GridContext, index: number, isSelected: boolean): ReactElement {
  const hasHiddenLeft = context.graphScroll > 0;
  const hasHiddenRight = context.graphScroll < context.graphMaxScroll;
  const mask = getGraphContentMask(hasHiddenLeft, hasHiddenRight);
  return (
    <div
      className="graph-scroll-viewport"
      style={{ width: `${context.columnWidth}px` }}
      onWheel={context.onGraphWheel}
    >
      <div
        className="graph-scroll-content"
        style={{
          transform: `translateX(${-context.graphScroll}px)`,
          width: `${context.width}px`,
          maskImage: mask,
          WebkitMaskImage: mask,
        }}
      >
        <GraphCell
          {...getCellProps(context.model, index, {
            style: GRAPH_STYLE,
            rowHeight: ROW_HEIGHT,
            width: context.width,
            isSelected,
          })}
        />
      </div>
      {renderGraphEdgeFade(hasHiddenLeft, "graph-scroll-fade-left")}
      {renderGraphEdgeFade(hasHiddenRight, "graph-scroll-fade-right")}
    </div>
  );
}

/** The cells after the message, in the user's column order and widths. */
function renderColumnCells(
  context: GridContext,
  cells: Readonly<Record<ColumnId, ReactElement>>,
): readonly ReactElement[] {
  return visibleColumns(context.props.columns).map((id) => (
    <div
      key={id}
      className={`vsc-cell vsc-cell-${id}`}
      style={{ width: `${context.props.columns.widths[id]}px` }}
    >
      {cells[id]}
    </div>
  ));
}

const NO_VALUE = <span className="grid-no-value">—</span>;

function workingRowLabel(kind: "worktree" | "index"): string {
  return kind === "worktree" ? "Uncommitted changes" : "Staged changes";
}

function renderWorkingRow(
  context: GridContext,
  entry: GridEntry & { readonly kind: "worktree" | "index" },
  index: number,
): ReactElement {
  const id = entryId(entry);
  const isSelected = context.selected.has(id);
  const style: RowStyle = {
    isSelected,
    isNonRelative: false,
    isAlternate: context.props.appearance.alternateRows && index % 2 === 0,
    isAuthored: false,
    isUncommitted: true,
  };
  return (
    <div
      key={id}
      className={rowClass(style)}
      data-testid={`row-${id}`}
      data-vscode-context={JSON.stringify(
        contextData(entry, context.props.selectedIds, context.props.currentBranch, context.props.headId),
      )}
      onClick={(event) => context.onRowClick(id, event)}
      onContextMenu={() => context.onRowContextMenu(id)}
      onDoubleClick={() => context.props.onActivate(id)}
      role="option"
      aria-selected={isSelected}
    >
      {renderGraph(context, index, isSelected)}
      <div className="vsc-grow grid-message grid-message-uncommitted">
        {workingRowLabel(entry.kind)}{" "}
        <span className="grid-uncommitted-count">{formatFileCount(entry.fileCount)}</span>
      </div>
      {renderColumnCells(context, { author: NO_VALUE, date: NO_VALUE, id: NO_VALUE })}
    </div>
  );
}

function isNonRelativeRow(model: GraphModel, row: GridRowModel): boolean {
  return model.highlights?.get(row.id)?.isRelative === false;
}

function renderCommitRow(context: GridContext, row: GridRowModel, index: number): ReactElement {
  const { props } = context;
  const isSelected = context.selected.has(row.id);
  const entry: GridEntry = { kind: "commit", row };
  const style: RowStyle = {
    isSelected,
    isNonRelative: props.appearance.dimText && isNonRelativeRow(context.model, row),
    isAlternate: props.appearance.alternateRows && index % 2 === 0,
    // "Highlight authored revisions": commits by the configured `user.email`
    isAuthored:
      props.appearance.authorEmail !== undefined &&
      row.authorEmail.toLowerCase() === props.appearance.authorEmail,
    isUncommitted: false,
  };
  return (
    <div
      key={row.id}
      className={rowClass(style)}
      data-testid={`row-${row.id}`}
      data-vscode-context={JSON.stringify(
        contextData(entry, props.selectedIds, props.currentBranch, props.headId),
      )}
      onClick={(event) => context.onRowClick(row.id, event)}
      onContextMenu={() => context.onRowContextMenu(row.id)}
      onDoubleClick={() => props.onActivate(row.id)}
      role="option"
      aria-selected={isSelected}
    >
      {renderGraph(context, index, isSelected)}
      <div
        className="vsc-grow grid-message"
        onMouseEnter={(event) => context.onHoverStart(row, event.currentTarget)}
        onMouseLeave={context.onHoverEnd}
      >
        <RefBadges refs={row.refs} />
        <span className="grid-subject">{row.subject}</span>
      </div>
      {renderColumnCells(context, {
        author: (
          <span className="grid-author">
            <span
              className="avatar"
              style={{ width: "18px", height: "18px", fontSize: "8px", background: avatarColor(row.author) }}
            >
              {authorInitials(row.author)}
            </span>
            <span className="grid-author-name" title={row.authorEmail}>
              {row.author}
            </span>
          </span>
        ),
        date: (
          <span className="grid-date">
            {formatGridDate(row.authorUnixTime, props.appearance.dateFormat, props.now)}
          </span>
        ),
        id: <code className="grid-id">{row.shortId}</code>,
      })}
    </div>
  );
}

function renderEntry(context: GridContext, entry: GridEntry, index: number): ReactElement {
  if (entry.kind === "commit") {
    return renderCommitRow(context, entry.row, index);
  }
  return renderWorkingRow(context, entry, index);
}

const SKELETON_WIDTHS = ["70%", "45%", "60%", "35%", "55%", "40%", "65%"];

function renderSkeleton(): ReactElement {
  return (
    <div className="vsc-skeleton" data-testid="grid-loading">
      {SKELETON_WIDTHS.map((width) => (
        <div className="vsc-skeleton-row" key={width}>
          <span className="skeleton" style={{ width: "20px", height: "20px", borderRadius: "50%" }} />
          <span className="skeleton" style={{ width, height: "10px" }} />
        </div>
      ))}
    </div>
  );
}

/**
 * An empty grid (desktop `getGridEmptyMessage`): skeleton rows while the first page loads, then "No commits
 * match …" with Clear Filter when a filter narrowed the list to nothing, or a plain "No commits." otherwise.
 */
function renderEmpty(props: RevisionGridProps, entryCount: number): ReactElement | undefined {
  if (entryCount > 0) {
    return undefined;
  }
  if (props.isLoading) {
    return renderSkeleton();
  }
  if (!props.isFilterActive) {
    return (
      <div className="empty-state" style={{ height: "100%" }}>
        <span className="text-sec">No commits.</span>
      </div>
    );
  }
  return (
    <div className="empty-state" style={{ height: "100%" }} data-testid="grid-filter-empty">
      <span className="text-body-md">{emptyFilterTitle(props.filterText)}</span>
      <span className="text-sec">Check the spelling, or clear the filter</span>
      <button className="btn btn-sm" onClick={props.onResetFilters}>
        Clear Filter
      </button>
    </div>
  );
}

function emptyFilterTitle(text: string): string {
  const trimmed = text.trim();
  return trimmed.length > 0 ? `No commits match "${trimmed}"` : "No commits match the current filter";
}

function renderFooter(props: RevisionGridProps): ReactElement | undefined {
  // Only while a further page is actually being read; sticky so it stays visible at the end of the list
  if (!props.isLoading || props.rows.length === 0) {
    return undefined;
  }
  return (
    <div
      className="empty-state-inline"
      style={{ position: "sticky", bottom: 0, background: "var(--content)" }}
    >
      <span className="spinner" />
      Loading more…
    </div>
  );
}

function renderFindBar(
  text: string | undefined,
  isMissing: boolean,
  setText: (text: string | undefined) => void,
  find: (direction: 1 | -1) => void,
): ReactElement | undefined {
  if (text === undefined) {
    return undefined;
  }
  return (
    <FindBar
      text={text}
      isMissing={isMissing}
      onTextChange={setText}
      onFind={find}
      onClose={() => setText(undefined)}
    />
  );
}

function renderHover(
  hover: { readonly row: GridRowModel; readonly anchor: DOMRect } | undefined,
): ReactElement | undefined {
  if (hover === undefined) {
    return undefined;
  }
  return <HoverCard row={hover.row} anchor={hover.anchor} />;
}

/** True for the platform's "add to selection" modifier held during a click or key press. */
function isToggleKey(event: { readonly ctrlKey: boolean; readonly metaKey: boolean }): boolean {
  return event.ctrlKey || event.metaKey;
}

export function RevisionGrid(props: RevisionGridProps): ReactElement {
  const entries = useMemo(
    () =>
      buildEntries(
        props.rows,
        { unstaged: props.unstagedCount, staged: props.stagedCount },
        props.headId,
        props.showWorkingRows,
      ),
    [props.rows, props.unstagedCount, props.stagedCount, props.headId, props.showWorkingRows],
  );
  // Which commits belong to the active branch (the rest are drawn gray), the spans and the uncommitted connector
  const model = useMemo(
    () => buildGraphModel(entries.map(toGraphEntry), props.headId, props.appearance.dimGraph),
    [entries, props.headId, props.appearance.dimGraph],
  );
  const selected = useMemo(() => new Set(props.selectedIds), [props.selectedIds]);
  const scroller = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewport, setViewport] = useState(FALLBACK_VIEWPORT);
  const [viewportWidth, setViewportWidth] = useState(FALLBACK_VIEWPORT_WIDTH);
  const [anchor, setAnchor] = useState<string | undefined>(undefined);
  const [findText, setFindText] = useState<string | undefined>(undefined);
  const [isFindMissing, setIsFindMissing] = useState(false);
  const [hover, setHover] = useState<{ readonly row: GridRowModel; readonly anchor: DOMRect } | undefined>(
    undefined,
  );
  const hoverTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const width = getGraphWidth(model, GRAPH_STYLE);
  // At least one lane, so a line stays visible and the resize handle stays grabbable (as the desktop)
  const minColumnWidth = getGraphColumnWidth(1, GRAPH_STYLE);
  const columnWidth = getColumnWidth(props.graphWidth, width, minColumnWidth, viewportWidth);
  // How far the graph can scroll sideways to reveal lanes the narrower column clips
  const graphMaxScroll = Math.max(0, width - columnWidth);
  const [graphScroll, setGraphScroll] = useState(0);
  // Never scrolled past the point where nothing is left to reveal (fewer lanes, or a wider column)
  useEffect(() => {
    setGraphScroll((current) => Math.min(current, graphMaxScroll));
  }, [graphMaxScroll]);
  const handleGraphWheel = useCallback(
    (event: ReactWheelEvent<HTMLDivElement>) => {
      // A real sideways delta first; otherwise Shift+wheel, the usual "scroll sideways" gesture
      const delta = event.deltaX !== 0 ? event.deltaX : event.shiftKey ? event.deltaY : 0;
      // Plain vertical wheeling over the graph still scrolls the rows
      if (delta === 0 || graphMaxScroll === 0) {
        return;
      }
      setGraphScroll((current) => Math.min(graphMaxScroll, Math.max(0, current + delta)));
    },
    [graphMaxScroll],
  );

  const select = (ids: readonly string[]): void => {
    if (ids.length > 0) {
      props.onSelectionChange(ids);
    }
  };
  const onRowClick = (id: string, event: ReactMouseEvent<HTMLDivElement>): void => {
    const change = clickSelection(entries, props.selectedIds, anchor ?? props.selectedIds[0], id, {
      toggle: isToggleKey(event),
      range: event.shiftKey,
    });
    setAnchor(change.anchor);
    select(change.ids);
  };
  // Right-clicking outside the selection selects that row first (standard list behaviour), so the menu acts on it
  const onRowContextMenu = (id: string): void => {
    if (!selected.has(id)) {
      setAnchor(id);
      select([id]);
    }
  };
  const endHover = useCallback(() => {
    clearTimeout(hoverTimer.current);
    setHover(undefined);
  }, []);
  const startHover = useCallback((row: GridRowModel, element: HTMLElement) => {
    clearTimeout(hoverTimer.current);
    hoverTimer.current = setTimeout(
      () => setHover({ row, anchor: element.getBoundingClientRect() }),
      HOVER_DELAY_MS,
    );
  }, []);
  useEffect(() => () => clearTimeout(hoverTimer.current), []);

  const context: GridContext = {
    props,
    model,
    selected,
    width,
    columnWidth,
    graphScroll,
    graphMaxScroll,
    onGraphWheel: handleGraphWheel,
    onRowClick,
    onRowContextMenu,
    onHoverStart: startHover,
    onHoverEnd: endHover,
  };

  // Track the real viewport size (layout is unknown on the first render)
  useEffect(() => {
    const element = scroller.current;
    if (element === null) {
      return;
    }
    const measure = (): void => {
      setViewport(element.clientHeight > 0 ? element.clientHeight : FALLBACK_VIEWPORT);
      setViewportWidth(element.clientWidth > 0 ? element.clientWidth : FALLBACK_VIEWPORT_WIDTH);
    };
    measure();
    if (typeof ResizeObserver === "undefined") {
      return;
    }
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  // A find request from VS Code (Ctrl/Cmd+F while the panel is focused) opens the bar, keeping any text
  useEffect(() => {
    if (props.findRequest > 0) {
      setFindText((current) => current ?? "");
    }
  }, [props.findRequest]);

  const { start, end } = visibleRange(scrollTop, viewport, entries.length);

  function handleScroll(event: UIEvent<HTMLDivElement>): void {
    const element = event.currentTarget;
    // `visibleRange` only reads the first visible row, so keep the state at row granularity: React then skips the
    // re-render (every visible row and its graph SVG) for the ~31 of 32 scroll events that stay inside one row
    setScrollTop(Math.floor(element.scrollTop / ROW_HEIGHT) * ROW_HEIGHT);
    endHover();
    const rowsLeft = entries.length - (element.scrollTop + element.clientHeight) / ROW_HEIGHT;
    if (rowsLeft < LOAD_MORE_THRESHOLD) {
      props.onLoadMore();
    }
  }

  // Keep the primary selection visible when it changes (keyboard navigation, "go to" actions)
  const primary = props.selectedIds[0];
  useEffect(() => {
    const element = scroller.current;
    const index = entries.findIndex((entry) => entryId(entry) === primary);
    if (element === null || index === -1) {
      return;
    }
    const top = index * ROW_HEIGHT;
    const height = element.clientHeight > 0 ? element.clientHeight : FALLBACK_VIEWPORT;
    if (top < element.scrollTop) {
      element.scrollTop = top;
    } else if (top + ROW_HEIGHT > element.scrollTop + height) {
      element.scrollTop = top + ROW_HEIGHT - height;
    }
  }, [primary, entries]);

  function find(direction: 1 | -1): void {
    if (findText === undefined || findText.trim().length === 0) {
      return;
    }
    const current = entries.findIndex((entry) => entryId(entry) === primary);
    const index = findNext(entries, current, findText, direction);
    setIsFindMissing(index === undefined);
    const entry = index === undefined ? undefined : entries[index];
    if (entry !== undefined) {
      setAnchor(entryId(entry));
      select([entryId(entry)]);
    }
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    // Ctrl/Cmd+F inside the grid opens find (VS Code's own binding does the same when focus is elsewhere)
    if (isToggleKey(event) && event.key.toLowerCase() === "f") {
      event.preventDefault();
      setFindText((current) => current ?? "");
      return;
    }
    // Ctrl/Cmd+A selects every loaded commit (multi-select, as the desktop grid)
    if (isToggleKey(event) && event.key.toLowerCase() === "a") {
      event.preventDefault();
      select(entries.flatMap((entry) => (entry.kind === "commit" ? [entry.row.id] : [])));
      return;
    }
    const current = entries.findIndex((entry) => entryId(entry) === primary);
    const page = Math.max(1, Math.floor(viewport / ROW_HEIGHT) - 1);
    const target = keyTarget(event.key, current, entries.length, page);
    const entry = target === undefined ? undefined : entries[target];
    if (entry === undefined) {
      return;
    }
    event.preventDefault();
    const id = entryId(entry);
    // Shift+arrows extend the selection from the anchor, as Shift+click does
    if (event.shiftKey) {
      select(
        clickSelection(entries, props.selectedIds, anchor ?? primary, id, { toggle: false, range: true }).ids,
      );
      return;
    }
    setAnchor(id);
    select([id]);
  }

  return (
    <>
      <GridHeader
        graphWidth={columnWidth}
        graphMinWidth={minColumnWidth}
        columns={props.columns}
        onGraphResize={(next) => props.onGraphWidthChange?.(next)}
        onColumnsChange={props.onColumnsChange}
      />
      {renderFindBar(
        findText,
        isFindMissing,
        (text) => {
          setFindText(text);
          setIsFindMissing(false);
        },
        find,
      )}
      <div
        className="vsc-scroll"
        ref={scroller}
        onScroll={handleScroll}
        onKeyDown={handleKeyDown}
        tabIndex={0}
        role="listbox"
        aria-label="Revisions"
        aria-multiselectable={true}
        data-testid="grid-scroll"
      >
        {renderEmpty(props, entries.length)}
        <div style={{ height: `${entries.length * ROW_HEIGHT}px`, position: "relative" }}>
          <div style={{ position: "absolute", top: `${start * ROW_HEIGHT}px`, left: 0, right: 0 }}>
            {entries.slice(start, end).map((entry, offset) => renderEntry(context, entry, start + offset))}
          </div>
        </div>
        {renderFooter(props)}
      </div>
      {renderHover(hover)}
    </>
  );
}
