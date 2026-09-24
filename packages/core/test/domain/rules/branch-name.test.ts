import { describe, expect, it } from "vitest";
import { normaliseBranchName, type GitBranchNameOptions } from "../../../src/domain/rules/branch-name.js";

const options: GitBranchNameOptions = { replacementToken: "_", allowTrailingSlash: false };

describe("normaliseBranchName", () => {
  // Original: GitBranchNameNormaliserTest
  it("returns empty for blank input", () => {
    expect(normaliseBranchName("", options)).toBe("");
    expect(normaliseBranchName("   ", options)).toBe("");
    expect(normaliseBranchName(undefined, options)).toBe("");
  });

  it("rule 1: replaces a leading dot in a path component", () => {
    expect(normaliseBranchName(".feature/x", options)).toBe("_feature/x");
    expect(normaliseBranchName("feature/.x", options)).toBe("feature/_x");
  });

  it("rule 1: replaces a trailing .lock in a path component", () => {
    expect(normaliseBranchName("feature.lock", options)).toBe("feature_lock");
  });

  it("rule 3: collapses consecutive dots", () => {
    expect(normaliseBranchName("feature..x", options)).toBe("feature_x");
  });

  it("rule 4: replaces control chars, space, ~, ^, :", () => {
    expect(normaliseBranchName("my feature", options)).toBe("my_feature");
    expect(normaliseBranchName("a~b^c:d", options)).toBe("a_b_c_d");
  });

  it("rule 4: keeps unicode letters", () => {
    expect(normaliseBranchName("功能/新特性", options)).toBe("功能/新特性");
  });

  it("rule 5: replaces ? * [", () => {
    expect(normaliseBranchName("a?b*c[d", options)).toBe("a_b_c_d");
  });

  it("rule 6: strips leading/trailing and collapses consecutive slashes", () => {
    expect(normaliseBranchName("/a//b/", options)).toBe("a/b");
  });

  it("rule 6: keeps a trailing slash when allowed", () => {
    expect(normaliseBranchName("a/b/", { ...options, allowTrailingSlash: true })).toBe("a/b/");
  });

  it("rule 7: replaces a trailing dot", () => {
    expect(normaliseBranchName("feature.", options)).toBe("feature_");
  });

  it("rule 8: replaces @{", () => {
    expect(normaliseBranchName("a@{1}", options)).toBe("a_1}");
  });

  it("rule 9: replaces a bare @", () => {
    expect(normaliseBranchName("@", options)).toBe("_");
  });

  it("rule 10: replaces backslashes", () => {
    expect(normaliseBranchName("a\\b", options)).toBe("a_b");
  });

  it("leaves an already-valid branch name untouched", () => {
    expect(normaliseBranchName("feature/nice-name_123", options)).toBe("feature/nice-name_123");
  });
});
