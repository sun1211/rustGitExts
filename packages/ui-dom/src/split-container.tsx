/**
 * `SplitContainer`: two resizable panes with a draggable splitter — the original's `SplitContainer`
 * (Orientation, FixedPanel, SplitterDistance, Panel1MinSize, Panel1Collapsed) expressed as flex
 * layout. `size` is the pixel size of the *fixed* panel; the other pane takes the remaining space,
 * so a window resize grows the flexible pane exactly as `FixedPanel` did in WinForms.
 */
import { useRef, type KeyboardEvent, type PointerEvent as ReactPointerEvent, type ReactElement, type ReactNode } from "react";

export type SplitDirection = "row" | "column";

export interface SplitContainerProps {
  /** `row`: panes side by side (vertical splitter); `column`: panes stacked (horizontal splitter). */
  readonly direction: SplitDirection;
  readonly first: ReactNode;
  readonly second: ReactNode;
  /** Pixel size of the fixed pane. */
  readonly size: number;
  readonly onSizeChange: (size: number) => void;
  readonly fixedPanel?: "first" | "second" | undefined;
  readonly minFirst?: number | undefined;
  readonly minSecond?: number | undefined;
  /** Hides one pane entirely (the original's `Panel1Collapsed`/`Panel2Collapsed`). */
  readonly collapsed?: "first" | "second" | undefined;
  readonly splitterSize?: number | undefined;
  readonly className?: string | undefined;
  readonly testId?: string | undefined;
}

const DEFAULT_SPLITTER_SIZE = 5;
const KEYBOARD_STEP = 16;

export function SplitContainer(props: SplitContainerProps): ReactElement {
  const containerRef = useRef<HTMLDivElement>(null);
  const fixedPanel = getFixedPanel(props.fixedPanel);
  const splitterSize = getSplitterSize(props.splitterSize);
  const minFirst = getMin(props.minFirst);
  const minSecond = getMin(props.minSecond);

  function clamp(size: number, total: number): number {
    // The fixed pane may not squeeze the flexible one below its own minimum.
    const fixedMin = fixedPanel === "first" ? minFirst : minSecond;
    const flexibleMin = fixedPanel === "first" ? minSecond : minFirst;
    const max = Math.max(fixedMin, total - flexibleMin - splitterSize);
    return Math.min(Math.max(size, fixedMin), max);
  }

  function handlePointerDown(event: ReactPointerEvent<HTMLDivElement>): void {
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
  }

  function handlePointerMove(event: ReactPointerEvent<HTMLDivElement>): void {
    if (!event.currentTarget.hasPointerCapture(event.pointerId)) {
      return;
    }
    const container = containerRef.current;
    if (container === null) {
      return;
    }
    const rect = container.getBoundingClientRect();
    const total = props.direction === "row" ? rect.width : rect.height;
    const pointer = props.direction === "row" ? event.clientX - rect.left : event.clientY - rect.top;
    const rawSize = fixedPanel === "first" ? pointer - splitterSize / 2 : total - pointer - splitterSize / 2;
    props.onSizeChange(Math.round(clamp(rawSize, total)));
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    const delta = getKeyboardDelta(event.key, props.direction, fixedPanel);
    if (delta === 0) {
      return;
    }
    event.preventDefault();
    const container = containerRef.current;
    const total = getContainerExtent(container, props.direction);
    props.onSizeChange(Math.round(clamp(props.size + delta, total)));
  }

  return (
    <div
      ref={containerRef}
      className={getSplitClassName(props.direction, props.className)}
      data-testid={props.testId}
    >
      {renderPane("first", props, fixedPanel)}
      {renderSplitter(props, splitterSize, handlePointerDown, handlePointerMove, handleKeyDown)}
      {renderPane("second", props, fixedPanel)}
    </div>
  );
}

function getFixedPanel(fixed: "first" | "second" | undefined): "first" | "second" {
  if (fixed === undefined) {
    return "first";
  }
  return fixed;
}

function getSplitterSize(size: number | undefined): number {
  if (size === undefined) {
    return DEFAULT_SPLITTER_SIZE;
  }
  return size;
}

function getMin(min: number | undefined): number {
  if (min === undefined) {
    return 0;
  }
  return min;
}

function getSplitClassName(direction: SplitDirection, className: string | undefined): string {
  const base = `ui-split ui-split-${direction}`;
  if (className === undefined) {
    return base;
  }
  return `${base} ${className}`;
}

function getContainerExtent(container: HTMLElement | null, direction: SplitDirection): number {
  if (container === null) {
    return Number.MAX_SAFE_INTEGER;
  }
  const rect = container.getBoundingClientRect();
  if (direction === "row") {
    return rect.width;
  }
  return rect.height;
}

function getKeyboardDelta(key: string, direction: SplitDirection, fixedPanel: "first" | "second"): number {
  const growKey = direction === "row" ? "ArrowRight" : "ArrowDown";
  const shrinkKey = direction === "row" ? "ArrowLeft" : "ArrowUp";
  if (key !== growKey && key !== shrinkKey) {
    return 0;
  }
  // Moving the splitter toward the end grows the first pane but shrinks the second.
  const towardEnd = key === growKey;
  const growsFixed = towardEnd === (fixedPanel === "first");
  if (growsFixed) {
    return KEYBOARD_STEP;
  }
  return -KEYBOARD_STEP;
}

function renderPane(which: "first" | "second", props: SplitContainerProps, fixedPanel: "first" | "second"): ReactElement | undefined {
  if (props.collapsed === which) {
    return undefined;
  }
  const isFixed = fixedPanel === which;
  const content = which === "first" ? props.first : props.second;
  const isOnlyPane = props.collapsed !== undefined;
  return (
    <div className={getPaneClassName(isFixed, isOnlyPane)} style={getPaneStyle(isFixed, isOnlyPane, props)}>
      {content}
    </div>
  );
}

function getPaneClassName(isFixed: boolean, isOnlyPane: boolean): string {
  if (isFixed && !isOnlyPane) {
    return "ui-split-pane ui-split-pane-fixed";
  }
  return "ui-split-pane ui-split-pane-flex";
}

function getPaneStyle(isFixed: boolean, isOnlyPane: boolean, props: SplitContainerProps): { readonly flexBasis: number } | undefined {
  if (!isFixed || isOnlyPane) {
    return undefined;
  }
  return { flexBasis: props.size };
}

function renderSplitter(
  props: SplitContainerProps,
  splitterSize: number,
  onPointerDown: (event: ReactPointerEvent<HTMLDivElement>) => void,
  onPointerMove: (event: ReactPointerEvent<HTMLDivElement>) => void,
  onKeyDown: (event: KeyboardEvent<HTMLDivElement>) => void,
): ReactElement | undefined {
  if (props.collapsed !== undefined) {
    return undefined;
  }
  return (
    <div
      className={`ui-splitter ui-splitter-${props.direction}`}
      role="separator"
      aria-orientation={getAriaOrientation(props.direction)}
      tabIndex={0}
      style={getSplitterStyle(props.direction, splitterSize)}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onKeyDown={onKeyDown}
    />
  );
}

function getAriaOrientation(direction: SplitDirection): "vertical" | "horizontal" {
  if (direction === "row") {
    return "vertical";
  }
  return "horizontal";
}

function getSplitterStyle(direction: SplitDirection, size: number): { readonly width: number } | { readonly height: number } {
  if (direction === "row") {
    return { width: size };
  }
  return { height: size };
}
