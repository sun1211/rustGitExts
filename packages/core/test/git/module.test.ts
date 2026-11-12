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

describe("GitModule refs freshness", () => {
  it("re-reads refs on every call, so a commit made outside the app decorates the right revision", async () => {
    const h = "a".repeat(40);
    const runner = new FakeGitRunner([ok(`${h}\trefs/heads/main\n`), ok(`${h}\trefs/heads/develop\n`)]);
    const module = makeModule(runner);
    const before = await module.getRefs();
    const after = await module.getRefs();
    expect(before[0]?.name).toBe("main");
    expect(after[0]?.name).toBe("develop");
    expect(runner.calls).toHaveLength(2);
  });
});

/** The `cat-file --batch-check` answer for MERGE_HEAD, CHERRY_PICK_HEAD, REVERT_HEAD, REBASE_HEAD: `present` marks the ones that exist. */
function batch(present: readonly boolean[]) {
  const names = ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "REBASE_HEAD"];
  return ok(names.map((name, index) => (present[index] === true ? `${"a".repeat(40)} commit 200` : `${name} missing`)).join("\n") + "\n");
}
const NONE = [false, false, false, false];

describe("GitModule.getState", () => {
  it("returns clean when no operation pseudo-refs exist and no bisect is in progress", async () => {
    const runner = new FakeGitRunner([batch(NONE), fail(1), fail(128)]);
    expect(await makeModule(runner).getState()).toEqual({ kind: "clean" });
  });

  it("returns merging with conflicts when MERGE_HEAD exists and files are unmerged", async () => {
    const h = "a".repeat(40);
    const runner = new FakeGitRunner([
      batch([true, false, false, false]), // MERGE_HEAD exists; the other three markers do not (one process)
      fail(1), // bisect log (not bisecting)
      ok(`100644 ${h} 2\tconflict.txt\0`), // ls-files --stage
    ]);
    expect(await makeModule(runner).getState()).toEqual({ kind: "merging", hasConflicts: true });
  });

  it("returns bisecting as soon as 'bisect start' has run, before any good/bad mark exists", async () => {
    // `bisect log` exits 0 the moment a session is active, even with no marks yet — the only
    // reliable signal, since `refs/bisect/*` don't exist until the first mark.
    const runner = new FakeGitRunner([batch(NONE), ok("git bisect start\n")]);
    expect(await makeModule(runner).getState()).toEqual({ kind: "bisecting" });
  });
});

describe("GitModule.getConflicts", () => {
  it("groups ls-files --stage entries by path into base/local/remote sides", async () => {
    const base = "1".repeat(40);
    const local = "2".repeat(40);
    const remote = "3".repeat(40);
    const entries = [`100644 ${base} 1\ta.txt`, `100644 ${local} 2\ta.txt`, `100644 ${remote} 3\ta.txt`, ""];
    const runner = new FakeGitRunner([ok(entries.join("\0"))]);
    const conflicts = await makeModule(runner).getConflicts();
    expect(conflicts).toHaveLength(1);
    expect(conflicts[0]?.filename).toBe("a.txt");
    expect(conflicts[0]?.base?.objectId).toBe(base);
    expect(conflicts[0]?.local?.objectId).toBe(local);
    expect(conflicts[0]?.remote?.objectId).toBe(remote);
  });

  it("leaves a side undefined when its stage is missing (e.g. an add/add conflict has no base)", async () => {
    const local = "2".repeat(40);
    const remote = "3".repeat(40);
    const stageEntries = [`100644 ${local} 2\ta.txt`, `100644 ${remote} 3\ta.txt`, ""];
    const runner = new FakeGitRunner([ok(stageEntries.join("\0"))]);
    const [conflict] = await makeModule(runner).getConflicts();
    expect(conflict?.base).toBeUndefined();
  });

  it("ignores stage-0 (non-conflicted) entries", async () => {
    const h = "1".repeat(40);
    const runner = new FakeGitRunner([ok(`100644 ${h} 0\tclean.txt\0`)]);
    expect(await makeModule(runner).getConflicts()).toEqual([]);
  });
});

describe("GitModule.getReflog", () => {
  it("parses reflog entries and defaults to HEAD", async () => {
    const h = "a".repeat(40);
    const runner = new FakeGitRunner([ok(`${h} HEAD@{0}: commit: Subject\0`)]);
    const entries = await makeModule(runner).getReflog();
    expect(entries).toEqual([{ objectId: h, selector: "HEAD@{0}", message: "commit: Subject" }]);
    expect(runner.calls[0]?.argv).toContain("HEAD");
  });
});

