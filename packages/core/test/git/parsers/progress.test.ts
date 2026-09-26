import { describe, expect, it } from "vitest";
import { condenseProgressOutput, findLatestProgress, parseGitProgressLine } from "../../../src/git/parsers/progress.js";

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

describe("condenseProgressOutput", () => {
  it("keeps only the last redraw of a line that git rewrote with carriage returns", () => {
    expect(condenseProgressOutput("Writing objects:  10% (1/10)\rWriting objects:  50% (5/10)\rWriting objects: 100% (10/10), done.\n")).toBe("Writing objects: 100% (10/10), done.\n");
  });

  it("leaves ordinary lines alone", () => {
    expect(condenseProgressOutput("remote: hello\nTo origin\n")).toBe("remote: hello\nTo origin\n");
  });

  it("keeps the last complete segment of a line that is still being redrawn", () => {
    expect(condenseProgressOutput("Compressing objects:  30% (3/10)\r")).toBe("Compressing objects:  30% (3/10)");
  });
});

describe("findLatestProgress", () => {
  it("finds the newest progress line, skipping plain text after it", () => {
    const text = "Compressing objects: 100% (54/54), done.\nWriting objects:  62% (186/300)\rWriting objects:  63% (189/300)\nremote: something\n";
    expect(findLatestProgress(text)).toEqual({ stage: "Writing objects", percent: 63, current: 189, total: 300 });
  });

  it("is undefined before git has printed any progress", () => {
    expect(findLatestProgress("Enumerating objects...\n")).toBeUndefined();
    expect(findLatestProgress("")).toBeUndefined();
  });
});
