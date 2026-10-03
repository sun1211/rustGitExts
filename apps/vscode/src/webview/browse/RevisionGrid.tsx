/**
 * The revision grid (design "Screen — VS Code extension", top area): graph, message with ref badges,
 * avatar, author, date and id, for the "Uncommitted changes" row plus every loaded commit. Rows are a
 * fixed 32px, so only the visible window (plus overscan) is in the DOM and 100k-commit histories scroll
 * smoothly; scrolling near the end asks the host for the next page.
 */
import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactElement,
  type UIEvent,
} from "react";
import { formatGridDate } from "../../shared/date-format.js";
import { graphWidth } from "../../shared/graph-geometry.js";
import { authorInitials, avatarColorSlot } from "../../shared/initials.js";
import type { GridRowModel } from "../../shared/service-contract.js";
import { GraphCell, UncommittedGraphCell } from "./GraphCell.js";
import { RefBadges } from "./RefBadges.js";

export const ROW_HEIGHT = 32;
/** Rows rendered above and below the viewport so fast scrolling never shows blank space. */
const OVERSCAN = 12;
/** Distance from the end (in rows) at which the next page is requested. */
const LOAD_MORE_THRESHOLD = 40;
/** Viewport height assumed before layout is known (first render, tests without layout). */
const FALLBACK_VIEWPORT = 600;

export const WORKTREE_ID = "worktree";

export interface RevisionGridProps {
  readonly rows: readonly GridRowModel[];
  readonly maxLanes: number;
  /** Files changed in the working tree; the "Uncommitted changes" row is shown when above zero. */
  readonly changedCount: number;
  readonly selectedId: string | undefined;
  /** The checked-out commit: its message is set in the heavier weight, as the design does for the HEAD row. */
  readonly headId: string | undefined;
  readonly hasMore: boolean;
  readonly isLoading: boolean;
  readonly now: Date;
  onSelect(id: string): void;
  onLoadMore(): void;
  onOpenUncommitted(): void;
}

/** One entry of the virtual list: the synthetic working-tree row or a commit. */
type GridEntry = { readonly kind: "worktree" } | { readonly kind: "commit"; readonly row: GridRowModel };

export function buildEntries(rows: readonly GridRowModel[], changedCount: number): readonly GridEntry[] {
  const commits = rows.map((row): GridEntry => ({ kind: "commit", row }));
  return changedCount > 0 ? [{ kind: "worktree" }, ...commits] : commits;
}

