/**
 * Maps VS Code's theme kind to the design's light/dark token sets (V3-01 step 4). VS Code puts
 * `vscode-light`, `vscode-dark`, `vscode-high-contrast` or `vscode-high-contrast-light` on `<body>` and
 * changes it live when the user switches theme, so a MutationObserver keeps `data-theme` in step.
 */
import {
  applyRefinedGitColors,
  resolveOriginalPalette,
  resolveTheme,
  toCssCustomProperties,
  toOriginalCssProperties,
} from "@gitext/tokens";

export type DesignTheme = "light" | "dark";

/** `  --name: value;` lines (the tokens package's output) as [name, value] pairs. */
function parseDeclarations(css: string): readonly (readonly [string, string])[] {
  return css.split("\n").flatMap((line) => {
    const match = /^\s*(--[\w-]+):\s*(.+?);\s*$/.exec(line);
    return match?.[1] !== undefined && match[2] !== undefined ? [[match[1], match[2]] as const] : [];
  });
}

/**
 * The graph's lane colors (`--gitext-app-graph-branch-N`, `--gitext-app-graph-non-relative-branch`) and the
 * branch-family colors, written for the active theme from the same `@gitext/tokens` the desktop uses, so
 * both apps draw identical lines and ref labels.
 *
 * Set one by one on the root element's style (the CSSOM), never through an injected `<style>` element: the
 * webview's Content Security Policy has no `'unsafe-inline'`, so a `<style>` block is silently dropped and
 * every variable would fall back to the light-theme hex, leaving the "other branches are gray" lines bright
 * on a dark theme.
 */
export function applyGraphColors(theme: DesignTheme, root: HTMLElement): void {
  const semantic = toCssCustomProperties(resolveTheme(theme, []));
  const original = toOriginalCssProperties(
    applyRefinedGitColors(resolveOriginalPalette(theme, []), theme === "dark", false),
  );
  for (const [name, value] of parseDeclarations(`${semantic}\n${original}`)) {
    root.style.setProperty(name, value);
  }
}

export function themeFromBodyClasses(classNames: string): DesignTheme {
  const classes = classNames.split(/\s+/);
  // High-contrast *light* is light; every other dark or high-contrast kind uses the dark tokens
  if (classes.includes("vscode-light") || classes.includes("vscode-high-contrast-light")) {
    return "light";
  }
  return "dark";
}

/** Applies the theme now and on every change; returns the stop function. */
export function bindTheme(body: HTMLElement, root: HTMLElement): () => void {
  const apply = (): void => {
    const theme = themeFromBodyClasses(body.className);
    root.setAttribute("data-theme", theme);
    applyGraphColors(theme, root);
  };
  apply();
  const observer = new MutationObserver(apply);
  observer.observe(body, { attributes: true, attributeFilter: ["class"] });
  return () => observer.disconnect();
}
