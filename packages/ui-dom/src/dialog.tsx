/**
 * `Dialog`: the modal (or non-modal tool window) chrome the original's `Form`s used — title bar,
 * body, and a footer button row. The dialog is a `<form>`, so Enter in a text field submits it
 * (the original's `AcceptButton`) and Escape cancels it (`CancelButton`).
 */
import { createContext, useContext, useEffect, useRef, useState, type FormEvent, type PointerEvent as ReactPointerEvent, type ReactElement, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Icon } from "./icon.js";
import { Button } from "./controls.js";

/** Color of the title icon in the mac skin (docs/design/mac-refresh dialogs: branch sheets use the branch green, generic ones the accent). */
export type DialogIconTone = "accent" | "branch" | "tag" | "success" | "warning" | "danger";

export interface DialogProps {
  readonly title: string;
  readonly icon?: string | undefined;
  readonly iconTone?: DialogIconTone | undefined;
  readonly children: ReactNode;
  readonly footer?: ReactNode;
  readonly width?: number | undefined;
  readonly height?: number | undefined;
  readonly minWidth?: number | undefined;
  readonly minHeight?: number | undefined;
  /** Modal dialogs dim and block the window behind them; tool windows (command log) don't. */
  readonly modal?: boolean | undefined;
  readonly resizable?: boolean | undefined;
  readonly onClose: () => void;
  /** Called on Enter / the submit button; when omitted the dialog is not a form. */
  readonly onSubmit?: (() => void) | undefined;
  readonly testId?: string | undefined;
  readonly bodyClassName?: string | undefined;
  /** Overrides the presentation the skin would pick. */
  readonly presentation?: DialogPresentation | undefined;
  /**
   * The mac sheet drops its title row (the confirmation sheet leads with its own question, per
   * docs/design/mac-refresh dialogs). The title still names the dialog for assistive tech; the classic
   * window keeps its title bar.
   */
  readonly titleless?: boolean | undefined;
}

/**
 * How dialogs are presented. `window` is the classic floating, draggable dialog with a title bar.
 * The mac skin presents small forms as **sheets** (attached to the top of the window, no title bar
 * or close button) and large tools as **panels** (centered, titled, resizable). The app provides
 * the skin; components never sniff the platform.
 */
export type DialogStyle = "window" | "mac";
export type DialogPresentation = "window" | "sheet" | "panel";

const DialogStyleContext = createContext<DialogStyle>("window");
export const DialogStyleProvider = DialogStyleContext.Provider;

/** Panels are the big tools: resizable dialogs and anything 700 px or wider. Everything else is a sheet. */
export function resolvePresentation(style: DialogStyle, props: { readonly presentation?: DialogPresentation | undefined; readonly resizable?: boolean | undefined; readonly width?: number | undefined; readonly modal?: boolean | undefined }): DialogPresentation {
  if (props.presentation !== undefined) {
    return props.presentation;
  }
  if (style === "window") {
    return "window";
  }
  // Non-modal tool windows (the command log) stay real windows/panels, never sheets
  if (props.resizable === true || (props.width ?? 0) >= 700 || props.modal === false) {
    return "panel";
  }
  return "sheet";
}

let dialogCounter = 0;
/** Ids of the dialogs currently open, oldest first; only the last one reacts to Escape. */
const openDialogs: number[] = [];

