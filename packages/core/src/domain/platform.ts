/**
 * What the shell tells the UI about the machine it runs on: the platform, the system appearance,
 * and the window state. The UI hangs its platform "skin" and behavior differences off this instead
 * of sniffing `navigator` in components.
 */
export type PlatformName = "mac" | "windows" | "linux";
export type WindowStateName = "active" | "inactive" | "full-screen";
export type AppearanceName = "light" | "dark";

/** System colors read from the OS (macOS `NSColor`s), as CSS color strings keyed by token name. */
export type SystemColors = Readonly<Record<string, string>>;

/** Which UI the window shows: the Mac-style skin, or the classic (Windows-style) layout. */
export type SkinName = "mac" | "classic";

export interface PlatformInfo {
  readonly platform: PlatformName;
  /** `mac` only on macOS with the Native interface style; everything else uses `classic`. */
  readonly skin: SkinName;
  readonly osVersion: string;
  readonly appearance: AppearanceName;
  /** The user's accent color as `#rrggbb` (macOS only). */
  readonly accentColor: string | undefined;
  readonly reducedMotion: boolean;
  readonly reducedTransparency: boolean;
  readonly highContrast: boolean;
  readonly windowState: WindowStateName;
  readonly systemColors: SystemColors | undefined;
}

/** Raw facts as an OS shell reports them; `toPlatformInfo` normalizes them. */
export interface RawPlatformFacts {
  /** Node's `process.platform`. */
  readonly nodePlatform: string;
  readonly osVersion: string;
  readonly isDark: boolean;
  readonly accentColorRgba: string | undefined;
  readonly reducedMotion: boolean;
  readonly reducedTransparency: boolean;
  readonly highContrast: boolean;
  readonly isFullScreen: boolean;
  readonly isFocused: boolean;
  readonly systemColors: SystemColors | undefined;
  /** The user's Interface style setting. */
  readonly interfaceStyle: "native" | "classic";
}

export function toPlatformName(nodePlatform: string): PlatformName {
  if (nodePlatform === "darwin") {
    return "mac";
  }
  if (nodePlatform === "win32") {
    return "windows";
  }
  return "linux";
}

/** Electron reports the accent color as `RRGGBBAA`; the UI wants `#rrggbb`. */
export function accentToHex(rgba: string | undefined): string | undefined {
  if (rgba === undefined || !/^[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(rgba)) {
    return undefined;
  }
  return `#${rgba.slice(0, 6).toLowerCase()}`;
}

export function toPlatformInfo(raw: RawPlatformFacts): PlatformInfo {
  const platform = toPlatformName(raw.nodePlatform);
  // Full screen wins over focus: traffic-light insets and menu-bar behavior key off it.
  const windowState: WindowStateName = raw.isFullScreen ? "full-screen" : raw.isFocused ? "active" : "inactive";
  return {
    platform,
    skin: platform === "mac" && raw.interfaceStyle === "native" ? "mac" : "classic",
    osVersion: raw.osVersion,
    appearance: raw.isDark ? "dark" : "light",
    // Accent and system colors only exist on macOS; other platforms keep the static tokens.
    accentColor: platform === "mac" ? accentToHex(raw.accentColorRgba) : undefined,
    reducedMotion: raw.reducedMotion,
    reducedTransparency: raw.reducedTransparency,
    highContrast: raw.highContrast,
    windowState,
    systemColors: platform === "mac" ? raw.systemColors : undefined,
  };
}

/**
 * `#rrggbb` / `#rrggbbaa` (what `systemPreferences.getColor` returns) → a CSS color. Alpha is kept
 * as a real `rgba()` so translucent system colors (separators, secondary labels) stay translucent.
 */
export function hexToCssColor(hex: string): string | undefined {
  const match = /^#?([0-9a-fA-F]{6})([0-9a-fA-F]{2})?$/.exec(hex);
  if (match?.[1] === undefined) {
    return undefined;
  }
  const rgb = match[1];
  const r = Number.parseInt(rgb.slice(0, 2), 16);
  const g = Number.parseInt(rgb.slice(2, 4), 16);
  const b = Number.parseInt(rgb.slice(4, 6), 16);
  if (match[2] === undefined) {
    return `rgb(${r}, ${g}, ${b})`;
  }
  const alpha = Math.round((Number.parseInt(match[2], 16) / 255) * 100) / 100;
  return alpha >= 1 ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${alpha})`;
}
