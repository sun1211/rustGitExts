/**
 * Maps VS Code's theme kind to the design's light/dark token sets (V3-01 step 4). VS Code puts
 * `vscode-light`, `vscode-dark`, `vscode-high-contrast` or `vscode-high-contrast-light` on `<body>` and
 * changes it live when the user switches theme, so a MutationObserver keeps `data-theme` in step.
 */
export type DesignTheme = "light" | "dark";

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
    root.setAttribute("data-theme", themeFromBodyClasses(body.className));
  };
  apply();
  const observer = new MutationObserver(apply);
  observer.observe(body, { attributes: true, attributeFilter: ["class"] });
  return () => observer.disconnect();
}
