import { execFileSync } from "node:child_process";
import { DEFAULT_REVISION_FILTER, type RevisionPageModel } from "../../src/shared/service-contract.js";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { createFixture, pushFromAnotherClone, type Fixture } from "../support/fixture-repo.js";
import { createRealHost, type RealHost } from "../support/real-host.js";

let fixture: Fixture;
let host: RealHost;

beforeEach(async () => {
  fixture = createFixture();
  host = await createRealHost(fixture.dir, fixture.root);
});
afterEach(() => fixture.cleanup());

const request = { ...DEFAULT_REVISION_FILTER, scope: "current" as const, maxCount: 100 };

describe("getRevisions", () => {
  it("lists the current branch in topological order (children first) with refs and a graph per row", async () => {
    const page = await host.browse.getRevisions(request);
    expect(page.rows.map((row) => row.subject)).toEqual([
      "Merge branch 'feature/login'",
      "Login form",
      "Bump changelog",
      "Add auth module",
      "Initial commit",
    ]);
    expect(page.headId).toBe(page.rows[0]?.id);
    const head = page.rows[0];
    expect(head?.refs.map((ref) => ref.name)).toEqual(
      expect.arrayContaining(["main", "origin/main", "v1.0.0"]),
    );
    expect(head?.refs.find((ref) => ref.name === "main")?.isCurrent).toBe(true);
    // The merge commit has two parents and its graph row bends toward a second lane
    expect(head?.parentIds).toHaveLength(2);
    expect(head?.graph?.parentLanes).toHaveLength(2);
    expect(head?.graph?.objectId).toBe(head?.id);
  });

  it("maps a conventional branch name to its family color", async () => {
    const page = await host.browse.getRevisions({ ...request, scope: "all" });
    const feature = page.rows.flatMap((row) => row.refs).find((ref) => ref.name === "feature/login");
    expect(feature?.family).toBe("feature");
  });

  it("reports hasMore when the page is full", async () => {
    const page = await host.browse.getRevisions({ ...request, maxCount: 2 });
    expect(page.rows).toHaveLength(2);
    expect(page.hasMore).toBe(true);
  });

  it("answers a request based on the held page with only the rows after the unchanged ones", async () => {
    const first = await host.browse.getRevisions({ ...request, maxCount: 2 });
    expect(first.token).toBeDefined();
    const more = await host.browse.getRevisions(request, {
      token: first.token as string,
      count: first.rows.length,
    });
    expect(more.reused).toBe(2);
    expect(more.rows.map((row) => row.subject)).toEqual([
      "Bump changelog",
      "Add auth module",
      "Initial commit",
    ]);
    // Counted over the whole page, not just the rows sent: 5 rows of 100 wanted is the end of the history
    expect(more.hasMore).toBe(false);
  });

  it("takes a missing or malformed base as no base (JSON turns the webview's undefined into null)", async () => {
    const getRevisions = host.browse.getRevisions as (request: unknown, base: unknown) => Promise<RevisionPageModel>;
    for (const base of [null, 42, { token: 7, count: 1 }, { token: "x", count: -1 }]) {
      const page = await getRevisions(request, base);
      expect(page.rows).toHaveLength(5);
      expect(page.reused).toBeUndefined();
    }
  });

  it("sends the whole page again when the refs changed, so reused rows never keep stale ref badges", async () => {
    const first = await host.browse.getRevisions(request);
    execFileSync("git", ["tag", "v0.1.0", first.rows[4]?.id ?? ""], { cwd: fixture.dir });
    host.session.bus.notify(host.session.repoId, "watcher");
    const next = await host.browse.getRevisions(request, {
      token: first.token as string,
      count: first.rows.length,
    });
    expect(next.reused).toBeUndefined();
    expect(next.rows).toHaveLength(5);
    expect(next.rows[4]?.refs.map((ref) => ref.name)).toContain("v0.1.0");
  });

  it("locates a commit's position in the same history the grid pages through (the HEAD jump)", async () => {
    const page = await host.browse.getRevisions(request);
    const target = page.rows[3];
    expect(await host.browse.locateRevision(request, target?.id ?? "", 100)).toBe(3);
    // Not within the searched depth, not a hex id, or a nonsense depth: nothing found, nothing run
    expect(await host.browse.locateRevision(request, target?.id ?? "", 2)).toBeUndefined();
    expect(await host.browse.locateRevision(request, "--all", 100)).toBeUndefined();
    expect(await host.browse.locateRevision(request, target?.id ?? "", -1)).toBeUndefined();
  });

  it("hides merge commits through the advanced filter", async () => {
    const page = await host.browse.getRevisions({ ...request, advanced: { hideMerges: true } });
    expect(page.rows.map((row) => row.subject)).not.toContain("Merge branch 'feature/login'");
  });

  it("filters by message in one query and keeps the graph (the desktop's filter)", async () => {
    const page = await host.browse.getRevisions({ ...request, text: "changelog" });
    expect(page.rows.map((row) => row.subject)).toEqual(["Bump changelog"]);
    // Still laid out: lanes and the active-branch dimming survive filtering
    expect(page.rows[0]?.graph?.objectId).toBe(page.rows[0]?.id);
  });

  it("filters by author, committer or diff content, one field at a time", async () => {
    expect(
      (await host.browse.getRevisions({ ...request, text: "Kim", textKind: "author" })).rows,
    ).toHaveLength(5);
    expect(
      (await host.browse.getRevisions({ ...request, text: "Kim", textKind: "message" })).rows,
    ).toHaveLength(0);
    expect(
      (await host.browse.getRevisions({ ...request, text: "A. Kim", textKind: "committer" })).rows,
    ).toHaveLength(5);
    const diff = await host.browse.getRevisions({ ...request, text: "logout", textKind: "diff" });
    expect(diff.rows.map((row) => row.subject)).toEqual(["Login form"]);
  });

  it("shows one branch with the branch filter and refuses option-like branch names", async () => {
    const page = await host.browse.getRevisions({
      ...request,
      scope: "filtered",
      branchFilter: "feature/login",
    });
    expect(page.rows.map((row) => row.subject)).toEqual(["Login form", "Add auth module", "Initial commit"]);
    await expect(
      host.browse.getRevisions({ ...request, scope: "filtered", branchFilter: "--output=x" }),
    ).rejects.toThrow(/not a branch name/);
  });

  it("filters by path, refusing a path outside the repository", async () => {
    const page = await host.browse.getRevisions({ ...request, pathFilter: "CHANGELOG.md" });
    expect(page.rows.map((row) => row.subject)).toEqual(["Bump changelog"]);
    await expect(host.browse.getRevisions({ ...request, pathFilter: "../secret" })).rejects.toThrow(
      /inside the repository/,
    );
  });

  it("applies the advanced filter: dates, author, limit", async () => {
    const since = await host.browse.getRevisions({ ...request, advanced: { since: "2026-01-04" } });
    expect(since.rows.map((row) => row.subject)).toEqual(["Merge branch 'feature/login'", "Bump changelog"]);
    const limited = await host.browse.getRevisions({ ...request, advanced: { limit: 2 } });
    expect(limited.rows).toHaveLength(2);
    // The limit caps the history: no "load more" past it
    expect(limited.hasMore).toBe(false);
    await expect(host.browse.getRevisions({ ...request, advanced: { since: "last week" } })).rejects.toThrow(
      /date like/,
    );
  });

  it("lists the reflog without a graph", async () => {
    const page = await host.browse.getRevisions({ ...request, reflog: true });
    expect(page.rows.length).toBeGreaterThan(0);
    expect(page.rows.every((row) => row.graph === undefined)).toBe(true);
  });

  it("returns an empty page for text that matches nothing", async () => {
    const page = await host.browse.getRevisions({ ...request, text: "zzz-no-such-text" });
    expect(page.rows).toEqual([]);
    expect(page.hasMore).toBe(false);
  });
});

