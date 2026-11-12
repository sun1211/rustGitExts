import { execFileSync } from "node:child_process";
import { EventEmitter } from "node:events";
import { mkdirSync, mkdtempSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import type { FSWatcher } from "node:fs";
import type { RepoChangedReason } from "@gitext/core/features";
import { classifyGitPath, resolveGitDirs, strongestReason, watchGitDirs, type GitDirWatcher } from "../src/git-dir-watcher.js";

const sleep = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

async function waitUntil(read: () => boolean, ms = 4000): Promise<boolean> {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (read()) {
      return true;
    }
    await sleep(25);
  }
  return read();
}

function git(cwd: string, ...args: string[]): string {
  return execFileSync("git", ["-c", "user.email=t@example.com", "-c", "user.name=T", ...args], { cwd, encoding: "utf8", env: { ...process.env, GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_SYSTEM: "/dev/null" } }).trim();
}

function makeRepo(): string {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "gitext-gdw-")));
  git(dir, "init", "-q", "-b", "main");
  writeFileSync(join(dir, "a.txt"), "one\n");
  git(dir, "add", "a.txt");
  git(dir, "commit", "-q", "-m", "first");
  return dir;
}

const stoppers: (() => void)[] = [];
afterEach(() => {
  for (const stop of stoppers.splice(0)) {
    stop();
  }
});

async function watchRepo(dir: string, options: Parameters<typeof watchGitDirs>[2] = {}): Promise<{ reasons: RepoChangedReason[]; watcher: GitDirWatcher }> {
  const reasons: RepoChangedReason[] = [];
  const watcher = watchGitDirs(await resolveGitDirs(dir), (reason) => reasons.push(reason), options);
  stoppers.push(watcher.stop);
  await watcher.ready;
  return { reasons, watcher };
}

/** A watch handle that never reports anything: the events a sleeping machine drops. */
function deafWatch(): FSWatcher {
  const emitter = new EventEmitter() as unknown as FSWatcher;
  (emitter as unknown as { close: () => void }).close = () => undefined;
  return emitter;
}

describe("classifyGitPath", () => {
  const table: readonly [string, RepoChangedReason | undefined][] = [
    ["HEAD", "watcher"],
    ["packed-refs", "watcher"],
    ["refs/heads/main", "watcher"],
    ["refs/heads/feature/x", "watcher"],
    ["refs/remotes/origin/feature/x", "watcher"],
    ["refs/tags/v1", "watcher"],
    ["refs/stash", "watcher"],
    ["logs/HEAD", "watcher"],
    ["logs/refs/heads/main", "watcher"],
    ["logs/refs/stash", "watcher"],
    ["MERGE_HEAD", "watcher"],
    ["CHERRY_PICK_HEAD", "watcher"],
    ["REVERT_HEAD", "watcher"],
    ["REBASE_HEAD", "watcher"],
    ["rebase-merge", "watcher"],
    ["rebase-merge/done", "watcher"],
    ["rebase-apply/applying", "watcher"],
    ["BISECT_LOG", "watcher"],
    ["sequencer/todo", "watcher"],
    ["index", "worktree"],
    ["info/exclude", "worktree"],
    ["config", "config"],
    ["config.worktree", "config"],
    ["worktrees", "config"],
    ["worktrees/wt/HEAD", "config"],
    // Git's temporary files: the rename that completes the update produces the real path's event
    ["index.lock", undefined],
    ["HEAD.lock", undefined],
    ["packed-refs.lock", undefined],
    ["refs/heads/main.lock", undefined],
    ["config.lock", undefined],
    // Rewritten by every fetch / commit / gc: noise
    ["FETCH_HEAD", undefined],
    ["ORIG_HEAD", undefined],
    ["COMMIT_EDITMSG", undefined],
    ["gc.pid", undefined],
    ["objects/ab/cdef", undefined],
    ["hooks/pre-commit", undefined],
    ["info/refs", undefined],
    ["modules/sub/HEAD", undefined],
    ["logs", undefined],
    ["logs/other", undefined],
    ["description", undefined],
    ["", undefined],
  ];
  it.each(table)("%s → %s", (path, expected) => {
    expect(classifyGitPath(path)).toBe(expected);
  });

  it("understands Windows separators", () => {
    expect(classifyGitPath("refs\\heads\\feature\\x")).toBe("watcher");
    expect(classifyGitPath("logs\\refs\\stash")).toBe("watcher");
    expect(classifyGitPath("worktrees\\wt\\HEAD")).toBe("config");
    expect(classifyGitPath("objects\\ab\\cdef")).toBeUndefined();
    expect(classifyGitPath("refs\\heads\\main.lock")).toBeUndefined();
  });
});

