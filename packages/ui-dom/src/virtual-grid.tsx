/**
 * `VirtualGrid`: a windowed, column-based row list — the engine behind the original's
 * `RevisionDataGridView` (VirtualMode DataGridView). Only rows in view (plus overscan) are in the
 * DOM, so a 100k-commit history scrolls as smoothly as a 100-commit one. Rows are fixed-height,
 * columns have pixel widths with one optional `fill` column absorbing the remaining width.
 */
import { forwardRef, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState, type KeyboardEvent, type MouseEvent as ReactMouseEvent, type PointerEvent as ReactPointerEvent, type ReactElement, type ReactNode } from "react";

export interface GridColumn {
  readonly id: string;
  readonly title: string;
  /** Pixel width (initial/current); ignored for a `fill` column. */
  readonly width: number;
  readonly minWidth?: number | undefined;
  readonly fill?: boolean | undefined;
  readonly resizable?: boolean | undefined;
  readonly hidden?: boolean | undefined;
}

export interface VirtualGridHandle {
  scrollToIndex(index: number): void;
}

export interface VirtualGridProps {
  readonly rowCount: number;
  readonly rowHeight: number;
  readonly columns: readonly GridColumn[];
  readonly renderCell: (column: GridColumn, index: number) => ReactNode;
  readonly onColumnWidthChange?: ((columnId: string, width: number) => void) | undefined;
  readonly showHeader?: boolean | undefined;
  /** Height of the header row in px (default 22; the mac design uses 26). */
  readonly headerHeight?: number | undefined;
  readonly selectedIndexes: ReadonlySet<number>;
  /** The row that keyboard navigation moves from (the primary selection). */
  readonly activeIndex?: number | undefined;
  readonly onRowClick?: ((index: number, event: ReactMouseEvent) => void) | undefined;
  readonly onRowDoubleClick?: ((index: number, event: ReactMouseEvent) => void) | undefined;
  readonly onRowContextMenu?: ((index: number, event: ReactMouseEvent) => void) | undefined;
  /** Arrow/Page/Home/End keys ask for a new active row. */
  readonly onNavigate?: ((index: number, event: KeyboardEvent) => void) | undefined;
  readonly getRowClassName?: ((index: number) => string | undefined) | undefined;
  /** Called with the first/last rendered row when the visible window changes (for lazy loading). */
  readonly onVisibleRangeChange?: ((first: number, last: number) => void) | undefined;
  readonly overscan?: number | undefined;
  readonly className?: string | undefined;
  readonly emptyMessage?: ReactNode;
  readonly testId?: string | undefined;
  readonly ariaLabel?: string | undefined;
}

const DEFAULT_OVERSCAN = 8;

