import { describe, expect, it } from "vitest";
import { parseSearchQuery } from "../../../src/features/search/query-parser.js";
import { SEARCH_MAX_QUERY_LENGTH, SEARCH_MAX_QUERY_TERMS } from "../../../src/features/search/limits.js";

describe("parseSearchQuery", () => {
  it("splits plain text into words", () => {
    const parsed = parseSearchQuery("retry  logic");
    expect(parsed.words).toEqual(["retry", "logic"]);
    expect(parsed.phrases).toEqual([]);
    expect(parsed.hasNoText).toBe(false);
    expect(parsed.hasFilters).toBe(false);
  });

  it("keeps the letter case of words as typed (the match-case check needs it)", () => {
    expect(parseSearchQuery("FixCrash").words).toEqual(["FixCrash"]);
  });

  it("reads a quoted run as one phrase", () => {
    const parsed = parseSearchQuery('"exponential backoff" retry');
    expect(parsed.phrases).toEqual(["exponential backoff"]);
    expect(parsed.words).toEqual(["retry"]);
  });

  it("treats an unterminated quote as a phrase up to the end", () => {
    expect(parseSearchQuery('retry "half open').phrases).toEqual(["half open"]);
  });

  it("reads -word and -\"phrase\" as exclusions", () => {
    const parsed = parseSearchQuery('retry -wip -"do not merge"');
    expect(parsed.words).toEqual(["retry"]);
    expect(parsed.exclusions).toEqual(["wip", "do not merge"]);
  });

  it("does not treat a hyphen inside a word, or a lone dash, as an exclusion", () => {
    // `re-add` is one word, and "a - b" is not "exclude b"
    expect(parseSearchQuery("re-add").words).toEqual(["re-add"]);
    expect(parseSearchQuery("a - b").words).toEqual(["a", "-", "b"]);
  });

  it("reads author, committer and path operators, quoted values included", () => {
    const parsed = parseSearchQuery('author:ana committer:"Bo Li" path:src/net');
    expect(parsed.filters.authors).toEqual(["ana"]);
    expect(parsed.filters.committers).toEqual(["Bo Li"]);
    expect(parsed.filters.paths).toEqual(["src/net"]);
    expect(parsed.hasFilters).toBe(true);
    expect(parsed.hasNoText).toBe(true);
  });

  it("treats unknown or space-separated 'key:' text as ordinary words", () => {
    // "fix: crash" is a commit-message style, not an operator
    expect(parseSearchQuery("fix: crash").words).toEqual(["fix:", "crash"]);
    expect(parseSearchQuery("feat:parser").words).toEqual(["feat:parser"]);
  });

  it("reads since/after and until/before as inclusive days", () => {
    const parsed = parseSearchQuery("since:2026-01-10 until:2026-01-12");
    const start = Math.floor(new Date(2026, 0, 10).getTime() / 1000);
    const end = Math.floor(new Date(2026, 0, 12).getTime() / 1000) + 86_399;
    expect(parsed.filters.sinceUnix).toBe(start);
    expect(parsed.filters.untilUnix).toBe(end);
    expect(parseSearchQuery("after:2026-01-10").filters.sinceUnix).toBe(start);
    expect(parseSearchQuery("before:2026-01-12").filters.untilUnix).toBe(end);
  });

  it("drops an invalid or impossible date with a notice", () => {
    const parsed = parseSearchQuery("retry since:yesterday until:2026-02-31");
    expect(parsed.filters.sinceUnix).toBeUndefined();
    expect(parsed.filters.untilUnix).toBeUndefined();
    expect(parsed.notices).toEqual([
      { kind: "invalid-date", detail: "since:yesterday" },
      { kind: "invalid-date", detail: "until:2026-02-31" },
    ]);
  });

  it("drops a path that leaves the repository with a notice", () => {
    for (const bad of ["../secret", "/etc/passwd", "C:\\Windows", "a/../../b"]) {
      const parsed = parseSearchQuery(`retry path:${bad}`);
      expect(parsed.filters.paths).toEqual([]);
      expect(parsed.notices).toEqual([{ kind: "invalid-path", detail: bad }]);
    }
  });

  it("notes a query of only exclusions and returns nothing to search for", () => {
    const parsed = parseSearchQuery("-wip -fixup");
    expect(parsed.hasNoText).toBe(true);
    expect(parsed.hasFilters).toBe(false);
    expect(parsed.notices).toEqual([{ kind: "exclusions-only" }]);
  });

  it("does not warn about exclusions when an operator gives the query something to do", () => {
    expect(parseSearchQuery("author:ana -wip").notices).toEqual([]);
  });

  it("cuts an over-long query and says so", () => {
    const parsed = parseSearchQuery("a".repeat(SEARCH_MAX_QUERY_LENGTH + 50));
    expect(parsed.words[0]?.length).toBe(SEARCH_MAX_QUERY_LENGTH);
    expect(parsed.notices).toEqual([{ kind: "query-truncated" }]);
  });

  it("keeps the first words when there are more than the limit, and says so", () => {
    const text = Array.from({ length: SEARCH_MAX_QUERY_TERMS + 5 }, (_, index) => `w${index}`).join(" ");
    const parsed = parseSearchQuery(text);
    expect(parsed.words).toHaveLength(SEARCH_MAX_QUERY_TERMS);
    expect(parsed.words[0]).toBe("w0");
    expect(parsed.notices).toEqual([{ kind: "terms-dropped" }]);
  });

  it("returns an empty parse for blank text", () => {
    const parsed = parseSearchQuery("   ");
    expect(parsed.hasNoText).toBe(true);
    expect(parsed.hasFilters).toBe(false);
    expect(parsed.notices).toEqual([]);
  });
});
