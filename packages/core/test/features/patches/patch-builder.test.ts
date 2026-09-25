import { describe, expect, it } from "vitest";
import { parseUnifiedDiff } from "../../../src/features/diff/diff-line-model.js";
import { buildPartialPatch } from "../../../src/features/patches/patch-builder.js";

const DIFF_TEXT = `--- a/file.txt
+++ b/file.txt
@@ -1,3 +1,4 @@
 line one
-line two
+line two changed
+line new
 line three
`;

describe("buildPartialPatch", () => {
  it("returns undefined when nothing is selected", () => {
    const diff = parseUnifiedDiff(DIFF_TEXT);
    expect(buildPartialPatch(diff, { path: "file.txt" }, () => false)).toBeUndefined();
  });

  it("keeps a selected added line and drops the unselected one", () => {
    const diff = parseUnifiedDiff(DIFF_TEXT);
    // Lines within the hunk: 0=context, 1=removed, 2=added("line two changed"), 3=added("line new"), 4=context.
    const patch = buildPartialPatch(diff, { path: "file.txt" }, (_h, line) => line === 2);
    expect(patch).toContain("+line two changed");
    expect(patch).not.toContain("+line new");
  });

  it("converts an unselected removed line to context (keeps its content, doesn't remove it)", () => {
    const diff = parseUnifiedDiff(DIFF_TEXT);
    // Select only the second added line; the removed line (index 1) stays unselected.
    const patch = buildPartialPatch(diff, { path: "file.txt" }, (_h, line) => line === 3);
    expect(patch).toContain(" line two"); // context, not removed
    expect(patch).not.toContain("-line two");
    expect(patch).toContain("+line new");
  });

  it("recomputes the hunk header counts for the selected subset", () => {
    const diff = parseUnifiedDiff(DIFF_TEXT);
    // Select the removed line and one added line: old = 3 (2 context + 1 removed), new = 3 (2 context + 1 added).
    const patch = buildPartialPatch(diff, { path: "file.txt" }, (_h, line) => line === 1 || line === 2);
    expect(patch).toContain("@@ -1,3 +1,3 @@");
  });

  it("includes the file header lines needed by git apply", () => {
    const diff = parseUnifiedDiff(DIFF_TEXT);
    const patch = buildPartialPatch(diff, { path: "file.txt" }, (_h, line) => line === 2);
    expect(patch).toContain("--- a/file.txt");
    expect(patch).toContain("+++ b/file.txt");
    expect(patch).toContain("diff --git a/file.txt b/file.txt");
  });

  it("marks a new file's patch with /dev/null and new file mode", () => {
    const newFileDiff = parseUnifiedDiff(["--- /dev/null", "+++ b/new.txt", "@@ -0,0 +1,2 @@", "+hello", "+world"].join("\n"));
    const patch = buildPartialPatch(newFileDiff, { path: "new.txt" }, () => true);
    expect(patch).toContain("--- /dev/null");
    expect(patch).toContain("new file mode 100644");
  });

  it("drops a hunk entirely when none of its lines are selected", () => {
    const twoHunkDiff = parseUnifiedDiff(
      ["--- a/f", "+++ b/f", "@@ -1,1 +1,1 @@", "-a", "+b", "@@ -10,1 +10,1 @@", "-c", "+d"].join("\n"),
    );
    // Select only from the second hunk (line indices reset per hunk, hunk index 1, line index 1 = "+d").
    const patch = buildPartialPatch(twoHunkDiff, { path: "f" }, (hunk, line) => hunk === 1 && line === 1);
    expect(patch).not.toContain("-a");
    expect(patch).not.toContain("@@ -1,1");
    expect(patch).toContain("+d");
  });
});
