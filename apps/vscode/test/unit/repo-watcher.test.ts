// Ported from apps/desktop/test/repo-watcher.test.ts (docs/plan/04-performance R2-03, R2-07); keep behaviour in step.
import { describe, expect, it } from "vitest";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { execFileSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { watchRepoForChanges } from "../../src/host/repositories/repo-watcher.js";

/** Just enough of `RepositorySession` for the watcher: `workingDir`, `repoId`, and a `bus.notify`. */
function fakeSession(workingDir: string) {
  const notified: { repoId: string; reason: string }[] = [];
  return {
    session: { workingDir, repoId: workingDir, bus: { notify: (repoId: string, reason: string) => notified.push({ repoId, reason }) } },
    notified,
  };
}

describe("watchRepoForChanges", () => {
  it("notifies (debounced) when .git/HEAD changes", async () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-watch-"));
    mkdirSync(join(dir, ".git"), { recursive: true });
    writeFileSync(join(dir, ".git", "HEAD"), "ref: refs/heads/main\n");
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 150 });
    try {
      // Past the watcher's start-up settle window (250 ms), which drops what the OS replays on open. One write can raise
      // two OS events a few ms apart (more under load): the debounce is long enough to make them one notification
      await new Promise((resolve) => setTimeout(resolve, 500));
      writeFileSync(join(dir, ".git", "HEAD"), "ref: refs/heads/feature\n");
      await new Promise((resolve) => setTimeout(resolve, 700));
      expect(notified).toEqual([{ repoId: dir, reason: "watcher" }]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 10_000);

  it("notifies on HEAD changes in a linked worktree (.git is a pointer file, not a directory)", async () => {
    // Mirrors `git worktree add`: the worktree's `.git` is a file pointing at the real metadata
    // directory elsewhere, which is what actually holds HEAD/refs for that checkout.
    const main = mkdtempSync(join(tmpdir(), "gitext-watch-main-"));
    const worktree = mkdtempSync(join(tmpdir(), "gitext-watch-wt-"));
    const realGitDir = join(main, ".git", "worktrees", "wt");
    mkdirSync(realGitDir, { recursive: true });
    writeFileSync(join(realGitDir, "HEAD"), "ref: refs/heads/main\n");
    writeFileSync(join(worktree, ".git"), `gitdir: ${realGitDir}\n`);
    const { session, notified } = fakeSession(worktree);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 150 });
    try {
      // Past the watcher's start-up settle window (250 ms), which drops what the OS replays on open
      await new Promise((resolve) => setTimeout(resolve, 500));
      writeFileSync(join(realGitDir, "HEAD"), "ref: refs/heads/feature\n");
      await new Promise((resolve) => setTimeout(resolve, 700));
      expect(notified).toEqual([{ repoId: worktree, reason: "watcher" }]);
    } finally {
      watcher.stop();
      rmSync(main, { recursive: true, force: true });
      rmSync(worktree, { recursive: true, force: true });
    }
  }, 10_000);

  it("does not notify when nothing changes", async () => {
    const dir = mkdtempSync(join(tmpdir(), "gitext-watch-"));
    mkdirSync(join(dir, ".git"), { recursive: true });
    writeFileSync(join(dir, ".git", "HEAD"), "ref: refs/heads/main\n");
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 150 });
    try {
      await new Promise((resolve) => setTimeout(resolve, 150));
      expect(notified).toEqual([]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 10_000);
});

/** A real repository with one commit, so both watchers have real metadata and a real working tree. */
function makeRealRepo(): string {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "gitext-watch-real-")));
  const git = (...args: string[]): void => void execFileSync("git", ["-c", "user.email=t@example.com", "-c", "user.name=T", ...args], { cwd: dir, stdio: "ignore" });
  git("init", "-q", "-b", "main");
  writeFileSync(join(dir, "a.txt"), "one\n");
  git("add", "a.txt");
  git("commit", "-q", "-m", "first");
  return dir;
}

const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * A repository whose creation has fully drained out of the OS's change notifications: FSEvents delivers (and
 * replays) the writes of the last second or so late, which would look like a change to a watcher started now.
 */
async function makeSettledRepo(): Promise<string> {
  const dir = makeRealRepo();
  await sleep(1100);
  return dir;
}

