import { describe, expect, it } from "vitest";
import { parseLogOutput, parseStashListOutput } from "../../../src/git/parsers/log.js";

const H1 = "a".repeat(40);
const T1 = "b".repeat(40);
const P1 = "c".repeat(40);
const P2 = "d".repeat(40);

function record(fields: readonly string[], body: string): string {
  return [...fields, body].join("\n");
}

describe("parseLogOutput", () => {
  it("parses a single-line-message commit", () => {
    const text =
      record([H1, T1, "", "1700000000", "1700000100", "Alice", "alice@example.com", "Bob", "bob@example.com"], "Subject only") +
      "\0";
    const [rev] = parseLogOutput(text);
    expect(rev?.objectId).toBe(H1);
    expect(rev?.treeId).toBe(T1);
    expect(rev?.parentIds).toEqual([]);
    expect(rev?.authorUnixTime).toBe(1700000000);
    expect(rev?.author).toBe("Alice");
    expect(rev?.authorEmail).toBe("alice@example.com");
    expect(rev?.subject).toBe("Subject only");
    expect(rev?.hasMultiLineMessage).toBe(false);
    expect(rev?.body).toBeUndefined();
  });

  it("parses two space-separated parent ids", () => {
    const text =
      record([H1, T1, `${P1} ${P2}`, "0", "0", "", "", "", ""], "merge") + "\0";
    const [rev] = parseLogOutput(text);
    expect(rev?.parentIds).toEqual([P1, P2]);
  });

  it("parses a multi-line message, joining body lines after the subject", () => {
    const text = record([H1, T1, "", "0", "0", "", "", "", ""], "Subject\n\nBody line 1\nBody line 2") + "\0";
    const [rev] = parseLogOutput(text);
    expect(rev?.subject).toBe("Subject");
    expect(rev?.hasMultiLineMessage).toBe(true);
    expect(rev?.body).toBe("Subject\n\nBody line 1\nBody line 2");
  });

  it("parses multiple NUL-terminated records", () => {
    const rec1 = record([H1, T1, "", "0", "0", "", "", "", ""], "first");
    const rec2 = record([P1, T1, "", "0", "0", "", "", "", ""], "second");
    const revisions = parseLogOutput(`${rec1}\0${rec2}\0`);
    expect(revisions).toHaveLength(2);
    expect(revisions[0]?.subject).toBe("first");
    expect(revisions[1]?.subject).toBe("second");
  });

  it("skips a truncated/malformed record instead of throwing", () => {
    expect(parseLogOutput("not-a-valid-record\0")).toEqual([]);
  });

  it("returns an empty list for empty input", () => {
    expect(parseLogOutput("")).toEqual([]);
  });
});

describe("parseStashListOutput", () => {
  it("extracts the stash@{N} selector and index", () => {
    const text = ["stash@{0}", H1, T1, "", "0", "0", "", "", "", "", "WIP on main"].join("\n") + "\0";
    const [stash] = parseStashListOutput(text);
    expect(stash?.reflogSelector).toBe("stash@{0}");
    expect(stash?.index).toBe(0);
    expect(stash?.objectId).toBe(H1);
    expect(stash?.message).toBe("WIP on main");
  });
});
