import { describe, expect, it } from "vitest";
import { layoutRevisionGraph } from "../../../src/features/graph/layout.js";
import type { GitRevision } from "../../../src/domain/models/revision.js";
import { parseObjectId } from "../../../src/domain/primitives.js";

function rev(hex: string, parents: readonly string[] = []): GitRevision {
  return {
    objectId: parseObjectId(hex.repeat(40).slice(0, 40)),
    refs: [],
    parentIds: parents.map((p) => parseObjectId(p.repeat(40).slice(0, 40))),
    treeId: undefined,
    author: undefined,
    authorEmail: undefined,
    authorUnixTime: 0,
    committer: undefined,
    committerEmail: undefined,
    commitUnixTime: 0,
    subject: "",
    body: undefined,
    hasMultiLineMessage: false,
    notes: undefined,
    isAutostash: false,
    reflogSelector: undefined,
  };
}

describe("layoutRevisionGraph", () => {
  it("keeps a linear history in a single lane", () => {
    const rows = layoutRevisionGraph([rev("c", ["b"]), rev("b", ["a"]), rev("a", [])]);
    expect(rows.map((r) => r.lane)).toEqual([0, 0, 0]);
  });

  it("opens a second lane for a merge's second parent", () => {
    // c is a merge of b (first parent) and f (second parent).
    const rows = layoutRevisionGraph([rev("c", ["b", "f"]), rev("b", ["a"]), rev("f", []), rev("a", [])]);
    const [c] = rows;
    expect(c?.parentLanes).toEqual([0, 1]);
  });

  it("frees a lane at a root commit so a later branch can reuse it", () => {
    // Two independent root commits should be able to share lane 0 sequentially if nothing keeps
    // lane 0 occupied in between.
    const rows = layoutRevisionGraph([rev("a", []), rev("b", [])]);
    expect(rows[0]?.lane).toBe(0);
    expect(rows[1]?.lane).toBe(0);
  });

  it("a revision waited-for by an earlier row reuses that row's lane", () => {
    // b has two children (c1, c2) via separate lanes merging isn't modeled here directly, but a
    // simple fork/join: c1 and c2 both have parent b; b should land in whichever lane first
    // reaches it.
    const rows = layoutRevisionGraph([rev("c1", ["b"]), rev("c2", ["b"]), rev("b", [])]);
    expect(rows[2]?.lane).toBe(rows[0]?.lane);
  });
});
