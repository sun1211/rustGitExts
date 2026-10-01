import { describe, expect, it } from "vitest";
import { DEFAULT_GRAPH_COLOR_COUNT, layoutRevisionGraph } from "../../../src/features/graph/layout.js";
import { BRANCH_FAMILIES } from "../../../src/features/graph/branch-family.js";
import type { GitRevision } from "../../../src/domain/models/revision.js";
import type { GitRef } from "../../../src/domain/models/refs.js";
import { parseObjectId } from "../../../src/domain/primitives.js";

function headRef(name: string): GitRef {
  return { objectId: parseObjectId("f".repeat(40)), completeName: `refs/heads/${name}`, name, kind: "head", remote: "", isDereference: false };
}

function rev(hex: string, parents: readonly string[] = [], refs: readonly GitRef[] = []): GitRevision {
  return {
    objectId: parseObjectId(hex.repeat(40).slice(0, 40)),
    refs,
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

describe("layoutRevisionGraph lane leak (C2)", () => {
  const rev = (objectId: string, ...parents: string[]) => ({ objectId, parentIds: parents, subject: objectId }) as unknown as Parameters<typeof layoutRevisionGraph>[0][number];

  it("frees both lanes when two lanes converge on the same parent (the 'merge main into feature' shape)", () => {
    // a (parents b, c) → lane 0 / lane 1 for c. c and b both eventually need "d"; b's row bends its
    // edge into c's lane instead of leaving a second, permanently-waiting lane behind.
    const rows = layoutRevisionGraph([rev("a", "b", "c"), rev("c", "d"), rev("b", "d"), rev("d", "e"), rev("e")]);
    const [a, c, b, d, e] = rows;
    expect(a?.laneCount).toBe(2);
    // Once "d" is reached, only the one lane still waiting for it (not two) should remain occupied.
    expect(d?.passThroughLanes).toEqual([]);
    expect(e?.passThroughLanes).toEqual([]);
    void b;
    void c;
  });

  it("shrinks laneCount back down once every concurrent branch has fully merged, instead of staying at its historic peak", () => {
    // 8 short-lived feature branches off the same root, all merged back into main one at a time,
    // then a long linear tail with nothing left concurrent. `lanes.length` (an implementation
    // detail: freed slots are marked unused, never popped) would stay at its widest point forever;
    // `laneCount` must reflect only lanes still actually waited-for at each row.
    const revisions: Parameters<typeof layoutRevisionGraph>[0][number][] = [rev("root")];
    const featureTips: string[] = [];
    let mainTip = "root";
    for (let branch = 0; branch < 8; branch += 1) {
      let tip = mainTip;
      for (let step = 0; step < 3; step += 1) {
        const next = `f${branch}-${step}`;
        revisions.push(rev(next, tip));
        tip = next;
      }
      featureTips.push(tip);
    }
    for (const [index, tip] of featureTips.entries()) {
      const merge = `merge${index}`;
      revisions.push(rev(merge, mainTip, tip));
      mainTip = merge;
    }
    for (let step = 0; step < 20; step += 1) {
      const next = `tail${step}`;
      revisions.push(rev(next, mainTip));
      mainTip = next;
    }
    // Children-before-parents order, as `git log` produces (this array was built parent-after-child,
    // starting with "root" first so it lands last once reversed).
    const ordered = [...revisions].reverse();
    const rows = layoutRevisionGraph(ordered);
    const peak = Math.max(...rows.map((row) => row.laneCount));
    // Rows are newest-first (as `git log` emits them), so the fully-converged region — long after
    // every feature branch merged — is at the *start* of the array, not the end.
    const convergedRows = rows.slice(0, 5);
    expect(peak).toBeGreaterThan(1);
    for (const row of convergedRows) {
      expect(row.laneCount).toBeLessThanOrEqual(1);
    }
  });

});

describe("layoutRevisionGraph lane colors (original LaneInfo)", () => {
  const rev = (objectId: string, ...parents: string[]) => ({ objectId, parentIds: parents, subject: objectId }) as unknown as Parameters<typeof layoutRevisionGraph>[0][number];

  it("keeps one color along a line of first parents", () => {
    const rows = layoutRevisionGraph([rev("c3", "c2"), rev("c2", "c1"), rev("c1")]);
    expect(new Set(rows.map((row) => row.nodeColor)).size).toBe(1);
    expect(rows[0]?.parentColors).toEqual([rows[0]?.nodeColor]);
  });

  it("gives a merged-in branch a color different from the branch it merges into", () => {
    const rows = layoutRevisionGraph([rev("m", "a", "f"), rev("f", "r"), rev("a", "r"), rev("r")]);
    const [merge] = rows;
    expect(merge?.parentColors[1]).not.toBe(merge?.nodeColor);
    // The feature commit sits in the merge lane and carries that color
    expect(rows[1]?.nodeColor).toBe(merge?.parentColors[1]);
  });

  it("never gives two neighboring lanes the same color, however many branches run side by side", () => {
    const tips = Array.from({ length: 12 }, (_, index) => rev(`tip${index}`, "base"));
    const rows = layoutRevisionGraph([...tips, rev("base")]);
    // Every tip after the first joins tip0's lane at once, so the lane it is drawn beside is tip0's
    tips.forEach((_, index) => {
      if (index > 0) {
        expect(rows[index]?.nodeColor).not.toBe(rows[0]?.nodeColor);
      }
    });
    for (const row of rows) {
      expect(row.nodeColor).toBeGreaterThanOrEqual(0);
      expect(row.nodeColor).toBeLessThan(7);
    }
  });

  it("allocates a new branch tip near its first parent's already-waiting lane instead of the leftmost free one", () => {
    // Six unrelated branches fill lanes 0-5, tip5 waiting for "p". rootB then frees lane 6, right next
    // to it, and resolving x0 frees the far-away lane 0 too — so when "y" (a second child of "p", the
    // fork/join diamond that triggers the "already expects this parent" bend in `connectParents`) needs
    // a lane, two free ones exist: a close one (6) and a far one (0). It should land in the close one,
    // so the eventual bend into p's lane is a short hop, not a diagonal spanning the whole graph width
    // (the bug the graph column's screenshot showed for a real, much wider history).
    const rows = layoutRevisionGraph([
      rev("rootA"),
      rev("tip0", "x0"),
      rev("tip1", "x1"),
      rev("tip2", "x2"),
      rev("tip3", "x3"),
      rev("tip4", "x4"),
      rev("tip5", "p"),
      rev("rootB"),
      rev("x0"),
      rev("y", "p"),
    ]);
    const pWaitingLane = rows[6]?.lane; // "tip5"'s own lane, where it parked "p"
    const y = rows[rows.length - 1];
    expect(y?.objectId).toBe("y");
    expect(Math.abs((y?.lane ?? 0) - (pWaitingLane ?? 0))).toBeLessThanOrEqual(1);
  });

  it("bends a first-parent edge into the lane already expecting that parent, in the child's own color", () => {
    const rows = layoutRevisionGraph([rev("x", "r"), rev("y", "r"), rev("r")]);
    // y joins x's lane at its own row instead of running down a second lane to r
    expect(rows[1]?.parentLanes).toEqual([rows[0]?.lane]);
    expect(rows[1]?.parentColors).toEqual([rows[1]?.nodeColor]);
    // ... and leaves no line behind: r has nothing passing through beside it
    expect(rows[2]?.passThroughLanes).toEqual([]);
  });

  it("colors pass-through lines with the color of the lane they belong to", () => {
    const rows = layoutRevisionGraph([rev("x", "r"), rev("y", "r"), rev("r")]);
    // While y is drawn, x's line to r passes through in x's color
    expect(rows[1]?.passThroughColors).toEqual([rows[0]?.nodeColor]);
  });

  it("is deterministic and honors a smaller color count", () => {
    const revisions = [rev("a", "b"), rev("c", "b"), rev("d", "b"), rev("b")];
    expect(layoutRevisionGraph(revisions)).toEqual(layoutRevisionGraph(revisions));
    for (const row of layoutRevisionGraph(revisions, 4)) {
      expect(row.nodeColor).toBeLessThan(4);
    }
  });
});

describe("layoutRevisionGraph branch-family colors", () => {
  it("gives a branch tip with a recognizable name its family's fixed slot", () => {
    const [tip] = layoutRevisionGraph([rev("f", ["b"], [headRef("feature/login")]), rev("b", [])]);
    expect(tip?.nodeColor).toBe(DEFAULT_GRAPH_COLOR_COUNT + BRANCH_FAMILIES.indexOf("feature"));
  });

  it("gives every branch of the same family the same slot, even side by side", () => {
    const rows = layoutRevisionGraph([rev("a", ["1"], [headRef("feature/login")]), rev("b", ["1"], [headRef("feature/signup")]), rev("1", [])]);
    expect(rows[0]?.nodeColor).toBe(rows[1]?.nodeColor);
  });

  it("falls back to the hash-picked palette for a tip with no recognizable name", () => {
    const [tip] = layoutRevisionGraph([rev("f", ["b"], [headRef("spike/try-something")]), rev("b", [])]);
    expect(tip?.nodeColor).toBeLessThan(DEFAULT_GRAPH_COLOR_COUNT);
  });

  it("classifies a remote-tracking branch ref the same as a local one", () => {
    const remoteRef: GitRef = { objectId: parseObjectId("f".repeat(40)), completeName: "refs/remotes/origin/hotfix/auth", name: "hotfix/auth", kind: "remote", remote: "origin", isDereference: false };
    const [tip] = layoutRevisionGraph([rev("f", ["b"], [remoteRef]), rev("b", [])]);
    expect(tip?.nodeColor).toBe(DEFAULT_GRAPH_COLOR_COUNT + BRANCH_FAMILIES.indexOf("hotfix"));
  });

  it("ignores a tag ref when picking a tip's family", () => {
    const tagRef: GitRef = { objectId: parseObjectId("f".repeat(40)), completeName: "refs/tags/feature-flag-on", name: "feature-flag-on", kind: "tag", remote: "", isDereference: false };
    const [tip] = layoutRevisionGraph([rev("f", ["b"], [tagRef]), rev("b", [])]);
    expect(tip?.nodeColor).toBeLessThan(DEFAULT_GRAPH_COLOR_COUNT);
  });

});

describe("layoutRevisionGraph with priorityId (the checked-out commit)", () => {
  const id = (hex: string) => parseObjectId(hex.repeat(40).slice(0, 40));

  it("keeps the active line in lane 0 even when another branch is listed first", () => {
    // e (another branch) is above the active line d → b → a; both fork from b
    const rows = layoutRevisionGraph([rev("e", ["b"]), rev("d", ["b"]), rev("b", ["a"]), rev("a", [])], undefined, { priorityId: id("d") });
    expect(rows.map((r) => r.lane)).toEqual([1, 0, 0, 0]);
    expect(rows[1]?.isBranchTip).toBe(true);
  });

  it("joins a branch forking below the active tip at the fork commit's row, not earlier", () => {
    const rows = layoutRevisionGraph([rev("e", ["b"]), rev("d", ["c"]), rev("c", ["b"]), rev("b", ["a"]), rev("a", [])], undefined, { priorityId: id("d") });
    // e keeps its own lane beside the spine all the way down to b ...
    expect(rows[0]?.parentLanes).toEqual([1]);
    expect(rows[1]?.passThroughLanes).toEqual([1]);
    expect(rows[2]?.passThroughLanes).toEqual([1]);
    // ... and bends into b's node there
    expect(rows[3]?.lane).toBe(0);
    expect(rows[3]?.joinLanes).toEqual([1]);
    expect(rows[3]?.isBranchTip).toBe(false);
  });

  it("never puts another branch in lane 0 above the active tip", () => {
    const rows = layoutRevisionGraph([rev("9", ["8"]), rev("8", []), rev("d", ["a"]), rev("a", [])], undefined, { priorityId: id("d") });
    expect(rows[0]?.lane).toBe(1);
    expect(rows[1]?.lane).toBe(1);
    expect(rows[2]?.lane).toBe(0);
  });

  it("lays out as before without a priorityId (no joins)", () => {
    const rows = layoutRevisionGraph([rev("e", ["b"]), rev("d", ["b"]), rev("b", ["a"]), rev("a", [])]);
    expect(rows.map((r) => r.lane)).toEqual([0, 1, 0, 0]);
    expect(rows.every((r) => r.joinLanes.length === 0)).toBe(true);
  });
});
