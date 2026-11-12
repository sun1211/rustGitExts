import { describe, expect, it } from "vitest";
import { SearchService } from "../../src/services/search-service.js";
import { RepoChangedBus } from "../../src/services/repo-changed-bus.js";
import { FakeHistoryRepository, fakeCommitId, type FakeCommitSpec } from "../../src/testing/index.js";
import type { SearchRequest } from "../../src/domain/models/search.js";
import type { GitRef } from "../../src/domain/models/refs.js";
import type { EmbeddingProvider } from "../../src/interfaces/embedding-provider.js";
import { HashingEmbeddingProvider } from "../../src/features/search/hash-embedding.js";
import { SEARCH_CANDIDATE_LIMIT, SEARCH_INCREMENTAL_MAX_MISSING, SEARCH_MAX_RESULTS } from "../../src/features/search/limits.js";

/** A request with every toggle off; tests switch on what they exercise. */
function request(query: string, overrides: Partial<SearchRequest> = {}): SearchRequest {
  return { query, scope: "current-branch", matchCase: false, wholeWord: false, semantic: false, ...overrides };
}

/** A repository holding `specs` (newest first) and a service over it. */
function setup(specs: readonly FakeCommitSpec[], options: { bus?: RepoChangedBus; embeddings?: EmbeddingProvider; indexWindow?: number } = {}): { repository: FakeHistoryRepository; service: SearchService } {
  const repository = new FakeHistoryRepository();
  repository.setCommits(specs);
  const service = new SearchService(repository, options);
  return { repository, service };
}

const HISTORY: readonly FakeCommitSpec[] = [
  { subject: "feat: add dark theme toggle", author: "Ana Silva", time: 1_700_000_500, paths: ["src/ui/toolbar.tsx"] },
  { subject: "fix: Retry the fetch after a timeout", body: "Uses exponential backoff between attempts.", author: "Bo Li", authorEmail: "bo@example.com", time: 1_700_000_400, paths: ["src/net/fetch.ts"] },
  { subject: "refactor: extract retryPolicy helper", author: "Ana Silva", time: 1_700_000_300, paths: ["src/net/policy.ts"] },
  { subject: "docs: describe retrying in the readme", author: "Chen Wei", time: 1_700_000_200, paths: ["README.md"] },
  { subject: "chore: wip experiment, do not merge", author: "Bo Li", time: 1_700_000_100, paths: ["src/net/fetch.ts"] },
  { subject: "initial commit", author: "Ana Silva", time: 1_700_000_000, paths: ["README.md"] },
];

async function subjectsOf(service: SearchService, req: SearchRequest): Promise<string[]> {
  const response = await service.search(req);
  return (response?.hits ?? []).map((hit) => hit.subject);
}

describe("SearchService: lexical search", () => {
  it("finds commits by shared words, best match first", async () => {
    const { service } = setup(HISTORY);
    const subjects = await subjectsOf(service, request("retry fetch"));
    expect(subjects[0]).toBe("fix: Retry the fetch after a timeout");
  });

  it("ORs the words, so a long question still finds something", async () => {
    // `How does the retry work when the fetch times out` shares only "retry"/"fetch" with the commits
    const { service } = setup(HISTORY);
    const subjects = await subjectsOf(service, request("how does the retry work when the fetch times out unexpectedly"));
    expect(subjects).toContain("fix: Retry the fetch after a timeout");
  });

  it("finds a commit by a word of its body", async () => {
    const { service } = setup(HISTORY);
    expect(await subjectsOf(service, request("backoff"))).toEqual(["fix: Retry the fetch after a timeout"]);
  });

  it("finds a commit by its author's name", async () => {
    const { service } = setup(HISTORY);
    const subjects = await subjectsOf(service, request("chen"));
    expect(subjects).toEqual(["docs: describe retrying in the readme"]);
  });

  it("finds an identifier by one of its parts", async () => {
    const { service } = setup(HISTORY);
    expect(await subjectsOf(service, request("policy"))).toContain("refactor: extract retryPolicy helper");
  });

  it("returns the id, author, time and per-signal explanation of each hit", async () => {
    const { service } = setup(HISTORY);
    const response = await service.search(request("backoff"));
    const hit = response?.hits[0];
    expect(hit?.objectId).toBe(fakeCommitId(5));
    expect(hit?.author).toBe("Bo Li");
    expect(hit?.unixTime).toBe(1_700_000_400);
    expect(hit?.matchedBy).toEqual(["lexical"]);
    expect(hit?.signals.lexical?.rank).toBe(1);
    expect(hit?.signals.lexical?.contribution).toBeGreaterThan(0);
  });

  it("returns the same results, in the same order, on every run", async () => {
    const { service } = setup(HISTORY);
    const first = await subjectsOf(service, request("retry"));
    const second = await subjectsOf(service, request("retry"));
    expect(first).toEqual(second);
  });

  it("returns nothing when nothing matches", async () => {
    const { service } = setup(HISTORY);
    const response = await service.search(request("zebra"));
    expect(response?.hits).toEqual([]);
    expect(response?.poolSize).toBe(0);
  });
});

