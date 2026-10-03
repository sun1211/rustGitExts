import { describe, expect, it } from "vitest";
import { catFileBatchCheck, refsContaining, revListIds, diffFile, diffNameStatus, diffNumstat, getRefs, log, reflog, status, version } from "../../../src/git/commands/read.js";

describe("read commands are read-only", () => {
  it("version/log/status/diff/getRefs never access the remote or change repo state", () => {
    for (const cmd of [version(), log(), status(), diffNameStatus(), diffNumstat(), getRefs()]) {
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
  it("adds --follow only when requested", () => {
    expect(log({ paths: ["a.ts"], follow: true }).argv).toContain("--follow");
    expect(log({ paths: ["a.ts"] }).argv).not.toContain("--follow");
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

describe("reflog", () => {
  it("defaults to HEAD and forces a full-hash format (the default format abbreviates the commit id)", () => {
    expect(reflog().argv).toEqual(["reflog", "show", "-z", "--format=%H %gd: %gs", "HEAD"]);
  });
  it("takes an explicit ref", () => {
    expect(reflog("refs/heads/main").argv).toContain("refs/heads/main");
  });
});

describe("diffFile whitespace and context options", () => {
  it("adds -w / -b / --ignore-space-at-eol and -U<n>", () => {
    expect(diffFile("a.txt", { whitespace: "all", contextLines: 9 }).argv).toEqual(["diff", "-U9", "-w", "--", "a.txt"]);
    expect(diffFile("a.txt", { whitespace: "change" }).argv).toContain("-b");
    expect(diffFile("a.txt", { whitespace: "eol" }).argv).toContain("--ignore-space-at-eol");
  });

  it("diffs an untracked file against /dev/null with --no-index instead of a revision range", () => {
    expect(diffFile("a.txt", { noIndex: true }).argv).toEqual(["diff", "--no-index", "--", "/dev/null", "a.txt"]);
  });
});

describe("diffNumstat", () => {
  it("matches diffNameStatus: -M so a rename is one record, -z so paths need no quoting", () => {
    const argv = diffNumstat({ fromRevision: "a1", toRevision: "b2" }).argv;
    expect(argv).toEqual(expect.arrayContaining(["diff", "--numstat", "-M", "-z"]));
    // Revisions come after the flags
    expect(argv.slice(-2)).toEqual(["a1", "b2"]);
  });

  it("reads the index with --cached", () => {
    expect(diffNumstat({ staged: true }).argv).toContain("--cached");
  });
});

describe("revListIds", () => {
  it("lists ids only, in the log's order, bounded by --max-count, paths after --", () => {
    const cmd = revListIds({ topoOrder: true, firstParentOnly: true, maxCount: 500, extraArgs: ["HEAD"], paths: ["a.ts"] });
    expect(cmd.kind).toBe("read");
    expect(cmd.argv[0]).toBe("rev-list");
    expect(cmd.argv).toEqual(expect.arrayContaining(["--first-parent", "--topo-order", "--max-count=500", "HEAD"]));
    expect(cmd.argv.slice(-2)).toEqual(["--", "a.ts"]);
  });
});

describe("catFileBatchCheck", () => {
  it("reads object names from stdin and reports each on one line", () => {
    const cmd = catFileBatchCheck();
    expect(cmd.kind).toBe("read");
    expect(cmd.argv).toEqual(expect.arrayContaining(["cat-file", "--batch-check"]));
  });
});

describe("refsContaining", () => {
  it("asks for branches, remote branches and tags in one for-each-ref", () => {
    const cmd = refsContaining("abc");
    expect(cmd.kind).toBe("read");
    expect(cmd.argv).toEqual(["for-each-ref", "--contains", "abc", "--format=%(refname)", "refs/heads/", "refs/remotes/", "refs/tags/"]);
  });
});