describe("getCommit", () => {
  it("returns author, parents, message split and the changed files with counts", async () => {
    const id = fixture.git("rev-parse", "HEAD~2");
    const commit = await host.browse.getCommit(id);
    expect(commit.subject).toBe("Add auth module");
    expect(commit.body).toBe("Introduces the login helper and bumps the app constant.");
    expect(commit.authorName).toBe("A. Kim");
    expect(commit.authorEmail).toBe("kim@example.com");
    expect(commit.parents).toHaveLength(1);
    expect(commit.files.files.map((file) => [file.path, file.kind]).sort()).toEqual([
      ["src/app.ts", "modified"],
      ["src/auth/login.ts", "added"],
    ]);
    expect(commit.files.totalAdded).toBe(2);
    expect(commit.files.totalRemoved).toBe(1);
    expect(commit.containedIn.map((ref) => ref.name)).toEqual(
      expect.arrayContaining(["main", "feature/login"]),
    );
  });

  it("lists every file of a root commit against the empty tree", async () => {
    const root = fixture.git("rev-list", "--max-parents=0", "HEAD");
    const commit = await host.browse.getCommit(root);
    expect(commit.parents).toEqual([]);
    expect(commit.files.files.map((file) => file.path).sort()).toEqual(["README.md", "src/app.ts"]);
    expect(commit.files.files.every((file) => file.kind === "added")).toBe(true);
  });

  it("shows a merge commit's changes against its first parent", async () => {
    const commit = await host.browse.getCommit(fixture.git("rev-parse", "HEAD"));
    expect(commit.parents).toHaveLength(2);
    expect(commit.files.files.map((file) => file.path)).toEqual(["src/auth/login.ts"]);
  });

  it("rejects an unknown commit with a readable message", async () => {
    await expect(host.browse.getCommit("0".repeat(40))).rejects.toThrow();
  });
});

