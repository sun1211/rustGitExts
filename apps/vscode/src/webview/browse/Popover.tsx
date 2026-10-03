/** The design's popover (`.popover` + `.popover-body` + caret): a trigger and a menu that closes on outside click or Escape. */
import { useEffect, useState, type ReactElement, type ReactNode } from "react";

export interface PopoverProps {
  /** Renders the trigger; `toggle` flips the menu, `isOpen` lets it show a pressed state. */
  readonly renderTrigger: (isOpen: boolean, toggle: () => void, open: () => void) => ReactNode;
  /** Renders the menu content; `close` dismisses the popover (call it after an action). */
  readonly renderBody: (close: () => void) => ReactNode;
  readonly width: number;
  /** Anchor the menu to the trigger's right edge (for triggers at the end of the toolbar). */
  readonly alignRight?: boolean;
  readonly onOpen?: () => void;
}

function bodyClass(alignRight: boolean): string {
  return alignRight
    ? "popover-body popover-body-right vsc-popover-body vsc-popover-body-right"
    : "popover-body vsc-popover-body";
}

function renderOpenBody(props: PopoverProps, close: () => void): ReactElement {
  return (
    <>
      <div className="vsc-popover-scrim" onClick={close} data-testid="popover-scrim" />
      <div className={bodyClass(props.alignRight === true)} style={{ width: `${props.width}px` }} role="menu">
        <div className="menu">{props.renderBody(close)}</div>
      </div>
    </>
  );
}

function renderBodyIf(isOpen: boolean, props: PopoverProps, close: () => void): ReactElement | undefined {
  return isOpen ? renderOpenBody(props, close) : undefined;
}

export function Popover(props: PopoverProps): ReactElement {
  const [isOpen, setIsOpen] = useState(false);
  const close = (): void => setIsOpen(false);
  const toggle = (): void => setIsOpen((value) => !value);
  const open = (): void => {
    setIsOpen(true);
    props.onOpen?.();
  };

  useEffect(() => {
    if (!isOpen) {
      return;
    }
    const onKey = (event: KeyboardEvent): void => {
      if (event.key === "Escape") {
        setIsOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isOpen]);

  return (
    <div className="popover" style={{ display: "inline-flex" }}>
      {props.renderTrigger(
        isOpen,
        () => {
          if (!isOpen) {
            props.onOpen?.();
          }
          toggle();
        },
        open,
      )}
      {renderBodyIf(isOpen, props, close)}
    </div>
  );
}

/** A menu row. `checked` rows use the design's active style with a check mark; others are indented to align. */
export function menuItemClass(checked: boolean): string {
  return checked ? "menu-item menu-item-active" : "menu-item vsc-menu-item-indent";
}
