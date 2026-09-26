/**
 * Window options and window-state persistence as pure functions, so the rules (which window style
 * on which platform, where a saved window may reappear) are unit-tested without Electron.
 */
import type { PlatformName } from "../domain/platform.js";

export type InterfaceStyleName = "native" | "classic";

/** The subset of Electron `BrowserWindow` options that depend on platform and style. */
export interface WindowChrome {
  readonly titleBarStyle: "default" | "hiddenInset";
  readonly trafficLightPosition: { readonly x: number; readonly y: number } | undefined;
  readonly vibrancy: "sidebar" | undefined;
  readonly visualEffectState: "followWindow" | undefined;
  readonly backgroundColor: string;
  readonly minWidth: number;
  readonly minHeight: number;
  /** Show the window only after the first paint (avoids a white flash in dark mode). */
  readonly showWhenReady: boolean;
}

/** Height of the unified toolbar the traffic lights sit in (design-language.md §1). */
export const MAC_TOOLBAR_HEIGHT = 52;
export const MAC_TRAFFIC_LIGHT_POSITION = { x: 16, y: 18 } as const;

/** Height of a utility window's own slim titlebar (design-system.html's `.util-titlebar`), shorter
 *  than the main window's unified toolbar since there is no toolbar content beside the lights. */
export const UTILITY_TRAFFIC_LIGHT_POSITION = { x: 12, y: 10 } as const;

const LIGHT_BACKGROUND = "#ffffff";
const DARK_BACKGROUND = "#1e1e1e";

export function windowChrome(platform: PlatformName, style: InterfaceStyleName, isDark: boolean): WindowChrome {
  const solid = isDark ? DARK_BACKGROUND : LIGHT_BACKGROUND;
  if (platform === "mac" && style === "native") {
    return {
      titleBarStyle: "hiddenInset",
      trafficLightPosition: MAC_TRAFFIC_LIGHT_POSITION,
      vibrancy: "sidebar",
      visualEffectState: "followWindow",
      // Fully transparent so the sidebar's vibrancy shows through; every other surface paints its own background
      backgroundColor: "#00000000",
      minWidth: 900,
      minHeight: 560,
      showWhenReady: true,
    };
  }
  return { titleBarStyle: "default", trafficLightPosition: undefined, vibrancy: undefined, visualEffectState: undefined, backgroundColor: solid, minWidth: 640, minHeight: 400, showWhenReady: true };
}

/**
 * Chrome for About/Changelog/Command log (design-system.html's "Utility window" card and
 * `screen-about-utility-windows`): real separate macOS windows with their own traffic-light
 * gutter, never an attached sheet. Only meaningful on mac's native style; other platforms get a
 * plain default-framed window (there is no macOS-style hidden-inset titlebar to imitate there).
 */
export function utilityWindowChrome(platform: PlatformName, style: InterfaceStyleName, isDark: boolean): WindowChrome {
  const solid = isDark ? DARK_BACKGROUND : LIGHT_BACKGROUND;
  if (platform === "mac" && style === "native") {
    return {
      titleBarStyle: "hiddenInset",
      trafficLightPosition: UTILITY_TRAFFIC_LIGHT_POSITION,
      vibrancy: undefined,
      visualEffectState: undefined,
      backgroundColor: solid,
      minWidth: 260,
      minHeight: 200,
      showWhenReady: true,
    };
  }
  return { titleBarStyle: "default", trafficLightPosition: undefined, vibrancy: undefined, visualEffectState: undefined, backgroundColor: solid, minWidth: 260, minHeight: 200, showWhenReady: true };
}

export interface SavedWindowState {
  readonly x: number | undefined;
  readonly y: number | undefined;
  readonly width: number;
  readonly height: number;
  readonly isMaximized: boolean;
  readonly isFullScreen: boolean;
}

export interface DisplayArea {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
}

export const DEFAULT_WINDOW_SIZE = { width: 1280, height: 800 } as const;

export function decodeWindowState(json: string | undefined): SavedWindowState | undefined {
  if (json === undefined) {
    return undefined;
  }
  try {
    const value = JSON.parse(json) as Partial<Record<keyof SavedWindowState, unknown>>;
    const width = value.width;
    const height = value.height;
    if (typeof width !== "number" || typeof height !== "number" || width < 200 || height < 200) {
      return undefined;
    }
    return {
      x: typeof value.x === "number" ? value.x : undefined,
      y: typeof value.y === "number" ? value.y : undefined,
      width,
      height,
      isMaximized: value.isMaximized === true,
      isFullScreen: value.isFullScreen === true,
    };
  } catch {
    return undefined;
  }
}

function intersectionArea(a: DisplayArea, b: DisplayArea): number {
  const width = Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x);
  const height = Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y);
  return width > 0 && height > 0 ? width * height : 0;
}

/**
 * The bounds to open the window with. A saved position that is no longer (mostly) on any display
 * (an unplugged monitor, a changed resolution) is dropped so the OS centers the window instead;
 * the size is clamped to the largest display.
 */
export function fitWindowState(saved: SavedWindowState | undefined, displays: readonly DisplayArea[]): { readonly x?: number; readonly y?: number; readonly width: number; readonly height: number } {
  const largest = displays.reduce<DisplayArea | undefined>((best, display) => (best === undefined || display.width * display.height > best.width * best.height ? display : best), undefined);
  if (saved === undefined) {
    return { ...DEFAULT_WINDOW_SIZE };
  }
  const width = largest === undefined ? saved.width : Math.min(saved.width, largest.width);
  const height = largest === undefined ? saved.height : Math.min(saved.height, largest.height);
  if (saved.x === undefined || saved.y === undefined) {
    return { width, height };
  }
  const window: DisplayArea = { x: saved.x, y: saved.y, width, height };
  // "Visible enough" = at least a third of the window is on some display
  const visible = displays.some((display) => intersectionArea(window, display) >= (width * height) / 3);
  return visible ? { x: saved.x, y: saved.y, width, height } : { width, height };
}
