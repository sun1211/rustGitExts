import { describe, expect, it } from "vitest";
import { isStopWord, removeStopWords } from "../../../src/features/search/stop-words.js";

describe("stop words", () => {
  it("recognises function words regardless of case", () => {
    expect(isStopWord("the")).toBe(true);
    expect(isStopWord("After")).toBe(true);
    expect(isStopWord("retry")).toBe(false);
  });

  it("drops function words from a query", () => {
    expect(removeStopWords(["reconnect", "after", "timeout"])).toEqual(["reconnect", "timeout"]);
  });

  it("keeps the query as typed when it is only function words", () => {
    // "to be or not to be" must not become an empty keyword search
    expect(removeStopWords(["to", "be", "or", "not"])).toEqual(["to", "be", "or", "not"]);
  });

  it("returns an empty list for an empty query", () => {
    expect(removeStopWords([])).toEqual([]);
  });
});
