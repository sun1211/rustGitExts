import { describe, expect, it } from "vitest";
import { VectorIndex, dot, normalize } from "../../../src/features/search/vector.js";

const always = (): boolean => true;
const byOrdinal = (ordinal: number): string => String(ordinal).padStart(4, "0");

describe("normalize and dot", () => {
  it("scales a vector to unit length", () => {
    const vector = normalize(new Float32Array([3, 4]));
    expect(dot(vector, vector)).toBeCloseTo(1, 6);
  });

  it("leaves an all-zero vector zero (it matches nothing)", () => {
    expect(Array.from(normalize(new Float32Array(3)))).toEqual([0, 0, 0]);
  });
});

describe("VectorIndex", () => {
  function index(): VectorIndex {
    const vectors = new VectorIndex(2);
    vectors.set(0, normalize(new Float32Array([1, 0])));
    vectors.set(1, normalize(new Float32Array([1, 1])));
    vectors.set(2, normalize(new Float32Array([0, 1])));
    return vectors;
  }

  it("returns the most similar vectors first", () => {
    const hits = index().nearest(normalize(new Float32Array([1, 0])), 10, 0, always, byOrdinal);
    expect(hits.map((hit) => hit.ordinal)).toEqual([0, 1, 2]);
    expect(hits[0]?.score).toBeCloseTo(1, 6);
  });

  it("drops candidates under the similarity floor", () => {
    const hits = index().nearest(normalize(new Float32Array([1, 0])), 10, 0.5, always, byOrdinal);
    expect(hits.map((hit) => hit.ordinal)).toEqual([0, 1]);
  });

  it("applies the acceptor before ranking", () => {
    const hits = index().nearest(normalize(new Float32Array([1, 0])), 1, 0, (ordinal) => ordinal !== 0, byOrdinal);
    expect(hits.map((hit) => hit.ordinal)).toEqual([1]);
  });

  it("breaks equal scores by the caller's key", () => {
    const vectors = new VectorIndex(1);
    vectors.set(0, new Float32Array([1]));
    vectors.set(1, new Float32Array([1]));
    const hits = vectors.nearest(new Float32Array([1]), 10, 0, always, (ordinal) => String(9 - ordinal));
    expect(hits.map((hit) => hit.ordinal)).toEqual([1, 0]);
  });

  it("refuses a vector of the wrong dimension", () => {
    expect(() => new VectorIndex(2).set(0, new Float32Array(3))).toThrow(RangeError);
  });

  it("returns nothing for a query of the wrong dimension (a provider was swapped)", () => {
    expect(index().nearest(new Float32Array(5), 10, 0, always, byOrdinal)).toEqual([]);
  });

  it("forgets removed vectors", () => {
    const vectors = index();
    vectors.remove(0);
    expect(vectors.has(0)).toBe(false);
    expect(vectors.size).toBe(2);
  });
});
