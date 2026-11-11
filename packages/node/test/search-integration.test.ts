/**
 * Hybrid commit search against a real git repository (ADR 0019): the unit tests use a fake history, so
 * this is where `git rev-list`, `git log --no-walk=unsorted <ids>` and pathspecs are proven to behave as
 * the service assumes. Each test builds its own repository in a temp folder.
 */
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { CliGitRepository } from "@gitext/core/engines";
import { RepoChangedBus, SearchService } from "@gitext/core/services";
import type { SearchRequest } from "@gitext/core/domain";
import { NodeGitRunner } from "../src/node-git-runner.js";
import { discoverGit, type DiscoveredGit } from "../src/git-discovery.js";
import { iconvTextCodec } from "../src/iconv-text-codec.js";

let git: DiscoveredGit;
beforeAll(async () => {
  const discovered = await discoverGit();
  if (discovered === undefined) {
    throw new Error("These integration tests need a git executable.");
  }
  git = discovered;
});

const made: string[] = [];
afterEach(() => {
  made.splice(0).forEach((dir) => rmSync(dir, { recursive: true, force: true }));
});

/** Runs the real git in `dir` with a fixed identity (and date, when given) and no user configuration leaking in. */
function run(dir: string, args: readonly string[], date?: string): string {
  const dates = date === undefined ? {} : { GIT_AUTHOR_DATE: date, GIT_COMMITTER_DATE: date };
  return execFileSync(git.path, [...args], {
    cwd: dir,
    encoding: "utf8",
    env: { ...process.env, GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_SYSTEM: "/dev/null", GIT_AUTHOR_NAME: "Ana Silva", GIT_AUTHOR_EMAIL: "ana@example.com", GIT_COMMITTER_NAME: "Ana Silva", GIT_COMMITTER_EMAIL: "ana@example.com", ...dates },
  }).trim();
}

function makeRepo(): string {
  const dir = mkdtempSync(join(tmpdir(), "gitext-search-int-"));
  made.push(dir);
  run(dir, ["init", "-q", "-b", "main"]);
  return dir;
}

function commit(dir: string, path: string, subject: string, body?: string, date?: string): string {
  const file = join(dir, path);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, `${subject}\n${Math.random()}\n`);
  run(dir, ["add", "."]);
  run(dir, ["commit", "-q", "-m", subject, ...(body === undefined ? [] : ["-m", body])], date);
  return run(dir, ["rev-parse", "HEAD"]);
}

function serviceFor(dir: string, bus?: RepoChangedBus): SearchService {
  const runner = new NodeGitRunner({ gitPath: git.path, platform: process.platform === "win32" ? "win32" : process.platform === "darwin" ? "darwin" : "linux", gitVersion: git.version });
  const repository = new CliGitRepository({ runner, codec: iconvTextCodec, workingDir: dir });
  return new SearchService(repository, bus === undefined ? {} : { bus });
}

function request(query: string, overrides: Partial<SearchRequest> = {}): SearchRequest {
  return { query, scope: "current-branch", matchCase: false, wholeWord: false, semantic: false, ...overrides };
}

async function subjects(service: SearchService, req: SearchRequest): Promise<string[]> {
  return ((await service.search(req))?.hits ?? []).map((hit) => hit.subject);
}

