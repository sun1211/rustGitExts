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
});
