/**
 * `ToolStrip`: the original's toolbar (buttons, split buttons, drop-down buttons, separators,
 * labels and combo boxes) described as data. A split button has a primary click action plus a
 * drop-down menu; the drop-down is a `MenuPopup` anchored below the arrow.
 */
import { useState, type ReactElement, type ReactNode } from "react";
import { Spinner } from "./controls.js";
import { Icon } from "./icon.js";
import { MenuPopup } from "./menu.js";
import { toNativeMenu, useNativeMenuHost } from "./native-menu-host.js";
import { resolveMenuSource, stripMnemonic, type MenuSource } from "./menu-model.js";

export type ToolStripDisplay = "icon" | "text" | "both";

/**
 * How a button is drawn in the mac skin (docs/design/mac-refresh): `pill` is the borderless
 * repository/branch switcher, `primary` the one accent action of the bar, `plain` (default) the
 * bordered `.btn`. The classic skin ignores it.
 */
export type ToolStripTone = "plain" | "pill" | "primary" | "filter";

interface ToolStripItemBase {
  readonly id: string;
  readonly hidden?: boolean | undefined;
}

export interface ToolStripButtonItem extends ToolStripItemBase {
  readonly kind: "button";
  readonly label?: string | undefined;
  readonly icon?: string | undefined;
  readonly tooltip?: string | undefined;
  readonly display?: ToolStripDisplay | undefined;
  readonly onClick?: (() => void) | undefined;
  readonly disabled?: boolean | undefined;
  readonly checked?: boolean | undefined;
  /** Short text shown after the label (ahead/behind counts, dirty-file count). */
  readonly badge?: string | undefined;
  readonly tone?: ToolStripTone | undefined;
  /** A quiet word before the label ("Branches" in "Branches All ▾"). */
  readonly caption?: string | undefined;
  /** The action is running: a spinner takes the icon's place (design: the Refresh button reads "Refreshing…"). */
  readonly busy?: boolean | undefined;
}

export interface ToolStripSplitItem extends Omit<ToolStripButtonItem, "kind"> {
  readonly kind: "split";
  readonly menu: MenuSource;
}

export interface ToolStripDropdownItem extends Omit<ToolStripButtonItem, "kind" | "onClick"> {
  readonly kind: "dropdown";
  readonly menu: MenuSource;
}

export interface ToolStripSeparatorItem {
  readonly kind: "separator";
  readonly id?: string | undefined;
}

export interface ToolStripLabelItem extends ToolStripItemBase {
  readonly kind: "label";
  readonly text: string;
}

export interface ToolStripComboItem extends ToolStripItemBase {
  readonly kind: "combo";
  readonly value: string;
  readonly options: readonly string[];
  readonly onChange: (value: string) => void;
  /** Keys typed in the input, for a combo that also drives a result list (arrows, Enter, Escape). */
  readonly onKeyDown?: ((event: React.KeyboardEvent<HTMLInputElement>) => void) | undefined;
  readonly width?: number | undefined;
  readonly placeholder?: string | undefined;
  readonly tooltip?: string | undefined;
}

export interface ToolStripCustomItem extends ToolStripItemBase {
  readonly kind: "custom";
  readonly node: ReactNode;
}

export type ToolStripItem =
  | ToolStripButtonItem
  | ToolStripSplitItem
  | ToolStripDropdownItem
  | ToolStripSeparatorItem
  | ToolStripLabelItem
  | ToolStripComboItem
  | ToolStripCustomItem;

export interface ToolStripProps {
  readonly items: readonly ToolStripItem[];
  readonly className?: string | undefined;
  readonly label?: string | undefined;
  /** Right-click on empty toolbar space (the original's "show/hide toolbars" menu). */
  readonly onContextMenu?: ((event: React.MouseEvent) => void) | undefined;
  /** Disables every button/split/dropdown item (merged with each item's own `disabled`): a
   *  background operation is running and a second click on this toolbar would race it. */
  readonly disabled?: boolean | undefined;
}

/** `item.disabled` (its own state) or `props.disabled` (the whole strip is gated) disables it. */
function isItemDisabled(item: { readonly disabled?: boolean | undefined }, props: ToolStripProps): boolean {
  return item.disabled === true || props.disabled === true;
}

