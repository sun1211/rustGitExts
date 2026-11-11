import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createRemoteServices, serveServices, createInProcessTransportPair } from "@gitext/protocol";
import { describe, expect, it } from "vitest";
import {
  createPostMessageTransport,
  isRpcMessage,
  type MessagePort,
} from "../../src/shared/post-message-transport.js";
import { HOST_EVENTS, type BrowseStateModel } from "../../src/shared/service-contract.js";
import { DEFAULT_IGNORED_FOLDERS } from "@gitext/node";
import {
  REPOSITORY_SCAN_DEFAULT_DEPTH,
  discoverRepositories,
  discoverRepositoriesDetailed,
} from "../../src/host/repositories/discovery.js";
import {
  buildWebviewHtml,
  contentSecurityPolicy,
  createNonce,
  serializeInitialState,
} from "../../src/host/webviews/html.js";
import { INDEX_REF, planDiff, planWorkingCopy } from "../../src/host/workbench/diff-plan.js";
import { buildGitextQuery, EMPTY_REF, parseGitextUri } from "../../src/host/workbench/uri-codec.js";
import { branchItemText, operationItemText } from "../../src/host/workbench/status-text.js";
import { splitMessage, toChangeKind } from "../../src/host/services/view-models.js";
import { splitUpstream } from "../../src/host/workbench/command-handlers.js";
import { validateRefName } from "../../src/host/workbench/command-ui.js";
import { summarizeFailure } from "../../src/host/services/operation-runner.js";
import { Emitter } from "../../src/host/events.js";
import {
  isObjectIdLike,
  isSafeRelativePath,
  type ChangedFileModel,
} from "../../src/shared/service-contract.js";
import type { GitItemStatus } from "@gitext/core/domain";

describe("PostMessageTransport", () => {
  /** Two ports wired like host and webview: what one posts the other hears. */
  function portPair(): readonly [MessagePort, MessagePort] {
    const listeners: [Set<(data: unknown) => void>, Set<(data: unknown) => void>] = [new Set(), new Set()];
    const make = (me: 0 | 1): MessagePort => ({
      post: (message) =>
        queueMicrotask(() =>
          listeners[me === 0 ? 1 : 0].forEach((listener) => listener(JSON.parse(JSON.stringify(message)))),
        ),
      listen: (handler) => {
        listeners[me].add(handler);
        return () => listeners[me].delete(handler);
      },
    });
    return [make(0), make(1)];
  }

  it("carries typed service calls and results through serveServices/createRemoteServices unchanged", async () => {
    const [hostPort, webviewPort] = portPair();
    const stop = serveServices(
      { add: (a, b) => (a as number) + (b as number), fail: () => Promise.reject(new Error("boom")) },
      createPostMessageTransport(hostPort),
    );
    const client = createRemoteServices<{
      add(a: number, b: number): Promise<number>;
      fail(): Promise<void>;
    }>(createPostMessageTransport(webviewPort));
    expect(await client.add(2, 3)).toBe(5);
    await expect(client.fail()).rejects.toThrow("boom");
    stop();
  });

  it("ignores messages that are not protocol frames", () => {
    expect(isRpcMessage({ kind: "request", id: "1", method: "x", params: [] })).toBe(true);
    expect(isRpcMessage({ kind: "event", name: "stateChanged", payload: {} })).toBe(true);
    expect(isRpcMessage({ kind: "request" })).toBe(false);
    expect(isRpcMessage("hello")).toBe(false);
    expect(isRpcMessage(undefined)).toBe(false);
    expect(isRpcMessage({ type: "something-else" })).toBe(false);
  });

  it("does not deliver junk to listeners", () => {
    const seen: unknown[] = [];
    let handler: ((data: unknown) => void) | undefined;
    const transport = createPostMessageTransport({
      post: () => undefined,
      listen: (h) => {
        handler = h;
        return () => undefined;
      },
    });
    transport.onMessage((message) => seen.push(message));
    handler?.({ nonsense: true });
    handler?.({ kind: "event", name: "x", payload: 1 });
    expect(seen).toEqual([{ kind: "event", name: "x", payload: 1 }]);
  });

  it("works over the protocol's in-process pair as a reference", async () => {
    const [a, b] = createInProcessTransportPair();
    serveServices({ ping: () => "pong" }, a);
    expect(await createRemoteServices<{ ping(): Promise<string> }>(b).ping()).toBe("pong");
  });
});