export function entryId(entry: GridEntry): string {
  return entry.kind === "worktree" ? WORKTREE_ID : entry.row.id;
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

function rowClass(isSelected: boolean): string {
  return isSelected ? "grid-row grid-row-selected" : "grid-row";
}

function subjectClass(isHead: boolean): string {
  return isHead ? "text-body-md vsc-ellipsis" : "text-body vsc-ellipsis";
}

function contextData(entry: GridEntry): string {
  if (entry.kind === "worktree") {
    return JSON.stringify({ webviewSection: "grid.artificial", preventDefaultContextMenuItems: true });
  }
  return JSON.stringify({
    webviewSection: "grid.commit",
    id: entry.row.id,
    preventDefaultContextMenuItems: true,
  });
}

function renderWorktreeRow(props: RevisionGridProps, width: number, isSelected: boolean): ReactElement {
  return (
    <div
      key={WORKTREE_ID}
      className={rowClass(isSelected)}
      data-testid="row-worktree"
      data-vscode-context={contextData({ kind: "worktree" })}
      onClick={() => props.onSelect(WORKTREE_ID)}
      onDoubleClick={props.onOpenUncommitted}
    >
      <div style={{ width: `${width}px`, flex: "none" }}>
        <UncommittedGraphCell width={width} />
      </div>
      <div className="vsc-grow">
        <span className="text-body" style={{ fontStyle: "italic", color: "var(--accent)" }}>
          Uncommitted changes
        </span>{" "}
        <span className="text-cap">{formatFileCount(props.changedCount)}</span>
      </div>
      <div
        style={{
          width: "28px",
          flex: "none",
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
        }}
        className="text-cap"
      >
        —
      </div>
      <div style={{ width: "100px" }} className="text-cap">
        —
      </div>
      <div className="text-cap vsc-row-time">—</div>
      <div style={{ width: "60px" }} className="text-mono">
        —
      </div>
    </div>
  );
}

export function formatFileCount(count: number): string {
  return count === 1 ? "1 file" : `${count} files`;
}

function renderCommitRow(
  props: RevisionGridProps,
  row: GridRowModel,
  width: number,
  isSelected: boolean,
): ReactElement {
  const slot = avatarColorSlot(row.authorEmail);
  return (
    <div
      key={row.id}
      className={rowClass(isSelected)}
      data-testid={`row-${row.id}`}
      data-vscode-context={contextData({ kind: "commit", row })}
      onClick={() => props.onSelect(row.id)}
    >
      <div style={{ width: `${width}px`, flex: "none" }}>
        <GraphCell row={row.graph} parentCount={row.parentCount} width={width} />
      </div>
      <div
        className="vsc-grow grid-subject"
        style={{ display: "flex", alignItems: "center", gap: "6px" }}
        title={row.subject}
      >
        <RefBadges refs={row.refs} />
        <span className={subjectClass(row.id === props.headId)}>{row.subject}</span>
      </div>
      <div
        style={{
          width: "28px",
          flex: "none",
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
        }}
      >
        <span
          className="avatar"
          style={{ width: "18px", height: "18px", fontSize: "8px", background: `var(--lane-${slot})` }}
        >
          {authorInitials(row.author)}
        </span>
      </div>
      <div style={{ width: "100px" }} className="text-cap vsc-ellipsis" title={row.authorEmail}>
        {row.author}
      </div>
      <div className="text-cap vsc-row-time">{formatGridDate(row.authorUnixTime, props.now)}</div>
      <div style={{ width: "60px" }} className="text-mono">
        {row.shortId}
      </div>
    </div>
  );
}

function renderEntry(props: RevisionGridProps, entry: GridEntry, width: number): ReactElement {
  const isSelected = entryId(entry) === props.selectedId;
  if (entry.kind === "worktree") {
    return renderWorktreeRow(props, width, isSelected);
  }
  return renderCommitRow(props, entry.row, width, isSelected);
}

function renderEmpty(props: RevisionGridProps): ReactElement | undefined {
  if (props.rows.length > 0 || props.changedCount > 0) {
    return undefined;
  }
  const text = props.isLoading ? "Loading history…" : "No commits to show.";
  return (
    <div className="empty-state" style={{ height: "100%" }}>
      <span className="text-sec">{text}</span>
    </div>
  );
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

export function RevisionGrid(props: RevisionGridProps): ReactElement {
  const entries = useMemo(
    () => buildEntries(props.rows, props.changedCount),
    [props.rows, props.changedCount],
  );
  const scroller = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewport, setViewport] = useState(FALLBACK_VIEWPORT);
  const width = graphWidth(props.maxLanes);

  // Track the real viewport height (layout is unknown on the first render)
  useEffect(() => {
    const element = scroller.current;
    if (element === null) {
      return;
    }
    const measure = (): void =>
      setViewport(element.clientHeight > 0 ? element.clientHeight : FALLBACK_VIEWPORT);
    measure();
    if (typeof ResizeObserver === "undefined") {
      return;
    }
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const { start, end } = visibleRange(scrollTop, viewport, entries.length);

  function handleScroll(event: UIEvent<HTMLDivElement>): void {
    const element = event.currentTarget;
    setScrollTop(element.scrollTop);
    const rowsLeft = entries.length - (element.scrollTop + element.clientHeight) / ROW_HEIGHT;
    if (rowsLeft < LOAD_MORE_THRESHOLD) {
      props.onLoadMore();
    }
  }

  // Keep the selected row visible when it changes (keyboard navigation, "go to" actions)
  useEffect(() => {
    const element = scroller.current;
    const index = entries.findIndex((entry) => entryId(entry) === props.selectedId);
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
  }, [props.selectedId, entries]);

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    const current = entries.findIndex((entry) => entryId(entry) === props.selectedId);
    const page = Math.max(1, Math.floor(viewport / ROW_HEIGHT) - 1);
    const target = keyTarget(event.key, current, entries.length, page);
    const entry = target === undefined ? undefined : entries[target];
    if (entry !== undefined) {
      event.preventDefault();
      props.onSelect(entryId(entry));
    }
  }

  return (
    <>
      <div className="grid-header">
        <div className="grid-header-cell" style={{ width: `${width}px` }} />
        <div className="grid-header-cell" style={{ flex: 1 }}>
          Message
        </div>
        <div className="grid-header-cell" style={{ width: "28px" }} />
        <div className="grid-header-cell" style={{ width: "100px" }}>
          Author
        </div>
        <div className="grid-header-cell" style={{ width: "90px" }}>
          Date
        </div>
        <div className="grid-header-cell" style={{ width: "60px" }}>
          ID
        </div>
      </div>
      <div
        className="vsc-scroll"
        ref={scroller}
        onScroll={handleScroll}
        onKeyDown={handleKeyDown}
        tabIndex={0}
        role="listbox"
        aria-label="Revisions"
        data-testid="grid-scroll"
      >
        {renderEmpty(props)}
        <div style={{ height: `${entries.length * ROW_HEIGHT}px`, position: "relative" }}>
          <div style={{ position: "absolute", top: `${start * ROW_HEIGHT}px`, left: 0, right: 0 }}>
            {entries.slice(start, end).map((entry) => renderEntry(props, entry, width))}
          </div>
        </div>
        {renderFooter(props)}
      </div>
    </>
  );
}

/** Index the arrow/Home/End/Page keys move the selection to; `undefined` for any other key. */
export function keyTarget(key: string, current: number, total: number, page: number): number | undefined {
  if (total === 0) {
    return undefined;
  }
  const last = total - 1;
  switch (key) {
    case "ArrowDown":
      return Math.min(last, current + 1);
    case "ArrowUp":
      return Math.max(0, current - 1);
    case "PageDown":
      return Math.min(last, current + page);
    case "PageUp":
      return Math.max(0, current - page);
    case "Home":
      return 0;
    case "End":
      return last;
    default:
      return undefined;
  }
}
