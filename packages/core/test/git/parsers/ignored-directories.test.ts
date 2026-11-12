import { describe, expect, it } from "vitest";
import { MAX_IGNORED_DIRECTORIES, parseIgnoredDirectories } from "../../../src/git/parsers/ignored-directories.js";
import { listIgnoredDirectories } from "../../../src/git/commands/read.js";

describe("listIgnoredDirectories", () => {
  it("is a read that lists ignored paths, folders as one entry, NUL separated", () => {
    const cmd = listIgnoredDirectories();
    expect(cmd.kind).toBe("read");
    expect(cmd.argv).toEqual(["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"]);
  });
});

describe("parseIgnoredDirectories", () => {
  it("keeps whole folders (entries ending in /) and drops single files", () => {
    const text = ["dist/", ".DS_Store", "build/", "logs/app.log", "packages/app/.next/", ""].join("\0");
    expect(parseIgnoredDirectories(text)).toEqual(["dist", "build", "packages/app/.next"].sort((a, b) => a.length - b.length || a.localeCompare(b)));
  });

  it("puts the shortest paths first, alphabetically among equals", () => {
    expect(parseIgnoredDirectories(["zz/", "aa/", "deep/er/path/", "mid/dle/"].join("\0"))).toEqual(["aa", "zz", "mid/dle", "deep/er/path"]);
  });

  it("returns nothing for empty output and ignores a lone slash", () => {
    expect(parseIgnoredDirectories("")).toEqual([]);
    expect(parseIgnoredDirectories("/\0")).toEqual([]);
  });

  it("caps the list, dropping the deepest folders", () => {
    const text = Array.from({ length: MAX_IGNORED_DIRECTORIES + 50 }, (_, index) => `d${String(index).padStart(4, "0")}/`).join("\0");
    const folders = parseIgnoredDirectories(text);
    expect(folders).toHaveLength(MAX_IGNORED_DIRECTORIES);
    expect(folders[0]).toBe("d0000");
  });
});
