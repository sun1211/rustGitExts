/**
 * The grid's column header (desktop `VirtualGrid` header, mac skin): the graph column, Message, then Author,
 * Date and ID. Every column but Message is resized by dragging its left edge (the graph its right edge) and
 * a double-click resets it; a right-click opens the column chooser, as the desktop's header menu.
 */
import { useState, type MouseEvent as ReactMouseEvent, type ReactElement } from "react";
import { menuItemClass } from "../Popover.js";
import { Icon } from "../../icons.js";
import { DEFAULT_COLUMNS, MIN_COLUMN_WIDTH, type ColumnId, type ColumnLayout } from "../../view-state.js";

const COLUMN_TITLES: Readonly<Record<ColumnId, string>> = { author: "Author", date: "Date", id: "ID" };
export const COLUMN_ORDER: readonly ColumnId[] = ["author", "date", "id"];

export interface GridHeaderProps {
  readonly graphWidth: number;
  /** One lane: the graph column never gets narrower, so a line stays visible and the handle grabbable. */
  readonly graphMinWidth: number;
  readonly columns: ColumnLayout;
  onGraphResize(width: number | undefined): void;
  onColumnsChange(columns: ColumnLayout): void;
}

/** Calls `onWidth` with `startWidth` plus the pointer's travel (times `sign`) while the button is held. */
export function startDrag(
  event: ReactMouseEvent<HTMLElement>,
  startWidth: number,
  sign: 1 | -1,
  minimum: number,
  onWidth: (width: number) => void,
): void {
  event.preventDefault();
  event.stopPropagation();
  const startX = event.clientX;
  const onMove = (move: MouseEvent): void =>
    onWidth(Math.max(minimum, Math.round(startWidth + sign * (move.clientX - startX))));
  const onUp = (): void => {
    window.removeEventListener("mousemove", onMove);
    window.removeEventListener("mouseup", onUp);
  };
  window.addEventListener("mousemove", onMove);
  window.addEventListener("mouseup", onUp);
}

export function visibleColumns(columns: ColumnLayout): readonly ColumnId[] {
  return COLUMN_ORDER.filter((id) => !columns.hidden.includes(id));
}

function withWidth(columns: ColumnLayout, id: ColumnId, width: number): ColumnLayout {
  return { ...columns, widths: { ...columns.widths, [id]: width } };
}

function toggleColumn(columns: ColumnLayout, id: ColumnId): ColumnLayout {
  const hidden = columns.hidden.includes(id)
    ? columns.hidden.filter((entry) => entry !== id)
    : [...columns.hidden, id];
  return { ...columns, hidden };
}

function renderColumn(props: GridHeaderProps, id: ColumnId): ReactElement {
  const width = props.columns.widths[id];
  return (
    <div
      key={id}
      className="grid-header-cell vsc-header-cell"
      style={{ width: `${width}px` }}
      data-testid={`header-${id}`}
    >
      <div
        className="vsc-col-resize vsc-col-resize-left"
        role="separator"
        aria-orientation="vertical"
        aria-label={`Resize the ${COLUMN_TITLES[id]} column`}
        title={`Drag to resize ${COLUMN_TITLES[id]} (the Message column takes what is left); double-click to reset`}
        data-testid={`resize-${id}`}
        onMouseDown={(event) =>
          startDrag(event, width, -1, MIN_COLUMN_WIDTH, (next) =>
            props.onColumnsChange(withWidth(props.columns, id, next)),
          )
        }
        onDoubleClick={() => props.onColumnsChange(withWidth(props.columns, id, DEFAULT_COLUMNS.widths[id]))}
      />
      {COLUMN_TITLES[id]}
    </div>
  );
}

function renderChooser(
  props: GridHeaderProps,
  position: { readonly x: number; readonly y: number } | undefined,
  close: () => void,
): ReactElement | undefined {
  if (position === undefined) {
    return undefined;
  }
  return (
    <>
      <div
        className="vsc-popover-scrim"
        onClick={close}
        onContextMenu={(event) => {
          event.preventDefault();
          close();
        }}
      />
      <div
        className="popover-body vsc-context-menu"
        style={{ left: `${position.x}px`, top: `${position.y}px` }}
        role="menu"
        data-testid="column-chooser"
      >
        <div className="menu">
          {COLUMN_ORDER.map((id) => renderChooserItem(props, id))}
          <div className="menu-sep" />
          <div
            className="menu-item vsc-menu-item-indent"
            role="menuitem"
            onClick={() => {
              props.onColumnsChange(DEFAULT_COLUMNS);
              props.onGraphResize(undefined);
              close();
            }}
          >
            Reset columns
          </div>
        </div>
      </div>
    </>
  );
}

function renderChooserItem(props: GridHeaderProps, id: ColumnId): ReactElement {
  const isShown = !props.columns.hidden.includes(id);
  return (
    <div
      key={id}
      className={menuItemClass(isShown)}
      role="menuitemcheckbox"
      aria-checked={isShown}
      onClick={() => props.onColumnsChange(toggleColumn(props.columns, id))}
    >
      {renderShownCheck(isShown)}
      {COLUMN_TITLES[id]}
    </div>
  );
}

function renderShownCheck(isShown: boolean): ReactElement | undefined {
  if (!isShown) {
    return undefined;
  }
  return <Icon name="checkBold" size={15} />;
}

export function GridHeader(props: GridHeaderProps): ReactElement {
  const [chooser, setChooser] = useState<{ readonly x: number; readonly y: number } | undefined>(undefined);
  return (
    <div
      className="grid-header"
      onContextMenu={(event) => {
        // The column chooser is the webview's own menu: VS Code's native one has nothing for the header
        event.preventDefault();
        setChooser({ x: event.clientX, y: event.clientY });
      }}
    >
      <div
        className="grid-header-cell grid-header-graph"
        style={{ width: `${props.graphWidth}px` }}
        data-testid="graph-header"
      >
        <div
          className="vsc-col-resize"
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize the graph column"
          title="Drag to resize; double-click to fit the lanes"
          data-testid="graph-resize"
          onMouseDown={(event) =>
            startDrag(event, props.graphWidth, 1, props.graphMinWidth, props.onGraphResize)
          }
          onDoubleClick={() => props.onGraphResize(undefined)}
        />
      </div>
      <div className="grid-header-cell" style={{ flex: 1 }}>
        Message
      </div>
      {visibleColumns(props.columns).map((id) => renderColumn(props, id))}
      {renderChooser(props, chooser, () => setChooser(undefined))}
    </div>
  );
}
