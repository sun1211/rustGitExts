// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { bindTheme, themeFromBodyClasses } from "../../src/webview/theme.js";
import { DEFAULT_VIEW_STATE, MIN_DETAILS_HEIGHT, parseViewState } from "../../src/webview/view-state.js";
import { getColumnWidth, keyTarget, visibleRange } from "../../src/webview/browse/RevisionGrid.js";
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

  it("writes the graph colors through the CSSOM, because the webview CSP blocks injected <style> blocks", async () => {
    const body = document.createElement("body");
    const root = document.documentElement;
    body.className = "vscode-dark";
    const stop = bindTheme(body, root);
    const dark = root.style.getPropertyValue("--gitext-app-graph-non-relative-branch");
    expect(dark).not.toBe("");
    expect(root.style.getPropertyValue("--gitext-app-graph-branch-1")).not.toBe("");
    expect(root.style.getPropertyValue("--gitext-branch-family-main")).not.toBe("");
    // No <style> element: `style-src` has no 'unsafe-inline', so it would be dropped in a real webview
    expect(document.getElementById("gitext-theme-vars")).toBeNull();
    // The gray follows the theme (a light gray on light, a darker one on dark)
    body.className = "vscode-light";
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(root.style.getPropertyValue("--gitext-app-graph-non-relative-branch")).not.toBe(dark);
    stop();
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
    const parsed = parseViewState({
      filter: {
        text: "a",
        textKind: "author",
        scope: "filtered",
        branchFilter: "main",
        reflog: true,
        advanced: { since: "2026-01-01", limit: 5 },
      },
      detailsHeight: 10,
      filesMode: "tree",
      selectedIds: ["abc", 3, "def"],
      columns: { widths: { author: 200, date: 1 }, hidden: ["id", "nope"] },
    });
    expect(parsed).toMatchObject({
      detailsHeight: MIN_DETAILS_HEIGHT,
      filesMode: "tree",
      selectedIds: ["abc", "def"],
      filter: {
        text: "a",
        textKind: "author",
        scope: "filtered",
        branchFilter: "main",
        reflog: true,
        advanced: { since: "2026-01-01", limit: 5 },
      },
    });
    // A too-narrow width is raised to the minimum; an unknown column is dropped
    expect(parsed.columns).toEqual({ widths: { author: 200, date: 40, id: 70 }, hidden: ["id"] });
    expect(parseViewState({ filter: { textKind: "x", scope: "everything" }, filesMode: "grid" })).toEqual(
      DEFAULT_VIEW_STATE,
    );
  });

  it("keeps the search toggles, and starts them all off for a state saved before they existed", () => {
    const saved = parseViewState({ filter: { text: "a", matchCase: true, wholeWord: true, regex: true, smart: true } });
    expect(saved.filter).toMatchObject({ matchCase: true, wholeWord: true, regex: true, smart: true });
    // An old state has none of them (the field then behaved as a plain filter), and a wrongly typed one counts as off
    expect(parseViewState({ filter: { text: "a" } }).filter).toMatchObject({ matchCase: false, wholeWord: false, regex: false, smart: false });
    expect(parseViewState({ filter: { smart: "yes", matchCase: 1 } }).filter).toMatchObject({ matchCase: false, smart: false });
  });

  it("carries over the first version's flat filter and single selection", () => {
    expect(
      parseViewState({
        filterText: "fix",
        allBranches: false,
        firstParentOnly: true,
        hideMerges: true,
        selectedId: "abc",
      }),
    ).toMatchObject({
      selectedIds: ["abc"],
      filter: { text: "fix", scope: "current", firstParentOnly: true, advanced: { hideMerges: true } },
    });
    // The desktop's default is every branch
    expect(parseViewState({ filterText: "" }).filter.scope).toBe("all");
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
  it("builds file targets for commits (against a parent), the working tree and a range", () => {
    const changed = file({ path: "a.ts" });
    expect(fileTargetOf({ kind: "commit", commitId: "abc" }, changed)).toEqual({
      kind: "commit",
      commitId: "abc",
      file: changed,
    });
    expect(fileTargetOf({ kind: "commit", commitId: "abc", parentId: "def" }, changed)).toEqual({
      kind: "commit",
      commitId: "abc",
      parentId: "def",
      file: changed,
    });
    expect(fileTargetOf({ kind: "worktree", staged: false }, changed)).toEqual({
      kind: "worktree",
      file: changed,
    });
    expect(fileTargetOf({ kind: "range", fromId: "a1", toId: "b2" }, changed)).toEqual({
      kind: "range",
      fromId: "a1",
      toId: "b2",
      file: changed,
    });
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

describe("graph column width", () => {
  it("fits the lanes, but by default takes at most 40% of the panel", () => {
    expect(getColumnWidth(undefined, 88, 34, 1200)).toBe(88);
    expect(getColumnWidth(undefined, 1300, 34, 1000)).toBe(400);
  });
  it("uses the user's width, never below one lane", () => {
    expect(getColumnWidth(250, 1300, 34, 1000)).toBe(250);
    expect(getColumnWidth(10, 1300, 34, 1000)).toBe(34);
  });
});