describe("GitModule.fillCredential", () => {
  it("runs `git credential fill` with url= on stdin and parses the result", async () => {
    const runner = new FakeGitRunner([ok("protocol=https\nhost=example.com\nusername=alice\npassword=secret\n")]);
    const credential = await makeModule(runner).fillCredential("https://example.com/repo.git");
    expect(credential).toEqual({ protocol: "https", host: "example.com", username: "alice", password: "secret" });
    expect(runner.calls[0]?.argv).toEqual(["credential", "fill"]);
    expect(new TextDecoder().decode(runner.calls[0]?.stdin)).toBe("url=https://example.com/repo.git\n\n");
  });

  it("threads the interactive hooks through to the runner (the askpass bridge itself lives there)", async () => {
    const runner = new FakeGitRunner([ok("")]);
    const onCredentialPrompt = async () => "answer";
    await makeModule(runner).fillCredential("https://example.com/repo.git", { onCredentialPrompt });
    expect(runner.calls[0]?.interactive?.onCredentialPrompt).toBe(onCredentialPrompt);
  });
});

describe("GitModule.getRevision notes", () => {
  const h = "a".repeat(40);
  const record = [h, "b".repeat(40), "", "0", "0", "Alice", "a@x.com", "Alice", "a@x.com", "Subject"].join("\n");

  it("reads the commit's note with `git notes show`", async () => {
    const runner = new FakeGitRunner([ok(`${record}\0`), ok("Reviewed\n")]);
    const revision = await makeModule(runner).getRevision(h as never);
    expect(revision?.notes).toBe("Reviewed");
    expect(runner.calls[1]?.argv).toEqual(expect.arrayContaining(["notes", "show", h]));
  });

  it("a commit without a note (exit code 1) has empty notes, not an error", async () => {
    const runner = new FakeGitRunner([ok(`${record}\0`), fail(1, "error: no note found for object")]);
    expect((await makeModule(runner).getRevision(h as never))?.notes).toBe("");
  });
});

describe("GitModule.getState applying-mailbox", () => {
  // getState probes the four markers in one batch, then bisect, then `am`
  const missing = fail(1);
  it("reports applying-mailbox when `git am --show-current-patch` succeeds", async () => {
    const runner = new FakeGitRunner([batch(NONE), missing, ok("diff --git a b\n"), ok("")]);
    expect(await makeModule(runner).getState()).toEqual({ kind: "applying-mailbox", hasConflicts: false });
  });
  it("is clean when no `git am` session is in progress (exit 128)", async () => {
    const runner = new FakeGitRunner([batch(NONE), missing, fail(128, "Resolve operation not in progress")]);
    expect(await makeModule(runner).getState()).toEqual({ kind: "clean" });
  });
});