describe("strongestReason", () => {
  it("ranks watcher over config over worktree", () => {
    expect(strongestReason("worktree", "watcher")).toBe("watcher");
    expect(strongestReason("config", "worktree")).toBe("config");
    expect(strongestReason("watcher", "config")).toBe("watcher");
    expect(strongestReason(undefined, "worktree")).toBe("worktree");
    expect(strongestReason("config", undefined)).toBe("config");
  });
});

describe("resolveGitDirs", () => {
  it("is one directory for a normal repository", async () => {
    const dir = makeRepo();
    expect(await resolveGitDirs(dir)).toEqual({ gitDir: join(dir, ".git"), commonDir: join(dir, ".git") });
  });

  it("splits a linked worktree into its own git dir and the main repository's common dir", async () => {
    const dir = makeRepo();
    const worktree = join(realpathSync(mkdtempSync(join(tmpdir(), "gitext-gdw-wt-"))), "wt");
    git(dir, "worktree", "add", "-q", worktree, "-b", "wtbranch");
    const dirs = await resolveGitDirs(worktree);
    expect(dirs.gitDir).toBe(join(dir, ".git", "worktrees", "wt"));
    expect(realpathSync(dirs.commonDir)).toBe(join(dir, ".git"));
  });
});

describe("GitDirWatcher with real git", () => {
  it("reports a branch created in a nested folder", async () => {
    const dir = makeRepo();
    const { reasons } = await watchRepo(dir);
    git(dir, "branch", "feature/x");
    expect(await waitUntil(() => reasons.includes("watcher"))).toBe(true);
  });

  it("reports a change made inside the start-up settle window, once the window is over", async () => {
    const dir = makeRepo();
    // No `await watcher.ready`: the branch is created right after the watcher starts, inside its first 250 ms, where
    // events are dropped on purpose (macOS replays older ones)
    const reasons: RepoChangedReason[] = [];
    const watcher = watchGitDirs(await resolveGitDirs(dir), (reason) => reasons.push(reason));
    stoppers.push(watcher.stop);
    // Let the start snapshot's file reads finish (a blocking `execFileSync` right away would keep them from running)
    await sleep(80);
    git(dir, "branch", "made-in-the-settle-window");
    expect(await waitUntil(() => reasons.includes("watcher"), 3000)).toBe(true);
  });

  it("does not report what happened before it started, however late the OS replays it", async () => {
    const dir = makeRepo();
    git(dir, "branch", "made-before-start");
    const { reasons } = await watchRepo(dir);
    await sleep(700);
    expect(reasons).toEqual([]);
  });

  it("reports a remote-tracking ref written the way an external fetch writes it", async () => {
    const dir = makeRepo();
    const { reasons } = await watchRepo(dir);
    git(dir, "update-ref", "refs/remotes/origin/a", "HEAD");
    expect(await waitUntil(() => reasons.includes("watcher"))).toBe(true);
  });

  it("reports a moved nested remote ref (a fetch that updates origin/feature/x)", async () => {
    const dir = makeRepo();
    git(dir, "update-ref", "refs/remotes/origin/feature/x", "HEAD");
    const { reasons } = await watchRepo(dir);
    writeFileSync(join(dir, "b.txt"), "two\n");
    git(dir, "add", "b.txt");
    git(dir, "commit", "-q", "-m", "second");
    reasons.length = 0;
    git(dir, "update-ref", "refs/remotes/origin/feature/x", "HEAD");
    expect(await waitUntil(() => reasons.includes("watcher"))).toBe(true);
  });

  it("reports a stash", async () => {
    const dir = makeRepo();
    writeFileSync(join(dir, "a.txt"), "changed\n");
    const { reasons } = await watchRepo(dir);
    git(dir, "stash", "push", "-q", "-m", "wip");
    expect(await waitUntil(() => reasons.includes("watcher"))).toBe(true);
  });

  it("reports a config change as config", async () => {
    const dir = makeRepo();
    const { reasons } = await watchRepo(dir);
    git(dir, "config", "user.email", "x@example.com");
    expect(await waitUntil(() => reasons.includes("config"))).toBe(true);
    expect(reasons.includes("watcher")).toBe(false);
  });

  it("reports staging as worktree", async () => {
    const dir = makeRepo();
    writeFileSync(join(dir, "c.txt"), "new\n");
    const { reasons } = await watchRepo(dir);
    git(dir, "add", "c.txt");
    expect(await waitUntil(() => reasons.includes("worktree"))).toBe(true);
    expect(reasons.includes("watcher")).toBe(false);
  });

  it("survives git gc (it packs the refs) and reports it as history", async () => {
    const dir = makeRepo();
    git(dir, "branch", "b1");
    git(dir, "branch", "b2");
    const { reasons } = await watchRepo(dir);
    git(dir, "gc", "-q");
    expect(await waitUntil(() => reasons.length > 0)).toBe(true);
    await sleep(300);
    expect(reasons.every((reason) => reason === "watcher" || reason === "worktree")).toBe(true);
    expect(reasons).toContain("watcher");
  });

  it("is silent for git's own noise: lock files, FETCH_HEAD, COMMIT_EDITMSG", async () => {
    const dir = makeRepo();
    const { reasons } = await watchRepo(dir);
    writeFileSync(join(dir, ".git", "index.lock"), "");
    writeFileSync(join(dir, ".git", "FETCH_HEAD"), "x\n");
    writeFileSync(join(dir, ".git", "COMMIT_EDITMSG"), "x\n");
    writeFileSync(join(dir, ".git", "refs", "heads", "pending.lock"), "");
    await sleep(700);
    expect(reasons).toEqual([]);
  });

  it("reports changes in a linked worktree and in the main checkout, which share refs through the common dir", async () => {
    const dir = makeRepo();
    const worktree = join(realpathSync(mkdtempSync(join(tmpdir(), "gitext-gdw-wt-"))), "wt");
    git(dir, "worktree", "add", "-q", worktree, "-b", "wtbranch");
    const { reasons } = await watchRepo(worktree);

    // A commit made in the worktree moves its branch, which lives in the common dir
    writeFileSync(join(worktree, "w.txt"), "w\n");
    git(worktree, "add", "w.txt");
    git(worktree, "commit", "-q", "-m", "in the worktree");
    expect(await waitUntil(() => reasons.includes("watcher"))).toBe(true);

    // A branch created in the main checkout is a ref of the very same repository
    reasons.length = 0;
    await sleep(500);
    reasons.length = 0;
    git(dir, "branch", "made-in-main");
    expect(await waitUntil(() => reasons.includes("watcher"))).toBe(true);
  });

  it("checkNow reports a change the events missed, with the right reason", async () => {
    const dir = makeRepo();
    const reasons: RepoChangedReason[] = [];
    // A watcher whose handles never fire: what a laptop that slept would have lost
    const watcher = watchGitDirs(await resolveGitDirs(dir), (reason) => reasons.push(reason), { watchFn: () => deafWatch(), settleMs: 10 });
    stoppers.push(watcher.stop);
    await watcher.ready;
    expect(await watcher.checkNow()).toBe(false);
    expect(reasons).toEqual([]);

    git(dir, "branch", "while-asleep");
    expect(await watcher.checkNow()).toBe(true);
    expect(reasons).toEqual(["watcher"]);
    // Reported once: the snapshot moved on
    expect(await watcher.checkNow()).toBe(false);
  });

  it("checkNow reports config and worktree changes with their own reason, the strongest when several", async () => {
    const dir = makeRepo();
    const reasons: RepoChangedReason[] = [];
    const watcher = watchGitDirs(await resolveGitDirs(dir), (reason) => reasons.push(reason), { watchFn: () => deafWatch(), settleMs: 10 });
    stoppers.push(watcher.stop);
    await watcher.ready;
    git(dir, "config", "user.name", "Someone");
    expect(await watcher.checkNow()).toBe(true);
    expect(reasons).toEqual(["config"]);
    writeFileSync(join(dir, "z.txt"), "z\n");
    git(dir, "add", "z.txt");
    expect(await watcher.checkNow()).toBe(true);
    expect(reasons).toEqual(["config", "worktree"]);
    // Both at once: one report, the stronger reason
    git(dir, "config", "user.name", "Another");
    git(dir, "branch", "both");
    reasons.length = 0;
    expect(await watcher.checkNow()).toBe(true);
    expect(reasons).toEqual(["watcher"]);
  });

  it("does not announce an event's change a second time when checkNow follows it", async () => {
    const dir = makeRepo();
    const { reasons, watcher } = await watchRepo(dir);
    git(dir, "branch", "once");
    expect(await waitUntil(() => reasons.includes("watcher"))).toBe(true);
    const seen = reasons.length;
    expect(await watcher.checkNow()).toBe(false);
    expect(reasons).toHaveLength(seen);
  });

  it("falls back to polling when a recursive watch cannot be opened, and still sees a nested remote ref", async () => {
    const dir = makeRepo();
    const reasons: RepoChangedReason[] = [];
    const fallbacks: string[] = [];
    const watchFn = (path: string, options: { readonly recursive: boolean }): FSWatcher => {
      if (options.recursive) {
        const error = new Error("out of inotify watches") as NodeJS.ErrnoException;
        error.code = "ENOSPC";
        throw error;
      }
      return deafWatch();
    };
    const watcher = watchGitDirs(await resolveGitDirs(dir), (reason) => reasons.push(reason), { watchFn, fallbackPollMs: 80, settleMs: 10, onFallback: (part) => fallbacks.push(part) });
    stoppers.push(watcher.stop);
    await watcher.ready;
    expect(watcher.isPolling).toBe(true);
    expect(fallbacks).toContain("refs");

    mkdirSync(join(dir, ".git", "refs", "remotes", "origin", "feature"), { recursive: true });
    git(dir, "update-ref", "refs/remotes/origin/feature/x", "HEAD");
    expect(await waitUntil(() => reasons.includes("watcher"))).toBe(true);
  });

  it("does not poll just because logs/refs does not exist yet", async () => {
    const dir = makeRepo();
    const fallbacks: string[] = [];
    const { watcher } = await watchRepo(dir, { onFallback: (part) => fallbacks.push(part) });
    // `git init` + one commit may have created it; either way no fallback is needed
    expect(fallbacks).toEqual([]);
    expect(watcher.isPolling).toBe(false);
  });

  it("can pause the fallback poll and resume it", async () => {
    const dir = makeRepo();
    const reasons: RepoChangedReason[] = [];
    const watchFn = (_path: string, options: { readonly recursive: boolean }): FSWatcher => {
      if (options.recursive) {
        throw new Error("unsupported");
      }
      return deafWatch();
    };
    const watcher = watchGitDirs(await resolveGitDirs(dir), (reason) => reasons.push(reason), { watchFn, fallbackPollMs: 60, settleMs: 10 });
    stoppers.push(watcher.stop);
    await watcher.ready;
    watcher.setPollingEnabled(false);
    git(dir, "branch", "while-paused");
    await sleep(400);
    expect(reasons).toEqual([]);
    watcher.setPollingEnabled(true);
    expect(await waitUntil(() => reasons.includes("watcher"))).toBe(true);
  });

  it("reports nothing after stop", async () => {
    const dir = makeRepo();
    const { reasons, watcher } = await watchRepo(dir);
    watcher.stop();
    git(dir, "branch", "after-stop");
    await sleep(600);
    expect(reasons).toEqual([]);
    expect(await watcher.checkNow()).toBe(false);
  });

  it("tells the caller when the git-ignore rules change (info/exclude)", async () => {
    const dir = makeRepo();
    let excludeChanges = 0;
    const { reasons } = await watchRepo(dir, { onExcludeChanged: () => (excludeChanges += 1) });
    mkdirSync(join(dir, ".git", "info"), { recursive: true });
    writeFileSync(join(dir, ".git", "info", "exclude"), "secret/\n");
    expect(await waitUntil(() => excludeChanges > 0)).toBe(true);
    expect(reasons).toContain("worktree");
  });
});