describe("untrusted input from the webview", () => {
  it("refuses a commit id that is not hex, so nothing option-like reaches git", async () => {
    await expect(host.browse.getCommit("--output=/tmp/x")).rejects.toThrow(/Not a commit id/);
    await expect(host.browse.getCommit("main")).rejects.toThrow(/Not a commit id/);
  });
});

describe("working tree", () => {
  it("combines staged, unstaged and untracked changes once per file", async () => {
    fixture.write("README.md", "# demo\nmore\n");
    fixture.write("src/app.ts", "export const app = 3;\n");
    fixture.git("add", "src/app.ts");
    fixture.write("src/app.ts", "export const app = 4;\n");
    fixture.write("notes.txt", "todo\n");
    const changes = await host.browse.getWorkingChanges();
    const byPath = new Map(changes.files.map((file) => [file.path, file]));
    expect([...byPath.keys()].sort()).toEqual(["README.md", "notes.txt", "src/app.ts"]);
    expect(byPath.get("notes.txt")?.kind).toBe("untracked");
    expect(byPath.get("README.md")?.kind).toBe("modified");
    // A file with both staged and unstaged edits appears once, as unstaged (what the next add acts on)
    expect(byPath.get("src/app.ts")?.isStaged).toBe(false);
    expect(byPath.get("README.md")?.added).toBe(1);
  });

  it("marks a staged-only file as staged", async () => {
    fixture.write("added.txt", "x\n");
    fixture.git("add", "added.txt");
    const changes = await host.browse.getWorkingChanges();
    const added = changes.files.find((file) => file.path === "added.txt");
    expect(added).toMatchObject({ kind: "added", isStaged: true });
  });
});

describe("state and branches", () => {
  it("reports branch, upstream, counters and the changed-file count", async () => {
    fixture.write("README.md", "# changed\n");
    fixture.write("new.txt", "n\n");
    const state = await host.state();
    expect(state).toMatchObject({
      branch: "main",
      isDetached: false,
      upstream: "origin/main",
      ahead: 0,
      behind: 0,
      repoState: "clean",
      changedCount: 2,
    });
  });

  it("counts commits ahead of and behind the upstream", async () => {
    fixture.write("local.txt", "l\n");
    fixture.git("add", ".");
    fixture.git("commit", "-q", "-m", "Local work");
    pushFromAnotherClone(fixture, "remote.txt", "Remote work");
    fixture.git("fetch", "-q");
    const state = await host.state();
    expect(state).toMatchObject({ ahead: 1, behind: 1 });
  });

  it("reports a detached HEAD", async () => {
    fixture.git("checkout", "-q", "--detach", "HEAD~1");
    const state = await host.state();
    expect(state).toMatchObject({ isDetached: true, branch: undefined });
  });

  it("lists local and remote branches and flags the current one", async () => {
    const branches = await host.browse.getBranches();
    expect(branches.find((branch) => branch.name === "main")).toMatchObject({
      isCurrent: true,
      isRemote: false,
    });
    expect(branches.find((branch) => branch.name === "feature/login")).toMatchObject({
      isCurrent: false,
      isRemote: false,
      family: "feature",
    });
    expect(branches.find((branch) => branch.name === "origin/main")).toMatchObject({ isRemote: true });
    expect(branches.some((branch) => branch.name.endsWith("/HEAD"))).toBe(false);
  });
});

