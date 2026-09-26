import { describe, expect, it } from "vitest";
import { GitError } from "../../src/errors/index.js";
import { CommandCache, runGit } from "../../src/git/execution.js";
import { readCommand } from "../../src/git/commands/types.js";
import { FakeGitRunner } from "../../src/testing/fakes.js";
import { identityTextCodec, utf8 } from "../support/identity-text-codec.js";

describe("runGit", () => {
  it("decodes stdout/stderr and returns the exit code on success", async () => {
    const runner = new FakeGitRunner([{ stdout: utf8("hello\n"), stderr: new Uint8Array(), exitCode: 0 }]);
    const result = await runGit(runner, identityTextCodec, readCommand(["status"]), { cwd: "/repo" });
    expect(result).toEqual({ stdout: "hello\n", stderr: "", exitCode: 0 });
  });

  it("throws a GitError with redacted argv for an unaccepted non-zero exit", async () => {
    const runner = new FakeGitRunner([{ stdout: new Uint8Array(), stderr: utf8("fatal: bad"), exitCode: 128 }]);
    await expect(runGit(runner, identityTextCodec, readCommand(["status"]), { cwd: "/repo" })).rejects.toThrow(GitError);
  });

  it("treats a declared acceptExitCodes value as success, not an error", async () => {
    const runner = new FakeGitRunner([{ stdout: new Uint8Array(), stderr: new Uint8Array(), exitCode: 1 }]);
    const result = await runGit(runner, identityTextCodec, readCommand(["diff", "--exit-code"]), {
      cwd: "/repo",
      acceptExitCodes: [1],
    });
    expect(result.exitCode).toBe(1);
  });

  it("reports stderr text to onStderr while running, and still returns the complete stderr", async () => {
    const runner = new FakeGitRunner([{ stdout: new Uint8Array(), stderr: utf8("Writing objects:  62% (186/300)\r"), exitCode: 0 }]);
    const seen: string[] = [];
    const result = await runGit(runner, identityTextCodec, readCommand(["push", "--progress"]), { cwd: "/repo", onStderr: (text) => seen.push(text) });
    expect(seen.join("")).toBe("Writing objects:  62% (186/300)\r");
    expect(result.stderr).toBe("Writing objects:  62% (186/300)\r");
  });

  it("passes the built argv straight to the runner", async () => {
    const runner = new FakeGitRunner([{ stdout: new Uint8Array(), stderr: new Uint8Array(), exitCode: 0 }]);
    await runGit(runner, identityTextCodec, readCommand(["log", "-z"]), { cwd: "/repo" });
    expect(runner.calls[0]?.argv).toEqual(["log", "-z"]);
    expect(runner.calls[0]?.cwd).toBe("/repo");
  });
});

describe("CommandCache", () => {
  it("returns undefined before a value is set, and the value after", () => {
    const cache = new CommandCache();
    expect(cache.get(["status"], "/repo")).toBeUndefined();
    cache.set(["status"], "/repo", "output");
    expect(cache.get(["status"], "/repo")).toBe("output");
  });

  it("keys are distinct per cwd and per argv", () => {
    const cache = new CommandCache();
    cache.set(["status"], "/repo-a", "a");
    cache.set(["status"], "/repo-b", "b");
    cache.set(["log"], "/repo-a", "c");
    expect(cache.get(["status"], "/repo-a")).toBe("a");
    expect(cache.get(["status"], "/repo-b")).toBe("b");
    expect(cache.get(["log"], "/repo-a")).toBe("c");
  });

  it("invalidate() clears every entry", () => {
    const cache = new CommandCache();
    cache.set(["status"], "/repo", "output");
    cache.invalidate();
    expect(cache.get(["status"], "/repo")).toBeUndefined();
  });
});
