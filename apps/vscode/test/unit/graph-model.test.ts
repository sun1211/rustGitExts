// Graph highlighting with real git: "All branches" must colour only the active branch (HEAD and its
// ancestors); every other branch is drawn gray, as in the desktop app.
import { renderToStaticMarkup } from "react-dom/server";
import { createElement } from "react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { GraphCell } from "../../src/webview/browse/graph/graph-cell.js";
import {
  buildGraphModel,
  getCellProps,
  getGraphWidth,
  type GraphEntry,
} from "../../src/webview/browse/graph/graph-model.js";
import { DEFAULT_REVISION_FILTER, type GridRowModel } from "../../src/shared/service-contract.js";
import { createFixture, type Fixture } from "../support/fixture-repo.js";
import { createRealHost, type RealHost } from "../support/real-host.js";

let fixture: Fixture;
let host: RealHost;

beforeEach(async () => {
  fixture = createFixture();
  // A branch that is not merged into main, forked from the first commit
  fixture.git("checkout", "-q", "-b", "experiment", "main~3");
  fixture.write("experiment.txt", "x\n");
  fixture.git("add", ".");
  fixture.git("commit", "-q", "-m", "Experiment on the side");
  fixture.git("checkout", "-q", "main");
  host = await createRealHost(fixture.dir, fixture.root);
});
afterEach(() => fixture.cleanup());

const request = { ...DEFAULT_REVISION_FILTER, scope: "all" as const, maxCount: 100 };

function toEntry(row: GridRowModel): GraphEntry {
  return {
    kind: "commit",
    id: row.id,
    parentIds: row.parentIds,
    graph: row.graph,
    hasRefs: row.refs.length > 0,
  };
}

async function loadAll(): Promise<{
  readonly rows: readonly GridRowModel[];
  readonly headId: string | undefined;
}> {
  const page = await host.browse.getRevisions(request);
  return { rows: page.rows, headId: page.headId };
}

describe("active-branch highlight with all branches shown", () => {
  it("flags HEAD and its ancestors as relative and every other branch's commits as not", async () => {
    const { rows, headId } = await loadAll();
    const model = buildGraphModel(rows.map(toEntry), headId, true);
    const relativeOf = (subject: string): boolean | undefined =>
      model.highlights?.get(rows.find((row) => row.subject === subject)?.id ?? "")?.isRelative;

    expect(relativeOf("Merge branch 'feature/login'")).toBe(true);
    expect(relativeOf("Bump changelog")).toBe(true);
    // Merged into main, so part of the active branch's history
    expect(relativeOf("Login form")).toBe(true);
    expect(relativeOf("Initial commit")).toBe(true);
    // Only reachable from the side branch
    expect(relativeOf("Experiment on the side")).toBe(false);
  });

  it("dims the side branch's lines while the active branch keeps its lane colors", async () => {
    const { rows, headId } = await loadAll();
    const model = buildGraphModel(rows.map(toEntry), headId, true);
    const index = rows.findIndex((row) => row.subject === "Experiment on the side");
    const dimmed = renderToStaticMarkup(
      createElement(
        GraphCell,
        getCellProps(model, index, { style: "mac", rowHeight: 32, width: 70, isSelected: false }),
      ),
    );
    // The side branch's node is the theme's "non relative branch" gray, not a lane color
    expect(dimmed).toContain("graph-non-relative-branch");
    expect(dimmed).not.toContain("graph-branch-");

    const headIndex = rows.findIndex((row) => row.id === headId);
    const active = renderToStaticMarkup(
      createElement(
        GraphCell,
        getCellProps(model, headIndex, { style: "mac", rowHeight: 32, width: 70, isSelected: false }),
      ),
    );
    // HEAD's own node keeps its lane color, while the side branch's line passing through its row is gray
    expect(active).toMatch(/<rect[^>]*fill:var\(--gitext-app-graph-branch-\d/);
    expect(active).toContain("graph-non-relative-branch");
  });

  it("keeps a side branch's line gray where it passes through rows of the active branch", async () => {
    const { rows, headId } = await loadAll();
    const model = buildGraphModel(rows.map(toEntry), headId, true);
    // Every pass-through lane in a row of the active branch that belongs to the side line is non-relative
    const sideId = rows.find((row) => row.subject === "Experiment on the side")?.id;
    const sideRow = rows.find((row) => row.id === sideId)?.graph;
    expect(sideRow).toBeDefined();
    const crossing = rows.filter((row) => row.graph?.passThroughLanes.includes(sideRow?.lane ?? -1) === true);
    expect(crossing.length).toBeGreaterThan(0);
    for (const row of crossing) {
      const highlight = model.highlights?.get(row.id);
      const slot = row.graph?.passThroughLanes.indexOf(sideRow?.lane ?? -1) ?? -1;
      expect(highlight?.passThroughRelative[slot]).toBe(false);
    }
  });

  it("colors everything when the setting is off or HEAD is not among the loaded rows", async () => {
    const { rows, headId } = await loadAll();
    expect(buildGraphModel(rows.map(toEntry), headId, false).highlights).toBeUndefined();
    // A paged or filtered history without HEAD: dimming everything would be wrong, so nothing is dimmed
    const withoutHead = rows.filter((row) => row.id !== headId);
    expect(buildGraphModel(withoutHead.map(toEntry), headId, true).highlights).toBeUndefined();
  });

  it("keeps the graph and the dimming while a text filter narrows the list (as the desktop)", async () => {
    const { headId } = await loadAll();
    const page = await host.browse.getRevisions({ ...request, text: "Experiment" });
    expect(page.rows[0]?.graph).toBeDefined();
    // HEAD is filtered out: nothing can be told apart, so nothing is dimmed rather than everything
    expect(buildGraphModel(page.rows.map(toEntry), headId, true).highlights).toBeUndefined();
  });

  it("draws a lone dot and dims nothing for the reflog, which has no layout", async () => {
    const page = await host.browse.getRevisions({ ...request, reflog: true });
    expect(page.rows[0]?.graph).toBeUndefined();
    const model = buildGraphModel(page.rows.map(toEntry), page.headId, true);
    expect(model.highlights).toBeUndefined();
    expect(getGraphWidth(model, "mac")).toBe(34);
  });
});

describe("working-tree row placement", () => {
  it("hangs the uncommitted row off HEAD when it sits directly above it", async () => {
    const { rows, headId } = await loadAll();
    const entries = rows.map(toEntry);
    const headIndex = entries.findIndex((entry) => entry.id === headId);
    const withWorktree: GraphEntry[] = [
      ...entries.slice(0, headIndex),
      { kind: "worktree", id: "worktree", parentIds: [], graph: undefined, hasRefs: false },
      ...entries.slice(headIndex),
    ];
    const model = buildGraphModel(withWorktree, headId, true);
    const options = { style: "mac", rowHeight: 32, width: 70, isSelected: false } as const;
    expect(model.headAdjacent).toBe(true);

    // The uncommitted row is a dashed dot with a connector down to HEAD, which is now one row lower
    const pseudo = getCellProps(model, headIndex, options);
    expect(pseudo.kind).toBe("uncommitted");
    expect(pseudo.forceOutgoing).toBe(true);
    const head = getCellProps(model, headIndex + 1, options);
    expect(head.kind).toBe("commit");
    expect(head.isHead).toBe(true);
    // HEAD is a merge here, not a branch tip, so the uncommitted dot sits beside its lane or on it
    expect(pseudo.fallbackLane).toBe(model.head.pseudoLane);
  });
});
