import { describe, expect, it } from "vitest";
import { isDetachedHeadLabel, tryParseDetachedHeadSha } from "../../../src/domain/rules/detached-head.js";

describe("isDetachedHeadLabel", () => {
  it.each(["(no branch)", "(detached from origin/main)", "(HEAD detached at abc1234)"])(
    "recognizes %s",
    (label) => {
      expect(isDetachedHeadLabel(label)).toBe(true);
    },
  );

  it("rejects a real branch name", () => {
    expect(isDetachedHeadLabel("main")).toBe(false);
    expect(isDetachedHeadLabel(undefined)).toBe(false);
  });
});

describe("tryParseDetachedHeadSha", () => {
  it("extracts the sha from a detached-at label", () => {
    expect(tryParseDetachedHeadSha("(HEAD detached at abc1234)")).toBe("abc1234");
  });
  it("extracts the sha from a detached-from label", () => {
    expect(tryParseDetachedHeadSha("(detached from origin/main abc1234)")).toBe("abc1234");
  });
  it("returns undefined for a non-detached label", () => {
    expect(tryParseDetachedHeadSha("main")).toBeUndefined();
  });
});
