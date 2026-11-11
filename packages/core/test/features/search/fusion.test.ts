import { describe, expect, it } from "vitest";
import { fuseSignals } from "../../../src/features/search/fusion.js";

function ranked(...ids: string[]): { id: string; score: number }[] {
  return ids.map((id, index) => ({ id, score: 10 - index }));
}

describe("fuseSignals", () => {
  it("is a union: a commit only one signal found still ranks", () => {
    const fused = fuseSignals([
      { signal: "lexical", weight: 1, ranked: ranked("a", "b") },
      { signal: "semantic", weight: 1, ranked: ranked("c") },
    ]);
    expect(fused.map((item) => item.id).sort()).toEqual(["a", "b", "c"]);
  });

  it("puts a commit both signals rank second above one only a single signal ranks first", () => {
    // The pghybrid worked example: second on both lists beats first on one
    const fused = fuseSignals([
      { signal: "lexical", weight: 1, ranked: ranked("x", "both") },
      { signal: "semantic", weight: 1, ranked: ranked("y", "both") },
    ]);
    expect(fused[0]?.id).toBe("both");
  });

  it("scores each signal as weight / (k + rank) with a 1-based rank", () => {
    const [item] = fuseSignals([{ signal: "lexical", weight: 2, ranked: ranked("a") }], 60);
    expect(item?.score).toBeCloseTo(2 / 61, 12);
    expect(item?.signals.lexical).toEqual({ rank: 1, score: 10, contribution: 2 / 61 });
  });

  it("lets a heavier signal outrank a lighter one at the same rank", () => {
    const fused = fuseSignals([
      { signal: "exact", weight: 4, ranked: ranked("typed") },
      { signal: "lexical", weight: 1, ranked: ranked("keyword") },
    ]);
    expect(fused.map((item) => item.id)).toEqual(["typed", "keyword"]);
  });

  it("gives an exact tie to the item the first-listed signal ranked higher", () => {
    // `keyword-first` is lexical 1 / semantic 2 and `meaning-first` the reverse: the same fused score
    const inputs = [
      { signal: "lexical" as const, weight: 1, ranked: ranked("keyword-first", "meaning-first") },
      { signal: "semantic" as const, weight: 1, ranked: ranked("meaning-first", "keyword-first") },
    ];
    const [first, second] = fuseSignals(inputs);
    expect(first?.score).toBe(second?.score);
    expect(first?.id).toBe("keyword-first");
    // Listing the signals the other way round hands the tie to the other item
    const [swapped] = fuseSignals([...inputs].reverse());
    expect(swapped?.id).toBe("meaning-first");
  });

  it("only uses the signal order to break ties, never to override a higher score", () => {
    const fused = fuseSignals([
      { signal: "lexical", weight: 1, ranked: ranked("a", "b") },
      { signal: "semantic", weight: 1, ranked: ranked("b", "c", "a") },
    ]);
    // b: 1/62 + 1/61, a: 1/61 + 1/63 → b is ahead although lexical ranked a first
    expect(fused.map((item) => item.id)).toEqual(["b", "a", "c"]);
  });

  it("is the same on every run (deterministic order)", () => {
    const inputs = [
      { signal: "lexical" as const, weight: 1, ranked: ranked("x", "y", "z") },
      { signal: "semantic" as const, weight: 1, ranked: ranked("z", "y", "x") },
    ];
    expect(fuseSignals(inputs)).toEqual(fuseSignals(inputs));
  });

  it("does not count an id twice within one signal", () => {
    const [item] = fuseSignals([{ signal: "lexical", weight: 1, ranked: ranked("a", "a") }]);
    expect(item?.score).toBeCloseTo(1 / 61, 12);
    expect(item?.signals.lexical?.rank).toBe(1);
  });

  it("records every signal that found a commit", () => {
    const [item] = fuseSignals([
      { signal: "lexical", weight: 1, ranked: ranked("a") },
      { signal: "semantic", weight: 1, ranked: ranked("a") },
    ]);
    expect(Object.keys(item?.signals ?? {}).sort()).toEqual(["lexical", "semantic"]);
  });

  it("returns nothing when no signal found anything", () => {
    expect(fuseSignals([])).toEqual([]);
  });
});
