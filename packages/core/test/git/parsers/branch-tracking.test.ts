import { describe, expect, it } from "vitest";
import { parseBranchTracking } from "../../../src/git/parsers/branch-tracking.js";

describe("parseBranchTracking", () => {
  it("parses ahead, behind, both, in-sync, gone and untracked branches", () => {
    const text = [
      "refs/heads/a\trefs/remotes/origin/a\tahead 2",
      "refs/heads/b\trefs/remotes/origin/b\tbehind 3",
      "refs/heads/c\trefs/remotes/origin/c\tahead 1, behind 4",
      "refs/heads/d\trefs/remotes/origin/d\t",
      "refs/heads/e\trefs/remotes/origin/e\tgone",
      "refs/heads/f\t\t",
    ].join("\n");
    expect(parseBranchTracking(text)).toEqual([
      { name: "a", upstream: "origin/a", ahead: 2, behind: 0, isUpstreamGone: false },
      { name: "b", upstream: "origin/b", ahead: 0, behind: 3, isUpstreamGone: false },
      { name: "c", upstream: "origin/c", ahead: 1, behind: 4, isUpstreamGone: false },
      { name: "d", upstream: "origin/d", ahead: 0, behind: 0, isUpstreamGone: false },
      { name: "e", upstream: "origin/e", ahead: 0, behind: 0, isUpstreamGone: true },
      { name: "f", upstream: undefined, ahead: 0, behind: 0, isUpstreamGone: false },
    ]);
  });

  it("ignores blank and non-branch lines", () => {
    expect(parseBranchTracking("\nrefs/tags/x\t\t\n")).toEqual([]);
  });
});