export function Dialog(props: DialogProps): ReactElement {
  const style = useContext(DialogStyleContext);
  const presentation = resolvePresentation(style, props);
  const rootRef = useRef<HTMLDivElement>(null);
  const [offset, setOffset] = useState<{ readonly x: number; readonly y: number }>({ x: 0, y: 0 });
  const dragState = useRef<{ readonly startX: number; readonly startY: number; readonly origin: { readonly x: number; readonly y: number } } | undefined>(undefined);
  const [id] = useState(() => (dialogCounter += 1));
  const zIndex = 1000 + id;
  const onCloseRef = useRef(props.onClose);
  onCloseRef.current = props.onClose;

  useEffect(() => {
    const previouslyFocused = document.activeElement;
    focusFirstField(rootRef.current);
    openDialogs.push(id);
    // Escape closes the topmost dialog wherever focus is (after a menu closed, focus may be on the
    // page body, not inside the dialog); an open menu keeps Escape for itself.
    const onKeyDown = (event: globalThis.KeyboardEvent): void => {
      const isTopmost = openDialogs[openDialogs.length - 1] === id;
      // Escape and ⌘. (the macOS "Cancel" key) both dismiss the topmost dialog
      const isCancelKey = event.key === "Escape" || (event.key === "." && event.metaKey);
      if (isCancelKey && isTopmost && !event.defaultPrevented && document.querySelector("[data-menu-popup='true']") === null) {
        event.stopPropagation();
        onCloseRef.current();
      }
    };
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("keydown", onKeyDown);
      openDialogs.splice(openDialogs.indexOf(id), 1);
      if (previouslyFocused instanceof HTMLElement) {
        previouslyFocused.focus();
      }
    };
  }, [id]);

  function handleSubmit(event: FormEvent): void {
    event.preventDefault();
    // A dialog opened from inside another one (the commit chooser inside Create branch) is portalled to
    // <body>, but React still bubbles its submit event up the *component* tree. Without this the parent's
    // form would submit too, running its action before the user has finished with the inner dialog.
    event.stopPropagation();
    props.onSubmit?.();
  }

  function startDrag(event: ReactPointerEvent<HTMLDivElement>): void {
    // Only classic windows are draggable; sheets and panels stay where the window puts them
    if (presentation !== "window" || isInteractiveTarget(event.target)) {
      return;
    }
    event.currentTarget.setPointerCapture(event.pointerId);
    dragState.current = { startX: event.clientX, startY: event.clientY, origin: offset };
  }

  function moveDrag(event: ReactPointerEvent<HTMLDivElement>): void {
    const drag = dragState.current;
    if (drag === undefined) {
      return;
    }
    setOffset({ x: drag.origin.x + event.clientX - drag.startX, y: drag.origin.y + event.clientY - drag.startY });
  }

  function endDrag(): void {
    dragState.current = undefined;
  }

  return createPortal(
    <div className={getOverlayClassName(props.modal, presentation)} style={{ zIndex }} data-presentation={presentation}>
      <div
        ref={rootRef}
        className={getDialogClassName(props.resizable, presentation, props.titleless)}
        role="dialog"
        aria-label={props.title}
        aria-modal={props.modal !== false}
        data-testid={props.testId}
        style={getDialogStyle(props, offset)}
      >
        <div className="ui-dialog-titlebar" onPointerDown={startDrag} onPointerMove={moveDrag} onPointerUp={endDrag}>
          <Icon name={props.icon} className={getTitleIconClassName(props.iconTone)} />
          <span className="ui-dialog-title">{props.title}</span>
          <button type="button" className="ui-dialog-close" aria-label="Close" onClick={props.onClose}>
            {renderCloseGlyph()}
          </button>
        </div>
        <form className="ui-dialog-form" onSubmit={handleSubmit}>
          <div className={getBodyClassName(props.bodyClassName)}>{props.children}</div>
          {renderFooter(props.footer)}
        </form>
      </div>
    </div>,
    document.body,
  );
}

/** The design system's close glyph (`.panel-close`): a rounded cross, sized by the skin. */
function renderCloseGlyph(): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2.2} strokeLinecap="round" strokeLinejoin="round" width={11} height={11} aria-hidden="true">
      <path d="M6 6l12 12M18 6 6 18" />
    </svg>
  );
}

function getTitleIconClassName(tone: DialogIconTone | undefined): string {
  if (tone === undefined) {
    return "ui-dialog-icon ui-dialog-icon-accent";
  }
  return `ui-dialog-icon ui-dialog-icon-${tone}`;
}

function getOverlayClassName(modal: boolean | undefined, presentation: DialogPresentation): string {
  const base = modal === false ? "ui-dialog-overlay ui-dialog-overlay-modeless" : "ui-dialog-overlay";
  return `${base} ui-dialog-overlay-${presentation}`;
}

function getDialogClassName(resizable: boolean | undefined, presentation: DialogPresentation, titleless: boolean | undefined): string {
  const base = resizable === true ? "ui-dialog ui-dialog-resizable" : "ui-dialog";
  if (titleless === true) {
    return `${base} ui-dialog-${presentation} ui-dialog-titleless`;
  }
  return `${base} ui-dialog-${presentation}`;
}

function getBodyClassName(extra: string | undefined): string {
  if (extra === undefined) {
    return "ui-dialog-body";
  }
  return `ui-dialog-body ${extra}`;
}

