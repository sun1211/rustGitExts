import { describe, expect, it } from "vitest";
import type { GridRowModel, RevisionPageModel } from "../../src/shared/service-contract.js";
import { mergeRevisionPage, pageBaseOf } from "../../src/webview/browse/hooks.js";

function row(id: string): GridRowModel {
  return {
    id,
    shortId: id,
    subject: id,
    author: "",
    authorEmail: "",
    authorUnixTime: 0,
    refs: [],
    parentIds: [],
    graph: undefined,
    bodyPreview: "",
    bodyTruncated: false,
    committer: "",
    commitUnixTime: 0,
  };
}

const base: RevisionPageModel = {
  rows: [row("a"), row("b"), row("c")],
  hasMore: true,
  headId: "a",
  token: "t1",
};

describe("incremental revision pages (webview side)", () => {
  it("bases the next request on the held page, unless it came without a token", () => {
    expect(pageBaseOf(base)).toEqual({ token: "t1", count: 3 });
    expect(pageBaseOf({ rows: [], hasMore: false, headId: undefined })).toBeUndefined();
  });

  it("keeps the reused rows as the same objects and appends the rows sent", () => {
    const merged = mergeRevisionPage(base, {
      rows: [row("d")],
      hasMore: false,
      headId: "a",
      token: "t2",
      reused: 2,
    });
    expect(merged.rows.map((entry) => entry.id)).toEqual(["a", "b", "d"]);
    expect(merged.rows[0]).toBe(base.rows[0]);
    expect(merged).toMatchObject({ token: "t2", hasMore: false });
    expect(merged.reused).toBeUndefined();
  });

  it("keeps the very same row list when nothing changed, so nothing memoized on it is redone", () => {
    const merged = mergeRevisionPage(base, { rows: [], hasMore: true, headId: "a", token: "t2", reused: 3 });
    expect(merged.rows).toBe(base.rows);
    expect(merged.token).toBe("t2");
  });

  it("takes a reply without reused rows as the whole page", () => {
    const reply: RevisionPageModel = { rows: [row("x")], hasMore: false, headId: "x", token: "t2" };
    expect(mergeRevisionPage(base, reply).rows.map((entry) => entry.id)).toEqual(["x"]);
  });
});
