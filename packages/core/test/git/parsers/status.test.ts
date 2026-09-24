import { describe, expect, it } from "vitest";
import { parseStatusPorcelainV2 } from "../../../src/git/parsers/status.js";

const H = "1".repeat(40);
const I = "2".repeat(40);

describe("parseStatusPorcelainV2", () => {
  it("parses a file staged but not modified in the worktree (index only)", () => {
    const line = `1 M. N... 100644 100644 100644 ${H} ${I} file.txt`;
    const entries = parseStatusPorcelainV2(`${line}\0`);
    expect(entries).toHaveLength(1);
    expect(entries[0]).toMatchObject({ name: "file.txt", staged: "index", isChanged: true });
  });

  it("parses a file modified in the worktree but not staged", () => {
    const line = `1 .M N... 100644 100644 100644 ${H} ${I} file.txt`;
    const entries = parseStatusPorcelainV2(`${line}\0`);
    expect(entries).toHaveLength(1);
    expect(entries[0]).toMatchObject({ staged: "work-tree", isChanged: true });
  });

  it("emits two entries for a file changed in both index and worktree", () => {
    const line = `1 MM N... 100644 100644 100644 ${H} ${I} file.txt`;
    const entries = parseStatusPorcelainV2(`${line}\0`);
    expect(entries).toHaveLength(2);
    expect(entries.map((e) => e.staged).sort()).toEqual(["index", "work-tree"]);
  });

  it("parses an added file", () => {
    const line = `1 A. N... 000000 100644 100644 ${"0".repeat(40)} ${I} new.txt`;
    const [entry] = parseStatusPorcelainV2(`${line}\0`);
    expect(entry).toMatchObject({ isNew: true, staged: "index" });
  });

  it("parses a rename record, consuming the following token as oldName", () => {
    const line = `2 R. N... 100644 100644 100644 ${H} ${I} R100 new.txt`;
    const text = `${line}\0old.txt\0`;
    const [entry] = parseStatusPorcelainV2(text);
    expect(entry).toMatchObject({ name: "new.txt", oldName: "old.txt", isRenamed: true, renameCopyPercentage: "100" });
  });

  it("parses an unmerged (conflict) entry", () => {
    const line = `u UU N... 100644 100644 100644 100644 ${H} ${H} ${I} conflicted.txt`;
    const [entry] = parseStatusPorcelainV2(`${line}\0`);
    expect(entry).toMatchObject({ name: "conflicted.txt", isUnmerged: true, staged: "unset" });
  });

  it("parses an untracked entry", () => {
    const [entry] = parseStatusPorcelainV2("? untracked.txt\0");
    expect(entry).toMatchObject({ name: "untracked.txt", isNew: true, isTracked: false, staged: "work-tree" });
  });

  it("parses an ignored entry", () => {
    const [entry] = parseStatusPorcelainV2("! ignored.txt\0");
    expect(entry).toMatchObject({ name: "ignored.txt", isIgnored: true, isTracked: false });
  });

  it("marks a submodule entry as isSubmodule/isDirty from the sub field", () => {
    const line = `1 .M SC.. 160000 160000 160000 ${H} ${I} sub`;
    const [entry] = parseStatusPorcelainV2(`${line}\0`);
    expect(entry).toMatchObject({ isSubmodule: true, isDirty: true });
  });

  it("returns an empty list for empty input", () => {
    expect(parseStatusPorcelainV2("")).toEqual([]);
  });
});
