import { describe, expect, it } from "vitest";
import { parseReflogOutput } from "../../../src/git/parsers/reflog.js";

const H = "a".repeat(40);

describe("parseReflogOutput", () => {
  it("parses a selector and message (the message keeps its action prefix, e.g. 'commit: ')", () => {
    const [entry] = parseReflogOutput(`${H} HEAD@{0}: commit: fix bug\0`);
    expect(entry).toEqual({ objectId: H, selector: "HEAD@{0}", message: "commit: fix bug" });
  });

  it("skips a malformed entry", () => {
    expect(parseReflogOutput("not a reflog line\0")).toEqual([]);
  });
});
