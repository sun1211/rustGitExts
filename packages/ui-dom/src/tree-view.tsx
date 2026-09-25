/**
 * `TreeView`: a generic hierarchical list (the original's `TreeView`/`MultiSelectTreeView`): expand/
 * collapse, single or multi selection (ctrl/shift), keyboard navigation, context menu and
 * activation callbacks. Node content is data (`TreeNodeSpec`) so the left panel, file tree and
 * changed-files list share one implementation.
 */
import { useMemo, useRef, type DragEvent as ReactDragEvent, type KeyboardEvent, type MouseEvent as ReactMouseEvent, type ReactElement, type ReactNode } from "react";
import { Icon } from "./icon.js";

export interface TreeNodeSpec {
  readonly id: string;
  readonly label: ReactNode;
  readonly icon?: string | undefined;
  readonly children?: readonly TreeNodeSpec[] | undefined;
  /** Trailing content (ahead/behind badge, status text). */
  readonly badge?: ReactNode;
  readonly tooltip?: string | undefined;
  readonly muted?: boolean | undefined;
  readonly bold?: boolean | undefined;
  readonly className?: string | undefined;
  /** Not selectable (group headers in a status list). */
  readonly selectable?: boolean | undefined;
}

export interface TreeViewProps {
  readonly nodes: readonly TreeNodeSpec[];
  readonly expandedIds: ReadonlySet<string>;
  readonly onToggle: (id: string, expanded: boolean) => void;
  readonly selectedIds: ReadonlySet<string>;
  readonly onSelect: (ids: readonly string[], node: TreeNodeSpec) => void;
  readonly multiSelect?: boolean | undefined;
  readonly onActivate?: ((node: TreeNodeSpec) => void) | undefined;
  /** Rows become draggable and this runs when one is dragged (the app starts an OS drag of the file). */
  readonly onDragStartNode?: ((node: TreeNodeSpec, event: ReactDragEvent) => void) | undefined;
  readonly onContextMenu?: ((node: TreeNodeSpec | undefined, event: ReactMouseEvent) => void) | undefined;
  readonly showRootLines?: boolean | undefined;
  readonly className?: string | undefined;
  readonly emptyMessage?: ReactNode;
  readonly testId?: string | undefined;
  readonly ariaLabel?: string | undefined;
  readonly indent?: number | undefined;
}

interface FlatNode {
  readonly node: TreeNodeSpec;
  readonly depth: number;
  readonly hasChildren: boolean;
  readonly isExpanded: boolean;
}

const DEFAULT_INDENT = 16;

/** Flattens the visible part of the tree in display order. */
export function flattenTree(nodes: readonly TreeNodeSpec[], expandedIds: ReadonlySet<string>): readonly FlatNode[] {
  const flat: FlatNode[] = [];
  const visit = (list: readonly TreeNodeSpec[], depth: number): void => {
    for (const node of list) {
      const hasChildren = node.children !== undefined && node.children.length > 0;
      const isExpanded = hasChildren && expandedIds.has(node.id);
      flat.push({ node, depth, hasChildren, isExpanded });
      if (isExpanded && node.children !== undefined) {
        visit(node.children, depth + 1);
      }
    }
  };
  visit(nodes, 0);
  return flat;
}

