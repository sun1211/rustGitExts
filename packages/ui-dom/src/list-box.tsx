/** `ListBox`: a simple selectable list (the original's `ListBox`/`ListView` in dialogs). */
import type { KeyboardEvent, MouseEvent as ReactMouseEvent, ReactElement, ReactNode } from "react";

export interface ListBoxItem {
  readonly id: string;
  readonly content: ReactNode;
  readonly title?: string | undefined;
  readonly disabled?: boolean | undefined;
}

export interface ListBoxProps {
  readonly items: readonly ListBoxItem[];
  readonly selectedIds: ReadonlySet<string>;
  readonly onSelect: (ids: readonly string[]) => void;
  readonly multiSelect?: boolean | undefined;
  readonly onActivate?: ((id: string) => void) | undefined;
  readonly onContextMenu?: ((id: string | undefined, event: ReactMouseEvent) => void) | undefined;
  readonly emptyMessage?: ReactNode;
  readonly className?: string | undefined;
  readonly testId?: string | undefined;
  readonly ariaLabel?: string | undefined;
}

export function ListBox(props: ListBoxProps): ReactElement {
  function handleClick(event: ReactMouseEvent, item: ListBoxItem): void {
    if (item.disabled === true) {
      return;
    }
    if (props.multiSelect === true && (event.ctrlKey || event.metaKey)) {
      props.onSelect(toggle(props.selectedIds, item.id));
      return;
    }
    props.onSelect([item.id]);
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    const step = getStep(event.key);
    if (step === 0 || props.items.length === 0) {
      return;
    }
    event.preventDefault();
    const current = props.items.findIndex((item) => props.selectedIds.has(item.id));
    const next = props.items[Math.min(props.items.length - 1, Math.max(0, current + step))];
    if (next !== undefined) {
      props.onSelect([next.id]);
    }
  }

  function renderItem(item: ListBoxItem): ReactElement {
    return (
      <div
        key={item.id}
        role="option"
        aria-selected={props.selectedIds.has(item.id)}
        className={getItemClassName(props.selectedIds.has(item.id), item.disabled === true)}
        title={item.title}
        data-item-id={item.id}
        onClick={(event) => handleClick(event, item)}
        onDoubleClick={() => props.onActivate?.(item.id)}
        onContextMenu={(event) => props.onContextMenu?.(item.id, event)}
      >
        {item.content}
      </div>
    );
  }

  return (
    <div
      className={getListClassName(props.className)}
      role="listbox"
      tabIndex={0}
      aria-label={props.ariaLabel}
      aria-multiselectable={props.multiSelect}
      data-testid={props.testId}
      onKeyDown={handleKeyDown}
      onContextMenu={(event) => props.onContextMenu?.(undefined, event)}
    >
      {props.items.map(renderItem)}
      {renderEmpty(props.items.length, props.emptyMessage)}
    </div>
  );
}

function getStep(key: string): number {
  if (key === "ArrowDown") {
    return 1;
  }
  if (key === "ArrowUp") {
    return -1;
  }
  return 0;
}

function toggle(selected: ReadonlySet<string>, id: string): readonly string[] {
  const next = new Set(selected);
  if (next.has(id)) {
    next.delete(id);
  } else {
    next.add(id);
  }
  return [...next];
}

function getListClassName(className: string | undefined): string {
  if (className === undefined) {
    return "ui-list";
  }
  return `ui-list ${className}`;
}

function getItemClassName(isSelected: boolean, isDisabled: boolean): string {
  const classes = ["ui-list-item"];
  if (isSelected) {
    classes.push("ui-list-item-selected");
  }
  if (isDisabled) {
    classes.push("ui-list-item-disabled");
  }
  return classes.join(" ");
}

function renderEmpty(count: number, message: ReactNode): ReactElement | undefined {
  if (count > 0 || message === undefined) {
    return undefined;
  }
  return <div className="ui-list-empty">{message}</div>;
}
