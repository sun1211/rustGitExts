import { describe, expect, it } from "vitest";
import { parseGitProgressLine } from "../../../src/git/parsers/progress.js";

describe("parseGitProgressLine", () => {
  it("parses a stage with percent and counts", () => {
    expect(parseGitProgressLine("Receiving objects:  42% (21/50)")).toEqual({
      stage: "Receiving objects",
      percent: 42,
      current: 21,
      total: 50,
    });
  });

  it("parses a stage with percent only", () => {
    expect(parseGitProgressLine("Compressing objects: 100%, done.")).toMatchObject({
      stage: "Compressing objects",
      percent: 100,
    });
  });

  it("returns undefined for a non-progress line", () => {
    expect(parseGitProgressLine("To github.com:user/repo.git")).toBeUndefined();
  });
});
