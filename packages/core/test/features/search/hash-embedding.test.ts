import { describe, expect, it } from "vitest";
import { conceptsOf } from "../../../src/features/search/commit-concepts.js";
import { HASH_EMBEDDING_DIMENSIONS, HASH_EMBEDDING_MODEL_ID, HashingEmbeddingProvider, embedText } from "../../../src/features/search/hash-embedding.js";
import { dot } from "../../../src/features/search/vector.js";
import { runEmbeddingProviderContract } from "../../support/embedding-provider.contract.js";

function similarity(a: string, b: string): number {
  return dot(embedText(a), embedText(b));
}

runEmbeddingProviderContract("HashingEmbeddingProvider", () => new HashingEmbeddingProvider());

describe("embedText", () => {
  it("is deterministic", () => {
    expect(Array.from(embedText("fix the crash"))).toEqual(Array.from(embedText("fix the crash")));
  });

  it("returns a unit vector of the declared size", () => {
    const vector = embedText("add retry logic");
    expect(vector).toHaveLength(HASH_EMBEDDING_DIMENSIONS);
    expect(dot(vector, vector)).toBeCloseTo(1, 5);
  });

  it("returns a zero vector for text without words (it matches nothing)", () => {
    expect(Array.from(embedText("!!!")).every((value) => value === 0)).toBe(true);
  });

  it("scores identical text as 1", () => {
    expect(similarity("fix the crash", "fix the crash")).toBeCloseTo(1, 5);
  });

  it("relates words of the same concept that share no letters", () => {
    // `undo` and `revert` are both "revert"; `vulnerability` and `xss` are both "security"
    expect(similarity("undo", "revert")).toBeGreaterThan(0.5);
    expect(similarity("security vulnerability", "sanitize messages against xss")).toBeGreaterThan(0.2);
  });

  it("relates inflections of one word through trigrams and the concept lexicon", () => {
    expect(similarity("retries", "retry")).toBeGreaterThan(0.3);
    expect(similarity("fixing", "fixed")).toBeGreaterThan(0.5);
  });

  it("keeps unrelated texts far apart", () => {
    expect(similarity("add french translation", "avoid a race between status refresh and commit")).toBeLessThan(0.2);
  });

  it("is case-insensitive", () => {
    expect(similarity("RETRY", "retry")).toBeCloseTo(1, 5);
  });

  it("does not let a hash fragment contribute trigram noise", () => {
    // Two different SHAs must not look alike just because both are 40 hex characters
    expect(similarity("1f2e3d4c5b6a79881f2e3d4c5b6a79881f2e3d4c", "9a8b7c6d5e4f30219a8b7c6d5e4f30219a8b7c6d")).toBeLessThan(0.2);
  });
});

describe("conceptsOf", () => {
  it("finds a word directly and through its inflections", () => {
    expect(conceptsOf("fix")).toContain("fix");
    expect(conceptsOf("fixes")).toContain("fix");
    expect(conceptsOf("fixed")).toContain("fix");
    expect(conceptsOf("fixing")).toContain("fix");
    expect(conceptsOf("retried")).toContain("resilience");
    expect(conceptsOf("removing")).toContain("remove");
  });

  it("returns nothing for a word outside the lexicon", () => {
    expect(conceptsOf("zebra")).toEqual([]);
  });
});

describe("HashingEmbeddingProvider", () => {
  it("declares an offline model with a noise floor", () => {
    const provider = new HashingEmbeddingProvider();
    expect(provider.id).toBe(HASH_EMBEDDING_MODEL_ID);
    expect(provider.leavesDevice).toBe(false);
    expect(provider.minSimilarity).toBeGreaterThan(0);
  });

  it("cuts a text longer than maxInputChars before embedding it", async () => {
    const provider = new HashingEmbeddingProvider();
    const long = `retry ${"x ".repeat(provider.maxInputChars)} zebra`;
    const [full] = await provider.embed([long]);
    const [cut] = await provider.embed([long.slice(0, provider.maxInputChars)]);
    // The word after the cut-off must not influence the vector
    expect(Array.from(full ?? [])).toEqual(Array.from(cut ?? []));
  });
});
