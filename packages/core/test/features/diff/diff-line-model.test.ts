import { describe, expect, it } from "vitest";
import { countDiffChanges, parseUnifiedDiff } from "../../../src/features/diff/diff-line-model.js";

const SAMPLE_DIFF = `diff --git a/file.txt b/file.txt
index abc1234..def5678 100644
--- a/file.txt
+++ b/file.txt
@@ -1,3 +1,4 @@
 line one
-line two
+line two changed
+line new
 line three
`;

describe("parseUnifiedDiff", () => {
  it("parses old/new paths from the --- and +++ headers", () => {
    const diff = parseUnifiedDiff(SAMPLE_DIFF);
    expect(diff.oldPath).toBe("file.txt");
    expect(diff.newPath).toBe("file.txt");
    expect(diff.isBinary).toBe(false);
  });

  it("parses one hunk with correct start/count from the @@ header", () => {
    const diff = parseUnifiedDiff(SAMPLE_DIFF);
    expect(diff.hunks).toHaveLength(1);
    expect(diff.hunks[0]).toMatchObject({ oldStart: 1, oldCount: 3, newStart: 1, newCount: 4 });
  });

  it("assigns correct kinds and line numbers to each line", () => {
    const [hunk] = parseUnifiedDiff(SAMPLE_DIFF).hunks;
    const lines = hunk?.lines ?? [];
    expect(lines).toEqual([
      { kind: "context", content: "line one", oldLineNumber: 1, newLineNumber: 1 },
      { kind: "removed", content: "line two", oldLineNumber: 2, newLineNumber: undefined },
      { kind: "added", content: "line two changed", oldLineNumber: undefined, newLineNumber: 2 },
      { kind: "added", content: "line new", oldLineNumber: undefined, newLineNumber: 3 },
      { kind: "context", content: "line three", oldLineNumber: 3, newLineNumber: 4 },
    ]);
  });

  it("treats a/dev/null as no path (new or deleted file)", () => {
    const addedFileDiff = ["diff --git a/new.txt b/new.txt", "new file mode 100644", "--- /dev/null", "+++ b/new.txt", "@@ -0,0 +1 @@", "+hello"].join(
      "\n",
    );
    const diff = parseUnifiedDiff(addedFileDiff);
    expect(diff.oldPath).toBeUndefined();
    expect(diff.newPath).toBe("new.txt");
  });

  it("marks a binary diff", () => {
    const diff = parseUnifiedDiff("diff --git a/x.png b/x.png\nBinary files a/x.png and b/x.png differ\n");
    expect(diff.isBinary).toBe(true);
    expect(diff.hunks).toEqual([]);
  });

  it("captures a 'no newline at end of file' marker", () => {
    const diff = parseUnifiedDiff("--- a/f\n+++ b/f\n@@ -1 +1 @@\n-old\n\\ No newline at end of file\n+new\n\\ No newline at end of file\n");
    expect(diff.hunks[0]?.lines.some((l) => l.kind === "no-newline")).toBe(true);
  });

  it("defaults an omitted hunk count to 1", () => {
    const diff = parseUnifiedDiff("--- a/f\n+++ b/f\n@@ -5 +5 @@\n-x\n+y\n");
    expect(diff.hunks[0]).toMatchObject({ oldCount: 1, newCount: 1 });
  });

  it("handles multiple hunks in one file", () => {
    const text = ["--- a/f", "+++ b/f", "@@ -1,1 +1,1 @@", "-a", "+b", "@@ -10,1 +10,1 @@", "-c", "+d"].join("\n");
    const diff = parseUnifiedDiff(text);
    expect(diff.hunks).toHaveLength(2);
    expect(diff.hunks[1]?.oldStart).toBe(10);
  });
});

describe("countDiffChanges", () => {
  it("counts added and removed lines across all hunks", () => {
    const diff = parseUnifiedDiff(SAMPLE_DIFF);
    expect(countDiffChanges(diff)).toEqual({ added: 2, removed: 1 });
  });
});
