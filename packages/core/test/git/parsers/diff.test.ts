import { describe, expect, it } from "vitest";
import { parseDiffNameStatus, parseDiffNumstat } from "../../../src/git/parsers/diff.js";

describe("parseDiffNameStatus", () => {
  it("parses added/modified/deleted entries", () => {
    const text = ["A", "new.txt", "M", "changed.txt", "D", "removed.txt"].join("\0") + "\0";
    const entries = parseDiffNameStatus(text);
    expect(entries).toHaveLength(3);
    expect(entries[0]).toMatchObject({ name: "new.txt", isNew: true });
    expect(entries[1]).toMatchObject({ name: "changed.txt", isChanged: true });
    expect(entries[2]).toMatchObject({ name: "removed.txt", isDeleted: true });
  });

  it("parses a rename entry: code, oldPath, newPath (git's --name-status -z order)", () => {
    const text = ["R100", "old.txt", "new.txt"].join("\0") + "\0";
    const [entry] = parseDiffNameStatus(text);
    expect(entry).toMatchObject({ name: "new.txt", oldName: "old.txt", isRenamed: true, renameCopyPercentage: "100" });
  });
});

describe("parseDiffNumstat", () => {
  it("parses added/removed counts", () => {
    const text = "5\t2\tfile.txt\0";
    const [entry] = parseDiffNumstat(text);
    expect(entry).toEqual({ path: "file.txt", oldPath: undefined, added: 5, removed: 2 });
  });

  it("treats '-' counts as undefined (binary file)", () => {
    const [entry] = parseDiffNumstat("-\t-\tbinary.png\0");
    expect(entry?.added).toBeUndefined();
    expect(entry?.removed).toBeUndefined();
  });

  it("reads several records", () => {
    const entries = parseDiffNumstat("7\t2\ta.ts\0" + "64\t0\tb.ts\0");
    expect(entries.map((entry) => [entry.path, entry.added, entry.removed])).toEqual([
      ["a.ts", 7, 2],
      ["b.ts", 64, 0],
    ]);
  });

  // -M with -z: "<added>\t<removed>\t" then the old and the new path as their own NUL-terminated tokens
  it("reads a rename record (empty path, then old and new path)", () => {
    const [entry, next] = parseDiffNumstat("3\t1\t\0old.txt\0new.txt\0" + "2\t0\tafter.txt\0");
    expect(entry).toEqual({ path: "new.txt", oldPath: "old.txt", added: 3, removed: 1 });
    // The two path tokens must not be mistaken for records of their own
    expect(next).toEqual({ path: "after.txt", oldPath: undefined, added: 2, removed: 0 });
  });

  it("ignores a stray token that is not a record", () => {
    expect(parseDiffNumstat("garbage\0")).toEqual([]);
  });
});