describe("runCommand", () => {
  it("refuses anything outside the gitext.* namespace", async () => {
    await expect(host.browse.runCommand("workbench.action.terminal.new")).rejects.toThrow(
      /only gitext\.\* commands/,
    );
    await expect(host.browse.runCommand("git.push")).rejects.toThrow();
  });
});

describe("searchCommits (hybrid commit search over the fixture repository)", () => {
  const search = (query: string, overrides: Record<string, unknown> = {}) =>
    host.browse.searchCommits({ query, scope: "current-branch", matchCase: false, wholeWord: false, semantic: false, ...overrides });

  it("finds commits by the words of their message, best match first, with highlight ranges", async () => {
    const response = await search("login form");
    expect(response.hits[0]?.subject).toBe("Login form");
    expect(response.hits[0]?.matchedBy).toEqual(["lexical"]);
    // "Login form" is highlighted from its first character
    expect(response.hits[0]?.subjectRanges[0]).toEqual({ start: 0, end: 5 });
    expect(response.status.indexedCommits).toBeGreaterThanOrEqual(5);
  });

  it("puts a commit named by a tag first (exact signal)", async () => {
    const response = await search("v1.0.0");
    expect(response.hits[0]?.matchedBy).toContain("exact");
    expect(response.hits[0]?.objectId).toBe(execFileSync("git", ["rev-parse", "v1.0.0^{commit}"], { cwd: fixture.dir, encoding: "utf8" }).trim());
  });

  it("finds a commit by meaning when semantic search is on, and only then", async () => {
    // "authentication" shares no word with "Add auth module", but the same concept
    expect((await search("authentication")).hits.map((hit) => hit.subject)).not.toContain("Add auth module");
    const response = await search("authentication", { semantic: true });
    expect(response.hits.map((hit) => hit.subject)).toContain("Add auth module");
    expect(response.status.semanticModelId).toBeDefined();
  });

  it("applies Match case and Whole word", async () => {
    expect((await search("login", { matchCase: true })).hits.map((hit) => hit.subject)).not.toContain("Login form");
    expect((await search("Login", { matchCase: true })).hits.map((hit) => hit.subject)).toContain("Login form");
    expect((await search("logi", { wholeWord: true })).hits).toEqual([]);
  });

  it("does not trust the request: junk fields are coerced and nothing throws", async () => {
    // The webview is not trusted: wrong types, an unknown scope and a huge limit all fall back to safe values
    const response = await host.browse.searchCommits({ query: "login", scope: "../../etc", matchCase: "yes", wholeWord: 1, semantic: "true", limit: 1e12 } as never);
    expect(response.hits.length).toBeGreaterThan(0);
    // A non-string query is an empty query: no hits and no work
    const empty = await host.browse.searchCommits({ query: { evil: true } } as never);
    expect(empty.hits).toEqual([]);
  });

  it("is read-only: it runs no command that changes the repository", async () => {
    const head = execFileSync("git", ["rev-parse", "HEAD"], { cwd: fixture.dir, encoding: "utf8" }).trim();
    await search("login", { semantic: true, scope: "all-branches" });
    expect(execFileSync("git", ["rev-parse", "HEAD"], { cwd: fixture.dir, encoding: "utf8" }).trim()).toBe(head);
    expect(execFileSync("git", ["status", "--porcelain"], { cwd: fixture.dir, encoding: "utf8" }).trim()).toBe("");
  });
});
