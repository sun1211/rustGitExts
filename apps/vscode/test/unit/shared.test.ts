import { describe, expect, it } from "vitest";
import { formatDetailDate, formatRelativeDate } from "../../src/shared/date-format.js";
import { buildFileTree, fileKindBadgeClass, fileKindLetter } from "../../src/shared/file-tree.js";
import { authorInitials, avatarColor } from "../../src/shared/initials.js";
import type { ChangedFileModel } from "../../src/shared/service-contract.js";
import { isAllowedWebviewCommand } from "../../src/shared/service-contract.js";

const NOW = new Date(2026, 0, 14, 15, 0, 0);
const at = (year: number, month: number, day: number, hour = 10, minute = 41): number =>
  new Date(year, month, day, hour, minute).getTime() / 1000;

describe("formatRelativeDate (the desktop's default relative format)", () => {
  it("counts seconds, minutes, hours and days", () => {
    expect(formatRelativeDate(at(2026, 0, 14, 14, 59) + 30, NOW)).toBe("30 seconds ago");
    expect(formatRelativeDate(at(2026, 0, 14, 14, 55), NOW)).toBe("5 minutes ago");
    expect(formatRelativeDate(at(2026, 0, 14), NOW)).toBe("4 hours ago");
    expect(formatRelativeDate(at(2026, 0, 12, 15, 0), NOW)).toBe("2 days ago");
  });
  it("uses singular for one and counts months and years beyond a month", () => {
    expect(formatRelativeDate(at(2026, 0, 14, 14, 0), NOW)).toBe("1 hour ago");
    expect(formatRelativeDate(at(2025, 9, 14), NOW)).toBe("3 months ago");
    expect(formatRelativeDate(at(2023, 0, 14), NOW)).toBe("3 years ago");
  });
  it("leaves a missing date empty and treats the future as now", () => {
    expect(formatRelativeDate(0, NOW)).toBe("");
    expect(formatRelativeDate(undefined, NOW)).toBe("");
    expect(formatRelativeDate(at(2026, 0, 20), NOW)).toBe("0 seconds ago");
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
  it("colors an author with one of the graph's seven lane colors, the same one every time (as the desktop does)", () => {
    expect(avatarColor("A. Kim")).toMatch(/^var\(--gitext-app-graph-branch-[1-7]\)$/);
    expect(avatarColor("A. Kim")).toBe(avatarColor("A. Kim"));
    // hue 57 (the desktop's hash) % 7 + 1 = slot 2
    expect(avatarColor("ffmcgee")).toBe("var(--gitext-app-graph-branch-2)");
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

describe("webview command allow-list", () => {
  it("accepts only gitext.* ids", () => {
    expect(isAllowedWebviewCommand("gitext.fetch")).toBe(true);
    expect(isAllowedWebviewCommand("git.fetch")).toBe(false);
    expect(isAllowedWebviewCommand("workbench.action.openSettings")).toBe(false);
    expect(isAllowedWebviewCommand("xgitext.fetch")).toBe(false);
  });
});
