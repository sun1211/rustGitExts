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
  "branchFamilyMain",
  "branchFamilyDevelop",
  "branchFamilyFeature",
  "branchFamilyRelease",
  "branchFamilyHotfix",
  "branchFamilyBugfix",
  "branchFamilyChore",
  "branchFamilyRefactor",
  "branchFamilyDocs",
  "branchFamilyMainBackground",
  "branchFamilyDevelopBackground",
  "branchFamilyFeatureBackground",
  "branchFamilyReleaseBackground",
  "branchFamilyHotfixBackground",
  "branchFamilyBugfixBackground",
  "branchFamilyChoreBackground",
  "branchFamilyRefactorBackground",
  "branchFamilyDocsBackground",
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

/**
 * Git-domain colors from the design system (docs/design/design-system.html), replacing the
 * original-ported diff/branch/tag/graph-lane values below — a deliberate departure from `$ORIG`
 * fidelity for these specific colors, not a port. `resolveTheme`/`applyRefinedGitColors` fall back to
 * the original-ported values under the colorblind variation, which this palette doesn't cover.
 */
interface RefinedGitColors {
  readonly branchLocal: string;
  readonly branchRemote: string;
  readonly tag: string;
  readonly diffAddedBackground: string;
  readonly diffAddedForeground: string;
  readonly diffRemovedBackground: string;
  readonly diffRemovedForeground: string;
  readonly diffHunkHeaderBackground: string;
  readonly graphBranch: readonly [string, string, string, string, string, string, string];
  /** The family's text and lane color; the pill sits on `branchFamilyBackground` */
  readonly branchFamily: Readonly<Record<(typeof BRANCH_FAMILY_KEYS)[number], string>>;
  readonly branchFamilyBackground: Readonly<Record<(typeof BRANCH_FAMILY_KEYS)[number], string>>;
}

/** Same 9 keys, in the same order, as `@gitext/core`'s `BRANCH_FAMILIES` (`features/graph/branch-family.ts`) — kept in step by hand; `tokens` has no dependency on `core` to check it automatically. */
const BRANCH_FAMILY_KEYS = ["main", "develop", "feature", "release", "hotfix", "bugfix", "chore", "refactor", "docs"] as const;

const REFINED_LIGHT: RefinedGitColors = {
  branchLocal: "#1a7f37",
  branchRemote: "#0969da",
  tag: "#805900",
  diffAddedBackground: "rgba(26, 127, 55, 0.12)",
  diffAddedForeground: "#1a7f37",
  diffRemovedBackground: "rgba(207, 34, 46, 0.10)",
  diffRemovedForeground: "#cf222e",
  diffHunkHeaderBackground: "#ddf4ff",
  graphBranch: ["#0969da", "#783ae4", "#c50d28", "#a24610", "#2b6e3f", "#b12f79", "#106e75"],
  branchFamily: {
    main: "#2b6e3f",
    develop: "#005fcc",
    feature: "#783ae4",
    release: "#106e75",
    hotfix: "#c50d28",
    bugfix: "#a24610",
    chore: "#786002",
    refactor: "#494edf",
    docs: "#006a80",
  },
  branchFamilyBackground: {
    main: "#caf7ca",
    develop: "#d1f0ff",
    feature: "#f1e5ff",
    release: "#c7f5ef",
    hotfix: "#ffe2e0",
    bugfix: "#ffe7d1",
    chore: "#f7eea1",
    refactor: "#e5e9ff",
    docs: "#bdf4ff",
  },
};

const REFINED_DARK: RefinedGitColors = {
  branchLocal: "#57ab5a",
  branchRemote: "#4493f8",
  tag: "#d4a72c",
  diffAddedBackground: "rgba(87, 171, 90, 0.14)",
  diffAddedForeground: "#7ee787",
  diffRemovedBackground: "rgba(255, 106, 105, 0.13)",
  diffRemovedForeground: "#ffa198",
  diffHunkHeaderBackground: "#122a42",
  graphBranch: ["#4493f8", "#b083f0", "#ff7b72", "#e0823d", "#57ab5a", "#e57bb2", "#39c5cf"],
  branchFamily: {
    main: "#7ee787",
    develop: "#79c0ff",
    feature: "#d2a8ff",
    release: "#56d4dd",
    hotfix: "#ffa198",
    bugfix: "#f0883e",
    chore: "#e3b341",
    refactor: "#a5a8f3",
    docs: "#56d4dd",
  },
  branchFamilyBackground: {
    main: "rgba(87, 171, 90, 0.16)",
    develop: "rgba(68, 147, 248, 0.16)",
    feature: "rgba(188, 140, 255, 0.16)",
    release: "rgba(57, 197, 207, 0.16)",
    hotfix: "rgba(255, 123, 114, 0.16)",
    bugfix: "rgba(224, 130, 61, 0.16)",
    chore: "rgba(212, 167, 44, 0.16)",
    refactor: "rgba(133, 141, 240, 0.16)",
    docs: "rgba(57, 197, 207, 0.16)",
  },
};

