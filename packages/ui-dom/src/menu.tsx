/**
 * Menus: the in-window `MenuStrip` (the original's classic menu bar), the floating `MenuPopup` it
 * and every context menu / split-button dropdown share, and `useContextMenu` for right-click menus.
 * Menus are described as data (`MenuEntry`) so the same definition feeds menu bar, toolbar and
 * context menu without three renderers drifting apart.
 */
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type MouseEvent as ReactMouseEvent, type ReactElement } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./icon.js";
import { toNativeMenu, useNativeMenuHost } from "./native-menu-host.js";
import { isSeparator, normalizeMenu, resolveMenuSource, stripMnemonic, type MenuEntry, type MenuItemSpec, type MenuSource } from "./menu-model.js";

const SUBMENU_OPEN_DELAY_MS = 120;
const VIEWPORT_MARGIN = 4;

export interface MenuAnchor {
  readonly x: number;
  readonly y: number;
  /** When set, the popup opens below this rect's bottom-left instead of at x/y (menu bar buttons). */
  readonly rect?: { readonly left: number; readonly top: number; readonly bottom: number; readonly right: number } | undefined;
}

export interface MenuPopupProps {
  readonly entries: readonly MenuEntry[];
  readonly anchor: MenuAnchor;
  /** Closes the whole menu tree (called after an item is chosen, or on Escape/outside click). */
  readonly onClose: () => void;
  readonly isSubmenu?: boolean | undefined;
  /** Called for a submenu when ArrowLeft asks to return to the parent. */
  readonly onExitSubmenu?: (() => void) | undefined;
}

export function MenuPopup(props: MenuPopupProps): ReactElement {
  const entries = normalizeMenu(props.entries);
  const rootRef = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ readonly left: number; readonly top: number }>(getInitialPosition(props.anchor));
  const [activeId, setActiveId] = useState<string | undefined>(undefined);
  const [openSubmenuId, setOpenSubmenuId] = useState<string | undefined>(undefined);
  const submenuTimer = useRef<number | undefined>(undefined);

  // Measure after first paint and clamp inside the viewport; a menu opened near the bottom/right
  // edge flips or slides instead of being cut off.
  useLayoutEffect(() => {
    const element = rootRef.current;
    if (element === null) {
      return;
    }
    setPosition(clampToViewport(props.anchor, element.getBoundingClientRect(), props.isSubmenu === true));
  }, [props.anchor, props.isSubmenu]);

  useEffect(() => {
    if (props.isSubmenu === true) {
      return undefined;
    }
    const onPointerDown = (event: PointerEvent): void => {
      const root = rootRef.current;
      const target = event.target;
      if (root !== null && target instanceof Node && !isInsideMenuTree(target)) {
        props.onClose();
      }
    };
    const onWindowBlur = (): void => props.onClose();
    document.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("blur", onWindowBlur);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("blur", onWindowBlur);
    };
  }, [props]);

  useEffect(() => {
    rootRef.current?.focus();
  }, []);

  useEffect(() => {
    return () => window.clearTimeout(submenuTimer.current);
  }, []);

  const selectableEntries = entries.filter(isSelectable);

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      props.onClose();
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      setActiveId(getNextActiveId(selectableEntries, activeId, event.key === "ArrowDown"));
      return;
    }
    if (event.key === "ArrowRight") {
      event.preventDefault();
      openActiveSubmenu(selectableEntries, activeId, setOpenSubmenuId);
      return;
    }
    if (event.key === "ArrowLeft") {
      handleArrowLeft(event, props.onExitSubmenu);
      return;
    }
    if (event.key === "Enter") {
      event.preventDefault();
      activateEntry(selectableEntries.find((entry) => entry.id === activeId), props.onClose, setOpenSubmenuId);
    }
  }

  function scheduleSubmenu(item: MenuItemSpec): void {
    window.clearTimeout(submenuTimer.current);
    setActiveId(item.id);
    submenuTimer.current = window.setTimeout(() => setOpenSubmenuId(getSubmenuIdFor(item)), SUBMENU_OPEN_DELAY_MS);
  }

  function renderEntry(entry: MenuEntry, index: number): ReactElement {
    if (isSeparator(entry)) {
      return <div key={`sep-${index}`} className="ui-menu-separator" role="separator" />;
    }
    return (
      <MenuRow
        key={entry.id}
        item={entry}
        isActive={entry.id === activeId}
        isSubmenuOpen={entry.id === openSubmenuId}
        onHover={scheduleSubmenu}
        onChoose={() => activateEntry(entry, props.onClose, setOpenSubmenuId)}
        onCloseAll={props.onClose}
        onExitSubmenu={() => setOpenSubmenuId(undefined)}
      />
    );
  }

  return createPortal(
    <div
      ref={rootRef}
      className="ui-menu-popup"
      role="menu"
      tabIndex={-1}
      data-menu-popup="true"
      style={{ left: position.left, top: position.top }}
      onKeyDown={handleKeyDown}
      onContextMenu={preventDefault}
    >
      {entries.map(renderEntry)}
    </div>,
    document.body,
  );
}