describe("SearchService: prefixes, match case and whole word", () => {
  it("expands a half-typed word to the words it can become", async () => {
    const { service } = setup(HISTORY);
    const subjects = await subjectsOf(service, request("retr"));
    expect(subjects).toEqual(expect.arrayContaining(["fix: Retry the fetch after a timeout", "docs: describe retrying in the readme"]));
  });

  it("does not expand prefixes under whole word", async () => {
    const { service } = setup(HISTORY);
    expect(await subjectsOf(service, request("retr", { wholeWord: true }))).toEqual([]);
  });

  it("with whole word, only commits that contain the word itself match", async () => {
    const { service } = setup(HISTORY);
    // "retry" is a word in the fix commit; "retrying" and `retryPolicy` merely contain it
    expect(await subjectsOf(service, request("retry", { wholeWord: true }))).toEqual(["fix: Retry the fetch after a timeout"]);
  });

  it("is case-insensitive by default", async () => {
    const { service } = setup(HISTORY);
    expect(await subjectsOf(service, request("RETRY FETCH"))).toContain("fix: Retry the fetch after a timeout");
  });

  it("with match case, requires the exact spelling", async () => {
    const { service } = setup(HISTORY);
    // The fix commit says "Retry"; the lower-case spelling only appears in other commits
    const lower = await subjectsOf(service, request("retry", { matchCase: true }));
    expect(lower).not.toContain("fix: Retry the fetch after a timeout");
    expect(lower).toContain("docs: describe retrying in the readme");
    expect(await subjectsOf(service, request("Retry", { matchCase: true }))).toEqual(["fix: Retry the fetch after a timeout"]);
  });

  it("highlights the query's words in the subject, in the case the toggles ask for", async () => {
    const { service } = setup(HISTORY);
    const response = await service.search(request("retry", { wholeWord: true }));
    const hit = response?.hits[0];
    expect(hit?.subjectRanges).toEqual([{ start: 5, end: 10 }]);
    expect(hit?.subject.slice(5, 10)).toBe("Retry");
  });

  it("shows the matching body line when the subject holds no match", async () => {
    const { service } = setup(HISTORY);
    const response = await service.search(request("exponential"));
    const hit = response?.hits[0];
    expect(hit?.subjectRanges).toEqual([]);
    expect(hit?.snippet?.text).toBe("Uses exponential backoff between attempts.");
    expect(hit?.snippet?.ranges).toEqual([{ start: 5, end: 16 }]);
  });
});