export const VirtualGrid = forwardRef<VirtualGridHandle, VirtualGridProps>(function VirtualGrid(props, ref) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewport, setViewport] = useState<{ readonly width: number; readonly height: number }>({ width: 0, height: 0 });
  const columns = props.columns.filter(isVisibleColumn);
  const overscan = getOverscan(props.overscan);
  const showHeader = props.showHeader !== false;

  useLayoutEffect(() => {
    const element = scrollRef.current;
    if (element === null) {
      return undefined;
    }
    const measure = (): void => setViewport({ width: element.clientWidth, height: element.clientHeight });
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const scrollToIndex = useCallback(
    (index: number) => {
      const element = scrollRef.current;
      if (element === null) {
        return;
      }
      element.scrollTop = computeScrollTopForIndex(element, index, props.rowHeight, getHeaderHeight(showHeader, props.headerHeight));
    },
    [props.rowHeight, props.headerHeight, showHeader],
  );
  useImperativeHandle(ref, () => ({ scrollToIndex }), [scrollToIndex]);

  const bodyHeight = props.rowCount * props.rowHeight;
  const headerHeight = getHeaderHeight(showHeader, props.headerHeight);
  const visibleHeight = Math.max(0, viewport.height - headerHeight);
  const firstVisible = Math.max(0, Math.floor(scrollTop / props.rowHeight) - overscan);
  const lastVisible = Math.min(props.rowCount - 1, Math.ceil((scrollTop + visibleHeight) / props.rowHeight) + overscan);

  const { onVisibleRangeChange } = props;
  useEffect(() => {
    onVisibleRangeChange?.(firstVisible, lastVisible);
  }, [firstVisible, lastVisible, onVisibleRangeChange]);

  const template = buildTemplate(columns, viewport.width);

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    const target = getNavigationTarget(event.key, props.activeIndex, props.rowCount, Math.max(1, Math.floor(visibleHeight / props.rowHeight) - 1));
    if (target === undefined) {
      return;
    }
    event.preventDefault();
    props.onNavigate?.(target, event);
    ensureVisible(scrollRef.current, target, props.rowHeight, headerHeight);
  }

  function renderRow(index: number): ReactElement {
    return (
      <div
        key={index}
        className={getRowClass(props, index)}
        role="row"
        aria-selected={props.selectedIndexes.has(index)}
        data-row-index={index}
        style={{ top: index * props.rowHeight, height: props.rowHeight, gridTemplateColumns: template }}
        onClick={(event) => props.onRowClick?.(index, event)}
        onDoubleClick={(event) => props.onRowDoubleClick?.(index, event)}
        onContextMenu={(event) => props.onRowContextMenu?.(index, event)}
      >
        {columns.map((column) => renderCell(column, index))}
      </div>
    );
  }

  function renderCell(column: GridColumn, index: number): ReactElement {
    return (
      <div key={column.id} className={`ui-grid-cell ui-grid-cell-${column.id}`} role="gridcell">
        {props.renderCell(column, index)}
      </div>
    );
  }

  const rows: ReactElement[] = [];
  for (let index = firstVisible; index <= lastVisible; index += 1) {
    rows.push(renderRow(index));
  }

  return (
    <div
      ref={scrollRef}
      className={getGridClassName(props.className)}
      role="grid"
      tabIndex={0}
      aria-label={props.ariaLabel}
      aria-rowcount={props.rowCount}
      data-testid={props.testId}
      onScroll={(event) => setScrollTop(event.currentTarget.scrollTop)}
      onKeyDown={handleKeyDown}
    >
      {renderHeader(showHeader, headerHeight, columns, template, props.onColumnWidthChange)}
      <div className="ui-grid-body" style={{ height: bodyHeight }}>
        {rows}
      </div>
      {renderEmpty(props.rowCount, props.emptyMessage)}
    </div>
  );
});

function isVisibleColumn(column: GridColumn): boolean {
  return column.hidden !== true;
}

function getOverscan(overscan: number | undefined): number {
  if (overscan === undefined) {
    return DEFAULT_OVERSCAN;
  }
  return overscan;
}

const HEADER_HEIGHT = 22;

function getHeaderHeight(showHeader: boolean, headerHeight: number | undefined): number {
  if (!showHeader) {
    return 0;
  }
  if (headerHeight === undefined) {
    return HEADER_HEIGHT;
  }
  return headerHeight;
}

function getGridClassName(className: string | undefined): string {
  if (className === undefined) {
    return "ui-grid";
  }
  return `ui-grid ${className}`;
}

function getRowClass(props: VirtualGridProps, index: number): string {
  const classes = ["ui-grid-row"];
  if (props.selectedIndexes.has(index)) {
    classes.push("ui-grid-row-selected");
  }
  const extra = props.getRowClassName?.(index);
  if (extra !== undefined) {
    classes.push(extra);
  }
  return classes.join(" ");
}

/** CSS grid template: fixed columns in px, the `fill` column takes what's left (min its own minWidth). */
function buildTemplate(columns: readonly GridColumn[], viewportWidth: number): string {
  const fixedWidth = columns.filter((column) => column.fill !== true).reduce((sum, column) => sum + column.width, 0);
  const hasFill = columns.some((column) => column.fill === true);
  return columns
    .map((column) => {
      if (column.fill === true) {
        return `minmax(${getMinWidth(column)}px, ${Math.max(getMinWidth(column), viewportWidth - fixedWidth)}px)`;
      }
      return `${column.width}px`;
    })
    .join(" ") + getTrailingTrack(hasFill);
}

