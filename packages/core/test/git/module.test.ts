import { describe, expect, it } from "vitest";
import { GitModule } from "../../src/git/module.js";
import { FakeGitRunner } from "../../src/testing/fakes.js";
import { identityTextCodec, utf8 } from "../support/identity-text-codec.js";

function makeModule(runner: FakeGitRunner): GitModule {
  return new GitModule({ runner, codec: identityTextCodec, workingDir: "/repo" });
}

const ok = (stdout: string) => ({ stdout: utf8(stdout), stderr: new Uint8Array(), exitCode: 0 });
const fail = (exitCode: number, stderr = "") => ({ stdout: new Uint8Array(), stderr: utf8(stderr), exitCode });

describe("GitModule.getVersion", () => {
  it("parses the version from git --version", async () => {
    const runner = new FakeGitRunner([ok("git version 2.43.0\n")]);
    const version = await makeModule(runner).getVersion();
    expect(version).toEqual(expect.objectContaining({ major: 2, minor: 43, patch: 0 }));
  });
});

describe("GitModule.getCurrentBranch", () => {
  it("returns the branch name", async () => {
    const runner = new FakeGitRunner([ok("main\n")]);
    expect(await makeModule(runner).getCurrentBranch()).toBe("main");
  });
  it("returns undefined for a detached HEAD (rev-parse prints 'HEAD')", async () => {
    const runner = new FakeGitRunner([ok("HEAD\n")]);
    expect(await makeModule(runner).getCurrentBranch()).toBeUndefined();
  });
});

describe("GitModule.getRevisions", () => {
  it("runs the log command and parses its output", async () => {
    const h = "a".repeat(40);
    const record = [h, "b".repeat(40), "", "0", "0", "Alice", "a@x.com", "Alice", "a@x.com", "Subject"].join("\n");
    const runner = new FakeGitRunner([ok(`${record}\0`)]);
    const revisions = await makeModule(runner).getRevisions();
    expect(revisions).toHaveLength(1);
    expect(revisions[0]?.subject).toBe("Subject");
    expect(runner.calls[0]?.argv).toContain("log");
  });
});

describe("GitModule.getStatus", () => {
  it("runs status --porcelain=2 -z and parses entries", async () => {
    const h = "1".repeat(40);
    const line = `1 A. N... 000000 100644 100644 ${"0".repeat(40)} ${h} new.txt`;
    const runner = new FakeGitRunner([ok(`${line}\0`)]);
    const entries = await makeModule(runner).getStatus();
    expect(entries).toHaveLength(1);
    expect(entries[0]).toMatchObject({ name: "new.txt", isNew: true });
  });
});

describe("GitModule.getRemotes", () => {
  it("parses fetch/push URL pairs, treating a shared URL as one push URL", () => {
    return (async () => {
      const runner = new FakeGitRunner([ok("origin\thttps://example.com/r.git (fetch)\norigin\thttps://example.com/r.git (push)\n")]);
      const remotes = await makeModule(runner).getRemotes();
      expect(remotes).toEqual([{ name: "origin", fetchUrl: "https://example.com/r.git", pushUrl: undefined }]);
    })();
  });

  it("keeps a distinct push URL when it differs from the fetch URL", async () => {
    const runner = new FakeGitRunner([ok("origin\thttps://fetch.example/r.git (fetch)\norigin\thttps://push.example/r.git (push)\n")]);
    const [remote] = await makeModule(runner).getRemotes();
    expect(remote).toMatchObject({ pushUrl: "https://push.example/r.git" });
  });
});

describe("GitModule cache", () => {
  it("caches a read helper's output: calling getRefs twice only runs git once", async () => {
    const h = "a".repeat(40);
    const runner = new FakeGitRunner([ok(`${h}\trefs/heads/main\n`)]);
    const module = makeModule(runner);
    const first = await module.getRefs();
    const second = await module.getRefs();
    expect(first).toEqual(second);
    expect(runner.calls).toHaveLength(1);
  });

  it("invalidates the cache after a changesRepoState command, so the next read re-runs git", async () => {
    const h = "a".repeat(40);
    const runner = new FakeGitRunner([
      ok(`${h}\trefs/heads/main\n`),
      ok(""), // the mutate command itself
      ok(`${h}\trefs/heads/develop\n`),
    ]);
    const module = makeModule(runner);
    const before = await module.getRefs();
    await module.execute({ argv: ["commit"], accessesRemote: false, changesRepoState: true, kind: "mutate" });
    const after = await module.getRefs();
    expect(before[0]?.name).toBe("main");
    expect(after[0]?.name).toBe("develop");
    expect(runner.calls).toHaveLength(3);
  });
});

describe("GitModule.getState", () => {
  it("returns clean when no operation pseudo-refs exist and no bisect refs are present", async () => {
    const runner = new FakeGitRunner([fail(1), fail(1), fail(1), fail(1), ok("")]);
    expect(await makeModule(runner).getState()).toEqual({ kind: "clean" });
  });

  it("returns merging with conflicts when MERGE_HEAD exists and files are unmerged", async () => {
    const h = "a".repeat(40);
    const runner = new FakeGitRunner([
      ok(h), // MERGE_HEAD exists
      fail(1), // CHERRY_PICK_HEAD
      fail(1), // REVERT_HEAD
      fail(1), // REBASE_HEAD
      ok(""), // for-each-ref (bisect refs)
      ok(`100644 ${h} 2\tconflict.txt\0`), // ls-files --stage
    ]);
    expect(await makeModule(runner).getState()).toEqual({ kind: "merging", hasConflicts: true });
  });
});