function preventDefault(event: ReactMouseEvent): void {
  event.preventDefault();
}

function isInsideMenuTree(target: Node): boolean {
  const element = target instanceof Element ? target : target.parentElement;
  if (element === null) {
    return false;
  }
  return element.closest("[data-menu-popup='true'], [data-menu-strip='true']") !== null;
}

function handleArrowLeft(event: KeyboardEvent<HTMLDivElement>, onExitSubmenu: (() => void) | undefined): void {
  if (onExitSubmenu === undefined) {
    return;
  }
  event.preventDefault();
  event.stopPropagation();
  onExitSubmenu();
}

function isSelectable(entry: MenuEntry): entry is MenuItemSpec {
  return !isSeparator(entry) && entry.disabled !== true;
}

function getNextActiveId(items: readonly MenuItemSpec[], currentId: string | undefined, forward: boolean): string | undefined {
  if (items.length === 0) {
    return undefined;
  }
  const currentIndex = items.findIndex((item) => item.id === currentId);
  if (currentIndex === -1) {
    return getFirstOrLast(items, forward);
  }
  const step = forward ? 1 : -1;
  return items[(currentIndex + step + items.length) % items.length]?.id;
}

function getFirstOrLast(items: readonly MenuItemSpec[], forward: boolean): string | undefined {
  if (forward) {
    return items[0]?.id;
  }
  return items[items.length - 1]?.id;
}

function getSubmenuIdFor(item: MenuItemSpec): string | undefined {
  if (item.children === undefined || item.disabled === true) {
    return undefined;
  }
  return item.id;
}

function openActiveSubmenu(items: readonly MenuItemSpec[], activeId: string | undefined, setOpen: (id: string | undefined) => void): void {
  const active = items.find((item) => item.id === activeId);
  if (active !== undefined) {
    setOpen(getSubmenuIdFor(active));
  }
}

function activateEntry(item: MenuItemSpec | undefined, close: () => void, setOpen: (id: string | undefined) => void): void {
  if (item === undefined || item.disabled === true) {
    return;
  }
  if (item.children !== undefined) {
    setOpen(item.id);
    return;
  }
  close();
  item.onSelect?.();
}

function getInitialPosition(anchor: MenuAnchor): { readonly left: number; readonly top: number } {
  if (anchor.rect !== undefined) {
    return { left: anchor.rect.left, top: anchor.rect.bottom };
  }
  return { left: anchor.x, top: anchor.y };
}

function clampToViewport(anchor: MenuAnchor, box: DOMRect, isSubmenu: boolean): { readonly left: number; readonly top: number } {
  const initial = getInitialPosition(anchor);
  let left = initial.left;
  let top = initial.top;
  const maxLeft = window.innerWidth - box.width - VIEWPORT_MARGIN;
  const maxTop = window.innerHeight - box.height - VIEWPORT_MARGIN;
  if (left > maxLeft) {
    // A submenu flips to the parent's left side; a top-level menu just slides in.
    left = getFlippedLeft(anchor, box, isSubmenu, maxLeft);
  }
  if (top > maxTop) {
    top = Math.max(VIEWPORT_MARGIN, maxTop);
  }
  return { left: Math.max(VIEWPORT_MARGIN, left), top };
}

