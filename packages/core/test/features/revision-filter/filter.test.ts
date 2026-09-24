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
});
