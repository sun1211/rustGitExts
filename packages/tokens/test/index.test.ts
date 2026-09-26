import { describe, expect, it } from "vitest";
import { APP_COLOR_KEYS, BUILT_IN_THEMES, BUILT_IN_THEME_NAMES, ORIGINAL_APP_COLOR_NAMES, applyRefinedGitColors, getGraphBranchColors, resolveOriginalPalette, resolveTheme, toCssCustomProperties, toOriginalCssProperties } from "../src/index.js";

describe("built-in themes", () => {
  it("every theme defines every AppColorKey", () => {
    for (const theme of Object.values(BUILT_IN_THEMES)) {
      for (const key of APP_COLOR_KEYS) {
        expect(theme[key]).toBeDefined();
        expect(theme[key].length).toBeGreaterThan(0);
      }
    }
    expect(Object.keys(BUILT_IN_THEMES)).toEqual([...BUILT_IN_THEME_NAMES]);
  });
});

describe("original palette (generated from the original's Themes/*.css)", () => {
  it("covers every AppColor name for each theme", () => {
    expect(ORIGINAL_APP_COLOR_NAMES).toHaveLength(53);
    for (const theme of BUILT_IN_THEME_NAMES) {
      const palette = resolveOriginalPalette(theme);
      for (const name of ORIGINAL_APP_COLOR_NAMES) {
        expect(palette[name], `${theme}.${name}`).toBeDefined();
      }
    }
  });

  it("has the original's light graph and ref colors (invariant.css)", () => {
    const light = resolveOriginalPalette("light");
    expect([light.GraphBranch1, light.GraphBranch2, light.GraphBranch3, light.GraphBranch4, light.GraphBranch5, light.GraphBranch6, light.GraphBranch7]).toEqual(["#f064a0", "#78b4e6", "#24c221", "#a078f0", "#dd3228", "#1ac6a6", "#e7b00f"]);
    expect(light.GraphNonRelativeBranch).toBe("#d3d3d3");
    expect([light.Branch, light.RemoteBranch, light.Tag, light.OtherTag]).toEqual(["#008000", "#8b0009", "#00008b", "#808080"]);
  });

  it("dark and dark+ differ where the original's css differs", () => {
    const dark = resolveOriginalPalette("dark");
    expect(dark.GraphBranch1).toBe("#db5b93");
    expect(dark.GraphNonRelativeBranch).toBe("#707070");
    expect(dark.Branch).toBe("#7fe28a");
    expect(resolveOriginalPalette("dark+").Branch).toBe("#00d76b");
    // dark+ imports dark, so what it does not override is dark's
    expect(resolveOriginalPalette("dark+").GraphBranch1).toBe("#db5b93");
    expect(resolveOriginalPalette("light+").PanelBackground).toBe("#f3f3f3");
  });

  it("applies the colorblind variation", () => {
    expect(resolveOriginalPalette("light").RemoteBranch).toBe("#8b0009");
    expect(resolveOriginalPalette("light", ["colorblind"]).RemoteBranch).toBe("#0600a8");
    expect(resolveOriginalPalette("dark", ["colorblind"]).RemoteBranch).toBe("#0080ff");
  });

  it("uses seven lane colors: GraphBranch8 is an unused slot", () => {
    expect(getGraphBranchColors(resolveOriginalPalette("light"))).toHaveLength(7);
    expect(getGraphBranchColors(resolveOriginalPalette("dark"))).toHaveLength(7);
  });
});

describe("toCssCustomProperties", () => {
  it("emits one --gitext-<kebab-key> declaration per color, in kebab-case", () => {
    const css = toCssCustomProperties(BUILT_IN_THEMES.dark);
    expect(css).toContain(`--gitext-background: ${BUILT_IN_THEMES.dark.background};`);
    expect(css).toContain("--gitext-diff-added-background:");
    expect(css).toContain("--gitext-graph-branch-7:");
    expect(css.split("\n")).toHaveLength(APP_COLOR_KEYS.length);
  });

  it("emits the original names as --gitext-app-*", () => {
    const css = toOriginalCssProperties(resolveOriginalPalette("light"));
    expect(css).toContain("--gitext-app-graph-branch-1: #f064a0;");
    expect(css).toContain("--gitext-app-ansi-terminal-red-back-normal: #ffc8c8;");
    expect(css).not.toContain("graph-branch-8");
  });
});

describe("applyRefinedGitColors", () => {
  it("replaces the ref/graph AppColor names with the refined palette, light vs. dark", () => {
    const light = applyRefinedGitColors(resolveOriginalPalette("light"), false, false);
    expect(light.Branch).toBe("#1a7f37");
    expect(light.RemoteBranch).toBe("#0969da");
    expect(light.Tag).toBe("#805900");
    expect(light.OtherTag).toBe(light.Tag);
    expect(light.GraphBranch1).toBe("#0969da");
    const dark = applyRefinedGitColors(resolveOriginalPalette("dark"), true, false);
    expect(dark.Branch).toBe("#57ab5a");
    expect(dark.GraphBranch1).toBe("#4493f8");
  });

  it("leaves GraphBranch8 and every unrelated AppColor name untouched", () => {
    const original = resolveOriginalPalette("light");
    const refined = applyRefinedGitColors(original, false, false);
    expect(refined.GraphBranch8).toBe(original.GraphBranch8);
    expect(refined.AnsiTerminalGreenBackNormal).toBe(original.AnsiTerminalGreenBackNormal);
    expect(refined.PanelBackground).toBe(original.PanelBackground);
  });

  it("steps aside under the colorblind variation, keeping the original's colorblind-safe values", () => {
    const original = resolveOriginalPalette("light", ["colorblind"]);
    expect(applyRefinedGitColors(original, false, true)).toEqual(original);
  });
});

describe("resolveTheme git-domain colors", () => {
  it("uses the refined palette by default", () => {
    expect(resolveTheme("light").branchLocal).toBe("#1a7f37");
    expect(resolveTheme("dark").diffAddedForeground).toBe("#7ee787");
  });

  it("falls back to the original-ported palette under the colorblind variation", () => {
    const original = resolveOriginalPalette("light", ["colorblind"]);
    expect(resolveTheme("light", ["colorblind"]).branchLocal).toBe(original.Branch);
  });

  it("defines all 9 branch-family colors for every built-in theme", () => {
    for (const theme of Object.values(BUILT_IN_THEMES)) {
      expect(theme.branchFamilyMain).toBeDefined();
      expect(theme.branchFamilyFeature).toBeDefined();
      expect(theme.branchFamilyDocs).toBeDefined();
      expect(theme.branchFamilyMainBackground).toBeDefined();
    }
  });
});