describe("SearchService over real git", () => {
  it("indexes a real history and finds commits by subject, body and author", async () => {
    const dir = makeRepo();
    commit(dir, "src/net/fetch.ts", "Retry the fetch after a timeout", "Uses exponential backoff between attempts.");
    commit(dir, "docs/readme.md", "docs: describe the readme");
    const service = serviceFor(dir);
    expect(await subjects(service, request("retry fetch"))).toEqual(["Retry the fetch after a timeout"]);
    // The body line, which `git log --format` delivers after the subject
    expect(await subjects(service, request("exponential"))).toEqual(["Retry the fetch after a timeout"]);
    // The author's name
    expect((await subjects(service, request("silva"))).length).toBe(2);
    const response = await service.search(request("retry"));
    expect(response?.status.indexedCommits).toBe(2);
  });

  it("finds a commit by the id git printed for it, and by a branch name", async () => {
    const dir = makeRepo();
    commit(dir, "a.txt", "first commit");
    const second = commit(dir, "b.txt", "second commit");
    run(dir, ["branch", "release-train"]);
    const service = serviceFor(dir);
    const byId = await service.search(request(second.slice(0, 10)));
    expect(byId?.hits[0]?.objectId).toBe(second);
    expect(byId?.hits[0]?.matchedBy).toContain("exact");
    const byRef = await service.search(request("release-train"));
    expect(byRef?.hits[0]?.objectId).toBe(second);
  });

  it("reads only the new commits after a change, through a real `--no-walk` log", async () => {
    const dir = makeRepo();
    for (let index = 0; index < 5; index += 1) {
      commit(dir, `f${index}.txt`, `old commit number ${index}`);
    }
    const bus = new RepoChangedBus();
    const service = serviceFor(dir, bus);
    expect((await service.search(request("old")))?.status.indexedCommits).toBe(5);
    const added = commit(dir, "new.txt", "zebra stripes in the grid");
    bus.notify(dir, "operation");
    const response = await service.search(request("zebra"));
    expect(response?.hits.map((hit) => hit.objectId)).toEqual([added]);
    // The older commits are still there, and nothing was indexed twice
    expect(response?.status.indexedCommits).toBe(6);
    expect((await service.search(request("old")))?.hits).toHaveLength(5);
  });

  it("forgets a commit that a reset removed from the history", async () => {
    const dir = makeRepo();
    commit(dir, "a.txt", "keep this one");
    commit(dir, "b.txt", "drop this one");
    const bus = new RepoChangedBus();
    const service = serviceFor(dir, bus);
    expect(await subjects(service, request("drop"))).toEqual(["drop this one"]);
    run(dir, ["reset", "-q", "--hard", "HEAD~1"]);
    bus.notify(dir, "operation");
    expect(await subjects(service, request("drop"))).toEqual([]);
    expect(await subjects(service, request("keep"))).toEqual(["keep this one"]);
  });

  it("searches other branches only in the all-branches scope", async () => {
    const dir = makeRepo();
    commit(dir, "a.txt", "main work");
    run(dir, ["checkout", "-q", "-b", "side"]);
    commit(dir, "side.txt", "zebra stripes on a side branch");
    run(dir, ["checkout", "-q", "main"]);
    const service = serviceFor(dir);
    expect(await subjects(service, request("zebra"))).toEqual([]);
    expect(await subjects(service, request("zebra", { scope: "all-branches" }))).toEqual(["zebra stripes on a side branch"]);
  });

  it("narrows by path with git's own pathspec", async () => {
    const dir = makeRepo();
    commit(dir, "src/net/fetch.ts", "retry in the network layer");
    commit(dir, "src/ui/button.tsx", "retry in the user interface");
    const service = serviceFor(dir);
    expect(await subjects(service, request("retry path:src/net"))).toEqual(["retry in the network layer"]);
    expect(await subjects(service, request("retry path:src/ui"))).toEqual(["retry in the user interface"]);
    expect((await subjects(service, request("retry path:src"))).sort()).toEqual(["retry in the network layer", "retry in the user interface"]);
  });

  it("filters by author and date, and lists a filter-only query newest first", async () => {
    const dir = makeRepo();
    // Dates weeks apart, so the day filters hold in every time zone and "newest first" is not a same-second tie
    commit(dir, "a.txt", "first", undefined, "2026-01-02T12:00:00Z");
    commit(dir, "b.txt", "second", undefined, "2026-01-20T12:00:00Z");
    const service = serviceFor(dir);
    const listed = await service.search(request("author:ana"));
    expect(listed?.hits.map((hit) => hit.subject)).toEqual(["second", "first"]);
    expect(await subjects(service, request("author:someone-else"))).toEqual([]);
    expect(await subjects(service, request("author:ana since:2026-01-10"))).toEqual(["second"]);
    expect(await subjects(service, request("author:ana until:2026-01-10"))).toEqual(["first"]);
    expect(await subjects(service, request("first until:2000-01-01"))).toEqual([]);
  });

  it("finds multilingual commit messages end to end (CJK and accents)", async () => {
    const dir = makeRepo();
    commit(dir, "a.txt", "検索機能を追加");
    commit(dir, "b.txt", "Réparer le bogue de connexion");
    const service = serviceFor(dir);
    expect(await subjects(service, request("検索"))).toEqual(["検索機能を追加"]);
    expect(await subjects(service, request("réparer"))).toEqual(["Réparer le bogue de connexion"]);
  });

  it("answers a repository with no commits yet (an unborn branch) with no results instead of an error", async () => {
    const dir = makeRepo();
    const service = serviceFor(dir);
    const response = await service.search(request("anything"));
    expect(response?.hits).toEqual([]);
    expect(response?.status.indexedCommits).toBe(0);
  });

  it("runs the semantic signal over real commits", async () => {
    const dir = makeRepo();
    commit(dir, "a.txt", 'Revert "add quick filter bar"');
    commit(dir, "b.txt", "feat: add dark theme toggle");
    const service = serviceFor(dir);
    expect(await subjects(service, request("undo previous work"))).toEqual([]);
    const response = await service.search(request("undo previous work", { semantic: true }));
    expect(response?.hits[0]?.subject).toBe('Revert "add quick filter bar"');
    expect(response?.hits[0]?.matchedBy).toEqual(["semantic"]);
  });
});
