import { describe, expect, it } from "vitest";
import { parseBlamePorcelain } from "../../../src/git/parsers/blame.js";

const H = "a".repeat(40);

describe("parseBlamePorcelain", () => {
  it("parses a single-commit, single-line file", () => {
    const text = [
      `${H} 1 1 1`,
      "author Alice",
      "author-mail <alice@example.com>",
      "author-time 1700000000",
      "author-tz +0000",
      "summary Initial commit",
      "\tconsole.log('hi');",
    ].join("\n");
    const [line] = parseBlamePorcelain(text);
    expect(line).toMatchObject({
      objectId: H,
      originalLineNumber: 1,
      finalLineNumber: 1,
      author: "Alice",
      authorMail: "alice@example.com",
      summary: "Initial commit",
      content: "console.log('hi');",
    });
  });

  it("reuses commit metadata for a second line from the same commit (no repeated metadata block)", () => {
    const text = [
      `${H} 1 1 2`,
      "author Alice",
      "author-mail <alice@example.com>",
      "author-time 1700000000",
      "author-tz +0000",
      "summary Initial commit",
      "\tline one",
      `${H} 2 2`,
      "\tline two",
    ].join("\n");
    const lines = parseBlamePorcelain(text);
    expect(lines).toHaveLength(2);
    expect(lines[1]?.author).toBe("Alice");
    expect(lines[1]?.content).toBe("line two");
  });

  it("marks a boundary commit", () => {
    const text = [`${H} 1 1 1`, "boundary", "author Alice", "\tcontent"].join("\n");
    const [line] = parseBlamePorcelain(text);
    expect(line?.isBoundary).toBe(true);
  });
});
