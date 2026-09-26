/** `TabControl`: the original's `TabControl`/`FullBleedTabControl` — a tab strip plus the active page. */
import { useRef, type KeyboardEvent, type ReactElement, type ReactNode } from "react";
import { Icon } from "./icon.js";
import { stripMnemonic } from "./menu-model.js";

export interface TabSpec {
  readonly id: string;
  readonly title: string;
  readonly icon?: string | undefined;
  readonly hidden?: boolean | undefined;
  readonly content: ReactNode;
}

/**
 * How the strip looks in the mac skin (docs/design/mac-refresh components): `segmented` is the pill
 * group of the main window's lower pane, `underline` the quieter text tabs inside dialogs.
 */
export type TabVariant = "segmented" | "underline";

export interface TabControlProps {
  readonly tabs: readonly TabSpec[];
  readonly selectedId: string;
  readonly onSelect: (id: string) => void;
  /** Keep inactive pages mounted (hidden) so their state (scroll, selection) survives tab switches. */
  readonly keepMounted?: boolean | undefined;
  readonly className?: string | undefined;
  readonly testId?: string | undefined;
  /** Where the strip sits; the original's main tab control is at the top of the lower pane. */
  readonly position?: "top" | "bottom" | undefined;
  readonly variant?: TabVariant | undefined;
}

export function TabControl(props: TabControlProps): ReactElement {
  const stripRef = useRef<HTMLDivElement>(null);
  const tabs = props.tabs.filter(isVisibleTab);

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    const step = getArrowStep(event.key);
    if (step === 0) {
      return;
    }
    event.preventDefault();
    const index = tabs.findIndex((tab) => tab.id === props.selectedId);
    const next = tabs[(index + step + tabs.length) % tabs.length];
    if (next !== undefined) {
      props.onSelect(next.id);
    }
  }

  function renderTabButton(tab: TabSpec): ReactElement {
    const isSelected = tab.id === props.selectedId;
    return (
      <button
        key={tab.id}
        type="button"
        role="tab"
        aria-selected={isSelected}
        tabIndex={getTabIndex(isSelected)}
        className={getTabClassName(isSelected)}
        data-testid={`tab-${tab.id}`}
        onClick={() => props.onSelect(tab.id)}
      >
        <Icon name={tab.icon} />
        <span>{stripMnemonic(tab.title)}</span>
      </button>
    );
  }

  return (
    <div className={getTabControlClassName(props.className, props.position, props.variant)} data-testid={props.testId}>
      <div ref={stripRef} className="ui-tabs-strip" role="tablist" onKeyDown={handleKeyDown}>
        {tabs.map(renderTabButton)}
      </div>
      <div className="ui-tabs-pages">{renderPages(tabs, props.selectedId, props.keepMounted === true)}</div>
    </div>
  );
}

function isVisibleTab(tab: TabSpec): boolean {
  return tab.hidden !== true;
}

function getArrowStep(key: string): number {
  if (key === "ArrowRight") {
    return 1;
  }
  if (key === "ArrowLeft") {
    return -1;
  }
  return 0;
}

function getTabIndex(isSelected: boolean): number {
  if (isSelected) {
    return 0;
  }
  return -1;
}

function getTabClassName(isSelected: boolean): string {
  if (isSelected) {
    return "ui-tab ui-tab-selected";
  }
  return "ui-tab";
}

function getTabControlClassName(className: string | undefined, position: "top" | "bottom" | undefined, variant: TabVariant | undefined): string {
  const classes = ["ui-tabs", `ui-tabs-${getTabVariant(variant)}`];
  if (position === "bottom") {
    classes.push("ui-tabs-bottom");
  }
  if (className !== undefined) {
    classes.push(className);
  }
  return classes.join(" ");
}

function getTabVariant(variant: TabVariant | undefined): TabVariant {
  if (variant === undefined) {
    return "underline";
  }
  return variant;
}

function renderPages(tabs: readonly TabSpec[], selectedId: string, keepMounted: boolean): readonly ReactElement[] {
  const pages: ReactElement[] = [];
  for (const tab of tabs) {
    const isSelected = tab.id === selectedId;
    if (isSelected || keepMounted) {
      pages.push(
        <div key={tab.id} className="ui-tabs-page" role="tabpanel" hidden={!isSelected}>
          {tab.content}
        </div>,
      );
    }
  }
  return pages;
}