describe("webview HTML", () => {
  const options = {
    cspSource: "vscode-webview://abc",
    nonce: "n0nce",
    scriptUri: "vscode-webview://abc/index.js",
    styleUri: "vscode-webview://abc/index.css",
    title: "GitExt",
    initialState: { route: "browse" },
  };

  it("sets a strict CSP: nonce-only scripts, no unsafe-inline, no unsafe-eval, no remote origins", () => {
    const csp = contentSecurityPolicy(options.cspSource, options.nonce);
    expect(csp).toContain("default-src 'none'");
    expect(csp).toContain("script-src 'nonce-n0nce'");
    expect(csp).not.toContain("unsafe-inline");
    expect(csp).not.toContain("unsafe-eval");
    expect(csp).not.toMatch(/https?:/);
    const html = buildWebviewHtml(options);
    expect(html).toContain(`<meta http-equiv="Content-Security-Policy" content="${csp}">`);
    // Every script tag carries the nonce
    const scripts = html.match(/<script[^>]*>/g) ?? [];
    expect(scripts.length).toBeGreaterThan(0);
    expect(scripts.every((tag) => tag.includes('nonce="n0nce"'))).toBe(true);
    expect(html).toContain('<div id="root"></div>');
  });

  it("escapes the title and keeps initial state from closing the script block", () => {
    const html = buildWebviewHtml({
      ...options,
      title: "<b>x</b>",
      initialState: { evil: "</script><script>alert(1)</script>" },
    });
    expect(html).toContain("&lt;b&gt;x&lt;/b&gt;");
    expect(html).not.toContain("</script><script>alert");
    expect(serializeInitialState({ a: "<" })).toBe('{"a":"\\u003c"}');
  });

  it("creates a different nonce each time", () => {
    expect(createNonce()).not.toBe(createNonce());
    expect(createNonce()).toMatch(/^[0-9a-f]{32}$/);
  });
});

describe("diff plan", () => {
  const file = (patch: Partial<ChangedFileModel>): ChangedFileModel => ({
    path: "src/auth/login.ts",
    oldPath: undefined,
    kind: "modified",
    added: 1,
    removed: 1,
    isStaged: false,
    ...patch,
  });

  it("compares a commit with its parent", () => {
    const plan = planDiff({ kind: "commit", commitId: "abcdef1234567890", file: file({}) });
    expect(plan.left).toEqual({ kind: "git", ref: "abcdef1234567890^", path: "src/auth/login.ts" });
    expect(plan.right).toEqual({ kind: "git", ref: "abcdef1234567890", path: "src/auth/login.ts" });
    expect(plan.title).toBe("login.ts (abcdef1^ ↔ abcdef1)");
  });
  it("uses an empty left side for an added file and an empty right side for a deleted one", () => {
    expect(planDiff({ kind: "commit", commitId: "c1c1c1c", file: file({ kind: "added" }) }).left).toEqual({
      kind: "empty",
    });
    expect(planDiff({ kind: "commit", commitId: "c1c1c1c", file: file({ kind: "deleted" }) }).right).toEqual({
      kind: "empty",
    });
  });
  it("reads the old path on the left for a rename", () => {
    const plan = planDiff({
      kind: "commit",
      commitId: "c1c1c1c",
      file: file({ kind: "renamed", oldPath: "old/name.ts", path: "new/name.ts" }),
    });
    expect(plan.left).toEqual({ kind: "git", ref: "c1c1c1c^", path: "old/name.ts" });
    expect(plan.right).toEqual({ kind: "git", ref: "c1c1c1c", path: "new/name.ts" });
  });
  it("compares the index with the real working file for an unstaged change (so it stays editable)", () => {
    const plan = planDiff({ kind: "worktree", file: file({}) });
    expect(plan.left).toEqual({ kind: "git", ref: INDEX_REF, path: "src/auth/login.ts" });
    expect(plan.right).toEqual({ kind: "file", path: "src/auth/login.ts" });
  });
  it("compares HEAD with the index for a staged-only change", () => {
    const plan = planDiff({ kind: "worktree", file: file({ isStaged: true }) });
    expect(plan.left).toMatchObject({ kind: "git", ref: "HEAD" });
    expect(plan.right).toMatchObject({ kind: "git", ref: INDEX_REF });
  });
  it("uses an empty left side for an untracked file", () => {
    expect(planDiff({ kind: "worktree", file: file({ kind: "untracked" }) }).left).toEqual({ kind: "empty" });
  });
});

