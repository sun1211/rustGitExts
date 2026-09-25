/**
 * `@gitext/tokens`: design data only, no runtime logic (architect §4.3 `features/themes`).
 *
 * **Reduced port**: the original ships 56 `AppColor` keys across `invariant`/`light+`/`dark`/`dark+`
 * plus colorblind variants (architect §4.1 table). This is the subset the desktop UI actually
 * consumes today — `light` and `dark`, no colorblind variant yet — following the same
 * "reduced now, full port is future work" approach as `features/settings/schema.ts`.
 */

/** One themeable color slot. Every built-in theme below must define all of these. */
export const APP_COLOR_KEYS = [
  "background",
  "backgroundAlt",
  "foreground",
  "foregroundMuted",
  "border",
  "accent",
  "accentForeground",
  "danger",
  "warning",
  "success",
  "diffAddedBackground",
  "diffAddedForeground",
  "diffRemovedBackground",
  "diffRemovedForeground",
  "diffContextForeground",
  "diffHunkHeaderBackground",
  "diffHunkHeaderForeground",
  "graphBranch1",
  "graphBranch2",
  "graphBranch3",
  "graphBranch4",
] as const;

export type AppColorKey = (typeof APP_COLOR_KEYS)[number];

/** A complete color assignment for one theme — every `AppColorKey` maps to a CSS color value. */
export type AppColorTheme = Readonly<Record<AppColorKey, string>>;

export const THEME_LIGHT: AppColorTheme = {
  background: "#ffffff",
  backgroundAlt: "#f3f3f3",
  foreground: "#1e1e1e",
  foregroundMuted: "#5f6368",
  border: "#d0d0d0",
  accent: "#0969da",
  accentForeground: "#ffffff",
  danger: "#cf222e",
  warning: "#9a6700",
  success: "#1a7f37",
  diffAddedBackground: "#e6ffec",
  diffAddedForeground: "#1a7f37",
  diffRemovedBackground: "#ffebe9",
  diffRemovedForeground: "#cf222e",
  diffContextForeground: "#1e1e1e",
  diffHunkHeaderBackground: "#f6f8fa",
  diffHunkHeaderForeground: "#57606a",
  graphBranch1: "#0969da",
  graphBranch2: "#8250df",
  graphBranch3: "#1a7f37",
  graphBranch4: "#bf3989",
};

export const THEME_DARK: AppColorTheme = {
  background: "#1e1e1e",
  backgroundAlt: "#252526",
  foreground: "#dddddd",
  foregroundMuted: "#888888",
  border: "#333333",
  accent: "#6cb6ff",
  accentForeground: "#0d1117",
  danger: "#f85149",
  warning: "#e0b96a",
  success: "#3fb950",
  diffAddedBackground: "rgba(46, 160, 67, 0.2)",
  diffAddedForeground: "#3fb950",
  diffRemovedBackground: "rgba(248, 81, 73, 0.2)",
  diffRemovedForeground: "#f85149",
  diffContextForeground: "#dddddd",
  diffHunkHeaderBackground: "#22242c",
  diffHunkHeaderForeground: "#9a9adb",
  graphBranch1: "#6cb6ff",
  graphBranch2: "#d2a8ff",
  graphBranch3: "#3fb950",
  graphBranch4: "#f778ba",
};

export const BUILT_IN_THEME_NAMES = ["light", "dark"] as const;
export type BuiltInThemeName = (typeof BUILT_IN_THEME_NAMES)[number];

export const BUILT_IN_THEMES: Readonly<Record<BuiltInThemeName, AppColorTheme>> = {
  light: THEME_LIGHT,
  dark: THEME_DARK,
};

/** Converts an `AppColorTheme` into `--gitext-<kebab-key>: <value>;` declarations (one per line, no selector wrapper — callers decide where to apply them). */
export function toCssCustomProperties(theme: AppColorTheme): string {
  return APP_COLOR_KEYS.map((key) => `  --gitext-${toKebabCase(key)}: ${theme[key]};`).join("\n");
}

function toKebabCase(key: string): string {
  return key.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`);
}