describe("GitModule read concurrency", () => {
  /** A runner whose processes finish only when the test says so, recording how many ran at once. */
  function makeGatedRunner() {
    const finish: (() => void)[] = [];
    let running = 0;
    let peak = 0;
    const runner = {
      info: { gitVersion: "2.53.0", platform: "linux" as const },
      run: () => {
        running += 1;
        peak = Math.max(peak, running);
        const exit = new Promise<{ code: number }>((resolve) => {
          finish.push(() => {
            running -= 1;
            resolve({ code: 0 });
          });
        });
        return { stdout: (async function* () {})(), stderr: (async function* () {})(), exit, kill: () => undefined };
      },
    };
    return { runner, finish, getPeak: () => peak };
  }

  it("runs at most 8 read commands at a time and starts the rest as slots free up", async () => {
    const gate = makeGatedRunner();
    const module = new GitModule({ runner: gate.runner as never, codec: identityTextCodec, workingDir: "/repo" });
    // Distinct arguments so the command cache cannot merge them into one process
    const pending = Array.from({ length: 12 }, (_unused, index) => module.getRevisions({ maxCount: index + 1 }));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(gate.finish).toHaveLength(8);
    gate.finish.splice(0, 4).forEach((done) => done());
    await new Promise((resolve) => setTimeout(resolve, 20));
    // Four slots freed, so the four waiting reads started: 4 still running + 4 new = 8 in flight, 12 started overall
    expect(gate.finish).toHaveLength(8);
    while (gate.finish.length > 0) {
      gate.finish.shift()?.();
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
    await Promise.all(pending);
    expect(gate.getPeak()).toBe(8);
  });
});

describe("GitModule.getState pseudo-ref probe", () => {
  it("asks for all four pseudo-refs in one cat-file --batch-check, names on stdin", async () => {
    const runner = new FakeGitRunner([ok("MERGE_HEAD missing\nCHERRY_PICK_HEAD missing\nREVERT_HEAD missing\nREBASE_HEAD missing\n"), fail(1), fail(1)]);
    await makeModule(runner).getState();
    const probe = runner.calls.find((call) => call.argv.includes("cat-file"));
    expect(probe?.argv).toContain("--batch-check");
    expect(new TextDecoder().decode(probe?.stdin)).toBe("MERGE_HEAD\nCHERRY_PICK_HEAD\nREVERT_HEAD\nREBASE_HEAD\n");
  });
});

describe("GitModule read environment", () => {
  it("runs reads without optional locks so they cannot collide with a user's own mutation", async () => {
    const runner = new FakeGitRunner([ok("main\n")]);
    await makeModule(runner).getCurrentBranch();
    expect(runner.calls[0]?.env).toEqual({ GIT_OPTIONAL_LOCKS: "0" });
  });
});

describe("GitModule read priorities", () => {
  /** A runner whose processes end only when the test says so, to hold read slots open. */
  function gatedRunner(): { runner: import("../../src/interfaces/git-runner.js").GitRunner; started: string[]; finish: (label: string) => void } {
    const started: string[] = [];
    const gates = new Map<string, () => void>();
    const empty: AsyncIterable<Uint8Array> = {
      async *[Symbol.asyncIterator]() {
        // no output
      },
    };
    const runner = {
      info: { gitVersion: "2.47.1", platform: "linux" as const },
      run: (request: { argv: readonly string[] }) => {
        // The label travels as the revision argument of a `rev-parse`
        const label = request.argv[request.argv.length - 1] ?? "?";
        started.push(label);
        const exit = new Promise<{ code: number }>((resolve) => {
          gates.set(label, () => resolve({ code: 0 }));
        });
        return { stdout: empty, stderr: empty, exit, kill: () => undefined };
      },
    };
    return { runner, started, finish: (label) => gates.get(label)?.() };
  }
  const read = async (module: GitModule, label: string, view?: GitModule): Promise<unknown> => (view ?? module).execute((await import("../../src/git/commands/index.js")).commands.revParse([label]));
  const tick = (): Promise<void> => new Promise((resolve) => setTimeout(resolve, 5));

  it("a user read overtakes queued background reads when a slot frees, and background reads run at most two at a time", async () => {
    const { runner, started, finish } = gatedRunner();
    const module = new GitModule({ runner, codec: identityTextCodec, workingDir: "/repo" });
    const background = module.background();
    // Eight user reads hold every slot
    for (let index = 0; index < 8; index += 1) {
      void read(module, `n${index}`);
    }
    // Six background reads queue behind them, and then one more user read
    for (let index = 0; index < 6; index += 1) {
      void read(module, `b${index}`, background);
    }
    void read(module, "late");
    await tick();
    expect(started).toEqual(["n0", "n1", "n2", "n3", "n4", "n5", "n6", "n7"]);
    finish("n0");
    await tick();
    // The user's read starts next, ahead of the six background reads that were queued first
    expect(started[8]).toBe("late");
    finish("n1");
    finish("n2");
    finish("n3");
    await tick();
    // Free slots now go to background reads, but only two at once
    expect(started.slice(9)).toEqual(["b0", "b1"]);
    finish("b0");
    await tick();
    expect(started.slice(9)).toEqual(["b0", "b1", "b2"]);
    for (const label of ["n4", "n5", "n6", "n7", "late", "b1", "b2", "b3", "b4", "b5"]) {
      finish(label);
      await tick();
    }
    expect(started).toHaveLength(15);
  });

  it("a background view shares the module's limit and runner: it is the same repository", async () => {
    const { runner, started, finish } = gatedRunner();
    const module = new GitModule({ runner, codec: identityTextCodec, workingDir: "/repo" });
    const view = module.background();
    expect(view.workingDir).toBe("/repo");
    void read(module, "x", view);
    await tick();
    expect(started).toEqual(["x"]);
    finish("x");
  });
});