describe("SearchService: phrases, exclusions and operators", () => {
  it("requires a quoted phrase to appear literally", async () => {
    const { service } = setup(HISTORY);
    expect(await subjectsOf(service, request('"retry the fetch"'))).toEqual(["fix: Retry the fetch after a timeout"]);
    // Words in the wrong order are not the phrase
    expect(await subjectsOf(service, request('"fetch the retry"'))).toEqual([]);
  });

  it("drops commits that contain an excluded word", async () => {
    const { service } = setup(HISTORY);
    const subjects = await subjectsOf(service, request("net -wip"));
    expect(subjects).not.toContain("chore: wip experiment, do not merge");
    const withoutExclusion = await subjectsOf(service, request("experiment"));
    expect(withoutExclusion).toContain("chore: wip experiment, do not merge");
    expect(await subjectsOf(service, request("experiment -wip"))).toEqual([]);
  });

  it("returns nothing, with a notice, for a query of only exclusions", async () => {
    const { service, repository } = setup(HISTORY);
    const response = await service.search(request("-wip"));
    expect(response?.hits).toEqual([]);
    expect(response?.notices).toEqual([{ kind: "exclusions-only" }]);
    // It never even built the index
    expect(repository.executedCommands).toHaveLength(0);
  });

  it("filters by author name or e-mail, case-insensitively", async () => {
    const { service } = setup(HISTORY);
    expect(await subjectsOf(service, request("retry author:BO"))).toEqual(["fix: Retry the fetch after a timeout"]);
    expect(await subjectsOf(service, request("retry author:bo@example"))).toEqual(["fix: Retry the fetch after a timeout"]);
    expect(await subjectsOf(service, request("retry author:nobody"))).toEqual([]);
  });

  it("filters by day with since: and until: (both inclusive)", async () => {
    const local = new Date(2026, 0, 15, 12, 0, 0);
    const unix = Math.floor(local.getTime() / 1000);
    const { service } = setup([
      { subject: "feat: inside the window", time: unix },
      { subject: "feat: before the window", time: unix - 3 * 86_400 },
      { subject: "feat: after the window", time: unix + 3 * 86_400 },
    ]);
    expect(await subjectsOf(service, request("feat since:2026-01-14 until:2026-01-16"))).toEqual(["feat: inside the window"]);
    expect(await subjectsOf(service, request("feat since:2026-01-15 until:2026-01-15"))).toEqual(["feat: inside the window"]);
  });

  it("filters by path through git, not by re-implementing pathspecs", async () => {
    const { service, repository } = setup(HISTORY);
    const subjects = await subjectsOf(service, request("retry path:src/net"));
    expect(subjects).toEqual(expect.arrayContaining(["fix: Retry the fetch after a timeout", "refactor: extract retryPolicy helper"]));
    expect(subjects).not.toContain("docs: describe retrying in the readme");
    // The pathspec travels after `--`, never as an option
    const call = repository.revListCalls.find((args) => args.includes("--"));
    expect(call?.slice(call.indexOf("--"))).toEqual(["--", "src/net"]);
  });

  it("lists the newest commits that pass the operators when there are no words", async () => {
    const { service } = setup(HISTORY);
    const response = await service.search(request("author:ana"));
    expect(response?.hits.map((hit) => hit.subject)).toEqual(["feat: add dark theme toggle", "refactor: extract retryPolicy helper", "initial commit"]);
    // No signal ranked them
    expect(response?.hits[0]?.matchedBy).toEqual([]);
    expect(response?.hits[0]?.score).toBe(0);
  });

  it("ignores a path that leaves the repository and says so", async () => {
    const { service, repository } = setup(HISTORY);
    const response = await service.search(request("retry path:../outside"));
    expect(response?.notices).toEqual([{ kind: "invalid-path", detail: "../outside" }]);
    expect(response?.hits.length).toBeGreaterThan(0);
    expect(repository.revListCalls.some((args) => args.includes("--"))).toBe(false);
  });
});

describe("SearchService: exact signal", () => {
  it("puts a commit named by a SHA prefix first", async () => {
    const { service } = setup(HISTORY);
    // The fake ids share a long run of zeros, so only the full id names one commit (a 12-char prefix names all six)
    const id = fakeCommitId(5);
    const response = await service.search(request(`${id} retry`));
    expect(response?.hits[0]?.objectId).toBe(id);
    expect(response?.hits[0]?.matchedBy).toContain("exact");
  });

  it("treats a short hex word as an id only when it is the whole query", async () => {
    const { service } = setup([{ subject: "fix: cafe menu update" }, { subject: "other cafe thing" }]);
    // "0000" is 4 hex characters: the whole query → a lookup of the commit ids starting with it
    const lookup = await service.search(request("0000"));
    expect(lookup?.hits.every((hit) => hit.matchedBy.includes("exact"))).toBe(true);
    // Inside a sentence the same 4 characters are just a word ("cafe")
    const sentence = await service.search(request("cafe menu"));
    expect(sentence?.hits.some((hit) => hit.matchedBy.includes("exact"))).toBe(false);
  });

  it("ignores a prefix that too many commits share", async () => {
    // 6 commits with ids 000…001 to 000…006 all start with the same long run of zeros
    const specs = Array.from({ length: 6 }, (_, index) => ({ subject: `commit ${index}` }));
    const { service } = setup(specs);
    const response = await service.search(request("0000000"));
    expect(response?.hits).toEqual([]);
  });

  it("resolves a branch or tag name to its commit, and a tag to the commit it peels to", async () => {
    const { service, repository } = setup(HISTORY);
    const tagObject = fakeCommitId(900);
    const refs: GitRef[] = [
      { objectId: fakeCommitId(3), completeName: "refs/heads/release", name: "release", kind: "head", remote: "", isDereference: false },
      { objectId: tagObject, completeName: "refs/tags/v1.0", name: "v1.0", kind: "tag", remote: "", isDereference: false },
      { objectId: fakeCommitId(2), completeName: "refs/tags/v1.0^{}", name: "v1.0", kind: "tag", remote: "", isDereference: true },
    ];
    repository.refs = refs;
    const branch = await service.search(request("release"));
    expect(branch?.hits[0]?.objectId).toBe(fakeCommitId(3));
    expect(branch?.hits[0]?.matchedBy).toContain("exact");
    const tag = await service.search(request("v1.0"));
    expect(tag?.hits[0]?.objectId).toBe(fakeCommitId(2));
  });

  it("matches ref names exactly, as git does (case-sensitive)", async () => {
    const { service, repository } = setup(HISTORY);
    repository.refs = [{ objectId: fakeCommitId(3), completeName: "refs/heads/Release", name: "Release", kind: "head", remote: "", isDereference: false }];
    const response = await service.search(request("release"));
    expect(response?.hits.some((hit) => hit.matchedBy.includes("exact"))).toBe(false);
  });

  it("still applies the filters to an exact hit", async () => {
    const { service } = setup(HISTORY);
    const id = fakeCommitId(5);
    // The commit is by Bo Li, so author:ana must drop it even though its SHA was typed
    const response = await service.search(request(`${id} author:ana`));
    expect(response?.hits.map((hit) => hit.objectId)).not.toContain(id);
  });
});

