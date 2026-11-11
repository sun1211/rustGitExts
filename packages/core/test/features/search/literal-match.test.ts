import { describe, expect, it } from "vitest";
import { containsLiteral, cutSnippet, findLiteralRanges, highlightRanges, mergeRanges, needlesOf } from "../../../src/features/search/literal-match.js";
import { SEARCH_SNIPPET_MAX_CHARS } from "../../../src/features/search/limits.js";

const loose = { matchCase: false, wholeWord: false } as const;
const exactCase = { matchCase: true, wholeWord: false } as const;
const word = { matchCase: false, wholeWord: true } as const;
const wordAndCase = { matchCase: true, wholeWord: true } as const;

describe("findLiteralRanges", () => {
  it("finds every occurrence, ignoring case by default", () => {
    expect(findLiteralRanges("Retry, retry, RETRY", "retry", loose)).toEqual([
      { start: 0, end: 5 },
      { start: 7, end: 12 },
      { start: 14, end: 19 },
    ]);
  });

  it("with match case only finds the exact spelling", () => {
    expect(findLiteralRanges("Retry retry", "retry", exactCase)).toEqual([{ start: 6, end: 11 }]);
    expect(containsLiteral("Retry", "retry", exactCase)).toBe(false);
  });

  it("matches inside longer words unless whole word is on", () => {
    expect(containsLiteral("retrying", "retry", loose)).toBe(true);
    expect(containsLiteral("retrying", "retry", word)).toBe(false);
  });

  it("whole word accepts punctuation and string ends as boundaries", () => {
    expect(findLiteralRanges("(retry) now", "retry", word)).toEqual([{ start: 1, end: 6 }]);
    expect(findLiteralRanges("retry", "retry", word)).toEqual([{ start: 0, end: 5 }]);
  });

  it("whole word treats underscore, digits and letters as part of a word", () => {
    // `retry_policy`, `retry2` and `retryX` contain "retry" but are other words
    for (const text of ["retry_policy", "retry2", "retryX", "xretry"]) {
      expect(containsLiteral(text, "retry", word)).toBe(false);
    }
  });

  it("combines whole word and match case", () => {
    expect(containsLiteral("Fix the Retry", "retry", wordAndCase)).toBe(false);
    expect(containsLiteral("Fix the retry", "retry", wordAndCase)).toBe(true);
  });

  it("finds overlapping occurrences", () => {
    expect(findLiteralRanges("aaa", "aa", loose)).toHaveLength(2);
  });

  it("never matches an empty needle", () => {
    expect(findLiteralRanges("abc", "", loose)).toEqual([]);
    expect(containsLiteral("abc", "", loose)).toBe(false);
  });

  it("keeps offsets right when case folding changes the text length", () => {
    // "İ".toLowerCase() is two code units; the ranges must still index the original text
    const text = "İstanbul retry";
    const ranges = findLiteralRanges(text, "retry", loose);
    expect(ranges).toEqual([{ start: 9, end: 14 }]);
    expect(text.slice(9, 14)).toBe("retry");
  });

  it("treats regex metacharacters in the needle literally", () => {
    // The needle is user input: `.*` must mean the two characters, never "anything"
    expect(containsLiteral("a.*b", ".*", loose)).toBe(true);
    expect(containsLiteral("abc", ".*", loose)).toBe(false);
    expect(containsLiteral("(a+)+$", "(a+)+$", loose)).toBe(true);
  });

  it("finishes quickly on a pathological regex-looking needle and a long text", () => {
    // Regression guard for ReDoS: matching is plain string scanning
    const start = Date.now();
    containsLiteral("a".repeat(100_000), `${"(a+)+".repeat(10)}$`, wordAndCase);
    expect(Date.now() - start).toBeLessThan(1000);
  });
});

describe("needlesOf", () => {
  it("returns the word and, for an identifier, its parts in the typed case", () => {
    expect(needlesOf("retryPolicy")).toEqual(["retryPolicy", "retry", "Policy"]);
    expect(needlesOf("plain")).toEqual(["plain"]);
  });

  it("skips single-letter parts", () => {
    expect(needlesOf("a_policy")).toEqual(["a_policy", "policy"]);
  });
});

describe("ranges", () => {
  it("merges touching and overlapping ranges", () => {
    expect(
      mergeRanges([
        { start: 5, end: 8 },
        { start: 0, end: 3 },
        { start: 2, end: 4 },
        { start: 4, end: 5 },
      ]),
    ).toEqual([{ start: 0, end: 8 }]);
  });

  it("highlightRanges unions every needle's matches", () => {
    expect(highlightRanges("retry the retryPolicy", ["retry", "Policy"], loose)).toEqual([
      { start: 0, end: 5 },
      { start: 10, end: 21 },
    ]);
  });
});

describe("cutSnippet", () => {
  it("keeps a short line whole with its ranges", () => {
    expect(cutSnippet("retry here", [{ start: 0, end: 5 }])).toEqual({ text: "retry here", ranges: [{ start: 0, end: 5 }] });
  });

  it("cuts a long line around the first match and marks both cuts with an ellipsis", () => {
    const line = `${"x".repeat(300)}retry${"y".repeat(300)}`;
    const snippet = cutSnippet(line, [{ start: 300, end: 305 }]);
    expect(snippet.text.length).toBeLessThanOrEqual(SEARCH_SNIPPET_MAX_CHARS + 2);
    expect(snippet.text.startsWith("…")).toBe(true);
    expect(snippet.text.endsWith("…")).toBe(true);
    // The range still points at the word inside the cut text
    const range = snippet.ranges[0];
    expect(range).toBeDefined();
    expect(snippet.text.slice(range?.start, range?.end)).toBe("retry");
  });

  it("does not add a leading ellipsis when the match is near the start", () => {
    const line = `retry${"y".repeat(400)}`;
    const snippet = cutSnippet(line, [{ start: 0, end: 5 }]);
    expect(snippet.text.startsWith("…")).toBe(false);
    expect(snippet.text.endsWith("…")).toBe(true);
    expect(snippet.ranges).toEqual([{ start: 0, end: 5 }]);
  });
});
