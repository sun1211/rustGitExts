import { describe, expect, it } from "vitest";
import { clone, deleteRemoteBranches, fetch, pull, push, pushAll, pushMultiple } from "../../../src/git/commands/remote.js";

describe("remote commands access the remote", () => {
  it.each([fetch(), pull({ remote: "origin", strategy: "merge" }), push({ remote: "origin", fromBranch: "main" }), clone("u", "d")])(
    "%#",
    (cmd) => {
      expect(cmd.accessesRemote).toBe(true);
      expect(cmd.kind).toBe("remote");
    },
  );
});

describe("push", () => {
  it("defaults to no force flag (a plain push, so a moved-on remote rejects it instead of being overwritten)", () => {
    const cmd = push({ remote: "origin", fromBranch: "main" });
    expect(cmd.argv).not.toContain("--force");
    expect(cmd.argv).not.toContain("--force-with-lease");
  });
  it("uses --force-with-lease only when explicitly requested", () => {
    const cmd = push({ remote: "origin", fromBranch: "main", force: "force-with-lease" });
    expect(cmd.argv).toContain("--force-with-lease");
  });
  it("uses plain --force only when explicitly requested", () => {
    const cmd = push({ remote: "origin", fromBranch: "main", force: "force" });
    expect(cmd.argv).toContain("--force");
    expect(cmd.argv).not.toContain("--force-with-lease");
  });
  it("omits any force flag when force is 'none'", () => {
    const cmd = push({ remote: "origin", fromBranch: "main", force: "none" });
    expect(cmd.argv).not.toContain("--force");
    expect(cmd.argv).not.toContain("--force-with-lease");
  });
  it("builds a from:to refspec when toBranch is set", () => {
    const cmd = push({ remote: "origin", fromBranch: "main", toBranch: "main", force: "none" });
    expect(cmd.argv).toContain("main:main");
  });
});

describe("pull", () => {
  it("maps 'fetch-only' to a plain fetch of that remote/branch", () => {
    const cmd = pull({ remote: "origin", branch: "main", strategy: "fetch-only" });
    expect(cmd.argv[0]).toBe("fetch");
    expect(cmd.argv).not.toContain("--rebase");
  });
  it("adds --rebase for the rebase strategy and --autostash when requested", () => {
    const cmd = pull({ remote: "origin", strategy: "rebase", autoStash: true });
    expect(cmd.argv).toContain("--rebase");
    expect(cmd.argv).toContain("--autostash");
  });
});

describe("pushAll", () => {
  it("adds --all and defaults to no force flag", () => {
    const cmd = pushAll("origin");
    expect(cmd.argv).toContain("--all");
    expect(cmd.argv).not.toContain("--force");
    expect(cmd.argv).not.toContain("--force-with-lease");
  });
  it("uses --force-with-lease only when explicitly requested", () => {
    const cmd = pushAll("origin", { force: "force-with-lease" });
    expect(cmd.argv).toContain("--force-with-lease");
  });
});

describe("deleteRemoteBranches", () => {
  it("builds one :refs/heads/<name> refspec per branch", () => {
    const cmd = deleteRemoteBranches("origin", ["a", "b"]);
    expect(cmd.argv).toEqual(["push", "origin", ":refs/heads/a", ":refs/heads/b"]);
  });
});

describe("pushMultiple", () => {
  it("defaults each ref to no force flag", () => {
    const cmd = pushMultiple("origin", [{ localBranch: "a", remoteBranch: "a" }]);
    expect(cmd.argv).not.toContain("--force");
    expect(cmd.argv).not.toContain("--force-with-lease");
  });
  it("forces only a ref that explicitly asks for it", () => {
    const cmd = pushMultiple("origin", [{ localBranch: "a", remoteBranch: "a", force: "force-with-lease" }]);
    expect(cmd.argv).toContain("--force-with-lease");
  });
  it("deletes a remote branch by its short name", () => {
    expect(pushMultiple("origin", [{ localBranch: "", remoteBranch: "old", delete: true }]).argv).toContain(":refs/heads/old");
  });
  it("deletes a remote tag through its fully qualified ref, without a second refs/heads/ prefix", () => {
    const argv = pushMultiple("origin", [{ localBranch: "", remoteBranch: "refs/tags/v1", delete: true }]).argv;
    expect(argv).toContain(":refs/tags/v1");
    expect(argv.join(" ")).not.toContain("refs/heads/refs/tags");
  });
});

describe("clone", () => {
  it("adds --branch only for a non-empty branch, and --no-checkout for noCheckout", () => {
    expect(clone("u", "d", { branch: "main" }).argv).toEqual(expect.arrayContaining(["--branch", "main"]));
    expect(clone("u", "d", { noCheckout: true }).argv).toContain("--no-checkout");
  });
});