describe("SearchService: semantic signal", () => {
  const SEMANTIC_HISTORY: readonly FakeCommitSpec[] = [
    { subject: "feat: add dark theme toggle", author: "Ana Silva" },
    { subject: 'Revert "feat: add quick filter bar"', author: "Bo Li" },
    { subject: "fix: sanitize commit messages before rendering them", body: "A crafted message could inject markup (XSS).", author: "Dana Cruz" },
    { subject: "perf: cache the graph layout between pages", author: "Chen Wei" },
  ];

  it("finds a commit that says the same thing in other words", async () => {
    const { service } = setup(SEMANTIC_HISTORY);
    // No word of the query appears in the commit, so only meaning can reach it
    expect(await subjectsOf(service, request("undo previous work"))).toEqual([]);
    const response = await service.search(request("undo last change", { semantic: true }));
    expect(response?.hits[0]?.subject).toBe('Revert "feat: add quick filter bar"');
    expect(response?.hits[0]?.matchedBy).toEqual(["semantic"]);
    expect(response?.hits[0]?.signals.semantic?.score).toBeGreaterThan(0.2);
  });

  it("builds no vectors until semantic search is asked for", async () => {
    const { service } = setup(SEMANTIC_HISTORY);
    const lexicalOnly = await service.search(request("theme"));
    expect(lexicalOnly?.status.semanticModelId).toBeUndefined();
    expect(lexicalOnly?.status.semanticCoverage).toBe(0);
    const hybrid = await service.search(request("theme", { semantic: true }));
    expect(hybrid?.status.semanticModelId).toBe("local:hash-concept-v1");
    expect(hybrid?.status.semanticCoverage).toBe(1);
  });

  it("adds semantic hits to lexical ones instead of replacing them (a union)", async () => {
    const { service } = setup(SEMANTIC_HISTORY);
    const response = await service.search(request("faster layout", { semantic: true }));
    const hit = response?.hits.find((candidate) => candidate.subject.startsWith("perf:"));
    // "layout" is a shared word (lexical) and "faster" shares the performance concept (semantic)
    expect(hit?.matchedBy).toEqual(expect.arrayContaining(["lexical", "semantic"]));
  });

  it("applies the operators to the semantic signal too", async () => {
    const { service } = setup(SEMANTIC_HISTORY);
    const response = await service.search(request("undo previous work author:ana", { semantic: true }));
    // The revert is Bo Li's: filtered out of the semantic candidates, not just the keyword ones
    expect(response?.hits.map((hit) => hit.subject)).not.toContain('Revert "feat: add quick filter bar"');
  });

  it("applies exclusions to the semantic signal too", async () => {
    const { service } = setup(SEMANTIC_HISTORY);
    const response = await service.search(request("undo previous work -filter", { semantic: true }));
    expect(response?.hits.map((hit) => hit.subject)).not.toContain('Revert "feat: add quick filter bar"');
  });

  it("applies a quoted phrase to the semantic signal too", async () => {
    const { service } = setup(SEMANTIC_HISTORY);
    const response = await service.search(request('"quick filter" undo', { semantic: true }));
    expect(response?.hits.map((hit) => hit.subject)).toEqual(['Revert "feat: add quick filter bar"']);
    const none = await service.search(request('"slow filter" undo', { semantic: true }));
    expect(none?.hits).toEqual([]);
  });

  it("uses the injected provider and its own noise floor", async () => {
    const calls: string[][] = [];
    const provider: EmbeddingProvider = {
      id: "test:one-hot",
      dimensions: 2,
      maxInputChars: 1000,
      leavesDevice: false,
      minSimilarity: 0.9,
      embed(texts) {
        calls.push([...texts]);
        // "alpha" texts point one way, everything else the other
        return Promise.resolve(texts.map((text) => (text.includes("alpha") ? new Float32Array([1, 0]) : new Float32Array([0, 1]))));
      },
    };
    const { service } = setup([{ subject: "the alpha change" }, { subject: "the beta change" }], { embeddings: provider });
    const response = await service.search(request("alpha-ish", { semantic: true }));
    // Only the commit whose vector lines up with the query clears the 0.9 floor
    expect(response?.hits.map((hit) => hit.subject)).toEqual(["the alpha change"]);
    expect(response?.status.semanticModelId).toBe("test:one-hot");
    // Documents were embedded once, then the query
    expect(calls.map((texts) => texts.length)).toEqual([2, 1]);
  });

  it("keeps lexical results and reports a notice when the provider fails", async () => {
    const failing: EmbeddingProvider = {
      id: "test:failing",
      dimensions: 4,
      maxInputChars: 1000,
      leavesDevice: false,
      minSimilarity: 0.1,
      embed: () => Promise.reject(new Error("model not loaded")),
    };
    const { service } = setup(HISTORY, { embeddings: failing });
    const response = await service.search(request("retry", { semantic: true }));
    expect(response?.notices).toContainEqual({ kind: "semantic-unavailable" });
    expect(response?.hits.length).toBeGreaterThan(0);
    expect(response?.hits.every((hit) => !hit.matchedBy.includes("semantic"))).toBe(true);
  });

  it("embeds only the commits added since the last semantic search", async () => {
    const bus = new RepoChangedBus();
    const embedded: number[] = [];
    const base = new HashingEmbeddingProvider();
    const provider: EmbeddingProvider = {
      id: base.id,
      dimensions: base.dimensions,
      maxInputChars: base.maxInputChars,
      leavesDevice: false,
      minSimilarity: base.minSimilarity,
      embed(texts, signal) {
        embedded.push(texts.length);
        return base.embed(texts, signal);
      },
    };
    const { service, repository } = setup(SEMANTIC_HISTORY, { bus, embeddings: provider });
    await service.search(request("theme", { semantic: true }));
    repository.pushCommit({ subject: "feat: add a new thing" });
    bus.notify("/repo", "operation");
    await service.search(request("theme", { semantic: true }));
    // 4 documents + the query, then 1 new document + the query
    expect(embedded).toEqual([4, 1, 1, 1]);
  });
});

