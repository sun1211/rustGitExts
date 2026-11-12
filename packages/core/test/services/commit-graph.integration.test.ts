import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { writeCommitGraph } from "../../src/git/commands/read.js";

function git(cwd: string, ...args: string[]): string {
  return execFileSync("git", ["-c", "user.email=t@example.com", "-c", "user.name=T", ...args], { cwd, encoding: "utf8" }).trim();
}

describe("writeCommitGraph", () => {
  it("builds the plain argv, and the split argv with --size-multiple", () => {
    expect(writeCommitGraph().argv).toEqual(["commit-graph", "write", "--reachable", "--no-progress"]);
    expect(writeCommitGraph({ split: true }).argv).toEqual(["commit-graph", "write", "--reachable", "--split", "--size-multiple=4", "--no-progress"]);
    expect(writeCommitGraph({ split: true }).kind).toBe("read");
  });

  it("a split write after a full one leaves a graph that verify accepts (real git)", () => {
    const dir = realpathSync(mkdtempSync(join(tmpdir(), "gitext-cg-")));
    git(dir, "init", "-q", "-b", "main");
    for (let index = 1; index <= 20; index += 1) {
      writeFileSync(join(dir, "f.txt"), `${index}\n`);
      git(dir, "add", "f.txt");
      git(dir, "commit", "-q", "-m", `commit ${index}`);
    }
    // The full write, as for a repository with no graph
    git(dir, ...writeCommitGraph().argv);
    expect(existsSync(join(dir, ".git", "objects", "info", "commit-graph"))).toBe(true);
    git(dir, "commit-graph", "verify");

    // New commits arrive (a fetch), then the split write the app does
    for (let index = 21; index <= 25; index += 1) {
      writeFileSync(join(dir, "f.txt"), `${index}\n`);
      git(dir, "add", "f.txt");
      git(dir, "commit", "-q", "-m", `commit ${index}`);
    }
    git(dir, ...writeCommitGraph({ split: true }).argv);
    expect(existsSync(join(dir, ".git", "objects", "info", "commit-graphs", "commit-graph-chain"))).toBe(true);
    // Accepted by git, and the topo-ordered log (what the grid runs) reads the same history through it
    git(dir, "commit-graph", "verify");
    expect(git(dir, "rev-list", "--topo-order", "--count", "HEAD")).toBe("25");
  });
});
