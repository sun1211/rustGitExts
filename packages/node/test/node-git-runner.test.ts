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

describe("NodeGitRunner pathPrepend", () => {
  // `!` aliases run in a shell with git's own environment: the cheapest way to read the PATH git was given
  async function pathSeenByGit(pathPrepend: readonly string[] | undefined): Promise<string> {
    const discovered = await discoverGit();
    const runner = new NodeGitRunner({ gitPath: discovered!.path, platform: "linux", gitVersion: discovered!.version, pathPrepend });
    const process = runner.run({ argv: ["-c", "alias.showpath=!printenv PATH", "showpath"], cwd: tmpdir() });
    const stdout = await readAll(process.stdout);
    await process.exit;
    return stdout.trim();
  }

  it.skipIf(globalThis.process.platform === "win32")("puts the folders in front of the inherited PATH", async () => {
    const seen = await pathSeenByGit(["/gitext/first", "/gitext/second"]);
    // git puts its own exec-path in front of an alias's PATH, so look for the folders and what follows them
    expect(seen).toContain(`/gitext/first:/gitext/second:${globalThis.process.env["PATH"] ?? ""}`);
  });

  it.skipIf(globalThis.process.platform === "win32")("leaves PATH exactly as inherited without any", async () => {
    const seen = await pathSeenByGit(undefined);
    expect(seen.endsWith(globalThis.process.env["PATH"] ?? "")).toBe(true);
    expect(seen).not.toContain("/gitext/first");
  });
});

describe("NodeGitRunner askpass bridge (integration: real git credential fill)", () => {
  it("answers a credential prompt through GIT_ASKPASS and returns it as the fill result", async () => {
    const discovered = await discoverGit();
    const runner = new NodeGitRunner({ gitPath: discovered!.path, platform: "linux", gitVersion: discovered!.version });
    const dir = mkdtempSync(join(tmpdir(), "gitext-askpass-it-"));
    // A fresh HOME with no ~/.gitconfig means no credential helper is configured, so with
    // GIT_TERMINAL_PROMPT=0 the only way `credential fill` can produce a username/password is via
    // GIT_ASKPASS — a real end-to-end exercise of the bridge, deterministic and offline (nothing
    // here reaches the network).
    const prompts: string[] = [];
    const process = runner.run({
      argv: ["credential", "fill"],
      cwd: dir,
      env: { HOME: dir },
      stdin: new TextEncoder().encode("url=https://example.com/repo.git\n\n"),
      interactive: {
        onCredentialPrompt: async (prompt) => {
          prompts.push(prompt);
          return prompt.toLowerCase().includes("username") ? "alice" : "s3cret";
        },
      },
    });

    const stdout = await readAll(process.stdout);
    const exit = await process.exit;

    expect(exit.code).toBe(0);
    expect(stdout).toContain("username=alice");
    expect(stdout).toContain("password=s3cret");
    expect(prompts.length).toBeGreaterThanOrEqual(1);
  }, 15_000);

  it("makes git report a normal auth failure (not a hang) when the prompt callback declines", async () => {
    const discovered = await discoverGit();
    const runner = new NodeGitRunner({ gitPath: discovered!.path, platform: "linux", gitVersion: discovered!.version });
    const dir = mkdtempSync(join(tmpdir(), "gitext-askpass-cancel-"));

    const process = runner.run({
      argv: ["credential", "fill"],
      cwd: dir,
      env: { HOME: dir },
      stdin: new TextEncoder().encode("url=https://example.com/repo.git\n\n"),
      interactive: { onCredentialPrompt: async () => undefined },
    });

    const exit = await process.exit;
    // The declined askpass helper exits non-zero, so `credential fill` itself fails loudly
    // ("could not read Username...") instead of silently returning an empty/garbage credential.
    const stdout = await readAll(process.stdout);
    expect(exit.code).not.toBe(0);
    expect(stdout).not.toContain("password=");
  }, 15_000);
});

describe("discoverGit", () => {
  it("finds a working git binary in this environment", async () => {
    const discovered = await discoverGit();
    expect(discovered?.version).toContain("git version");
  });
});
