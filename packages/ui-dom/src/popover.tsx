/**
 * `Popover`: a small floating panel anchored to a button (macOS style: rounded, with a shadow),
 * used for pickers that need more than a menu, such as the branch switcher with a search field.
 * Closes on Escape or a click outside, and puts focus on its first field.
 */
import { useEffect, useLayoutEffect, useRef, useState, type ReactElement, type ReactNode } from "react";
import { createPortal } from "react-dom";

export interface PopoverProps {
  /** The element the popover is attached to. */
  readonly anchor: HTMLElement | undefined;
  readonly onClose: () => void;
  readonly ariaLabel: string;
  readonly width?: number | undefined;
  readonly testId?: string | undefined;
  readonly children: ReactNode;
}

const MARGIN = 8;

/** Left-aligned under the anchor, slid back inside the viewport when it would overflow. */
export function placePopover(anchor: { readonly left: number; readonly bottom: number }, size: { readonly width: number; readonly height: number }, viewport: { readonly width: number; readonly height: number }): { readonly left: number; readonly top: number } {
  const left = Math.max(MARGIN, Math.min(anchor.left, viewport.width - size.width - MARGIN));
  const below = anchor.bottom + 4;
  // Flip above when there is no room below (but never above the top edge)
  const top = below + size.height + MARGIN > viewport.height ? Math.max(MARGIN, anchor.bottom - size.height - 40) : below;
  return { left, top };
}

export function Popover(props: PopoverProps): ReactElement | undefined {
  const rootRef = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ readonly left: number; readonly top: number }>({ left: -9999, top: -9999 });
  const onCloseRef = useRef(props.onClose);
  onCloseRef.current = props.onClose;

  useLayoutEffect(() => {
    const root = rootRef.current;
    if (root === null || props.anchor === undefined) {
      return;
    }
    const rect = props.anchor.getBoundingClientRect();
    const box = root.getBoundingClientRect();
    setPosition(placePopover({ left: rect.left, bottom: rect.bottom }, { width: box.width, height: box.height }, { width: window.innerWidth, height: window.innerHeight }));
  }, [props.anchor]);

  useEffect(() => {
    // Closed (no anchor): listen to nothing. Otherwise a hidden popover would swallow Escape from every dialog.
    if (props.anchor === undefined) {
      return undefined;
    }
    rootRef.current?.querySelector<HTMLElement>("input, button, [tabindex]")?.focus();
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onCloseRef.current();
      }
    };
    const onPointerDown = (event: PointerEvent): void => {
      const target = event.target;
      if (target instanceof Node && rootRef.current !== null && !rootRef.current.contains(target) && !(props.anchor?.contains(target) ?? false)) {
        onCloseRef.current();
      }
    };
    document.addEventListener("keydown", onKeyDown, true);
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      document.removeEventListener("keydown", onKeyDown, true);
      document.removeEventListener("pointerdown", onPointerDown, true);
    };
  }, [props.anchor]);

  if (props.anchor === undefined) {
    return undefined;
  }
  return createPortal(
    <div ref={rootRef} className="ui-popover" role="dialog" aria-label={props.ariaLabel} data-testid={props.testId} style={{ left: position.left, top: position.top, width: props.width }}>
      {props.children}
    </div>,
    document.body,
  );
}
