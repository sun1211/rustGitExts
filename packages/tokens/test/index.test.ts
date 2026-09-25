import { describe, expect, it } from "vitest";
import { APP_COLOR_KEYS, BUILT_IN_THEMES, toCssCustomProperties } from "../src/index.js";

describe("built-in themes", () => {
  it("light and dark both define every AppColorKey", () => {
    for (const theme of Object.values(BUILT_IN_THEMES)) {
      for (const key of APP_COLOR_KEYS) {
        expect(theme[key]).toBeDefined();
        expect(theme[key].length).toBeGreaterThan(0);
      }
    }
  });
});

describe("toCssCustomProperties", () => {
  it("emits one --gitext-<kebab-key> declaration per color, in kebab-case", () => {
    const css = toCssCustomProperties(BUILT_IN_THEMES.dark);
    expect(css).toContain(`--gitext-background: ${BUILT_IN_THEMES.dark.background};`);
    expect(css).toContain("--gitext-diff-added-background:");
    expect(css.split("\n")).toHaveLength(APP_COLOR_KEYS.length);
  });
});