function getFlippedLeft(anchor: MenuAnchor, box: DOMRect, isSubmenu: boolean, maxLeft: number): number {
  if (isSubmenu && anchor.rect !== undefined) {
    return anchor.rect.left - box.width;
  }
  return maxLeft;
}

interface MenuRowProps {
  readonly item: MenuItemSpec;
  readonly isActive: boolean;
  readonly isSubmenuOpen: boolean;
  readonly onHover: (item: MenuItemSpec) => void;
  readonly onChoose: () => void;
  readonly onCloseAll: () => void;
  readonly onExitSubmenu: () => void;
}

function MenuRow(props: MenuRowProps): ReactElement {
  const rowRef = useRef<HTMLDivElement>(null);
  const item = props.item;
  return (
    <div
      ref={rowRef}
      className={getMenuRowClassName(props.isActive, item.disabled === true)}
      role={getMenuItemRole(item)}
      aria-checked={item.checked}
      aria-disabled={item.disabled}
      data-menu-id={item.id}
      title={item.tooltip}
      onMouseEnter={() => props.onHover(item)}
      onClick={props.onChoose}
    >
      <span className="ui-menu-check">{renderCheck(item)}</span>
      <span className="ui-menu-label">{stripMnemonic(item.label)}</span>
      <span className="ui-menu-shortcut">{item.shortcut}</span>
      <span className="ui-menu-arrow">{renderArrow(item)}</span>
      {renderSubmenu(props, rowRef)}
    </div>
  );
}

function getMenuItemRole(item: MenuItemSpec): string {
  if (item.checked !== undefined) {
    return "menuitemcheckbox";
  }
  return "menuitem";
}

function getMenuRowClassName(isActive: boolean, isDisabled: boolean): string {
  const classes = ["ui-menu-row"];
  if (isActive) {
    classes.push("ui-menu-row-active");
  }
  if (isDisabled) {
    classes.push("ui-menu-row-disabled");
  }
  return classes.join(" ");
}

function renderCheck(item: MenuItemSpec): ReactElement | undefined {
  if (item.checked === true) {
    return <span className="ui-menu-checkmark">✓</span>;
  }
  if (item.icon !== undefined) {
    return <Icon name={item.icon} />;
  }
  return undefined;
}

function renderArrow(item: MenuItemSpec): string | undefined {
  if (item.children === undefined) {
    return undefined;
  }
  return "▸";
}

function renderSubmenu(props: MenuRowProps, rowRef: { readonly current: HTMLDivElement | null }): ReactElement | undefined {
  const children = props.item.children;
  const row = rowRef.current;
  if (!props.isSubmenuOpen || children === undefined || row === null) {
    return undefined;
  }
  const rect = row.getBoundingClientRect();
  return (
    <MenuPopup
      entries={children}
      anchor={{ x: rect.right, y: rect.top, rect: { left: rect.right, top: rect.top, bottom: rect.top, right: rect.right } }}
      isSubmenu={true}
      onClose={props.onCloseAll}
      onExitSubmenu={props.onExitSubmenu}
    />
  );
}

/* ------------------------------------------------------------------------------------------ */

export interface MenuStripMenu {
  readonly id: string;
  readonly label: string;
  readonly entries: MenuSource;
  readonly hidden?: boolean | undefined;
}

export interface MenuStripProps {
  readonly menus: readonly MenuStripMenu[];
  readonly className?: string | undefined;
}