describe("watchRepoForChanges: reasons, pause and resume", () => {
  it("reports an edit of .gitmodules as a config change", async () => {
    const dir = makeRealRepo();
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(500); // past the start-up settle window of both watchers
      writeFileSync(join(dir, ".gitmodules"), '[submodule "x"]\n\tpath = x\n\turl = ./x\n');
      await sleep(400);
      expect(notified).toEqual([{ repoId: dir, reason: "config" }]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 15_000);

  it("reports a saved file as worktree", async () => {
    const dir = makeRealRepo();
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(500);
      writeFileSync(join(dir, "a.txt"), "edited\n");
      await sleep(400);
      expect(notified).toEqual([{ repoId: dir, reason: "worktree" }]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 15_000);

  it("turns a burst of a save and a commit into one watcher notification", async () => {
    const dir = makeRealRepo();
    const { session, notified } = fakeSession(dir);
    // A long debounce so the save, the commit's index write and its ref update all land in one window
    const watcher = watchRepoForChanges(session as never, { debounceMs: 700 });
    try {
      await sleep(500);
      writeFileSync(join(dir, "a.txt"), "second\n");
      execFileSync("git", ["-c", "user.email=t@example.com", "-c", "user.name=T", "commit", "-q", "-am", "second"], { cwd: dir, stdio: "ignore" });
      await sleep(1500);
      expect(notified).toEqual([{ repoId: dir, reason: "watcher" }]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 15_000);

  it("holds changes while paused and sends one notification, with the strongest reason, on resume", async () => {
    const dir = makeRealRepo();
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(500);
      watcher.pause();
      writeFileSync(join(dir, "a.txt"), "while parked\n");
      execFileSync("git", ["branch", "parked-branch"], { cwd: dir, stdio: "ignore" });
      await sleep(600);
      expect(notified).toEqual([]);
      watcher.resume();
      expect(notified).toEqual([{ repoId: dir, reason: "watcher" }]);
      // A second resume has nothing left to say
      watcher.resume();
      expect(notified).toHaveLength(1);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 15_000);

  it("says nothing on resume when nothing changed while paused", async () => {
    const dir = await makeSettledRepo();
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(400);
      watcher.pause();
      await sleep(200);
      watcher.resume();
      expect(notified).toEqual([]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 15_000);

  it("holds a change that was still waiting for its debounce when it is paused", async () => {
    const dir = makeRealRepo();
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 800 });
    try {
      await sleep(500);
      writeFileSync(join(dir, "a.txt"), "edit\n");
      await sleep(150);
      watcher.pause();
      await sleep(1000);
      expect(notified).toEqual([]);
      watcher.resume();
      expect(notified).toEqual([{ repoId: dir, reason: "worktree" }]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 15_000);

  it("notifies nothing after stop", async () => {
    const dir = makeRealRepo();
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    await sleep(500);
    watcher.stop();
    writeFileSync(join(dir, "a.txt"), "after stop\n");
    execFileSync("git", ["branch", "after-stop"], { cwd: dir, stdio: "ignore" });
    await sleep(500);
    expect(notified).toEqual([]);
    expect(await watcher.checkNow()).toBe(false);
    rmSync(dir, { recursive: true, force: true });
  }, 15_000);

  it("checkNow finds nothing in the git dir when nothing changed, and raises one working-tree event", async () => {
    const dir = await makeSettledRepo();
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(500);
      // The git dir has a snapshot to compare; the working tree has none, so one status asks git about it (a file the OS
      // watcher missed on a network drive, or across a sleep, would otherwise show only on Refresh)
      expect(await watcher.checkNow()).toBe(false);
      expect(notified).toEqual([{ repoId: dir, reason: "worktree" }]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 15_000);

  it("checkNow on a parked repository holds its working-tree event until resume", async () => {
    const dir = await makeSettledRepo();
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(500);
      watcher.pause();
      expect(await watcher.checkNow()).toBe(false);
      expect(notified).toEqual([]);
      watcher.resume();
      expect(notified).toEqual([{ repoId: dir, reason: "worktree" }]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 15_000);

  it("stopping before the git dir was resolved does not leave a watcher behind", async () => {
    const dir = makeRealRepo();
    const { session, notified } = fakeSession(dir);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    watcher.stop();
    await sleep(500);
    execFileSync("git", ["branch", "too-late"], { cwd: dir, stdio: "ignore" });
    await sleep(500);
    expect(notified).toEqual([]);
    rmSync(dir, { recursive: true, force: true });
  }, 15_000);
});

describe("watchRepoForChanges: git-ignored folders", () => {
  /** A session whose repository reports `lists[n]` as its ignored folders on the n-th call (the last one repeats). */
  function sessionWithIgnored(workingDir: string, lists: readonly (readonly string[])[]) {
    const notified: { repoId: string; reason: string }[] = [];
    let calls = 0;
    // The watcher reads the list through `background()` (nobody waits for it); here it is the same object
    const repository = { getIgnoredDirectories: async () => lists[Math.min(calls++, lists.length - 1)] ?? [], background: () => repository };
    return {
      session: {
        workingDir,
        repoId: workingDir,
        bus: { notify: (repoId: string, reason: string) => notified.push({ repoId, reason }) },
        repository,
      },
      notified,
      calls: () => calls,
    };
  }

  it("makes no notification for writes under an ignored folder, but still reports a tracked file", async () => {
    const dir = await makeSettledRepo();
    mkdirSync(join(dir, "dist"));
    mkdirSync(join(dir, "distribution"));
    const { session, notified } = sessionWithIgnored(dir, [["dist"]]);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(600); // past the settle window, and the ignored list has loaded
      for (let index = 0; index < 20; index += 1) {
        writeFileSync(join(dir, "dist", `chunk-${index}.js`), "built");
      }
      await sleep(500);
      expect(notified).toEqual([]);
      // `distribution/` only shares a prefix with `dist`: a different folder, not ignored
      writeFileSync(join(dir, "distribution", "x.js"), "x");
      await sleep(400);
      expect(notified).toEqual([{ repoId: dir, reason: "worktree" }]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 20_000);

  it("reads the ignored folders again after .gitignore changes", async () => {
    const dir = await makeSettledRepo();
    mkdirSync(join(dir, "out"));
    const { session, notified, calls } = sessionWithIgnored(dir, [[], ["out"]]);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(600);
      expect(calls()).toBe(1);
      // Before the rules change, `out/` is not ignored: a write there notifies
      writeFileSync(join(dir, "out", "a.js"), "x");
      await sleep(400);
      expect(notified.length).toBeGreaterThan(0);
      notified.length = 0;
      writeFileSync(join(dir, ".gitignore"), "out/\n");
      // The reload is debounced by 2 s
      await sleep(2800);
      expect(calls()).toBe(2);
      notified.length = 0;
      writeFileSync(join(dir, "out", "b.js"), "x");
      await sleep(500);
      expect(notified).toEqual([]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 30_000);

  it("reads the list again when a build creates a new top-level folder after the repository was opened", async () => {
    const dir = await makeSettledRepo();
    // `ls-files --directory` only lists folders that exist: the first read has no `dist`, the second has
    const { session, notified, calls } = sessionWithIgnored(dir, [[], ["dist"]]);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(600);
      expect(calls()).toBe(1);
      mkdirSync(join(dir, "dist"));
      writeFileSync(join(dir, "dist", "main.js"), "built");
      await sleep(400);
      // Not skipped yet: the folder is new to the list
      expect(notified.length).toBeGreaterThan(0);
      // The read is debounced by 2 s
      await sleep(2800);
      expect(calls()).toBe(2);
      notified.length = 0;
      for (let index = 0; index < 20; index += 1) {
        writeFileSync(join(dir, "dist", `chunk-${index}.js`), "built");
      }
      await sleep(500);
      expect(notified).toEqual([]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 30_000);

  it("does not read the list again for a folder that already existed when the repository was opened", async () => {
    const dir = await makeSettledRepo();
    mkdirSync(join(dir, "src"));
    const { session, calls } = sessionWithIgnored(dir, [[]]);
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(600);
      writeFileSync(join(dir, "src", "a.ts"), "x");
      await sleep(3000);
      expect(calls()).toBe(1);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 20_000);

  it("reads the list through the repository's background view, so it queues behind the user's reads", async () => {
    const dir = await makeSettledRepo();
    let foreground = 0;
    let background = 0;
    const notified: unknown[] = [];
    const session = {
      workingDir: dir,
      repoId: dir,
      bus: { notify: (...args: unknown[]) => notified.push(args) },
      repository: {
        getIgnoredDirectories: async () => {
          foreground += 1;
          return [] as string[];
        },
        background: () => ({
          getIgnoredDirectories: async () => {
            background += 1;
            return [] as string[];
          },
        }),
      },
    };
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(600);
      expect(background).toBe(1);
      expect(foreground).toBe(0);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 20_000);

  it("works as before when the list cannot be read", async () => {
    const dir = await makeSettledRepo();
    const { session, notified } = sessionWithIgnored(dir, [[]]);
    (session.repository as unknown as { getIgnoredDirectories: () => Promise<never> }).getIgnoredDirectories = async () => {
      throw new Error("git failed");
    };
    const watcher = watchRepoForChanges(session as never, { debounceMs: 20 });
    try {
      await sleep(500);
      writeFileSync(join(dir, "a.txt"), "edit\n");
      await sleep(400);
      expect(notified).toEqual([{ repoId: dir, reason: "worktree" }]);
    } finally {
      watcher.stop();
      rmSync(dir, { recursive: true, force: true });
    }
  }, 20_000);
});