export function ToolStrip(props: ToolStripProps): ReactElement {
  const [openMenu, setOpenMenu] = useState<{ readonly id: string; readonly rect: DOMRect; readonly source: MenuSource } | undefined>(undefined);
  const items = removeRedundantSeparators(props.items.filter(isVisibleItem));
  const nativeHost = useNativeMenuHost();

  function renderItem(item: ToolStripItem, index: number): ReactElement {
    switch (item.kind) {
      case "separator":
        return <span key={`sep-${index}`} className="ui-toolstrip-separator" role="separator" />;
      case "label":
        return (
          <span key={item.id} className="ui-toolstrip-label">
            {stripMnemonic(item.text)}
          </span>
        );
      case "combo":
        return renderCombo(item);
      case "custom":
        return (
          <span key={item.id} className="ui-toolstrip-custom">
            {item.node}
          </span>
        );
      case "button":
        return renderButton(item);
      case "split":
        return renderSplit(item);
      case "dropdown":
        return renderDropdown(item);
    }
  }

  function renderButton(item: ToolStripButtonItem): ReactElement {
    return (
      <button
        key={item.id}
        type="button"
        className={getButtonClassName(item)}
        title={item.tooltip}
        aria-label={getAccessibleName(item)}
        disabled={isItemDisabled(item, props)}
        aria-pressed={item.checked}
        aria-busy={item.busy}
        data-testid={`toolbar-${item.id}`}
        onClick={item.onClick}
      >
        {renderButtonContent(item)}
      </button>
    );
  }

  function openDropdown(id: string, source: MenuSource, element: HTMLElement): void {
    const rect = element.getBoundingClientRect();
    // On macOS the drop-down is a native menu popped just under the button
    if (nativeHost !== undefined) {
      const plan = toNativeMenu(resolveMenuSource(source));
      void nativeHost.show(plan.items, { x: rect.left, y: rect.bottom }).then((chosen) => {
        if (chosen !== undefined) {
          plan.run(chosen);
        }
      });
      return;
    }
    setOpenMenu({ id, source, rect });
  }

  function renderSplit(item: ToolStripSplitItem): ReactElement {
    return (
      <span key={item.id} className={getSplitClassName(item)}>
        <button
          type="button"
          className={getButtonClassName(item)}
          title={item.tooltip}
          aria-label={getAccessibleName(item)}
          disabled={isItemDisabled(item, props)}
          aria-pressed={item.checked}
          data-testid={`toolbar-${item.id}`}
          onClick={item.onClick}
        >
          {renderButtonContent(item)}
        </button>
        <button
          type="button"
          className="ui-toolstrip-button ui-toolstrip-arrow"
          aria-label={getMenuButtonLabel(item)}
          disabled={props.disabled === true}
          data-testid={`toolbar-${item.id}-menu`}
          onClick={(event) => openDropdown(item.id, item.menu, getSplitAnchor(event.currentTarget))}
        >
          ▾
        </button>
      </span>
    );
  }

  function renderDropdown(item: ToolStripDropdownItem): ReactElement {
    return (
      <button
        key={item.id}
        type="button"
        className={getButtonClassName(item)}
        title={item.tooltip}
        aria-label={getAccessibleName(item)}
        disabled={isItemDisabled(item, props)}
        data-testid={`toolbar-${item.id}`}
        onClick={(event) => openDropdown(item.id, item.menu, event.currentTarget)}
      >
        {renderButtonContent(item)}
        <span className="ui-toolstrip-caret">▾</span>
      </button>
    );
  }

  function renderCombo(item: ToolStripComboItem): ReactElement {
    const listId = `ui-toolstrip-list-${item.id}`;
    return (
      <span key={item.id} className="ui-toolstrip-combo">
        <input
          type="text"
          className="ui-toolstrip-input"
          list={listId}
          value={item.value}
          placeholder={item.placeholder}
          title={item.tooltip}
          style={getComboStyle(item.width)}
          data-testid={`toolbar-${item.id}`}
          onChange={(event) => item.onChange(event.target.value)}
          onKeyDown={item.onKeyDown}
        />
        <datalist id={listId}>{item.options.map(renderDatalistOption)}</datalist>
      </span>
    );
  }

  return (
    <div className={getToolStripClassName(props.className)} role="toolbar" aria-label={props.label} onContextMenu={props.onContextMenu}>
      {items.map(renderItem)}
      {renderDropdownPopup(openMenu, () => setOpenMenu(undefined))}
    </div>
  );
}

function getMenuButtonLabel(item: ToolStripSplitItem): string {
  if (item.label === undefined) {
    return `${item.id} options`;
  }
  return `${item.label} options`;
}

/** The whole split button (not just its arrow) anchors the drop-down, like the original. */
function getSplitAnchor(arrow: HTMLElement): HTMLElement {
  if (arrow.parentElement === null) {
    return arrow;
  }
  return arrow.parentElement;
}

function renderDatalistOption(option: string): ReactElement {
  return <option key={option} value={option} />;
}

