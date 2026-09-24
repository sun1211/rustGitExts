import { describe, expect, it } from "vitest";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { execFileSync } from "node:child_process";
import { NodeGitRunner } from "../src/node-git-runner.js";
import { discoverGit } from "../src/git-discovery.js";

async function readAll(stream: AsyncIterable<Uint8Array>): Promise<string> {
  const chunks: Uint8Array[] = [];
  for await (const chunk of stream) {
    chunks.push(chunk);
  }
  return Buffer.concat(chunks.map((c) => Buffer.from(c))).toString("utf8");
}

describe("NodeGitRunner (integration: spawns the real system git)", () => {
  it("runs git --version and reports a zero exit", async () => {
    const discovered = await discoverGit();
    expect(discovered).toBeDefined();
    const runner = new NodeGitRunner({ gitPath: discovered!.path, platform: "linux", gitVersion: discovered!.version });

    const process = runner.run({ argv: ["--version"], cwd: tmpdir() });
    const stdout = await readAll(process.stdout);
    const exit = await process.exit;

    expect(exit.code).toBe(0);
    expect(stdout).toContain("git version");
  });

  it("runs status in a real temp repo", async () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-node-runner-"));
    execFileSync("git", ["init", "-q", "-b", "main"], { cwd: dir });
    execFileSync("git", ["config", "user.email", "a@x.com"], { cwd: dir });
    execFileSync("git", ["config", "user.name", "Alice"], { cwd: dir });
    writeFileSync(join(dir, "file.txt"), "hello\n");

    const discovered = await discoverGit();
    const runner = new NodeGitRunner({ gitPath: discovered!.path, platform: "linux", gitVersion: discovered!.version });
    const process = runner.run({ argv: ["status", "--porcelain=2", "-z"], cwd: dir });
    const stdout = await readAll(process.stdout);
    const exit = await process.exit;

    expect(exit.code).toBe(0);
    expect(stdout).toContain("file.txt");
  });
});

describe("discoverGit", () => {
  it("finds a working git binary in this environment", async () => {
    const discovered = await discoverGit();
    expect(discovered?.version).toContain("git version");
  });
});
