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
});
