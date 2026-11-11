import { describe, expect, it } from "vitest";
import { countTerms, splitIdentifierParts, tokenize, uniqueTerms } from "../../../src/features/search/tokenizer.js";

describe("tokenize", () => {
  it("lower-cases words and splits on punctuation and paths", () => {
    expect(tokenize("Fix the Crash in src/app/main.ts!")).toEqual(["fix", "the", "crash", "in", "src", "app", "main", "ts"]);
  });

  it("keeps a compound identifier and also yields its camelCase parts", () => {
    // `retryPolicy` must be findable as written AND by either half
    expect(tokenize("retryPolicy")).toEqual(["retrypolicy", "retry", "policy"]);
  });

  it("splits an acronym followed by a word at the last capital", () => {
    expect(tokenize("HTTPServer")).toEqual(["httpserver", "http", "server"]);
  });

  it("keeps snake_case and kebab-case compounds and their parts", () => {
    expect(tokenize("retry_policy")).toEqual(["retry_policy", "retry", "policy"]);
    expect(tokenize("cherry-pick")).toEqual(["cherry-pick", "cherry", "pick"]);
  });

  it("keeps an issue key whole and also yields its two halves", () => {
    expect(tokenize("GX-1234")).toEqual(["gx-1234", "gx", "1234"]);
  });

  it("keeps a hash fragment whole even when it has a camel-case looking boundary", () => {
    // `a1B2c3d` must not be cut into `a1|B2c3d`: it is a SHA prefix
    expect(tokenize("a1B2c3d4")).toEqual(["a1b2c3d4"]);
    expect(splitIdentifierParts("deadbeef")).toEqual([]);
  });

  it("drops dashes and underscores at the edges of a word", () => {
    // `--force` is the word "force", not a token that starts with dashes
    expect(tokenize("use --force and _private_")).toEqual(["use", "force", "and", "private"]);
  });

  it("cuts CJK text into characters and neighbouring pairs, and keeps Latin runs whole", () => {
    // 検索機能 → each character plus each pair, so "検索" and "機能" both match
    const terms = tokenize("検索機能");
    expect(terms).toEqual(expect.arrayContaining(["検", "索", "機", "能", "検索", "索機", "機能"]));
    expect(tokenize("add検索")).toEqual(expect.arrayContaining(["add", "検", "索", "検索"]));
  });

  it("keeps accented letters", () => {
    expect(tokenize("Réparer le bogue")).toEqual(["réparer", "le", "bogue"]);
  });

  it("returns nothing for text without words", () => {
    expect(tokenize("  ... !!! ")).toEqual([]);
    expect(tokenize("")).toEqual([]);
  });
});

describe("term helpers", () => {
  it("uniqueTerms keeps first-seen order", () => {
    expect(uniqueTerms("retry retry policy retry")).toEqual(["retry", "policy"]);
  });

  it("countTerms counts repeats (the term frequency)", () => {
    expect(countTerms(["a", "b", "a"])).toEqual(
      new Map([
        ["a", 2],
        ["b", 1],
      ]),
    );
  });
});
