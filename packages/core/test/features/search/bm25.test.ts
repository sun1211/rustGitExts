import { describe, expect, it } from "vitest";
import { Bm25Index } from "../../../src/features/search/bm25.js";
import { SEARCH_PREFIX_EXPANSION_LIMIT } from "../../../src/features/search/limits.js";

const always = (): boolean => true;
const byOrdinal = (ordinal: number): string => String(ordinal).padStart(4, "0");

function freq(...terms: string[]): Map<string, number> {
  const map = new Map<string, number>();
  for (const term of terms) {
    map.set(term, (map.get(term) ?? 0) + 1);
  }
  return map;
}

function build(docs: readonly (readonly string[])[]): Bm25Index {
  const index = new Bm25Index();
  docs.forEach((terms, ordinal) => index.add(ordinal, freq(...terms)));
  return index;
}

describe("Bm25Index", () => {
  it("ORs the query terms: a document with only one of them is still a candidate", () => {
    const index = build([["retry", "logic"], ["retry"], ["unrelated"]]);
    const hits = index.search(
      [
        { term: "retry", weight: 1 },
        { term: "logic", weight: 1 },
      ],
      10,
      always,
      byOrdinal,
    );
    expect(hits.map((hit) => hit.ordinal)).toEqual([0, 1]);
  });

  it("ranks the document matching more (and rarer) terms first", () => {
    const index = build([["common", "rare"], ["common"], ["common"], ["common"]]);
    const hits = index.search(
      [
        { term: "common", weight: 1 },
        { term: "rare", weight: 1 },
      ],
      10,
      always,
      byOrdinal,
    );
    expect(hits[0]?.ordinal).toBe(0);
  });

  it("scores a repeated term higher but with diminishing returns (saturation)", () => {
    const index = build([["a"], ["a", "a"], ["a", "a", "a", "a", "a", "a", "a", "a"], ["b"]]);
    const hits = index.search([{ term: "a", weight: 1 }], 10, always, byOrdinal);
    const score = (ordinal: number): number => hits.find((hit) => hit.ordinal === ordinal)?.score ?? 0;
    expect(score(1)).toBeGreaterThan(score(0));
    // Eight repeats are worth less than eight times one occurrence
    expect(score(2)).toBeLessThan(score(0) * 8);
  });

  it("prefers the shorter document for the same term count (length normalisation)", () => {
    const index = build([["x", "filler", "filler", "filler", "filler", "filler"], ["x"], ["y"]]);
    const hits = index.search([{ term: "x", weight: 1 }], 10, always, byOrdinal);
    expect(hits.map((hit) => hit.ordinal)).toEqual([1, 0]);
  });

  it("scales a term's contribution by its weight", () => {
    const index = build([["alpha"], ["beta"], ["other"]]);
    const hits = index.search(
      [
        { term: "alpha", weight: 0.4 },
        { term: "beta", weight: 1 },
      ],
      10,
      always,
      byOrdinal,
    );
    expect(hits.map((hit) => hit.ordinal)).toEqual([1, 0]);
  });

  it("applies the acceptor before ranking, so rejected documents never take a slot", () => {
    const index = build([["a"], ["a"], ["a"], ["a"]]);
    const hits = index.search([{ term: "a", weight: 1 }], 2, (ordinal) => ordinal >= 2, byOrdinal);
    expect(hits.map((hit) => hit.ordinal)).toEqual([2, 3]);
  });

  it("breaks score ties with the caller's key, the same way every run", () => {
    const index = build([["a"], ["a"], ["a"]]);
    const reverse = (ordinal: number): string => String(9 - ordinal);
    const hits = index.search([{ term: "a", weight: 1 }], 10, always, reverse);
    expect(hits.map((hit) => hit.ordinal)).toEqual([2, 1, 0]);
  });

  it("stops at the limit", () => {
    const index = build([["a"], ["a"], ["a"]]);
    expect(index.search([{ term: "a", weight: 1 }], 2, always, byOrdinal)).toHaveLength(2);
  });

  it("returns nothing for an empty index, empty query or unknown term", () => {
    expect(new Bm25Index().search([{ term: "a", weight: 1 }], 5, always, byOrdinal)).toEqual([]);
    expect(build([["a"]]).search([], 5, always, byOrdinal)).toEqual([]);
    expect(build([["a"]]).search([{ term: "zzz", weight: 1 }], 5, always, byOrdinal)).toEqual([]);
  });

  it("forgets a removed document, including its words", () => {
    const index = build([["only"], ["other"]]);
    index.remove(0);
    expect(index.size).toBe(1);
    expect(index.documentFrequency("only")).toBe(0);
    expect(index.search([{ term: "only", weight: 1 }], 5, always, byOrdinal)).toEqual([]);
    // A dead word must also vanish from prefix expansion
    expect(index.expandPrefix("onl")).toEqual([]);
  });

  it("replaces a document that is added again under the same ordinal", () => {
    const index = build([["old"]]);
    index.add(0, freq("new"));
    expect(index.documentFrequency("old")).toBe(0);
    expect(index.documentFrequency("new")).toBe(1);
    expect(index.size).toBe(1);
  });

  it("removing an unknown ordinal is harmless", () => {
    const index = build([["a"]]);
    index.remove(42);
    expect(index.size).toBe(1);
  });
});

describe("Bm25Index.expandPrefix", () => {
  it("expands a prefix to the longer words that start with it, most common first", () => {
    const index = build([["retry"], ["retry"], ["retries"], ["retrying"], ["return"]]);
    expect(index.expandPrefix("retr")).toEqual(["retry", "retries", "retrying"]);
  });

  it("does not expand a prefix that is too short", () => {
    // `the` must not pull in `theme` and `them`: three letters are too common to say what was meant
    const index = build([["retry"], ["theme"], ["them"]]);
    expect(index.expandPrefix("re")).toEqual([]);
    expect(index.expandPrefix("the")).toEqual([]);
    expect(index.expandPrefix("retr")).toEqual(["retry"]);
  });

  it("does not include the prefix itself", () => {
    const index = build([["retry"]]);
    expect(index.expandPrefix("retry")).toEqual([]);
  });

  it("caps the expansion", () => {
    const words = Array.from({ length: SEARCH_PREFIX_EXPANSION_LIMIT + 20 }, (_, index) => [`prefix${index}`]);
    expect(build(words).expandPrefix("prefix")).toHaveLength(SEARCH_PREFIX_EXPANSION_LIMIT);
  });
});
