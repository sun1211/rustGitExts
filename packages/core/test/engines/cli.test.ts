import { describe, expect, it } from "vitest";
import { CliGitRepository } from "../../src/engines/cli.js";
import { readCommand } from "../../src/git/commands/types.js";
import { FakeGitRunner } from "../../src/testing/fakes.js";
import { identityTextCodec, utf8 } from "../support/identity-text-codec.js";

function makeRepo(runner: FakeGitRunner): CliGitRepository {
  return new CliGitRepository({ runner, codec: identityTextCodec, workingDir: "/repo" });
}

describe("CliGitRepository", () => {
  it("reports full capability for every feature", () => {
    const repo = makeRepo(new FakeGitRunner());
    expect(repo.capabilities.rebase).toBe("full");
    expect(repo.capabilities.log).toBe("full");
  });

  it("readRevisions yields one batch with the parsed revisions", async () => {
    const h = "a".repeat(40);
    const record = [h, "b".repeat(40), "", "0", "0", "", "", "", "", "Subject"].join("\n");
    const runner = new FakeGitRunner([{ stdout: utf8(`${record}\0`), stderr: new Uint8Array(), exitCode: 0 }]);
    const repo = makeRepo(runner);
    const batches: (readonly unknown[])[] = [];
    for await (const batch of repo.readRevisions({})) {
      batches.push(batch);
    }
    expect(batches).toHaveLength(1);
    expect(batches[0]).toHaveLength(1);
  });

  it("execute() returns kind 'succeeded' with decoded output on a zero exit", async () => {
    const runner = new FakeGitRunner([{ stdout: utf8("ok\n"), stderr: new Uint8Array(), exitCode: 0 }]);
    const repo = makeRepo(runner);
    const result = await repo.execute(readCommand(["status"]));
    expect(result).toEqual({ kind: "succeeded", stdout: "ok\n", stderr: "", exitCode: 0 });
  });

  it("execute() returns kind 'failed' with the GitError's stderr/exitCode on a non-zero exit", async () => {
    const runner = new FakeGitRunner([{ stdout: new Uint8Array(), stderr: utf8("fatal: no repo"), exitCode: 128 }]);
    const repo = makeRepo(runner);
    const result = await repo.execute(readCommand(["status"]));
    expect(result).toEqual({ kind: "failed", stdout: "", stderr: "fatal: no repo", exitCode: 128 });
  });

  it("execute() calls the sink with decoded stdout on success", async () => {
    const runner = new FakeGitRunner([{ stdout: utf8("output"), stderr: new Uint8Array(), exitCode: 0 }]);
    const repo = makeRepo(runner);
    const seen: string[] = [];
    await repo.execute(readCommand(["status"]), { onOutput: (chunk) => seen.push(chunk) });
    expect(seen).toEqual(["output"]);
  });

  it("execute() streams stderr to the sink's onProgress while the command runs", async () => {
    const runner = new FakeGitRunner([{ stdout: new Uint8Array(), stderr: utf8("Writing objects:  62% (186/300)\r"), exitCode: 0 }]);
    const repo = makeRepo(runner);
    const seen: string[] = [];
    const result = await repo.execute(readCommand(["push", "--progress"]), { onProgress: (text) => seen.push(text) });
    expect(seen.join("")).toBe("Writing objects:  62% (186/300)\r");
    expect(result.kind).toBe("succeeded");
  });

  it("execute() settles as cancelled the moment its signal aborts, even if the process's pipes stay open", async () => {
    // A push whose pre-receive hook is still running: git is killed, but the child keeps stderr open
    const hangingRunner = {
      info: { gitVersion: "2.53.0", platform: "linux" as const },
      run: () => ({
        stdout: (async function* (): AsyncGenerator<Uint8Array> {
          await new Promise<void>(() => undefined);
        })(),
        stderr: (async function* (): AsyncGenerator<Uint8Array> {
          await new Promise<void>(() => undefined);
        })(),
        exit: new Promise<{ code: number }>(() => undefined),
        kill: () => undefined,
      }),
    };
    const repo = new CliGitRepository({ runner: hangingRunner, codec: identityTextCodec, workingDir: "/repo" });
    const controller = new AbortController();
    const pending = repo.execute(readCommand(["push", "--progress"]), undefined, controller.signal);
    controller.abort();
    expect(await pending).toEqual({ kind: "cancelled", stdout: "", stderr: "", exitCode: -1 });
  });
});
