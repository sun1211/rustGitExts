/**
 * `TooltipHost`: draws the design's dark tooltip (docs/design/mac-refresh theme.css `.tooltip`)
 * for every element that has a `title`, instead of the OS one. Mounted once by the host app when it
 * runs the mac skin. On hover the element's `title` moves to `data-tooltip` (which silences the
 * native tooltip and lets a screen reader keep the name through `aria-label`), and after a short
 * delay the tooltip appears just below the element. Anything that presses, scrolls or leaves hides it.
 */
import { useEffect, useState, type ReactElement } from "react";

const SHOW_DELAY_MS = 500;
const GAP = 6;
const MARGIN = 8;

interface TooltipState {
  readonly text: string;
  readonly anchor: { readonly left: number; readonly top: number; readonly bottom: number };
}

/** Below-left of the anchor like the design's `top:32px; left:-6px`, kept inside the viewport. */
export function placeTooltip(anchor: { readonly left: number; readonly bottom: number; readonly top: number }, size: { readonly width: number; readonly height: number }, viewport: { readonly width: number; readonly height: number }): { readonly left: number; readonly top: number } {
  const left = Math.max(MARGIN, Math.min(anchor.left - 6, viewport.width - size.width - MARGIN));
  const below = anchor.bottom + GAP;
  // Flip above the anchor when there is no room underneath
  const top = below + size.height + MARGIN > viewport.height ? Math.max(MARGIN, anchor.top - size.height - GAP) : below;
  return { left, top };
}

/** The nearest ancestor (or self) carrying a tooltip, converting its `title` on first sight. */
function findTooltipTarget(target: EventTarget | null): HTMLElement | undefined {
  if (!(target instanceof Element)) {
    return undefined;
  }
  const element = target.closest<HTMLElement>("[title], [data-tooltip]");
  if (element === null) {
    return undefined;
  }
  const title = element.getAttribute("title");
  if (title !== null && title.length > 0) {
    element.setAttribute("data-tooltip", title);
    // The title was this control's only name when it has no text and no label of its own
    if (!element.hasAttribute("aria-label") && (element.textContent ?? "").trim().length === 0) {
      element.setAttribute("aria-label", title);
    }
    element.removeAttribute("title");
  }
  return element;
}

export function TooltipHost(): ReactElement | undefined {
  const [tooltip, setTooltip] = useState<TooltipState | undefined>(undefined);
  const [box, setBox] = useState<HTMLDivElement | null>(null);

  useEffect(() => {
    let timer: number | undefined;
    let current: HTMLElement | undefined;
    const hide = (): void => {
      window.clearTimeout(timer);
      current = undefined;
      setTooltip(undefined);
    };
    const onOver = (event: MouseEvent): void => {
      const element = findTooltipTarget(event.target);
      if (element === current) {
        return;
      }
      hide();
      const text = element?.getAttribute("data-tooltip");
      if (element === undefined || text === null || text === undefined || text.length === 0) {
        return;
      }
      current = element;
      timer = window.setTimeout(() => {
        const rect = element.getBoundingClientRect();
        setTooltip({ text, anchor: { left: rect.left, top: rect.top, bottom: rect.bottom } });
      }, SHOW_DELAY_MS);
    };
    document.addEventListener("mouseover", onOver, true);
    document.addEventListener("pointerdown", hide, true);
    document.addEventListener("keydown", hide, true);
    document.addEventListener("scroll", hide, true);
    window.addEventListener("blur", hide);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("mouseover", onOver, true);
      document.removeEventListener("pointerdown", hide, true);
      document.removeEventListener("keydown", hide, true);
      document.removeEventListener("scroll", hide, true);
      window.removeEventListener("blur", hide);
    };
  }, []);

  // Once measured, slide back inside the viewport (and above the anchor when it would run off the bottom)
  const placed = getPlacement(tooltip, box);
  if (tooltip === undefined) {
    return undefined;
  }
  return (
    <div ref={setBox} className="ui-tooltip" role="tooltip" style={{ left: placed.left, top: placed.top }}>
      {tooltip.text}
    </div>
  );
}

function getPlacement(tooltip: TooltipState | undefined, box: HTMLDivElement | null): { readonly left: number; readonly top: number } {
  if (tooltip === undefined) {
    return { left: 0, top: 0 };
  }
  if (box === null) {
    return { left: tooltip.anchor.left - 6, top: tooltip.anchor.bottom + GAP };
  }
  const size = box.getBoundingClientRect();
  return placeTooltip(tooltip.anchor, { width: size.width, height: size.height }, { width: window.innerWidth, height: window.innerHeight });
}
