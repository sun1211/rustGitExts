/**
 * Contract suite of the `EmbeddingProvider` interface (convention §12): every provider, the built-in
 * one and any adapter an app injects, must pass it.
 */
import { describe, expect, it } from "vitest";
import type { EmbeddingProvider } from "../../src/interfaces/embedding-provider.js";
import { dot } from "../../src/features/search/vector.js";

export function runEmbeddingProviderContract(name: string, create: () => EmbeddingProvider): void {
  describe(`EmbeddingProvider contract: ${name}`, () => {
    it("returns one vector per text, in order, each of the declared dimension", async () => {
      const provider = create();
      const vectors = await provider.embed(["fix the crash", "add retry logic", "docs: typo"]);
      expect(vectors).toHaveLength(3);
      for (const vector of vectors) {
        expect(vector).toHaveLength(provider.dimensions);
      }
    });

    it("returns unit-length vectors for text with words", async () => {
      const provider = create();
      const [vector] = await provider.embed(["add retry logic"]);
      expect(vector).toBeDefined();
      expect(dot(vector ?? new Float32Array(), vector ?? new Float32Array())).toBeCloseTo(1, 4);
    });

    it("returns the same vector for the same text", async () => {
      const provider = create();
      const [a] = await provider.embed(["retry logic"]);
      const [b] = await provider.embed(["retry logic"]);
      expect(Array.from(a ?? [])).toEqual(Array.from(b ?? []));
    });

    it("returns an empty list for no texts", async () => {
      expect(await create().embed([])).toEqual([]);
    });

    it("rejects with the abort reason when the signal is already aborted", async () => {
      const controller = new AbortController();
      controller.abort(new Error("stop"));
      await expect(create().embed(["x"], controller.signal)).rejects.toThrow("stop");
    });

    it("declares sane metadata", () => {
      const provider = create();
      expect(provider.id.length).toBeGreaterThan(0);
      expect(provider.dimensions).toBeGreaterThan(0);
      expect(provider.maxInputChars).toBeGreaterThan(0);
      expect(provider.minSimilarity).toBeGreaterThanOrEqual(-1);
      expect(provider.minSimilarity).toBeLessThanOrEqual(1);
      expect(typeof provider.leavesDevice).toBe("boolean");
    });
  });
}
