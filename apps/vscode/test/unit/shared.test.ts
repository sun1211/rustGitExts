import { describe, expect, it } from "vitest";
import { formatDetailDate, formatGridDate } from "../../src/shared/date-format.js";
import { buildFileTree, fileKindBadgeClass, fileKindLetter } from "../../src/shared/file-tree.js";
import {
  GRAPH_MIN_WIDTH,
  graphSegments,
  graphWidth,
  laneColorVar,
  laneX,
} from "../../src/shared/graph-geometry.js";
import { authorInitials, avatarColorSlot } from "../../src/shared/initials.js";
import type { ChangedFileModel, GraphRowModel } from "../../src/shared/service-contract.js";
import { isAllowedWebviewCommand } from "../../src/shared/service-contract.js";

const NOW = new Date(2026, 0, 14, 15, 0, 0);
const at = (year: number, month: number, day: number, hour = 10, minute = 41): number =>
  new Date(year, month, day, hour, minute).getTime() / 1000;

describe("formatGridDate", () => {
  it("shows the time for today", () => {
    expect(formatGridDate(at(2026, 0, 14), NOW, "en-US")).toBe("10:41 AM");
  });
  it("says Yesterday for the previous calendar day, even less than 24 hours ago", () => {
    expect(formatGridDate(at(2026, 0, 13, 23, 59), new Date(2026, 0, 14, 0, 5), "en-US")).toBe("Yesterday");
  });
  it("shows the weekday within a week", () => {
    expect(formatGridDate(at(2026, 0, 12), NOW, "en-US")).toBe("Mon");
  });
  it("counts weeks, months and years beyond that", () => {
    expect(formatGridDate(at(2026, 0, 1), NOW, "en-US")).toBe("1 week ago");
    expect(formatGridDate(at(2025, 9, 14), NOW, "en-US")).toBe("3 months ago");
    expect(formatGridDate(at(2023, 0, 14), NOW, "en-US")).toBe("3 years ago");
  });
  it("renders a dash for a missing date and treats the future as today", () => {
    expect(formatGridDate(0, NOW)).toBe("—");
    expect(formatGridDate(undefined, NOW)).toBe("—");
    expect(formatGridDate(at(2026, 0, 20), NOW, "en-US")).toBe("10:41 AM");
  });
  it("formats the details header date", () => {
    expect(formatDetailDate(at(2026, 0, 12), "en-US")).toBe("Mon, Jan 12 at 10:41 AM");
    expect(formatDetailDate(0)).toBe("");
  });
});

describe("initials", () => {
  it("takes the first and last word's initial", () => {
    expect(authorInitials("A. Kim")).toBe("AK");
    expect(authorInitials("Jordan Alexander Silva")).toBe("JS");
    expect(authorInitials("madonna")).toBe("M");
    expect(authorInitials("  ")).toBe("?");
  });
  it("gives one e-mail one stable color slot between 1 and 8", () => {
    const slot = avatarColorSlot("kim@example.com");
    expect(slot).toBeGreaterThanOrEqual(1);
    expect(slot).toBeLessThanOrEqual(8);
    expect(avatarColorSlot("KIM@example.com")).toBe(slot);
  });
});

function file(path: string, kind: ChangedFileModel["kind"] = "modified"): ChangedFileModel {
  return { path, oldPath: undefined, kind, added: 1, removed: 0, isStaged: false };
}

describe("buildFileTree", () => {
  it("groups by full folder path like the design and sorts folders and files", () => {
    const tree = buildFileTree([
      file("src/routes/guard.ts"),
      file("README.md"),
      file("src/auth/login-form.tsx"),
      file("src/auth/a.ts"),
    ]);
    expect(tree.map((node) => (node.type === "file" ? node.name : node.path))).toEqual([
      "README.md",
      "src/auth",
      "src/routes",
    ]);
    const auth = tree[1];
    expect(
      auth?.type === "folder" ? auth.children.map((child) => (child.type === "file" ? child.name : "")) : [],
    ).toEqual(["a.ts", "login-form.tsx"]);
  });
  it("maps change kinds to the design's badge letters and classes", () => {
    expect(fileKindLetter("modified")).toBe("M");
    expect(fileKindBadgeClass("modified")).toBe("badge badge-warning");
    expect(fileKindBadgeClass("added")).toBe("badge badge-success");
    expect(fileKindBadgeClass("deleted")).toBe("badge badge-danger");
    expect(fileKindLetter("untracked")).toBe("?");
  });
});

const row = (patch: Partial<GraphRowModel>): GraphRowModel => ({
  lane: 0,
  parentLanes: [0],
  laneCount: 1,
  isBranchTip: false,
  passThroughLanes: [],
  nodeColor: 0,
  parentColors: [0],
  passThroughColors: [],
  joinLanes: [],
  joinColors: [],
  ...patch,
});

describe("graph geometry (design cell: lane 0 at x=14, 14px per lane)", () => {
  it("places lanes at the design's x positions", () => {
    expect(laneX(0)).toBe(14);
    expect(laneX(1)).toBe(28);
  });
  it("keeps the design's 40px column for two lanes and grows beyond", () => {
    expect(graphWidth(1)).toBe(GRAPH_MIN_WIDTH);
    expect(graphWidth(2)).toBe(GRAPH_MIN_WIDTH);
    expect(graphWidth(5)).toBe(14 + 4 * 14 + 12);
  });
  it("draws a plain commit as an incoming and an outgoing vertical line", () => {
    expect(graphSegments(row({}))).toEqual([
      { kind: "line", x1: 14, y1: 0, x2: 14, y2: 15, color: 0 },
      { kind: "line", x1: 14, y1: 15, x2: 14, y2: 30, color: 0 },
    ]);
  });
  it("omits the incoming line for a branch tip", () => {
    expect(graphSegments(row({ isBranchTip: true }))).toEqual([
      { kind: "line", x1: 14, y1: 15, x2: 14, y2: 30, color: 0 },
    ]);
  });
  it("draws a merge's second parent as a curve to its lane", () => {
    const segments = graphSegments(row({ parentLanes: [0, 1], parentColors: [0, 1] }));
    expect(segments).toContainEqual({ kind: "curve", d: "M14,15 C14,22.5 28,22.5 28,30", color: 1 });
  });
  it("draws pass-through lanes full height and joins as curves into the node (the design's fork shape)", () => {
    const segments = graphSegments(
      row({ passThroughLanes: [1], passThroughColors: [2], joinLanes: [1], joinColors: [1] }),
    );
    expect(segments[0]).toEqual({ kind: "line", x1: 28, y1: 0, x2: 28, y2: 30, color: 2 });
    expect(segments).toContainEqual({ kind: "curve", d: "M28,0 C28,7.5 14,7.5 14,15", color: 1 });
  });
  it("maps 0-based color slots onto --lane-1..8, wrapping", () => {
    expect(laneColorVar(0)).toBe("var(--lane-1)");
    expect(laneColorVar(7)).toBe("var(--lane-8)");
    expect(laneColorVar(8)).toBe("var(--lane-1)");
  });
});

describe("webview command allow-list", () => {
  it("accepts only gitext.* ids", () => {
    expect(isAllowedWebviewCommand("gitext.fetch")).toBe(true);
    expect(isAllowedWebviewCommand("git.fetch")).toBe(false);
    expect(isAllowedWebviewCommand("workbench.action.openSettings")).toBe(false);
    expect(isAllowedWebviewCommand("xgitext.fetch")).toBe(false);
  });
});
