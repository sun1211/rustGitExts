import { describe, expect, it } from "vitest";
import {
  checkoutBranch,
  clean,
  commit,
  createTag,
  deleteBranches,
  stashSave,
} from "../../../src/git/commands/local-mutations.js";

describe("local mutation commands change repo state but never touch the remote", () => {
  it.each([checkoutBranch("main"), commit({ messageFile: "/tmp/msg" }), deleteBranches(["old"]), stashSave()])(
    "%#",
    (cmd) => {
      expect(cmd.accessesRemote).toBe(false);
      expect(cmd.changesRepoState).toBe(true);
      expect(cmd.kind).toBe("mutate");
    },
  );
});

describe("checkoutBranch", () => {
  it("adds --merge or --force for the chosen local-changes action", () => {
    expect(checkoutBranch("main", { localChanges: "merge" }).argv).toContain("--merge");
    expect(checkoutBranch("main", { localChanges: "reset" }).argv).toContain("--force");
    expect(checkoutBranch("main", { localChanges: "dont-change" }).argv).not.toContain("--merge");
  });

  it("creates and tracks a new branch from a remote branch (Original: Commands.CheckoutBranch)", () => {
    const cmd = checkoutBranch("origin/feature", { remote: true, newBranchName: "feature" });
    expect(cmd.argv).toEqual(["checkout", "-b", "feature", "--track", "origin/feature"]);
  });

  it("uses -B to reset an existing branch", () => {
    const cmd = checkoutBranch("origin/feature", { remote: true, newBranchName: "feature", resetIfExists: true });
    expect(cmd.argv).toContain("-B");
  });
});

describe("commit", () => {
  it("passes the message only via -F, never -m", () => {
    const cmd = commit({ messageFile: "/tmp/COMMIT_EDITMSG" });
    expect(cmd.argv).toContain("-F");
    expect(cmd.argv).not.toContain("-m");
  });
  it("adds --reset-author only together with --amend", () => {
    expect(commit({ amend: true, resetAuthor: true }).argv).toContain("--reset-author");
    expect(commit({ amend: false, resetAuthor: true }).argv).not.toContain("--reset-author");
  });
  it("--no-verify only appears when explicitly requested", () => {
    expect(commit({}).argv).not.toContain("--no-verify");
    expect(commit({ noVerify: true }).argv).toContain("--no-verify");
  });
});

describe("deleteBranches", () => {
  it("requires --force to delete an unmerged branch (caller decides, but the flag must round-trip)", () => {
    const cmd = deleteBranches(["feature"], { force: true });
    expect(cmd.argv).toEqual(["branch", "--delete", "--force", "feature"]);
  });
  it("uses --remotes only when every branch is remote", () => {
    expect(deleteBranches(["origin/x"], { isRemote: true }).argv).toContain("--remotes");
  });
});

describe("createTag", () => {
  it("uses -a for an annotated tag and puts the object id after --", () => {
    const cmd = createTag("v1.0.0", "abc123", { operation: "annotate" });
    expect(cmd.argv).toEqual(["tag", "-a", "v1.0.0", "--", "abc123"]);
  });
  it("uses -s for a default-key signed tag", () => {
    expect(createTag("v1", "abc", { operation: "sign-default-key" }).argv).toContain("-s");
  });
});

describe("clean", () => {
  it("defaults to a dry run (safety: convention §11.4 requires a preview)", () => {
    expect(clean("all", {}).argv).toContain("--dry-run");
  });
  it("passes -f only when dryRun is explicitly false", () => {
    const cmd = clean("all", { dryRun: false });
    expect(cmd.argv).toContain("-f");
    expect(cmd.argv).not.toContain("--dry-run");
  });
});

describe("stashSave", () => {
  it("adds -u for untracked files and -m for a message", () => {
    const cmd = stashSave({ untracked: true, message: "wip" });
    expect(cmd.argv).toEqual(["stash", "push", "-u", "-m", "wip"]);
  });
});

describe("rebase with a prepared todo list", () => {
  it("routes git's sequence editor to cp of the todo file", async () => {
    const { rebase } = await import("../../../src/git/commands/local-mutations.js");
    const argv = rebase({ branchName: "feature", interactive: true, todoFile: "C:\\tmp\\todo" }).argv;
    expect(argv.slice(0, 2)).toEqual(["-c", "sequence.editor=cp 'C:/tmp/todo'"]);
    expect(argv).toContain("-i");
  });
});