/** The classic top-level menu bar: click opens, hovering another top item while one is open switches. */
export function MenuStrip(props: MenuStripProps): ReactElement {
  const [openId, setOpenId] = useState<string | undefined>(undefined);
  const [rect, setRect] = useState<DOMRect | undefined>(undefined);
  const visibleMenus = props.menus.filter((menu) => menu.hidden !== true);

  const openMenu = useCallback((id: string, element: HTMLElement) => {
    setOpenId(id);
    setRect(element.getBoundingClientRect());
  }, []);
  const closeMenu = useCallback(() => setOpenId(undefined), []);

  function renderMenuButton(menu: MenuStripMenu): ReactElement {
    const isOpen = menu.id === openId;
    return (
      <button
        key={menu.id}
        type="button"
        className={getMenuButtonClassName(isOpen)}
        data-testid={`menu-${menu.id}`}
        onClick={(event) => toggleMenu(menu.id, event.currentTarget, isOpen)}
        onMouseEnter={(event) => switchIfOpen(menu.id, event.currentTarget)}
      >
        {stripMnemonic(menu.label)}
      </button>
    );
  }

  function toggleMenu(id: string, element: HTMLElement, isOpen: boolean): void {
    if (isOpen) {
      closeMenu();
      return;
    }
    openMenu(id, element);
  }

  function switchIfOpen(id: string, element: HTMLElement): void {
    if (openId !== undefined && openId !== id) {
      openMenu(id, element);
    }
  }

  return (
    <div className={getMenuStripClassName(props.className)} role="menubar" data-menu-strip="true">
      {visibleMenus.map(renderMenuButton)}
      {renderOpenMenu(visibleMenus, openId, rect, closeMenu)}
    </div>
  );
}

function getMenuStripClassName(className: string | undefined): string {
  if (className === undefined) {
    return "ui-menu-strip";
  }
  return `ui-menu-strip ${className}`;
}

function getMenuButtonClassName(isOpen: boolean): string {
  if (isOpen) {
    return "ui-menu-strip-button ui-menu-strip-button-open";
  }
  return "ui-menu-strip-button";
}

function renderOpenMenu(menus: readonly MenuStripMenu[], openId: string | undefined, rect: DOMRect | undefined, close: () => void): ReactElement | undefined {
  const menu = menus.find((candidate) => candidate.id === openId);
  if (menu === undefined || rect === undefined) {
    return undefined;
  }
  return (
    <MenuPopup
      // Re-resolved on every open so dynamic content (recent repositories) is always current.
      entries={resolveMenuSource(menu.entries)}
      anchor={{ x: rect.left, y: rect.bottom, rect }}
      onClose={close}
    />
  );
}

/* ------------------------------------------------------------------------------------------ */

export interface ContextMenuController {
  /** Opens a context menu at the pointer position of `event`. */
  readonly show: (event: { readonly clientX: number; readonly clientY: number; readonly preventDefault: () => void }, source: MenuSource) => void;
  readonly close: () => void;
  /** Render this once, anywhere in the component. */
  readonly element: ReactElement | undefined;
}

export function useContextMenu(): ContextMenuController {
  const [state, setState] = useState<{ readonly x: number; readonly y: number; readonly entries: readonly MenuEntry[] } | undefined>(undefined);
  const host = useNativeMenuHost();
  const close = useCallback(() => setState(undefined), []);
  const show = useCallback(
    (event: { readonly clientX: number; readonly clientY: number; readonly preventDefault: () => void }, source: MenuSource) => {
      event.preventDefault();
      const entries = resolveMenuSource(source);
      if (entries.length === 0) {
        return;
      }
      // A shell that can pop real OS menus (macOS) draws the menu; the page keeps the callbacks
      if (host !== undefined) {
        const plan = toNativeMenu(entries);
        void host.show(plan.items, { x: event.clientX, y: event.clientY }).then((id) => {
          if (id !== undefined) {
            plan.run(id);
          }
        });
        return;
      }
      setState({ x: event.clientX, y: event.clientY, entries });
    },
    [host],
  );
  return { show, close, element: renderContextMenu(state, close) };
}

function renderContextMenu(
  state: { readonly x: number; readonly y: number; readonly entries: readonly MenuEntry[] } | undefined,
  close: () => void,
): ReactElement | undefined {
  if (state === undefined) {
    return undefined;
  }
  return <MenuPopup entries={state.entries} anchor={{ x: state.x, y: state.y }} onClose={close} />;
}