function getDialogStyle(props: DialogProps, offset: { readonly x: number; readonly y: number }): Record<string, string | number> {
  const style: Record<string, string | number> = { transform: `translate(${offset.x}px, ${offset.y}px)` };
  if (props.width !== undefined) {
    style["width"] = props.width;
  }
  if (props.height !== undefined) {
    style["height"] = props.height;
  }
  if (props.minWidth !== undefined) {
    style["minWidth"] = props.minWidth;
  }
  if (props.minHeight !== undefined) {
    style["minHeight"] = props.minHeight;
  }
  return style;
}

function renderFooter(footer: ReactNode): ReactElement | undefined {
  if (footer === undefined) {
    return undefined;
  }
  return <div className="ui-dialog-footer">{footer}</div>;
}

function focusFirstField(root: HTMLElement | null): void {
  if (root === null) {
    return;
  }
  const autoFocus = root.querySelector<HTMLElement>("[autofocus], [data-autofocus]");
  const field = autoFocus ?? root.querySelector<HTMLElement>("input:not([type=checkbox]):not([type=radio]):not([disabled]), textarea:not([disabled]), select:not([disabled])");
  if (field !== null) {
    field.focus();
    return;
  }
  root.querySelector<HTMLElement>("button[type=submit]")?.focus();
}

function isInteractiveTarget(target: EventTarget): boolean {
  return target instanceof HTMLElement && target.closest("button, input, select, textarea") !== null;
}

/* ------------------------------------------------------------------------------------------ */

export interface DialogButtonsProps {
  readonly okLabel?: string | undefined;
  readonly cancelLabel?: string | undefined;
  readonly onCancel: () => void;
  readonly okDisabled?: boolean | undefined;
  readonly isBusy?: boolean | undefined;
  /** Extra buttons placed left of OK/Cancel (e.g. "Load"). */
  readonly extra?: ReactNode;
  readonly hideCancel?: boolean | undefined;
  /** No OK button (a progress sheet that only offers Stop while it runs). */
  readonly hideOk?: boolean | undefined;
  readonly okVariant?: "primary" | "danger" | "default" | undefined;
  /** Left-aligned content (a checkbox like "Remember choice"). */
  readonly leading?: ReactNode;
  /**
   * Starts with Cancel focused instead of the first field or OK, so Enter cancels: a destructive
   * action is never the default button (docs/design/mac-refresh dialogs).
   */
  readonly focusCancel?: boolean | undefined;
}

/** OK / Cancel row; OK is the form's submit button. */
export function DialogButtons(props: DialogButtonsProps): ReactElement {
  return (
    <>
      <span className="ui-dialog-footer-leading">{props.leading}</span>
      {/* While OK's action runs, the extra buttons (Load, Save, …) can't start a second one */}
      <fieldset className="ui-dialog-footer-extra" disabled={props.isBusy === true}>
        {props.extra}
      </fieldset>
      {renderOk(props)}
      {renderCancel(props)}
    </>
  );
}

function renderOk(props: DialogButtonsProps): ReactElement | undefined {
  if (props.hideOk === true) {
    return undefined;
  }
  return (
    <Button
      type="submit"
      variant={getOkVariant(props.okVariant)}
      label={getOkLabel(props.okLabel)}
      disabled={isOkDisabled(props)}
      loading={props.isBusy}
      testId="dialog-ok"
    />
  );
}

function isOkDisabled(props: DialogButtonsProps): boolean {
  return props.okDisabled === true || props.isBusy === true;
}

function getOkVariant(variant: "primary" | "danger" | "default" | undefined): "primary" | "danger" | "default" {
  if (variant === undefined) {
    return "primary";
  }
  return variant;
}

function getOkLabel(label: string | undefined): string {
  if (label === undefined) {
    return "OK";
  }
  return label;
}

function renderCancel(props: DialogButtonsProps): ReactElement | undefined {
  if (props.hideCancel === true) {
    return undefined;
  }
  return <Button label={getCancelLabel(props.cancelLabel)} testId="dialog-cancel" autoFocus={props.focusCancel} onClick={props.onCancel} />;
}

function getCancelLabel(label: string | undefined): string {
  if (label === undefined) {
    return "Cancel";
  }
  return label;
}
