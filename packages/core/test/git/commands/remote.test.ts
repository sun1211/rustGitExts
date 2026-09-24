import { describe, expect, it } from "vitest";
import { clone, deleteRemoteBranches, fetch, pull, push, pushAll } from "../../../src/git/commands/remote.js";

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
  it("defaults to --force-with-lease (convention §11.4 safety default)", () => {
    expect(push({ remote: "origin", fromBranch: "main" }).argv).toContain("--force-with-lease");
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
  it("adds --all and defaults to force-with-lease", () => {
    const cmd = pushAll("origin");
    expect(cmd.argv).toEqual(expect.arrayContaining(["--all", "--force-with-lease"]));
  });
});

describe("deleteRemoteBranches", () => {
  it("builds one :refs/heads/<name> refspec per branch", () => {
    const cmd = deleteRemoteBranches("origin", ["a", "b"]);
    expect(cmd.argv).toEqual(["push", "origin", ":refs/heads/a", ":refs/heads/b"]);
  });
});

describe("clone", () => {
  it("adds --branch only for a non-empty branch, and --no-checkout for noCheckout", () => {
    expect(clone("u", "d", { branch: "main" }).argv).toEqual(expect.arrayContaining(["--branch", "main"]));
    expect(clone("u", "d", { noCheckout: true }).argv).toContain("--no-checkout");
  });
});