/**
 * Overrides `Branch`/`RemoteBranch`/`Tag`/`OtherTag`/`GraphBranch1..7` on a raw original palette with
 * the design-system values, unless `isColorblind` (that variation's original values are colorblind-safe;
 * this palette doesn't have its own variant, so it steps aside rather than fight it). Ref labels and
 * the revision graph read these `AppColor` names directly (`--gitext-app-*`, `toOriginalCssProperties`),
 * bypassing the semantic `AppColorTheme` layer, so the override has to happen at this level to take
 * effect. `AnsiTerminal*` names are left untouched even though `resolveTheme`'s diff colors are derived
 * from them — they're also the embedded terminal's colors, and diff rendering reads the semantic layer
 * (`--gitext-diff-added-background`, not the raw Ansi name), so no diff color is lost by leaving them.
 */
export function applyRefinedGitColors(palette: OriginalPalette, isDark: boolean, isColorblind: boolean): OriginalPalette {
  if (isColorblind) {
    return palette;
  }
  const refined = isDark ? REFINED_DARK : REFINED_LIGHT;
  return {
    ...palette,
    Branch: refined.branchLocal,
    RemoteBranch: refined.branchRemote,
    Tag: refined.tag,
    OtherTag: refined.tag,
    GraphBranch1: refined.graphBranch[0],
    GraphBranch2: refined.graphBranch[1],
    GraphBranch3: refined.graphBranch[2],
    GraphBranch4: refined.graphBranch[3],
    GraphBranch5: refined.graphBranch[4],
    GraphBranch6: refined.graphBranch[5],
    GraphBranch7: refined.graphBranch[6],
  };
}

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
  const isColorblind = variations.includes("colorblind");
  const system = isDark ? SYSTEM_DARK : SYSTEM_LIGHT;
  const isPlus = name.endsWith("+");
  // Design-system values replace the original-ported ones below except under colorblind, which this
  // palette doesn't have its own variant for (see `applyRefinedGitColors`'s comment).
  const refined = isDark ? REFINED_DARK : REFINED_LIGHT;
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
    branchLocal: pick(isColorblind, p.Branch, refined.branchLocal),
    branchRemote: pick(isColorblind, p.RemoteBranch, refined.branchRemote),
    tag: pick(isColorblind, p.Tag, refined.tag),
    tagOther: pick(isColorblind, p.OtherTag, refined.tag),
    diffAddedBackground: pick(isColorblind, p.AnsiTerminalGreenBackNormal, refined.diffAddedBackground),
    diffAddedForeground: pick(isColorblind, p.AnsiTerminalGreenForeBold, refined.diffAddedForeground),
    diffRemovedBackground: pick(isColorblind, p.AnsiTerminalRedBackNormal, refined.diffRemovedBackground),
    diffRemovedForeground: pick(isColorblind, p.AnsiTerminalRedForeBold, refined.diffRemovedForeground),
    diffHunkHeaderBackground: pick(isColorblind, p.DiffSection, refined.diffHunkHeaderBackground),
    graphBranch1: pick(isColorblind, p.GraphBranch1, refined.graphBranch[0]),
    graphBranch2: pick(isColorblind, p.GraphBranch2, refined.graphBranch[1]),
    graphBranch3: pick(isColorblind, p.GraphBranch3, refined.graphBranch[2]),
    graphBranch4: pick(isColorblind, p.GraphBranch4, refined.graphBranch[3]),
    graphBranch5: pick(isColorblind, p.GraphBranch5, refined.graphBranch[4]),
    graphBranch6: pick(isColorblind, p.GraphBranch6, refined.graphBranch[5]),
    graphBranch7: pick(isColorblind, p.GraphBranch7, refined.graphBranch[6]),
    graphNonRelative: p.GraphNonRelativeBranch,
    branchFamilyMain: refined.branchFamily.main,
    branchFamilyDevelop: refined.branchFamily.develop,
    branchFamilyFeature: refined.branchFamily.feature,
    branchFamilyRelease: refined.branchFamily.release,
    branchFamilyHotfix: refined.branchFamily.hotfix,
    branchFamilyBugfix: refined.branchFamily.bugfix,
    branchFamilyChore: refined.branchFamily.chore,
    branchFamilyRefactor: refined.branchFamily.refactor,
    branchFamilyDocs: refined.branchFamily.docs,
    branchFamilyMainBackground: refined.branchFamilyBackground.main,
    branchFamilyDevelopBackground: refined.branchFamilyBackground.develop,
    branchFamilyFeatureBackground: refined.branchFamilyBackground.feature,
    branchFamilyReleaseBackground: refined.branchFamilyBackground.release,
    branchFamilyHotfixBackground: refined.branchFamilyBackground.hotfix,
    branchFamilyBugfixBackground: refined.branchFamilyBackground.bugfix,
    branchFamilyChoreBackground: refined.branchFamilyBackground.chore,
    branchFamilyRefactorBackground: refined.branchFamilyBackground.refactor,
    branchFamilyDocsBackground: refined.branchFamilyBackground.docs,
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
