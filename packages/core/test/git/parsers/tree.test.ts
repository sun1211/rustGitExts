import { describe, expect, it } from "vitest";
import { parseLsFilesStageOutput, parseLsTreeOutput } from "../../../src/git/parsers/tree.js";

const H = "a".repeat(40);

describe("parseLsTreeOutput", () => {
  it("parses a blob and a tree entry", () => {
    const text = [`100644 blob ${H}\tfile.txt`, `040000 tree ${H}\tsrc`].join("\0") + "\0";
    const entries = parseLsTreeOutput(text);
    expect(entries).toEqual([
      { mode: "100644", kind: "blob", objectId: H, path: "file.txt" },
      { mode: "040000", kind: "tree", objectId: H, path: "src" },
    ]);
  });
});

describe("parseLsFilesStageOutput", () => {
  it("parses a staged conflict entry with its stage number", () => {
    const text = `100644 ${H} 2\tconflicted.txt\0`;
    const [entry] = parseLsFilesStageOutput(text);
    expect(entry).toEqual({ mode: "100644", objectId: H, stage: 2, path: "conflicted.txt" });
  });
});
