import { describe, expect, it } from "vitest";
import { isSameData } from "../../../src/features/data/same-data.js";

describe("isSameData", () => {
  it("is true for identical primitives and the same reference", () => {
    const value = { a: [1, 2] };
    expect(isSameData(value, value)).toBe(true);
    expect(isSameData(1, 1)).toBe(true);
    expect(isSameData("x", "x")).toBe(true);
    expect(isSameData(undefined, undefined)).toBe(true);
    expect(isSameData(null, null)).toBe(true);
  });

  it("compares records and arrays by content, deeply", () => {
    expect(isSameData({ a: [1, { b: "x" }], c: undefined }, { a: [1, { b: "x" }], c: undefined })).toBe(true);
    expect(isSameData({ a: [1, { b: "x" }] }, { a: [1, { b: "y" }] })).toBe(false);
    expect(isSameData([1, 2, 3], [1, 2])).toBe(false);
    expect(isSameData([1, 2], [1, 3])).toBe(false);
  });

  it("tells a missing key from an undefined one, and an array from a record", () => {
    expect(isSameData({ a: undefined }, {})).toBe(false);
    expect(isSameData({ a: 1 }, { b: 1 })).toBe(false);
    expect(isSameData([], {})).toBe(false);
    expect(isSameData(null, {})).toBe(false);
    expect(isSameData(1, "1")).toBe(false);
  });

  it("compares 7,000 refs and 17,000 status entries quickly (cost guard)", () => {
    const refs = Array.from({ length: 7000 }, (_, index) => ({ name: `branch-${index}`, kind: "remote", completeName: `refs/remotes/origin/branch-${index}`, objectId: "a".repeat(40), remote: "origin" }));
    const status = Array.from({ length: 17_000 }, (_, index) => ({ name: `src/d${index % 50}/file-${index}.txt`, staged: "none", isNew: false, isDeleted: false, isTracked: true }));
    const refsCopy = structuredClone(refs);
    const statusCopy = structuredClone(status);
    // The best of five: a guard against a comparison that got expensive, not a timer for one sample that a garbage
    // collection or a busy machine (the other packages' tests run at the same time) can stretch
    let same = true;
    let elapsed = Number.POSITIVE_INFINITY;
    for (let attempt = 0; attempt < 5; attempt += 1) {
      const started = performance.now();
      same = same && isSameData(refs, refsCopy) && isSameData(status, statusCopy);
      elapsed = Math.min(elapsed, performance.now() - started);
    }
    // Logged for the plan's before/after table; the bound is loose so a slow CI machine does not make it flaky
    console.log(`isSameData: 7k refs + 17k status entries equal-compared in ${elapsed.toFixed(1)} ms`);
    expect(same).toBe(true);
    expect(elapsed).toBeLessThan(30);
  });
});
