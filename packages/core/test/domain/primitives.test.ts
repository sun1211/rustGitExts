import { describe, expect, it } from "vitest";
import {
  COMBINED_DIFF_ID,
  INDEX_ID,
  WORK_TREE_ID,
  ZERO_OBJECT_ID,
  assertNever,
  isArtificialObjectId,
  isValidObjectIdHex,
  isValidPartialObjectIdHex,
  isZeroObjectId,
  isZeroOrArtificialObjectId,
  parseObjectId,
  toRelativePath,
  toShortObjectId,
  tryParseObjectId,
} from "../../src/domain/primitives.js";

describe("ObjectId", () => {
  it("parses a valid 40-char SHA-1 hex string", () => {
    const id = parseObjectId("a".repeat(40));
    expect(id).toBe("a".repeat(40));
  });

  it("parses a valid 64-char SHA-256 hex string", () => {
    expect(isValidObjectIdHex("b".repeat(64))).toBe(true);
  });

  it("normalizes uppercase hex to lowercase instead of rejecting it", () => {
    const id = tryParseObjectId("A".repeat(40));
    expect(id).toBe("a".repeat(40));
  });

  it("rejects the wrong length", () => {
    expect(tryParseObjectId("abc")).toBeUndefined();
  });

  it("rejects non-hex characters", () => {
    expect(tryParseObjectId("g".repeat(40))).toBeUndefined();
  });

  it("throws a FormatException-equivalent when parsing fails", () => {
    expect(() => parseObjectId("not-a-hash")).toThrow(/Unable to parse object ID/);
  });

  it("accepts a partial hash of at least minLength", () => {
    expect(isValidPartialObjectIdHex("abc1234", 4)).toBe(true);
    expect(isValidPartialObjectIdHex("ab", 4)).toBe(false);
  });

  it("recognizes the three artificial sentinel ids", () => {
    expect(isArtificialObjectId(WORK_TREE_ID)).toBe(true);
    expect(isArtificialObjectId(INDEX_ID)).toBe(true);
    expect(isArtificialObjectId(COMBINED_DIFF_ID)).toBe(true);
    expect(isArtificialObjectId(parseObjectId("a".repeat(40)))).toBe(false);
  });

  it("recognizes the zero id", () => {
    expect(isZeroObjectId(ZERO_OBJECT_ID)).toBe(true);
    expect(isZeroOrArtificialObjectId(WORK_TREE_ID)).toBe(true);
    expect(isZeroOrArtificialObjectId(parseObjectId("c".repeat(40)))).toBe(false);
  });

  it("shortens to the requested length", () => {
    const id = parseObjectId("abcdef01" + "2".repeat(32));
    expect(toShortObjectId(id)).toBe("abcdef01");
    expect(toShortObjectId(id, 4)).toBe("abcd");
  });

  it("rejects an out-of-range short length", () => {
    const id = parseObjectId("a".repeat(40));
    expect(() => toShortObjectId(id, 0)).toThrow(RangeError);
    expect(() => toShortObjectId(id, 41)).toThrow(RangeError);
  });
});

describe("RelativePath", () => {
  it("converts backslashes to forward slashes", () => {
    expect(toRelativePath("a\\b\\c")).toBe("a/b/c");
  });

  it("strips a leading slash", () => {
    expect(toRelativePath("/a/b")).toBe("a/b");
  });
});

describe("assertNever", () => {
  it("throws for any value reached at runtime", () => {
    // @ts-expect-error deliberately calling with a non-`never` value to test the runtime guard
    expect(() => assertNever("unexpected")).toThrow(/Unexpected value/);
  });
});
