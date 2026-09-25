import { describe, expect, it } from "vitest";
import { parseGrepOutput } from "../../../src/git/parsers/grep.js";

describe("parseGrepOutput", () => {
  it("parses NUL-separated path, line number and text", () => {
    const text = "src/a.ts\u00003\u0000const x = 1;\nsrc/b.ts\u000012\u0000// x: y\n";
    expect(parseGrepOutput(text)).toEqual([
      { path: "src/a.ts", lineNumber: 3, text: "const x = 1;" },
      { path: "src/b.ts", lineNumber: 12, text: "// x: y" },
    ]);
  });

  it("skips malformed records", () => {
    expect(parseGrepOutput("no-separators\nfile\u0000notanumber\u0000x\n")).toEqual([]);
  });
});
