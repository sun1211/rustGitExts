import { describe, expect, it } from "vitest";
import { parseWorktreeListOutput } from "../../../src/git/parsers/worktree.js";

const H = "a".repeat(40);

describe("parseWorktreeListOutput", () => {
  it("parses two worktrees separated by a blank line", () => {
    const text = [`worktree /repo`, `HEAD ${H}`, `branch refs/heads/main`, "", `worktree /repo-feature`, `HEAD ${H}`, "detached", ""].join("\n");
    const worktrees = parseWorktreeListOutput(text);
    expect(worktrees).toHaveLength(2);
    expect(worktrees[0]).toMatchObject({ path: "/repo", branch: "main", isDetached: false });
    expect(worktrees[1]).toMatchObject({ path: "/repo-feature", isDetached: true });
  });

  it("parses a locked worktree with its reason", () => {
    const text = [`worktree /repo`, `HEAD ${H}`, "locked reason text", ""].join("\n");
    const [wt] = parseWorktreeListOutput(text);
    expect(wt).toMatchObject({ isLocked: true, lockReason: "reason text" });
  });
});