describe("working copy plan (the diff editor's Open File button)", () => {
  it("goes to the same path in the working tree of the repository named by the document", () => {
    expect(planWorkingCopy("/src/a b.ts", buildGitextQuery("/home/me/my repo", "abc1234"))).toEqual({
      kind: "open",
      repo: "/home/me/my repo",
      path: "src/a b.ts",
    });
  });
  it("has nowhere to go from the empty side of a diff (the commit deleted the file)", () => {
    expect(planWorkingCopy("/empty", buildGitextQuery("/r", EMPTY_REF))).toEqual({ kind: "empty-side" });
  });
  it("ignores a gitext: URI that GitExt did not make", () => {
    expect(planWorkingCopy("/a.ts", "")).toEqual({ kind: "unsupported" });
    expect(planWorkingCopy("/a.ts", "repo=x")).toEqual({ kind: "unsupported" });
  });
  it("refuses a hand-made URI whose path escapes the repository", () => {
    expect(() => planWorkingCopy("/../../etc/passwd", buildGitextQuery("/r", "abc1234"))).toThrow(
      /outside the repository/,
    );
  });
});

describe("input validation for webview-supplied values", () => {
  it("accepts hex ids of 7 to 64 characters only", () => {
    expect(isObjectIdLike("abc1234")).toBe(true);
    expect(isObjectIdLike("A4D51834F5B0000000000000000000000000000A")).toBe(true);
    for (const bad of ["", "abc123", "--output=x", "main", "abc123g", "a".repeat(65), "abc1234 --evil"]) {
      expect(isObjectIdLike(bad), bad).toBe(false);
    }
  });
  it("accepts repository-relative paths and rejects anything that could leave the repository", () => {
    for (const good of ["a.ts", "src/auth/login.ts", "dir with space/file.md", ".github/workflows/ci.yml"]) {
      expect(isSafeRelativePath(good), good).toBe(true);
    }
    for (const bad of [
      "",
      "/etc/passwd",
      "../x",
      "a/../../x",
      "a//b",
      "C:\\Windows\\x",
      "\\\\server\\share",
      "a/..",
    ]) {
      expect(isSafeRelativePath(bad), bad).toBe(false);
    }
  });
  it("refuses to plan a diff for an escaping path or a non-hex commit id", () => {
    const file = (path: string): ChangedFileModel => ({
      path,
      oldPath: undefined,
      kind: "modified",
      added: 1,
      removed: 0,
      isStaged: false,
    });
    expect(() => planDiff({ kind: "worktree", file: file("../../etc/passwd") })).toThrow(
      /outside the repository/,
    );
    expect(() => planDiff({ kind: "commit", commitId: "--evil", file: file("a.ts") })).toThrow(
      /not a commit id/,
    );
    expect(() =>
      planDiff({ kind: "commit", commitId: "abc1234", file: { ...file("a.ts"), oldPath: "/abs" } }),
    ).toThrow(/outside the repository/);
  });
});

describe("gitext: URIs", () => {
  it("round-trips repo and ref, including characters that need encoding", () => {
    const query = buildGitextQuery("/home/me/my repo", "abc^");
    expect(parseGitextUri("/src/a b.ts", query)).toEqual({
      repo: "/home/me/my repo",
      ref: "abc^",
      path: "src/a b.ts",
    });
  });
  it("rejects a URI without repo or ref", () => {
    expect(parseGitextUri("/a.ts", "")).toBeUndefined();
    expect(parseGitextUri("/a.ts", "repo=x")).toBeUndefined();
  });
  it("knows the empty ref", () => {
    expect(parseGitextUri("/empty", buildGitextQuery("/r", EMPTY_REF))?.ref).toBe("empty");
  });
});