function getComboStyle(width: number | undefined): { readonly width: number } | undefined {
  if (width === undefined) {
    return undefined;
  }
  return { width };
}

function getToolStripClassName(className: string | undefined): string {
  if (className === undefined) {
    return "ui-toolstrip";
  }
  return `ui-toolstrip ${className}`;
}

function isVisibleItem(item: ToolStripItem): boolean {
  if (item.kind === "separator") {
    return true;
  }
  return item.hidden !== true;
}

/** A button with only an icon is named by its tooltip (VoiceOver would otherwise read nothing). */
function getAccessibleName(item: { readonly label?: string | undefined; readonly tooltip?: string | undefined; readonly display?: ToolStripDisplay | undefined }): string | undefined {
  const showsText = item.label !== undefined && item.display !== "icon";
  return showsText ? undefined : item.tooltip;
}

function removeRedundantSeparators(items: readonly ToolStripItem[]): readonly ToolStripItem[] {
  const result: ToolStripItem[] = [];
  for (const item of items) {
    const previous = result[result.length - 1];
    if (item.kind === "separator" && (previous === undefined || previous.kind === "separator")) {
      continue;
    }
    result.push(item);
  }
  const last = result[result.length - 1];
  if (last !== undefined && last.kind === "separator") {
    result.pop();
  }
  return result;
}

function getButtonClassName(item: ToolStripButtonItem | ToolStripSplitItem | ToolStripDropdownItem): string {
  const classes = ["ui-toolstrip-button", ...getToneClasses(item.tone)];
  if (item.checked === true) {
    classes.push("ui-toolstrip-button-checked");
  }
  if (isIconOnlyItem(item)) {
    classes.push("ui-toolstrip-button-icon");
  }
  return classes.join(" ");
}

function getSplitClassName(item: ToolStripSplitItem): string {
  return ["ui-toolstrip-split", ...getToneClasses(item.tone)].join(" ");
}

function getToneClasses(tone: ToolStripTone | undefined): readonly string[] {
  if (tone === undefined || tone === "plain") {
    return [];
  }
  return [`ui-toolstrip-${tone}`];
}

/** No visible text: the mac skin draws it as a 26px square, like an icon `.btn`. */
function isIconOnlyItem(item: ToolStripButtonItem | ToolStripSplitItem | ToolStripDropdownItem): boolean {
  return getDisplay(item) === "icon";
}

function getDisplay(item: ToolStripButtonItem | ToolStripSplitItem | ToolStripDropdownItem): ToolStripDisplay {
  if (item.display !== undefined) {
    return item.display;
  }
  if (item.icon === undefined) {
    return "text";
  }
  if (item.label === undefined) {
    return "icon";
  }
  return "both";
}

function renderButtonContent(item: ToolStripButtonItem | ToolStripSplitItem | ToolStripDropdownItem): ReactElement {
  const display = getDisplay(item);
  return (
    <>
      {renderButtonIcon(item, display)}
      {renderCaption(item.caption)}
      {renderButtonText(item, display)}
      {renderBadge(item.badge)}
    </>
  );
}

function renderCaption(caption: string | undefined): ReactElement | undefined {
  if (caption === undefined) {
    return undefined;
  }
  return <span className="ui-toolstrip-caption">{caption}</span>;
}

function renderButtonIcon(item: { readonly icon?: string | undefined; readonly busy?: boolean | undefined }, display: ToolStripDisplay): ReactElement | undefined {
  if (display === "text") {
    return undefined;
  }
  // Same slot and size as the glyph, so the button does not change width while it works
  if (item.busy === true) {
    return <Spinner size={15} />;
  }
  return <Icon name={item.icon} />;
}

function renderButtonText(item: { readonly label?: string | undefined }, display: ToolStripDisplay): ReactElement | undefined {
  if (display === "icon" || item.label === undefined) {
    return undefined;
  }
  return <span className="ui-toolstrip-text">{stripMnemonic(item.label)}</span>;
}

function renderBadge(badge: string | undefined): ReactElement | undefined {
  if (badge === undefined || badge.length === 0) {
    return undefined;
  }
  return <span className="ui-toolstrip-badge">{badge}</span>;
}

function renderDropdownPopup(
  openMenu: { readonly id: string; readonly rect: DOMRect; readonly source: MenuSource } | undefined,
  close: () => void,
): ReactElement | undefined {
  if (openMenu === undefined) {
    return undefined;
  }
  return <MenuPopup entries={resolveMenuSource(openMenu.source)} anchor={{ x: openMenu.rect.left, y: openMenu.rect.bottom, rect: openMenu.rect }} onClose={close} />;
}
