import { describe, expect, it } from "vitest";
// @ts-expect-error plain ESM script without types
import { classifyPaths, isAppendOnlyDiff } from "../../scripts/check-isolation.mjs";

describe("isolation guard (rule I7)", () => {
  it("allows the extension's own files, its plan folder and the listed docs and workflows", () => {
    const { violations } = classifyPaths([
      "apps/vscode/src/extension.ts",
      "docs/plan/03-vscode/STATUS.md",
      "docs/adr/0018-vscode-extension.md",
      "docs/review/vscode-feature-checklist.md",
      ".github/workflows/vscode.yml",
      "pnpm-lock.yaml",
    ]);
    expect(violations).toEqual([]);
  });

  it("refuses edits to desktop and to shared package sources, manifests and tests", () => {
    const { violations } = classifyPaths([
      "apps/desktop/src/main/index.ts",
      "packages/core/src/git/commands/read.ts",
      "packages/node/package.json",
      "packages/core/test/x.test.ts",
    ]);
    expect(violations.map((violation: { path: string }) => violation.path)).toEqual([
      "apps/desktop/src/main/index.ts",
      "packages/core/src/git/commands/read.ts",
      "packages/node/package.json",
      "packages/core/test/x.test.ts",
    ]);
  });

  it("refuses unlisted paths and routes shared infra to the append-only check", () => {
    const { violations, appendOnly } = classifyPaths([
      "README.md",
      "package.json",
      ".dependency-cruiser.cjs",
      "docs/architect.md",
    ]);
    expect(violations.map((violation: { path: string }) => violation.path)).toEqual(["README.md"]);
    expect(appendOnly).toEqual(["package.json", ".dependency-cruiser.cjs", "docs/architect.md"]);
  });

  it("accepts a diff that only adds lines and rejects one that removes or changes a line", () => {
    expect(
      isAppendOnlyDiff('--- a/package.json\n+++ b/package.json\n@@ -5,0 +6 @@\n+    "vscode:build": "x",\n'),
    ).toBe(true);
    expect(
      isAppendOnlyDiff('--- a/package.json\n+++ b/package.json\n@@ -5 +5 @@\n-    "a": 1\n+    "a": 2\n'),
    ).toBe(false);
  });
});
