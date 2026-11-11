import { describe, expect, it } from "vitest";
import { emptySearchResponse, normalizeSearchRequest } from "../../../src/features/search/request.js";
import { SEARCH_DEFAULT_RESULTS, SEARCH_INDEX_WINDOW, SEARCH_MAX_QUERY_LENGTH, SEARCH_MAX_RESULTS } from "../../../src/features/search/limits.js";

describe("normalizeSearchRequest", () => {
  it("keeps a well-formed request as it is", () => {
    expect(normalizeSearchRequest({ query: "retry", scope: "all-branches", matchCase: true, wholeWord: true, semantic: true, limit: 10 })).toEqual({
      query: "retry",
      scope: "all-branches",
      matchCase: true,
      wholeWord: true,
      semantic: true,
      limit: 10,
    });
  });

  it("falls back to safe defaults for anything that is not an object", () => {
    for (const input of [undefined, null, 42, "retry", [], true]) {
      expect(normalizeSearchRequest(input)).toEqual({ query: "", scope: "current-branch", matchCase: false, wholeWord: false, semantic: false, limit: SEARCH_DEFAULT_RESULTS });
    }
  });

  it("coerces every field to its type: a flag is on only when it is exactly true", () => {
    const request = normalizeSearchRequest({ query: 123, scope: "everywhere", matchCase: "yes", wholeWord: 1, semantic: "true" });
    expect(request.query).toBe("");
    expect(request.scope).toBe("current-branch");
    expect(request.matchCase).toBe(false);
    expect(request.wholeWord).toBe(false);
    expect(request.semantic).toBe(false);
  });

  it("bounds the limit and ignores a limit that is not a finite number", () => {
    expect(normalizeSearchRequest({ limit: 1e9 }).limit).toBe(SEARCH_MAX_RESULTS);
    expect(normalizeSearchRequest({ limit: -5 }).limit).toBe(1);
    expect(normalizeSearchRequest({ limit: 7.9 }).limit).toBe(7);
    for (const limit of [Number.NaN, Number.POSITIVE_INFINITY, "10", undefined, null]) {
      expect(normalizeSearchRequest({ limit }).limit).toBe(SEARCH_DEFAULT_RESULTS);
    }
  });

  it("cuts a huge query but keeps one character past the limit so the parser can still report the cut", () => {
    const request = normalizeSearchRequest({ query: "a".repeat(1_000_000) });
    expect(request.query).toHaveLength(SEARCH_MAX_QUERY_LENGTH + 1);
  });

  it("drops fields it does not know", () => {
    const request = normalizeSearchRequest({ query: "x", extra: "<script>", __proto__: { polluted: true } });
    expect(Object.keys(request).sort()).toEqual(["limit", "matchCase", "query", "scope", "semantic", "wholeWord"]);
  });
});

describe("emptySearchResponse", () => {
  it("has no hits and an empty index status", () => {
    const response = emptySearchResponse();
    expect(response.hits).toEqual([]);
    expect(response.poolSize).toBe(0);
    expect(response.status).toEqual({ indexedCommits: 0, windowLimit: SEARCH_INDEX_WINDOW, isWindowTruncated: false, semanticModelId: undefined, semanticCoverage: 0 });
    expect(response.notices).toEqual([]);
  });
});
