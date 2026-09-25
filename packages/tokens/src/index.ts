/**
 * `@gitext/tokens`: design data only, no runtime logic (architect §4.3 `features/themes`).
 *
 * The original's color schema is ported in full: every `AppColor` name with the values of its four
 * themes (`invariant` = light, `light+`, `dark`, `dark+`) and the `colorblind` variation, generated
 * from its `Themes/*.css` by `scripts/gen-original-palette.py` (`original-palette.ts`). The
 * semantic tokens below (`AppColorKey`, what the UI styles read) are derived from that palette
 * wherever the original has a matching color, so a value never exists in two places.
 */
import { ORIGINAL_APP_COLOR_NAMES, ORIGINAL_PALETTES, type OriginalAppColorName, type OriginalPalette, type OriginalThemeName } from "./original-palette.js";

export * from "./original-palette.js";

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
  "accentInactive",
  "authoredHighlight",
  "highlightOccurrences",
  "editorBackground",
  "lineNumberBackground",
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
  "tagOther",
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
  "graphBranch5",
  "graphBranch6",
  "graphBranch7",
  "graphNonRelative",
] as const;

export type AppColorKey = (typeof APP_COLOR_KEYS)[number];

/** A complete color assignment for one theme — every `AppColorKey` maps to a CSS color value. */
export type AppColorTheme = Readonly<Record<AppColorKey, string>>;

export const BUILT_IN_THEME_NAMES = ["light", "light+", "dark", "dark+"] as const;
export type BuiltInThemeName = (typeof BUILT_IN_THEME_NAMES)[number];

/** The variation names the original knows (`.Name.colorblind { }` rules). */
export type ThemeVariation = "colorblind";

/**
 * Hand-authored slots the original does not define as an `AppColor` (it takes them from Windows'
 * `SystemColors`): surfaces, borders, the accent and the muted text. Light and dark only; the `+`
 * themes reuse them and change only what their css files change.
 */
type SystemSlots = Pick<
  AppColorTheme,
  "background" | "backgroundAlt" | "backgroundRaised" | "foreground" | "foregroundMuted" | "border" | "borderSubtle" | "accent" | "accentForeground" | "link" | "overlay" | "diffContextForeground" | "diffHunkHeaderForeground"
>;

const SYSTEM_LIGHT: SystemSlots = {
  background: "#ffffff",
  backgroundAlt: "#f5f5f5",
  backgroundRaised: "#ffffff",
  foreground: "#1a1a1a",
  foregroundMuted: "#5a5a5a",
  border: "#d4d4d4",
  borderSubtle: "#e6e6e6",
  accent: "#0078d4",
  accentForeground: "#ffffff",
  link: "#0078d4",
  overlay: "rgba(26, 26, 26, 0.45)",
  diffContextForeground: "#1a1a1a",
  diffHunkHeaderForeground: "#5a5a5a",
};

const SYSTEM_DARK: SystemSlots = {
  background: "#1e1e1e",
  backgroundAlt: "#252526",
  backgroundRaised: "#2d2d2d",
  foreground: "#e4e4e4",
  foregroundMuted: "#9d9d9d",
  border: "#3f3f3f",
  borderSubtle: "#333333",
  accent: "#4cc2ff",
  accentForeground: "#1e1e1e",
  link: "#4cc2ff",
  overlay: "rgba(0, 0, 0, 0.6)",
  diffContextForeground: "#e4e4e4",
  diffHunkHeaderForeground: "#9d9d9d",
};

/** The palette of a theme with the variation's alternative values applied (the original's `GetBy(name, variations)`). */
export function resolveOriginalPalette(theme: OriginalThemeName, variations: readonly ThemeVariation[] = []): OriginalPalette {
  const { colors, variations: available } = ORIGINAL_PALETTES[theme];
  const result: Record<string, string> = { ...colors };
  for (const variation of variations) {
    Object.assign(result, available[variation]);
  }
  return result as OriginalPalette;
}