describe("status bar text", () => {
  const state = (patch: Partial<BrowseStateModel>): BrowseStateModel => ({
    gitFound: true,
    repos: [{ path: "/r", name: "demo" }],
    activeRepo: "/r",
    branch: "main",
    isDetached: false,
    upstream: "origin/main",
    ahead: 0,
    behind: 0,
    changedCount: 0,
    unstagedCount: 0,
    stagedCount: 0,
    hasConflicts: false,
    stashCount: 0,
    rebaseStep: undefined,
    repoState: "clean",
    busy: undefined,
    ...patch,
  });
  it("shows branch with ahead/behind", () => {
    expect(branchItemText(state({}))).toBe("$(git-branch) main");
    expect(branchItemText(state({ ahead: 2, behind: 1 }))).toBe("$(git-branch) main ↑2 ↓1");
  });
  it("prefixes the repository name only when several are open", () => {
    expect(
      branchItemText(
        state({
          repos: [
            { path: "/r", name: "demo" },
            { path: "/s", name: "other" },
          ],
        }),
      ),
    ).toBe("$(git-branch) demo · main");
  });
  it("shows the running operation and a detached HEAD", () => {
    expect(branchItemText(state({ busy: "Fetch" }))).toBe("$(sync~spin) Fetch");
    expect(branchItemText(state({ isDetached: true, branch: undefined }))).toBe(
      "$(git-branch) detached HEAD",
    );
  });
  it("shows the in-progress operation item only when not clean", () => {
    expect(operationItemText(state({}))).toBeUndefined();
    expect(operationItemText(state({ repoState: "merging" }))).toBe("$(warning) merging");
  });
});

describe("small helpers", () => {
  it("splits a message into subject and body", () => {
    expect(splitMessage("Subject\n\nBody line 1\nline 2\n")).toEqual({
      subject: "Subject",
      body: "Body line 1\nline 2",
    });
    expect(splitMessage("Only subject")).toEqual({ subject: "Only subject", body: "" });
  });
  it("splits an upstream into remote and branch (remote names have no slash)", () => {
    expect(splitUpstream("origin/feature/x")).toEqual({ remote: "origin", branch: "feature/x" });
    expect(splitUpstream("origin")).toBeUndefined();
    expect(splitUpstream("/x")).toBeUndefined();
  });
  it("validates ref names", () => {
    expect(validateRefName("feature/login-2")).toBeUndefined();
    for (const bad of ["", "a b", "a..b", "-x", "a~1", "a:b", "x.lock", "a@{1}", "end/"]) {
      expect(validateRefName(bad), bad).toBeDefined();
    }
  });
  it("classifies status entries", () => {
    const item = (patch: Partial<GitItemStatus>): GitItemStatus =>
      ({
        name: "a",
        isNew: false,
        isTracked: true,
        isDeleted: false,
        isRenamed: false,
        isCopied: false,
        isUnmerged: false,
        ...patch,
      }) as GitItemStatus;
    expect(toChangeKind(item({}))).toBe("modified");
    expect(toChangeKind(item({ isNew: true }))).toBe("added");
    expect(toChangeKind(item({ isNew: true, isTracked: false }))).toBe("untracked");
    expect(toChangeKind(item({ isDeleted: true }))).toBe("deleted");
    expect(toChangeKind(item({ isRenamed: true }))).toBe("renamed");
    expect(toChangeKind(item({ isUnmerged: true, isNew: true }))).toBe("unmerged");
  });
  it("summarizes a failure from the first meaningful line and redacts credentials in URLs", () => {
    expect(
      summarizeFailure({
        kind: "failed",
        stdout: "",
        stderr: "\nfatal: unable to access 'https://user:secret@example.com/r.git/': denied\n",
        exitCode: 128,
      }),
    ).not.toContain("secret");
    expect(summarizeFailure({ kind: "failed", stdout: "", stderr: "", exitCode: 3 })).toBe(
      "git exited with code 3",
    );
  });
  it("emits to subscribers and supports unsubscribing during emit", () => {
    const emitter = new Emitter<number>();
    const seen: number[] = [];
    const stop = emitter.subscribe((value) => {
      seen.push(value);
      stop();
    });
    emitter.emit(1);
    emitter.emit(2);
    expect(seen).toEqual([1]);
    expect(emitter.size).toBe(0);
    expect(HOST_EVENTS.stateChanged).toBe("stateChanged");
  });
});