describe("SearchService: index lifecycle", () => {
  it("reads the history once, however many searches follow", async () => {
    const { service, repository } = setup(HISTORY);
    await service.search(request("retry"));
    await service.search(request("theme"));
    await service.search(request("readme"));
    expect(repository.readRevisionCalls).toHaveLength(1);
  });

  it("shares one build among searches that start together", async () => {
    const { service, repository } = setup(HISTORY);
    await Promise.all([service.search(request("retry")), service.search(request("theme")), service.search(request("readme"))]);
    expect(repository.readRevisionCalls).toHaveLength(1);
  });

  it("reads only the new commits after a repository change", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(HISTORY, { bus });
    await service.search(request("retry"));
    const added = repository.pushCommit({ subject: "feat: zebra stripes in the grid" });
    bus.notify("/repo", "operation");
    const response = await service.search(request("zebra"));
    expect(response?.hits.map((hit) => hit.subject)).toEqual(["feat: zebra stripes in the grid"]);
    // The second read was a `--no-walk` read of exactly the one new commit
    expect(repository.readIds[repository.readIds.length - 1]).toEqual([added.objectId]);
    expect(repository.readRevisionCalls[1]?.extraArgs).toContain("--no-walk=unsorted");
  });

  it("forgets commits that left the history", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(HISTORY, { bus });
    expect(await subjectsOf(service, request("theme"))).toEqual(["feat: add dark theme toggle"]);
    repository.removeCommit(fakeCommitId(6));
    bus.notify("/repo", "watcher");
    expect(await subjectsOf(service, request("theme"))).toEqual([]);
  });

  it("does not re-read anything after a working-tree-only change", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(HISTORY, { bus });
    await service.search(request("retry"));
    const reads = repository.readRevisionCalls.length;
    const lists = repository.revListCalls.length;
    bus.notify("/repo", "worktree");
    await service.search(request("retry"));
    expect(repository.readRevisionCalls).toHaveLength(reads);
    expect(repository.revListCalls).toHaveLength(lists);
  });

  it("does not re-read anything after a config-only change (a remote or user.email edit)", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(HISTORY, { bus });
    await service.search(request("retry"));
    const reads = repository.readRevisionCalls.length;
    const lists = repository.revListCalls.length;
    bus.notify("/repo", "config");
    await service.search(request("retry"));
    expect(repository.readRevisionCalls).toHaveLength(reads);
    expect(repository.revListCalls).toHaveLength(lists);
  });

  it("re-reads the whole window instead when a change added many commits", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(HISTORY, { bus });
    await service.search(request("retry"));
    for (let index = 0; index <= SEARCH_INCREMENTAL_MAX_MISSING; index += 1) {
      repository.pushCommit({ subject: `bulk commit ${index}` });
    }
    bus.notify("/repo", "operation");
    await service.search(request("bulk"));
    const last = repository.readRevisionCalls[repository.readRevisionCalls.length - 1];
    expect(last?.extraArgs).toEqual(["HEAD"]);
  });

  it("keeps the scopes apart", async () => {
    const { service, repository } = setup(HISTORY);
    await service.search(request("retry", { scope: "current-branch" }));
    await service.search(request("retry", { scope: "all-branches" }));
    expect(repository.readRevisionCalls.map((call) => call.extraArgs)).toEqual([["HEAD"], ["--all"]]);
  });

  it("indexes only the newest commits of a long history and says so", async () => {
    const { service } = setup(HISTORY, { indexWindow: 3 });
    const response = await service.search(request("retry"));
    expect(response?.status.indexedCommits).toBe(3);
    expect(response?.status.isWindowTruncated).toBe(true);
    expect(response?.status.windowLimit).toBe(3);
    expect(response?.notices).toContainEqual({ kind: "window-truncated" });
    // "initial commit" is the oldest, outside the window
    expect(await subjectsOf(service, request("initial"))).toEqual([]);
  });

  it("treats an unborn branch (rev-list fails) as an empty history", async () => {
    const repository = new FakeHistoryRepository();
    repository.execute = () => Promise.resolve({ kind: "failed", stdout: "", stderr: "fatal: ambiguous argument 'HEAD'", exitCode: 128 });
    // Like real git: `git log HEAD` on an unborn branch fails, so the service must not even try it
    // Regression: it used to stream the window anyway and the whole search rejected with exit code 128
    repository.readRevisions = () => {
      throw new Error("git log exited with code 128");
    };
    const service = new SearchService(repository);
    const response = await service.search(request("anything"));
    expect(response?.hits).toEqual([]);
    expect(response?.status.indexedCommits).toBe(0);
  });

  it("skips the artificial working-tree and index rows", async () => {
    const repository = new FakeHistoryRepository();
    repository.setCommits([{ subject: "real commit" }]);
    const service = new SearchService(repository);
    const response = await service.search(request("real"));
    expect(response?.status.indexedCommits).toBe(1);
  });

  it("frees the index on dispose and ignores later repository events", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(HISTORY, { bus });
    await service.search(request("retry"));
    service.dispose();
    bus.notify("/repo", "operation");
    expect(repository.readRevisionCalls).toHaveLength(1);
  });
});