/** Builds the semantic theme: the original's colors wherever it has one, the system slots elsewhere. */
export function resolveTheme(name: BuiltInThemeName, variations: readonly ThemeVariation[] = []): AppColorTheme {
  const p = resolveOriginalPalette(name, variations);
  const isDark = name.startsWith("dark");
  const system = isDark ? SYSTEM_DARK : SYSTEM_LIGHT;
  const isPlus = name.endsWith("+");
  return {
    ...system,
    // "+" themes exist for their slightly different panels: those become the window surfaces
    background: pick(isPlus, p.PanelBackground, system.background),
    backgroundAlt: pick(isPlus, p.LineNumberBackground, system.backgroundAlt),
    accentSubtle: p.Selection,
    accentInactive: p.InactiveSelectionHighlight,
    authoredHighlight: p.AuthoredHighlight,
    highlightOccurrences: p.HighlightAllOccurences,
    editorBackground: p.EditorBackground,
    lineNumberBackground: p.LineNumberBackground,
    danger: p.AnsiTerminalRedForeNormal,
    dangerSubtle: p.AnsiTerminalRedBackNormal,
    dangerBorder: p.AnsiTerminalRedBackBold,
    warning: p.AnsiTerminalYellowForeNormal,
    success: p.AnsiTerminalGreenForeNormal,
    branchLocal: p.Branch,
    branchRemote: p.RemoteBranch,
    tag: p.Tag,
    tagOther: p.OtherTag,
    // Diff lines use the original's DiffHighlightService pairs: back Normal, fore Bold
    diffAddedBackground: p.AnsiTerminalGreenBackNormal,
    diffAddedForeground: p.AnsiTerminalGreenForeBold,
    diffRemovedBackground: p.AnsiTerminalRedBackNormal,
    diffRemovedForeground: p.AnsiTerminalRedForeBold,
    diffHunkHeaderBackground: p.DiffSection,
    graphBranch1: p.GraphBranch1,
    graphBranch2: p.GraphBranch2,
    graphBranch3: p.GraphBranch3,
    graphBranch4: p.GraphBranch4,
    graphBranch5: p.GraphBranch5,
    graphBranch6: p.GraphBranch6,
    graphBranch7: p.GraphBranch7,
    graphNonRelative: p.GraphNonRelativeBranch,
  };
}

function pick(condition: boolean, whenTrue: string, whenFalse: string): string {
  if (condition) {
    return whenTrue;
  }
  return whenFalse;
}

export const THEME_LIGHT: AppColorTheme = resolveTheme("light");
export const THEME_DARK: AppColorTheme = resolveTheme("dark");

export const BUILT_IN_THEMES: Readonly<Record<BuiltInThemeName, AppColorTheme>> = {
  light: THEME_LIGHT,
  "light+": resolveTheme("light+"),
  dark: THEME_DARK,
  "dark+": resolveTheme("dark+"),
};

/** The graph's lane colors in slot order. An empty slot (`GraphBranch8`) is skipped, as in the original's `RevisionGraphLaneColor`. */
export function getGraphBranchColors(palette: OriginalPalette): readonly string[] {
  const colors = ORIGINAL_APP_COLOR_NAMES.filter((name) => /^GraphBranch\d+$/.test(name)).map((name) => palette[name]);
  // Distinct and non-empty, like the original; it also needs at least four to tell lanes apart
  const unique = [...new Set(colors.filter((color) => color !== ""))];
  if (unique.length < 4) {
    return ["#00ffff", "#ff00ff", "#ffff00", "#00ff00"];
  }
  return unique;
}

/** Converts an `AppColorTheme` into `--gitext-<kebab-key>: <value>;` declarations (one per line, no selector wrapper — callers decide where to apply them). */
export function toCssCustomProperties(theme: AppColorTheme): string {
  return APP_COLOR_KEYS.map((key) => `  --gitext-${toKebabCase(key)}: ${theme[key]};`).join("\n");
}

/**
 * Every original `AppColor` as `--gitext-app-<kebab-name>` (e.g. `--gitext-app-graph-branch-1`), the
 * original's own vocabulary, for styles that want a color by its original name.
 */
export function toOriginalCssProperties(palette: OriginalPalette): string {
  return ORIGINAL_APP_COLOR_NAMES.filter((name: OriginalAppColorName) => palette[name] !== "")
    .map((name) => `  --gitext-app-${toKebabCase(name)}: ${palette[name]};`)
    .join("\n");
}

function toKebabCase(key: string): string {
  return key.replace(/([a-z])([A-Z0-9])/g, (_match, a: string, b: string) => `${a}-${b.toLowerCase()}`).replace(/([A-Z])([A-Z])/g, "$1-$2").toLowerCase();
}
