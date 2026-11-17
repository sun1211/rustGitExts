import { describe, expect, it } from "vitest";
import { buildLogOptionsFromFilter } from "../../../src/features/revision-filter/filter.js";

describe("buildLogOptionsFromFilter", () => {
  it("passes revisions and --all through to extraArgs", () => {
    const options = buildLogOptionsFromFilter({ revisions: ["main"], allBranches: true });
    expect(options.extraArgs).toEqual(expect.arrayContaining(["main", "--all"]));
  });

  it("builds --author/--committer/--grep flags", () => {
    const options = buildLogOptionsFromFilter({ author: "Alice", committer: "Bob", messagePattern: "fix" });
    expect(options.extraArgs).toEqual(expect.arrayContaining(["--author=Alice", "--committer=Bob", "--grep=fix"]));
  });

  it("adds the case and dialect flags only when asked, and before the patterns", () => {
    const flagged = buildLogOptionsFromFilter({ ignoreCase: true, extendedRegexp: true, messagePattern: "fix" }).extraArgs;
    expect(flagged).toEqual(["--extended-regexp", "--regexp-ignore-case", "--grep=fix"]);
    // Neither flag: git's own defaults (case-sensitive, basic regex), exactly as before this option existed
    const plain = buildLogOptionsFromFilter({ messagePattern: "fix" }).extraArgs;
    expect(plain).toEqual(["--grep=fix"]);
  });

  it("adds --no-merges only when showMerges is explicitly false", () => {
    expect(buildLogOptionsFromFilter({ showMerges: false }).extraArgs).toContain("--no-merges");
    expect(buildLogOptionsFromFilter({}).extraArgs).not.toContain("--no-merges");
  });

  it("carries paths/maxCount/firstParentOnly only when set", () => {
    const options = buildLogOptionsFromFilter({ paths: ["src"], maxCount: 50, firstParentOnly: true });
    expect(options.paths).toEqual(["src"]);
    expect(options.maxCount).toBe(50);
    expect(options.firstParentOnly).toBe(true);
    expect(buildLogOptionsFromFilter({}).paths).toBeUndefined();
  });

  it("adds follow only when explicitly requested with exactly one path", () => {
    expect(buildLogOptionsFromFilter({ paths: ["a.txt"], follow: true }).follow).toBe(true);
    expect(buildLogOptionsFromFilter({ paths: ["a.txt", "b.txt"], follow: true }).follow).toBeUndefined();
    expect(buildLogOptionsFromFilter({ paths: ["a.txt"] }).follow).toBeUndefined();
  });

  it("keeps topo order for normal history but not for a reflog walk (git rejects the combination)", () => {
    expect(buildLogOptionsFromFilter({ allBranches: true }).topoOrder).toBe(true);
    expect(buildLogOptionsFromFilter({ revisions: ["--walk-reflogs"] }).topoOrder).toBe(false);
  });
});