export function TreeView(props: TreeViewProps): ReactElement {
  const flat = useMemo(() => flattenTree(props.nodes, props.expandedIds), [props.nodes, props.expandedIds]);
  const anchorId = useRef<string | undefined>(undefined);
  const indent = getIndent(props.indent);

  function selectFromClick(event: ReactMouseEvent, item: FlatNode): void {
    if (item.node.selectable === false) {
      return;
    }
    const ids = computeSelection(flat, props, item.node.id, event, anchorId.current);
    if (!event.shiftKey) {
      anchorId.current = item.node.id;
    }
    props.onSelect(ids, item.node);
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    const currentIndex = flat.findIndex((item) => props.selectedIds.has(item.node.id));
    const current = flat[currentIndex];
    const handled = handleTreeKey(event.key, flat, currentIndex, current, props);
    if (handled) {
      event.preventDefault();
    }
  }

  function renderRow(item: FlatNode): ReactElement {
    const isSelected = props.selectedIds.has(item.node.id);
    return (
      <div
        key={item.node.id}
        className={getRowClassName(item, isSelected)}
        role="treeitem"
        aria-selected={isSelected}
        aria-expanded={getAriaExpanded(item)}
        aria-level={item.depth + 1}
        title={item.node.tooltip}
        data-node-id={item.node.id}
        data-depth={item.depth}
        draggable={props.onDragStartNode !== undefined}
        onDragStart={(event) => props.onDragStartNode?.(item.node, event)}
        style={{ paddingLeft: 4 + item.depth * indent }}
        onClick={(event) => selectFromClick(event, item)}
        onDoubleClick={() => activate(item)}
        onContextMenu={(event) => handleContextMenu(event, item)}
      >
        {renderTwisty(item, props)}
        <Icon name={item.node.icon} />
        <span className="ui-tree-label">{item.node.label}</span>
        {renderBadge(item.node.badge)}
      </div>
    );
  }

  function activate(item: FlatNode): void {
    if (item.hasChildren) {
      props.onToggle(item.node.id, !item.isExpanded);
    }
    props.onActivate?.(item.node);
  }

  function handleContextMenu(event: ReactMouseEvent, item: FlatNode): void {
    if (props.onContextMenu === undefined) {
      return;
    }
    // Right-clicking an unselected row selects it first, like the original's `TreeView`.
    if (!props.selectedIds.has(item.node.id)) {
      props.onSelect([item.node.id], item.node);
    }
    props.onContextMenu(item.node, event);
  }

  return (
    <div
      className={getTreeClassName(props.className)}
      role="tree"
      tabIndex={0}
      aria-label={props.ariaLabel}
      aria-multiselectable={props.multiSelect}
      data-testid={props.testId}
      onKeyDown={handleKeyDown}
      onContextMenu={(event) => props.onContextMenu?.(undefined, event)}
    >
      {flat.map(renderRow)}
      {renderEmpty(flat.length, props.emptyMessage)}
    </div>
  );
}

function getIndent(indent: number | undefined): number {
  if (indent === undefined) {
    return DEFAULT_INDENT;
  }
  return indent;
}

function getTreeClassName(className: string | undefined): string {
  if (className === undefined) {
    return "ui-tree";
  }
  return `ui-tree ${className}`;
}

function getRowClassName(item: FlatNode, isSelected: boolean): string {
  const classes = ["ui-tree-row"];
  if (isSelected) {
    classes.push("ui-tree-row-selected");
  }
  if (item.node.muted === true) {
    classes.push("ui-tree-row-muted");
  }
  if (item.node.bold === true) {
    classes.push("ui-tree-row-bold");
  }
  if (item.node.className !== undefined) {
    classes.push(item.node.className);
  }
  return classes.join(" ");
}

function getAriaExpanded(item: FlatNode): boolean | undefined {
  if (!item.hasChildren) {
    return undefined;
  }
  return item.isExpanded;
}

function renderTwisty(item: FlatNode, props: TreeViewProps): ReactElement {
  if (!item.hasChildren) {
    return <span className="ui-tree-twisty ui-tree-twisty-empty" />;
  }
  return (
    <span
      className="ui-tree-twisty"
      role="button"
      aria-label={getTwistyLabel(item.isExpanded)}
      onClick={(event) => {
        event.stopPropagation();
        props.onToggle(item.node.id, !item.isExpanded);
      }}
    >
      {getTwistyGlyph(item.isExpanded)}
    </span>
  );
}

function getTwistyLabel(isExpanded: boolean): string {
  if (isExpanded) {
    return "Collapse";
  }
  return "Expand";
}

function getTwistyGlyph(isExpanded: boolean): string {
  if (isExpanded) {
    return "▾";
  }
  return "▸";
}

