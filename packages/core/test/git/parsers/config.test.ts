import { describe, expect, it } from "vitest";
import { getLastConfigValue, parseConfigListOutput } from "../../../src/git/parsers/config.js";

describe("parseConfigListOutput", () => {
  it("parses key=value entries with their origin", () => {
    const text = ["file:/home/me/.gitconfig\tuser.name=Alice", "file:.git/config\tcore.bare=false"].join("\0") + "\0";
    const entries = parseConfigListOutput(text);
    expect(entries).toEqual([
      { key: "user.name", value: "Alice", origin: "file:/home/me/.gitconfig" },
      { key: "core.bare", value: "false", origin: "file:.git/config" },
    ]);
  });

  it("getLastConfigValue returns the last (highest-priority) entry", () => {
    const entries = parseConfigListOutput(["a\tuser.name=Global", "b\tuser.name=Local"].join("\0") + "\0");
    expect(getLastConfigValue(entries, "user.name")).toBe("Local");
    expect(getLastConfigValue(entries, "missing.key")).toBeUndefined();
  });
});