function getTrailingTrack(hasFill: boolean): string {
  if (hasFill) {
    return "";
  }
  return " 1fr";
}

function getMinWidth(column: GridColumn): number {
  if (column.minWidth === undefined) {
    return 25;
  }
  return column.minWidth;
}

function renderHeader(
  showHeader: boolean,
  headerHeight: number,
  columns: readonly GridColumn[],
  template: string,
  onColumnWidthChange: ((columnId: string, width: number) => void) | undefined,
): ReactElement | undefined {
  if (!showHeader) {
    return undefined;
  }
  return (
    <div className="ui-grid-header" role="row" style={{ gridTemplateColumns: template, height: headerHeight }}>
      {columns.map((column) => (
        <HeaderCell key={column.id} column={column} onColumnWidthChange={onColumnWidthChange} />
      ))}
    </div>
  );
}

interface HeaderCellProps {
  readonly column: GridColumn;
  readonly onColumnWidthChange: ((columnId: string, width: number) => void) | undefined;
}

function HeaderCell(props: HeaderCellProps): ReactElement {
  const drag = useRef<{ readonly startX: number; readonly startWidth: number } | undefined>(undefined);
  const column = props.column;

  function start(event: ReactPointerEvent<HTMLDivElement>): void {
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { startX: event.clientX, startWidth: column.width };
  }

  function move(event: ReactPointerEvent<HTMLDivElement>): void {
    const state = drag.current;
    if (state === undefined) {
      return;
    }
    props.onColumnWidthChange?.(column.id, Math.max(getMinWidth(column), state.startWidth + event.clientX - state.startX));
  }

  function end(): void {
    drag.current = undefined;
  }

  return (
    <div className="ui-grid-header-cell" role="columnheader">
      <span className="ui-grid-header-title">{column.title}</span>
      {renderResizeHandle(column, start, move, end, props.onColumnWidthChange !== undefined)}
    </div>
  );
}

function renderResizeHandle(
  column: GridColumn,
  start: (event: ReactPointerEvent<HTMLDivElement>) => void,
  move: (event: ReactPointerEvent<HTMLDivElement>) => void,
  end: () => void,
  hasHandler: boolean,
): ReactElement | undefined {
  if (column.fill === true || column.resizable === false || !hasHandler) {
    return undefined;
  }
  return <div className="ui-grid-resize" onPointerDown={start} onPointerMove={move} onPointerUp={end} />;
}

function renderEmpty(rowCount: number, message: ReactNode): ReactElement | undefined {
  if (rowCount > 0 || message === undefined) {
    return undefined;
  }
  return <div className="ui-grid-empty">{message}</div>;
}

function getNavigationTarget(key: string, active: number | undefined, rowCount: number, pageSize: number): number | undefined {
  if (rowCount === 0) {
    return undefined;
  }
  const current = active ?? 0;
  const last = rowCount - 1;
  switch (key) {
    case "ArrowDown":
      return Math.min(last, current + 1);
    case "ArrowUp":
      return Math.max(0, current - 1);
    case "PageDown":
      return Math.min(last, current + pageSize);
    case "PageUp":
      return Math.max(0, current - pageSize);
    case "Home":
      return 0;
    case "End":
      return last;
    default:
      return undefined;
  }
}

function ensureVisible(element: HTMLElement | null, index: number, rowHeight: number, headerHeight: number): void {
  if (element === null) {
    return;
  }
  const top = index * rowHeight;
  const viewHeight = element.clientHeight - headerHeight;
  if (top < element.scrollTop) {
    element.scrollTop = top;
    return;
  }
  if (top + rowHeight > element.scrollTop + viewHeight) {
    element.scrollTop = top + rowHeight - viewHeight;
  }
}

function computeScrollTopForIndex(element: HTMLElement, index: number, rowHeight: number, headerHeight: number): number {
  const viewHeight = element.clientHeight - headerHeight;
  // Center the row when it's outside the current window; leave the scroll alone when already in view.
  const top = index * rowHeight;
  if (top >= element.scrollTop && top + rowHeight <= element.scrollTop + viewHeight) {
    return element.scrollTop;
  }
  return Math.max(0, top - viewHeight / 2 + rowHeight / 2);
}