function renderBadge(badge: ReactNode): ReactElement | undefined {
  if (badge === undefined) {
    return undefined;
  }
  return <span className="ui-tree-badge">{badge}</span>;
}

function renderEmpty(count: number, message: ReactNode): ReactElement | undefined {
  if (count > 0 || message === undefined) {
    return undefined;
  }
  return <div className="ui-tree-empty">{message}</div>;
}

function computeSelection(
  flat: readonly FlatNode[],
  props: TreeViewProps,
  clickedId: string,
  event: ReactMouseEvent,
  anchor: string | undefined,
): readonly string[] {
  if (props.multiSelect !== true) {
    return [clickedId];
  }
  if (event.shiftKey && anchor !== undefined) {
    return computeRange(flat, anchor, clickedId);
  }
  if (event.ctrlKey || event.metaKey) {
    return toggleId(props.selectedIds, clickedId);
  }
  return [clickedId];
}

function computeRange(flat: readonly FlatNode[], fromId: string, toId: string): readonly string[] {
  const from = flat.findIndex((item) => item.node.id === fromId);
  const to = flat.findIndex((item) => item.node.id === toId);
  if (from === -1 || to === -1) {
    return [toId];
  }
  const [start, end] = from < to ? [from, to] : [to, from];
  return flat
    .slice(start, end + 1)
    .filter((item) => item.node.selectable !== false)
    .map((item) => item.node.id);
}

function toggleId(selected: ReadonlySet<string>, id: string): readonly string[] {
  const next = new Set(selected);
  if (next.has(id)) {
    next.delete(id);
  } else {
    next.add(id);
  }
  return [...next];
}

function handleTreeKey(key: string, flat: readonly FlatNode[], currentIndex: number, current: FlatNode | undefined, props: TreeViewProps): boolean {
  switch (key) {
    case "ArrowDown":
      return moveSelection(flat, currentIndex, 1, props);
    case "ArrowUp":
      return moveSelection(flat, currentIndex, -1, props);
    case "Home":
      return selectAt(flat, 0, props);
    case "End":
      return selectAt(flat, flat.length - 1, props);
    case "ArrowRight":
      return expandOrDescend(flat, currentIndex, current, props);
    case "ArrowLeft":
      return collapseOrAscend(flat, currentIndex, current, props);
    case "Enter":
      return activateCurrent(current, props);
    default:
      return false;
  }
}

function selectAt(flat: readonly FlatNode[], index: number, props: TreeViewProps): boolean {
  const target = flat[index];
  if (target === undefined) {
    return false;
  }
  props.onSelect([target.node.id], target.node);
  return true;
}

function moveSelection(flat: readonly FlatNode[], currentIndex: number, step: number, props: TreeViewProps): boolean {
  let index = currentIndex + step;
  // Skip non-selectable group headers.
  while (flat[index] !== undefined && flat[index]?.node.selectable === false) {
    index += step;
  }
  if (currentIndex === -1) {
    index = 0;
  }
  return selectAt(flat, index, props);
}

function expandOrDescend(flat: readonly FlatNode[], currentIndex: number, current: FlatNode | undefined, props: TreeViewProps): boolean {
  if (current === undefined || !current.hasChildren) {
    return false;
  }
  if (!current.isExpanded) {
    props.onToggle(current.node.id, true);
    return true;
  }
  return selectAt(flat, currentIndex + 1, props);
}

function collapseOrAscend(flat: readonly FlatNode[], currentIndex: number, current: FlatNode | undefined, props: TreeViewProps): boolean {
  if (current === undefined) {
    return false;
  }
  if (current.isExpanded) {
    props.onToggle(current.node.id, false);
    return true;
  }
  for (let index = currentIndex - 1; index >= 0; index -= 1) {
    const candidate = flat[index];
    if (candidate !== undefined && candidate.depth < current.depth) {
      return selectAt(flat, index, props);
    }
  }
  return false;
}

function activateCurrent(current: FlatNode | undefined, props: TreeViewProps): boolean {
  if (current === undefined) {
    return false;
  }
  props.onActivate?.(current.node);
  return true;
}