describe("repository discovery", () => {
  it("finds the root, nested repositories to the configured depth and skips ignored folders", async () => {
    const root = mkdtempSync(join(tmpdir(), "gitext-discovery-"));
    try {
      const mk = (path: string, withGit = true): void => {
        mkdirSync(join(root, path), { recursive: true });
        if (withGit) {
          // A `.git` file (worktree/submodule pointer) counts as much as a directory
          writeFileSync(join(root, path, ".git"), "gitdir: elsewhere\n");
        }
      };
      mk(".");
      mk("packages/api");
      mk("packages/web");
      mk("node_modules/dep");
      mk("deep/level1/level2");
      const repos = await discoverRepositories([root], { maxDepth: 2, ignoredFolders: ["node_modules"] });
      // The root itself, two nested repositories; node_modules is skipped and level2 is too deep for depth 2
      expect(repos.map((repo) => repo.path.slice(root.length)).sort()).toEqual([
        "",
        "/packages/api",
        "/packages/web",
      ]);
      const shallow = await discoverRepositories([root], { maxDepth: 0, ignoredFolders: [] });
      expect(shallow).toHaveLength(1);
      const deep = await discoverRepositories([root], { maxDepth: 3, ignoredFolders: ["node_modules"] });
      expect(deep.some((repo) => repo.path.endsWith("level2"))).toBe(true);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it("returns nothing for a missing folder", async () => {
    expect(await discoverRepositories(["/definitely/not/here"], { maxDepth: 1, ignoredFolders: [] })).toEqual(
      [],
    );
  });

  it("finds clones kept several levels below the workspace folder", async () => {
    // Regression: with the old default depth of 1, `<workspace>/<org>/<team>/<repo>` never showed up
    const root = mkdtempSync(join(tmpdir(), "gitext-discovery-"));
    try {
      const repo = join(root, "org", "team", "service");
      mkdirSync(join(repo, ".git"), { recursive: true });
      const found = await discoverRepositories([root], {
        maxDepth: REPOSITORY_SCAN_DEFAULT_DEPTH,
        ignoredFolders: DEFAULT_IGNORED_FOLDERS,
      });
      expect(found.map((entry) => entry.path)).toEqual([repo]);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it("merges several roots without listing a repository twice, sorted by name", async () => {
    const first = mkdtempSync(join(tmpdir(), "gitext-discovery-"));
    const second = mkdtempSync(join(tmpdir(), "gitext-discovery-"));
    try {
      mkdirSync(join(first, "zeta", ".git"), { recursive: true });
      mkdirSync(join(second, "alpha", ".git"), { recursive: true });
      // The second root is also reachable through the first (a nested workspace folder)
      const found = await discoverRepositories([first, first, second], { maxDepth: 2, ignoredFolders: [] });
      expect(found.map((entry) => entry.name)).toEqual(["alpha", "zeta"]);
    } finally {
      rmSync(first, { recursive: true, force: true });
      rmSync(second, { recursive: true, force: true });
    }
  });

  it("reports which limit cut a search short", async () => {
    const root = mkdtempSync(join(tmpdir(), "gitext-discovery-"));
    try {
      for (let index = 0; index < 5; index += 1) {
        mkdirSync(join(root, `repo-${index}`, ".git"), { recursive: true });
      }
      const complete = await discoverRepositoriesDetailed([root], { maxDepth: 3, ignoredFolders: [] });
      expect(complete.truncatedBy).toBeUndefined();
      expect(complete.repositories).toHaveLength(5);
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });
});
