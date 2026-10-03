// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { bindTheme, themeFromBodyClasses } from "../../src/webview/theme.js";
import { DEFAULT_VIEW_STATE, MIN_DETAILS_HEIGHT, parseViewState } from "../../src/webview/view-state.js";
import { keyTarget, visibleRange } from "../../src/webview/browse/RevisionGrid.js";
import { refBadgeClass } from "../../src/webview/browse/RefBadges.js";
import { handleSplitClick } from "../../src/webview/browse/Toolbar.js";
import { fileTargetOf } from "../../src/webview/browse/ChangedFiles.js";
import { file } from "../support/fake-services.js";

describe("theme bridge", () => {
  it("maps VS Code theme kinds to the design's token sets", () => {
    expect(themeFromBodyClasses("vscode-light")).toBe("light");
    expect(themeFromBodyClasses("vscode-dark")).toBe("dark");
    expect(themeFromBodyClasses("vscode-high-contrast")).toBe("dark");
    expect(themeFromBodyClasses("vscode-high-contrast-light")).toBe("light");
    expect(themeFromBodyClasses("")).toBe("dark");
  });

  it("restyles live when VS Code switches theme (Dark+ → Light+ → High Contrast) without a reload", async () => {
    const body = document.createElement("body");
    const root = document.createElement("html");
    body.className = "vscode-dark";
    const stop = bindTheme(body, root);
    expect(root.getAttribute("data-theme")).toBe("dark");
    body.className = "vscode-light";
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(root.getAttribute("data-theme")).toBe("light");
    body.className = "vscode-high-contrast";
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(root.getAttribute("data-theme")).toBe("dark");
    stop();
    body.className = "vscode-light";
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(root.getAttribute("data-theme")).toBe("dark");
  });
});

describe("view state parsing", () => {
  it("returns defaults for anything that is not an object", () => {
    expect(parseViewState(undefined)).toEqual(DEFAULT_VIEW_STATE);
    expect(parseViewState("x")).toEqual(DEFAULT_VIEW_STATE);
  });
  it("keeps valid fields, drops wrongly typed ones and clamps the panel height", () => {
    expect(
      parseViewState({
        filterText: "a",
        allBranches: true,
        detailsHeight: 10,
        filesMode: "tree",
        selectedId: "abc",
      }),
    ).toMatchObject({
      filterText: "a",
      allBranches: true,
      detailsHeight: MIN_DETAILS_HEIGHT,
      filesMode: "tree",
      selectedId: "abc",
    });
    expect(parseViewState({ filterText: 3, allBranches: "yes", filesMode: "grid" })).toEqual(
      DEFAULT_VIEW_STATE,
    );
  });
});

describe("grid helpers", () => {
  it("computes the visible window with overscan, clamped to the list", () => {
    expect(visibleRange(0, 320, 1000)).toEqual({ start: 0, end: 22 });
    expect(visibleRange(32 * 500, 320, 1000)).toEqual({ start: 488, end: 522 });
    expect(visibleRange(32 * 995, 320, 1000)).toEqual({ start: 983, end: 1000 });
  });
  it("maps navigation keys to a target row", () => {
    expect(keyTarget("ArrowDown", 0, 5, 3)).toBe(1);
    expect(keyTarget("ArrowDown", 4, 5, 3)).toBe(4);
    expect(keyTarget("ArrowUp", 0, 5, 3)).toBe(0);
    expect(keyTarget("PageDown", 0, 10, 3)).toBe(3);
    expect(keyTarget("PageUp", 2, 10, 5)).toBe(0);
    expect(keyTarget("Home", 3, 5, 3)).toBe(0);
    expect(keyTarget("End", 0, 5, 3)).toBe(4);
    expect(keyTarget("a", 0, 5, 3)).toBeUndefined();
    expect(keyTarget("ArrowDown", -1, 0, 3)).toBeUndefined();
  });
  it("picks badge classes: remote, tag, family, plain local", () => {
    expect(refBadgeClass({ name: "origin/x", kind: "remote", isCurrent: false })).toBe(
      "ref-badge ref-remote",
    );
    expect(refBadgeClass({ name: "v1", kind: "tag", isCurrent: false })).toBe("ref-badge ref-tag");
    expect(refBadgeClass({ name: "feature/a", kind: "local", isCurrent: false, family: "feature" })).toBe(
      "ref-badge ref-family-feature",
    );
    expect(refBadgeClass({ name: "main", kind: "local", isCurrent: true, family: "main" })).toBe(
      "ref-badge ref-local",
    );
    expect(refBadgeClass({ name: "x", kind: "local", isCurrent: false })).toBe("ref-badge ref-local");
  });
  it("builds file targets for commits and for the working tree", () => {
    const changed = file({ path: "a.ts" });
    expect(fileTargetOf("abc", changed)).toEqual({ kind: "commit", commitId: "abc", file: changed });
    expect(fileTargetOf(undefined, changed)).toEqual({ kind: "worktree", file: changed });
  });
  it("routes a split-button click to the menu only when the arrow area was hit", () => {
    const inside = document.createElement("span");
    inside.setAttribute("data-part", "menu");
    const child = document.createElement("svg");
    inside.appendChild(child);
    const outside = document.createElement("span");
    const calls: string[] = [];
    handleSplitClick(
      { target: child } as never,
      () => calls.push("menu"),
      () => calls.push("primary"),
    );
    handleSplitClick(
      { target: outside } as never,
      () => calls.push("menu"),
      () => calls.push("primary"),
    );
    expect(calls).toEqual(["menu", "primary"]);
  });
});