describe("SearchService: request handling", () => {
  it("answers an empty query without touching git", async () => {
    const { service, repository } = setup(HISTORY);
    const response = await service.search(request("   "));
    expect(response?.hits).toEqual([]);
    expect(repository.executedCommands).toHaveLength(0);
    expect(repository.readRevisionCalls).toHaveLength(0);
  });

  it("returns at most `limit` hits but reports the whole pool", async () => {
    const specs = Array.from({ length: 30 }, (_, index) => ({ subject: `retry attempt ${index}` }));
    const { service } = setup(specs);
    const response = await service.search(request("retry", { limit: 5 }));
    expect(response?.hits).toHaveLength(5);
    expect(response?.poolSize).toBe(30);
  });

  it("never proposes more candidates per signal than the fixed pool", async () => {
    // 300 commits match; each signal only ever proposes SEARCH_CANDIDATE_LIMIT of them
    const specs = Array.from({ length: SEARCH_CANDIDATE_LIMIT + 100 }, (_, index) => ({ subject: `retry attempt ${index}` }));
    const { service } = setup(specs);
    const response = await service.search(request("retry", { limit: SEARCH_MAX_RESULTS }));
    expect(response?.poolSize).toBe(SEARCH_CANDIDATE_LIMIT);
  });

  it("clamps the limit to the named maximum", async () => {
    const specs = Array.from({ length: SEARCH_MAX_RESULTS + 40 }, (_, index) => ({ subject: `retry attempt ${index}` }));
    const { service } = setup(specs);
    const response = await service.search(request("retry", { limit: 10_000 }));
    expect(response?.hits.length).toBeLessThanOrEqual(SEARCH_MAX_RESULTS);
    const zero = await service.search(request("retry", { limit: 0 }));
    expect(zero?.hits).toHaveLength(1);
  });

  it("resolves undefined for a search that a newer one superseded (latest request wins)", async () => {
    const { service } = setup(HISTORY);
    const first = new AbortController();
    const second = new AbortController();
    const slow = service.search(request("retry"), first.signal);
    const fast = service.search(request("theme"), second.signal);
    expect(await slow).toBeUndefined();
    expect((await fast)?.hits.map((hit) => hit.subject)).toEqual(["feat: add dark theme toggle"]);
  });

  it("rejects when its own signal aborts while the index is being built", async () => {
    const { service } = setup(HISTORY);
    const controller = new AbortController();
    const pending = service.search(request("retry"), controller.signal);
    controller.abort(new Error("cancelled by the user"));
    await expect(pending).rejects.toThrow("cancelled by the user");
    // The build went on without it: the next search needs no new read
    const again = await service.search(request("retry"));
    expect(again?.hits.length).toBeGreaterThan(0);
  });

  it("never fires the repository-changed bus (search is read-only)", async () => {
    const bus = new RepoChangedBus();
    const events: string[] = [];
    bus.onChanged((event) => events.push(event.reason));
    const { service, repository } = setup(HISTORY, { bus });
    await service.search(request("retry", { semantic: true }));
    await service.search(request("author:ana"));
    expect(events).toEqual([]);
    // And every command it ran was a read
    expect(repository.executedCommands.every((command) => !command.changesRepoState && !command.accessesRemote)).toBe(true);
  });
});

