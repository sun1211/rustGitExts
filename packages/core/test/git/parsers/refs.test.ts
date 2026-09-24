import { describe, expect, it } from "vitest";
import { parseForEachRefOutput } from "../../../src/git/parsers/refs.js";

const H = "a".repeat(40);

describe("parseForEachRefOutput", () => {
  it("parses a head, a remote, and a tag", () => {
    const text = [`${H}\trefs/heads/main`, `${H}\trefs/remotes/origin/main`, `${H}\trefs/tags/v1`].join("\n");
    const refs = parseForEachRefOutput(text);
    expect(refs).toHaveLength(3);
    expect(refs[0]).toMatchObject({ kind: "head", name: "main" });
    expect(refs[1]).toMatchObject({ kind: "remote", name: "origin/main", remote: "origin" });
    expect(refs[2]).toMatchObject({ kind: "tag", name: "v1" });
  });

  it("skips blank lines and lines without a tab", () => {
    expect(parseForEachRefOutput(`\n${H}\trefs/heads/main\n\nmalformed-line`)).toHaveLength(1);
  });
});
