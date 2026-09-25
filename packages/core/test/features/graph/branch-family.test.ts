import { describe, expect, it } from "vitest";
import { classifyBranchFamily } from "../../../src/features/graph/branch-family.js";

describe("classifyBranchFamily", () => {
  it.each([
    ["main", "main"],
    ["master", "main"],
    ["develop", "develop"],
    ["dev", "develop"],
    ["feature/login", "feature"],
    ["release/v2.1", "release"],
    ["hotfix/auth", "hotfix"],
    ["bugfix/crash", "bugfix"],
    ["fix/crash", "bugfix"],
    ["chore/deps", "chore"],
    ["refactor/api", "refactor"],
    ["docs/setup", "docs"],
  ])("classifies %s as %s", (name, family) => {
    expect(classifyBranchFamily(name)).toBe(family);
  });

  it("returns undefined for a name matching no known prefix", () => {
    expect(classifyBranchFamily("spike/try-something")).toBeUndefined();
  });

  it("requires the exact name for main/develop, not just a prefix", () => {
    expect(classifyBranchFamily("maintenance")).toBeUndefined();
    expect(classifyBranchFamily("developer-notes")).toBeUndefined();
  });
});
