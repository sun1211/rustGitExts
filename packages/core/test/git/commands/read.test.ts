import { describe, expect, it } from "vitest";
import { diffNameStatus, getRefs, log, status, version } from "../../../src/git/commands/read.js";

describe("read commands are read-only", () => {
  it("version/log/status/diff/getRefs never access the remote or change repo state", () => {
    for (const cmd of [version(), log(), status(), diffNameStatus(), getRefs()]) {
      expect(cmd.accessesRemote).toBe(false);
      expect(cmd.changesRepoState).toBe(false);
      expect(cmd.kind).toBe("read");
    }
  });
});

describe("log", () => {
  it("uses -z and the Contract pretty format", () => {
    const cmd = log();
    expect(cmd.argv).toContain("-z");
    expect(cmd.argv.some((a) => a.startsWith("--pretty=format:"))).toBe(true);
  });
  it("puts paths after -- ", () => {
    const cmd = log({ paths: ["src/a.ts"] });
    const dashDashIndex = cmd.argv.indexOf("--");
    expect(dashDashIndex).toBeGreaterThan(-1);
    expect(cmd.argv[dashDashIndex + 1]).toBe("src/a.ts");
  });
});

describe("status", () => {
  it("always uses --porcelain=2 -z (Contract, convention §11.2)", () => {
    const cmd = status();
    expect(cmd.argv).toEqual(expect.arrayContaining(["status", "--porcelain=2", "-z"]));
  });
  it("adds --no-optional-locks only for background reads", () => {
    expect(status({ noOptionalLocks: true }).argv).toContain("--no-optional-locks");
    expect(status().argv).not.toContain("--no-optional-locks");
  });
  it("places --no-optional-locks before the status subcommand (it's a global git option, not a status option)", () => {
    const argv = status({ noOptionalLocks: true }).argv;
    expect(argv.indexOf("--no-optional-locks")).toBeLessThan(argv.indexOf("status"));
  });
});

describe("getRefs", () => {
  it("scopes the ref patterns to the requested filter", () => {
    expect(getRefs("heads").argv).toEqual(expect.arrayContaining(["refs/heads/"]));
    expect(getRefs("heads").argv).not.toContain("refs/tags/");
    expect(getRefs("all").argv).toEqual(expect.arrayContaining(["refs/heads/", "refs/remotes/", "refs/tags/"]));
  });
});
