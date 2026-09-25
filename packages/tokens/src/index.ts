/**
 * `@gitext/tokens`: design data only, no runtime logic (architect §4.3 `features/themes`).
 *
 * **Reduced port**: the original ships 56 `AppColor` keys across `invariant`/`light+`/`dark`/`dark+`
 * plus colorblind variants (architect §4.1 table). This is the subset the desktop UI actually
 * consumes today — `light` and `dark`, no colorblind variant yet — following the same
 * "reduced now, full port is future work" approach as `features/settings/schema.ts`. Colors
 * themselves are ported from the original's real values where one exists (see the comment on
 * `THEME_LIGHT` below), not invented from scratch.
 */

/** One themeable color slot. Every built-in theme below must define all of these. */
export const APP_COLOR_KEYS = [
  "background",
  "backgroundAlt",
  "backgroundRaised",
  "foreground",
  "foregroundMuted",
  "border",
  "borderSubtle",
  "accent",
  "accentForeground",
  "accentSubtle",
  "link",
  "overlay",
  "danger",
  "dangerSubtle",
  "dangerBorder",
  "warning",
  "success",
  "branchLocal",
  "branchRemote",
  "tag",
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

// Ported from the original's actual palette (`$ORIG/src/app/GitExtUtils/GitUI/Theming/
// AppColorDefaults.cs`) rather than an invented one: `graphBranch*` are its `AppColor.GraphBranch1
// ..4` hex values verbatim; `branchLocal`/`branchRemote`/`tag` are its `AppColor.Branch`/
// `RemoteBranch`/`Tag`; the diff colors are its ANSI green/red terminal pair (the closest
// AppColorDefaults entry to a diff highlight, since diff-line color there is theme-derived, not a
// fixed AppColor). The original leans on Windows' own light/dark `SystemColors` for backgrounds
// rather than hand-authored hex, which this port can't do outside WinForms — those are a
// deliberately close approximation instead of a literal port.
export const THEME_LIGHT: AppColorTheme = {
  background: "#ffffff",
  backgroundAlt: "#f5f5f5",
  backgroundRaised: "#ffffff",
  foreground: "#1a1a1a",
  foregroundMuted: "#5a5a5a",
  border: "#d4d4d4",
  borderSubtle: "#e6e6e6",
  accent: "#0078d4",
  accentForeground: "#ffffff",
  accentSubtle: "#c3c3ff",
  link: "#0078d4",
  overlay: "rgba(26, 26, 26, 0.45)",
  danger: "#d3000b",
  dangerSubtle: "#ffc8c8",
  dangerBorder: "#ffa5a5",
  warning: "#c0a000",
  success: "#189100",
  branchLocal: "#008000",
  branchRemote: "#8b0009",
  tag: "#00008b",
  diffAddedBackground: "#c8ffc8",
  diffAddedForeground: "#189100",
  diffRemovedBackground: "#ffc8c8",
  diffRemovedForeground: "#d3000b",
  diffContextForeground: "#1a1a1a",
  diffHunkHeaderBackground: "#f5f5f5",
  diffHunkHeaderForeground: "#5a5a5a",
  graphBranch1: "#f064a0",
  graphBranch2: "#78b4e6",
  graphBranch3: "#24c221",
  graphBranch4: "#a078f0",
};

export const THEME_DARK: AppColorTheme = {
  background: "#1e1e1e",
  backgroundAlt: "#252526",
  backgroundRaised: "#2d2d2d",
  foreground: "#e4e4e4",
  foregroundMuted: "#9d9d9d",
  border: "#3f3f3f",
  borderSubtle: "#333333",
  accent: "#4cc2ff",
  accentForeground: "#1e1e1e",
  accentSubtle: "#39396b",
  link: "#4cc2ff",
  overlay: "rgba(0, 0, 0, 0.6)",
  danger: "#ff5e5e",
  dangerSubtle: "rgba(255, 94, 94, 0.16)",
  dangerBorder: "rgba(255, 94, 94, 0.4)",
  warning: "#e2c73f",
  success: "#21c800",
  branchLocal: "#5dc65d",
  branchRemote: "#ff8080",
  tag: "#7a94ff",
  diffAddedBackground: "rgba(33, 200, 0, 0.18)",
  diffAddedForeground: "#87ff87",
  diffRemovedBackground: "rgba(255, 94, 94, 0.18)",
  diffRemovedForeground: "#ffa5a5",
  diffContextForeground: "#e4e4e4",
  diffHunkHeaderBackground: "#2d2d2d",
  diffHunkHeaderForeground: "#9d9d9d",
  graphBranch1: "#f088b8",
  graphBranch2: "#78b4e6",
  graphBranch3: "#4dd64a",
  graphBranch4: "#b494f5",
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
