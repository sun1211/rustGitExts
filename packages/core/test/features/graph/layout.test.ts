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

  describe("isBranchTip", () => {
    it("is true for the first row (no earlier row expects it)", () => {
      const [head] = layoutRevisionGraph([rev("c", ["b"]), rev("b", [])]);
      expect(head?.isBranchTip).toBe(true);
    });

    it("is false for a row an earlier row already expects as its parent", () => {
      const rows = layoutRevisionGraph([rev("c", ["b"]), rev("b", [])]);
      expect(rows[1]?.isBranchTip).toBe(false);
    });

    it("is true only for the window's own entry point when every other row is someone's parent", () => {
      const rows = layoutRevisionGraph([rev("c", ["b", "f"]), rev("b", ["a"]), rev("f", []), rev("a", [])]);
      // c starts the window (nothing points at it) — the only tip here. b, f, and a are each
      // referenced as a parent by an earlier row (b and f by c, a by b), so none of them is a tip.
      expect(rows.map((r) => r.isBranchTip)).toEqual([true, false, false, false]);
    });

    it("is true for a genuinely unreferenced tip that isn't the window's first row", () => {
      // Two independent linear histories shown in one window: only their own first rows are tips.
      const rows = layoutRevisionGraph([rev("c", ["b"]), rev("b", []), rev("9", ["8"]), rev("8", [])]);
      expect(rows.map((r) => r.isBranchTip)).toEqual([true, false, true, false]);
    });
  });

  describe("passThroughLanes", () => {
    it("is empty when only one lane is active", () => {
      const rows = layoutRevisionGraph([rev("c", ["b"]), rev("b", [])]);
      expect(rows.every((r) => r.passThroughLanes.length === 0)).toBe(true);
    });

    it("reports the other branch's lane while a merge's two parents are both still pending", () => {
      // c merges b (lane 0) and f (lane 1). Rows for "a" (b's parent) should see lane 1 (f's
      // branch) as a pass-through, since f hasn't been reached yet at that row.
      const rows = layoutRevisionGraph([rev("c", ["b", "f"]), rev("b", ["a"]), rev("f", []), rev("a", [])]);
      const bRow = rows[1];
      expect(bRow?.lane).toBe(0);
      expect(bRow?.passThroughLanes).toContain(1);
    });
  });
});