describe("SearchService.releaseIndex", () => {
  it("drops the index but keeps the service usable: the next search rebuilds it and returns the same hits", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(HISTORY, { bus });
    const before = await subjectsOf(service, request("theme"));
    expect(before.length).toBeGreaterThan(0);
    const reads = repository.readRevisionCalls.length;
    service.releaseIndex();
    const after = await subjectsOf(service, request("theme"));
    expect(after).toEqual(before);
    // The index had to be built again: the history was read again
    expect(repository.readRevisionCalls.length).toBeGreaterThan(reads);
  });

  it("keeps listening to the bus (unlike dispose): a later history change still brings new commits in", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(HISTORY, { bus });
    await service.search(request("retry"));
    service.releaseIndex();
    repository.pushCommit({ subject: "feat: zebra stripes in the grid" });
    bus.notify("/repo", "operation");
    expect(await subjectsOf(service, request("zebra"))).toEqual(["feat: zebra stripes in the grid"]);
  });

  it("can be called before anything was built, and twice", async () => {
    const { service } = setup(HISTORY);
    service.releaseIndex();
    service.releaseIndex();
    expect((await subjectsOf(service, request("retry"))).length).toBeGreaterThan(0);
  });
});

describe("SearchService: compaction of an index full of holes", () => {
  /** `count` commits, each with a distinct word, newest first. */
  const wordsHistory = (count: number): FakeCommitSpec[] => Array.from({ length: count }, (_, index) => ({ subject: `feat: ${["alpha", "bravo", "charlie", "delta", "echo"][index % 5]} change number${index}`, author: "Ana Silva", time: 1_700_000_000 + count - index }));
  type Inspectable = { indexes: Map<string, { docs: unknown[]; ordinalById: Map<string, number> }> };
  const indexOf = (service: SearchService): { docs: unknown[]; ordinalById: Map<string, number> } | undefined => (service as unknown as Inspectable).indexes.get("current-branch");

  it("renumbers the live documents when more than a quarter of the ordinals are holes, and the same queries return the same hits", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(wordsHistory(20), { bus });
    const before = await service.search(request("alpha"));
    expect(indexOf(service)?.docs).toHaveLength(20);
    // A rebase drops 8 of 20 commits (40%)
    for (let number = 2; number <= 16; number += 2) {
      repository.removeCommit(fakeCommitId(number));
    }
    bus.notify("/repo", "watcher");
    const after = await service.search(request("alpha"));
    const index = indexOf(service);
    // No holes left: the array holds exactly the live documents
    expect(index?.docs).toHaveLength(12);
    expect(index?.docs.every((doc) => doc !== undefined)).toBe(true);
    expect(index?.ordinalById.size).toBe(12);
    // The hits that survived are the very same ones, in the same order
    const survivors = (before?.hits ?? []).filter((hit) => (after?.hits ?? []).some((candidate) => candidate.objectId === hit.objectId));
    expect((after?.hits ?? []).map((hit) => hit.objectId)).toEqual(survivors.map((hit) => hit.objectId));
    expect((after?.hits ?? []).length).toBeGreaterThan(0);
  });

  it("returns identical results before and after compaction for every query it is asked", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(wordsHistory(20), { bus });
    await service.search(request("alpha"));
    for (let number = 2; number <= 16; number += 2) {
      repository.removeCommit(fakeCommitId(number));
    }
    // Compaction happens on this refresh; compare with a service that never saw the removed commits at all
    bus.notify("/repo", "watcher");
    const compacted = await service.search(request("change delta"));
    const fresh = setup(wordsHistory(20).filter((_, index) => !(20 - index >= 2 && 20 - index <= 16 && (20 - index) % 2 === 0)));
    const reference = await fresh.service.search(request("change delta"));
    expect((compacted?.hits ?? []).map((hit) => hit.subject)).toEqual((reference?.hits ?? []).map((hit) => hit.subject));
  });

  it("does not compact below the ratio", async () => {
    const bus = new RepoChangedBus();
    const { service, repository } = setup(wordsHistory(20), { bus });
    await service.search(request("alpha"));
    // 4 of 20 (20%): below a quarter
    for (const number of [3, 7, 11, 15]) {
      repository.removeCommit(fakeCommitId(number));
    }
    bus.notify("/repo", "watcher");
    await service.search(request("alpha"));
    expect(indexOf(service)?.docs).toHaveLength(20);
  });

  it("keeps the vectors of the survivors on their new ordinals (the semantic hit is still found)", async () => {
    const bus = new RepoChangedBus();
    // The revert is the OLDEST commit, so every commit removed before it shifts its ordinal
    const specs: FakeCommitSpec[] = [...Array.from({ length: 11 }, (_, index) => ({ subject: `chore: bump dependency number${index}`, author: "Ana Silva" })), { subject: 'Revert "feat: add quick filter bar"', author: "Bo Li" }];
    const { service, repository } = setup(specs, { bus });
    const before = await service.search(request("undo last change", { semantic: true }));
    const revert = (response: typeof before): { score: number } | undefined => response?.hits.find((hit) => hit.subject === 'Revert "feat: add quick filter bar"')?.signals.semantic;
    const scoreBefore = revert(before)?.score;
    expect(scoreBefore).toBeGreaterThan(0);
    // Five of the twelve (the newest ones) leave the history: 41% holes
    for (const number of [12, 11, 10, 9, 8]) {
      repository.removeCommit(fakeCommitId(number));
    }
    bus.notify("/repo", "watcher");
    const after = await service.search(request("undo last change", { semantic: true }));
    expect(indexOf(service)?.docs).toHaveLength(7);
    // Its vector moved from ordinal 11 to ordinal 6 with it: the semantic signal still reaches the commit, with the very same score
    expect(revert(after)?.score).toBe(scoreBefore);
  });
});

