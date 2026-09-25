import { describe, expect, it } from "vitest";
import { parseFsckOutput } from "../../../src/git/parsers/fsck.js";

const A = "a".repeat(40);
const B = "b".repeat(40);

describe("parseFsckOutput", () => {
  it("keeps object lines and ignores notices", () => {
    const text = `Checking object directories: 100%\nnotice: HEAD points to an unborn branch\ndangling commit ${A}\nunreachable blob ${B}\nmissing tree ${A}\n`;
    expect(parseFsckOutput(text)).toEqual([
      { state: "dangling", type: "commit", objectId: A },
      { state: "unreachable", type: "blob", objectId: B },
      { state: "missing", type: "tree", objectId: A },
    ]);
  });
});
