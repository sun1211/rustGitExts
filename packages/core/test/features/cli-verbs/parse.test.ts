import { describe, expect, it } from "vitest";
import { parseCliArgs } from "../../../src/features/cli-verbs/parse.js";

describe("parseCliArgs", () => {
  it("parses a recognized verb with a path", () => {
    expect(parseCliArgs(["commit", "/repo/path"])).toEqual({ verb: "commit", path: "/repo/path" });
  });

  it("parses a recognized verb with no path", () => {
    expect(parseCliArgs(["settings"])).toEqual({ verb: "settings", path: undefined });
  });

  it("defaults to browse for a bare path (no recognized verb)", () => {
    expect(parseCliArgs(["/repo/path"])).toEqual({ verb: "browse", path: "/repo/path" });
  });

  it("defaults to browse with no path for empty args", () => {
    expect(parseCliArgs([])).toEqual({ verb: "browse", path: undefined });
  });

  it("skips leading flags when looking for the verb and path", () => {
    expect(parseCliArgs(["--no-sandbox", "push", "/repo/path"])).toEqual({ verb: "push", path: "/repo/path" });
  });

  it("does not mistake an unrecognized word for a verb", () => {
    expect(parseCliArgs(["bogus", "/repo/path"])).toEqual({ verb: "browse", path: "bogus" });
  });
});