describe("SearchService: the index build yields to the event loop", () => {
  it("lets a timer queued at the start run before a 5,000-document build ends", async () => {
    const specs: FakeCommitSpec[] = Array.from({ length: 5000 }, (_, index) => ({ subject: `feat: change number ${index} touching module${index % 50}`, author: "Ana Silva", time: 1_700_000_000 + 5000 - index }));
    const { service } = setup(specs);
    let timerRanAt = -1;
    let buildEndedAt = -1;
    let tick = 0;
    const search = service.search(request("module7")).then(() => {
      buildEndedAt = tick;
    });
    setTimeout(() => {
      timerRanAt = tick;
    }, 0);
    // A heartbeat that counts event-loop turns: a build that never yields finishes within one turn
    const heartbeat = setInterval(() => {
      tick += 1;
    }, 1);
    await search;
    clearInterval(heartbeat);
    expect(timerRanAt).toBeGreaterThanOrEqual(0);
    expect(timerRanAt).toBeLessThanOrEqual(buildEndedAt);
  });

  it("a search aborted during the build leaves a complete index for the next one", async () => {
    const specs: FakeCommitSpec[] = Array.from({ length: 1500 }, (_, index) => ({ subject: `feat: change ${index} in module${index % 10}`, author: "Ana Silva", time: 1_700_000_000 + 1500 - index }));
    const { service, repository } = setup(specs);
    const controller = new AbortController();
    const first = service.search(request("module3"), controller.signal).catch(() => "aborted");
    controller.abort();
    expect(await first).toBe("aborted");
    // The shared build kept going; the next search gets a complete index without reading the history again
    const second = await service.search(request("module3"));
    expect((second?.hits ?? []).length).toBeGreaterThan(0);
    expect(second?.status.indexedCommits).toBe(1500);
    expect(repository.readRevisionCalls.length).toBe(1);
  });
});
