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

const request = { text: "", allBranches: false, firstParentOnly: false, hideMerges: false, maxCount: 100 };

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
    expect(head?.parentCount).toBe(2);
    expect(head?.graph.parentLanes).toHaveLength(2);
    expect(page.maxLanes).toBeGreaterThan(1);
  });

  it("maps a conventional branch name to its family color", async () => {
    const page = await host.browse.getRevisions({ ...request, allBranches: true });
    const feature = page.rows.flatMap((row) => row.refs).find((ref) => ref.name === "feature/login");
    expect(feature?.family).toBe("feature");
  });

  it("reports hasMore when the page is full", async () => {
    const page = await host.browse.getRevisions({ ...request, maxCount: 2 });
    expect(page.rows).toHaveLength(2);
    expect(page.hasMore).toBe(true);
  });

  it("hides merge commits on request", async () => {
    const page = await host.browse.getRevisions({ ...request, hideMerges: true });
    expect(page.rows.map((row) => row.subject)).not.toContain("Merge branch 'feature/login'");
  });

  it("filters by message text with a flat graph", async () => {
    const page = await host.browse.getRevisions({ ...request, text: "changelog" });
    expect(page.rows.map((row) => row.subject)).toEqual(["Bump changelog"]);
    expect(page.maxLanes).toBe(1);
    expect(page.rows[0]?.graph.parentLanes).toEqual([]);
  });

  it("filters by author name", async () => {
    const page = await host.browse.getRevisions({ ...request, text: "Kim" });
    expect(page.rows.length).toBe(5);
  });

  it("finds a commit by (abbreviated) hash", async () => {
    const full = fixture.git("rev-parse", "HEAD~2");
    const page = await host.browse.getRevisions({ ...request, text: full.slice(0, 8) });
    expect(page.rows.map((row) => row.id)).toEqual([full]);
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
