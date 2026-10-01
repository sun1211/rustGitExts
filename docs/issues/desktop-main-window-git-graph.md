# Desktop main window: commit graph (git graph) rendering issues

Status: **fixed (uncommitted at time of writing, 2026-09-29)** — use this file to trace the history,
root causes, and design decisions if the graph regresses.

Scope: the revision grid's graph column in the desktop app's main (browse) window.

## Files involved

| File | Role |
|---|---|
| `packages/core/src/features/graph/layout.ts` | Lane layout (`layoutRevisionGraph`, `GraphRow`), HEAD priority lane, join lanes |
| `packages/core/src/features/graph/spans.ts` | Spreads wide lane changes over several rows (`computeGraphSpans`) |
| `packages/core/src/features/graph/relatives.ts` | Row highlight / dimming (`joinRelative`) |
| `packages/core/src/services/revision-service.ts` | Resolves HEAD and passes `priorityId` to the layout |
| `apps/desktop/src/renderer/browse/revision-grid/graph-cell.tsx` | Per-row SVG drawing (edges, arrivals, joins, bridges, span slices) |
| `apps/desktop/src/renderer/browse/revision-grid/revision-grid.tsx` | Grid wiring: `HeadLine`, pseudo lane, bridges, `buildGraphSpans` |
| `apps/desktop/src/renderer/browse/browse-window.tsx` | `buildGridRows` inserts the pseudo rows directly above HEAD (unchanged) |
| `packages/core/test/features/graph/layout.test.ts`, `spans.test.ts` | Unit tests |

Repos used for visual verification: `metamask-mobile` (HEAD `87223e1f`, ~24 long-running lanes,
dense merges around layout rows 36–50, 322–340, 650–670) and `autopilot_interview`
(stash commits `3f1d69a9` / `9a42eb20`, dependabot branches).

## Rendering model (needed to understand every issue below)

- Mac style geometry: lane x = `17 + 18 * lane`, row height 32 px.
- Each row draws only its own box. A one-row bend is split: the child row draws the **outgoing half**
  (node → midpoint at row bottom), the next row draws the **arrival half** (midpoint → parent lane
  center). `previous` (the row above) is only passed when it is a commit row.
- `passThroughLanes` is a snapshot taken **before** `connectParents` for that row.
- The pseudo rows ("Uncommitted changes" / "Staged changes") are not in the core layout; the
  renderer inserts them above HEAD. Lines crossing them are drawn by the renderer (pass-throughs
  borrowed from HEAD's row, and **bridges**).
- Multi-row curves (bridges, spans) are drawn once in each row's coordinates and clipped to the
  row box by a nested `<svg overflow="hidden">` (±0.5 px overlap to avoid anti-aliasing seams).

---

## Issue 1 — Edge into HEAD looks cut by the pseudo rows

**Symptom:** commit `814d759e` (parent = HEAD `87223e1f`) — its line appeared to stop, or ran along
HEAD's line, instead of connecting directly into HEAD's node.

**Root cause:** the commit right above the pseudo rows drew its normal one-row bend, which ended
inside the first pseudo row; the pseudo rows then drew HEAD's lane as a separate pass-through.

**Fix:**
- **Bridges** (`GraphBridge`, `holdBends`, `getBridges`, `renderBridges`, `getBridgePath`): the
  commit above the pseudo rows holds its lane-changing edges; one curve is drawn from its node across
  every pseudo row straight into HEAD's node (or to the target lane). Straight edges stay
  pass-throughs.
- Bridge shape: straight down the source lane, then an S-curve with **vertical tangents** over
  `clamp(ceil(|dx| / rowHeight), 1, span)` rows (the old `tangentSlide` diagonal was removed for
  bridges in Issue 5 because it looked like a straight line next to curved neighbours).

Rejected approach: adding HEAD's lane to the pseudo rows' pass-throughs — the line still looked cut.

## Issue 2 — Pseudo rows placed far from HEAD

**Symptom:** the uncommitted/staged dots sat in a far free lane (many busy lanes to the right).

**Fix:** `getPseudoLane` in `revision-grid.tsx`:
- HEAD is a branch tip → use HEAD's lane.
- Else lane+1 or lane−1 (whichever is free and not on the side a bridge comes from).
- Else share HEAD's lane.
Join lanes into HEAD are counted as busy. `computeGraphWidth` includes the pseudo lane.

## Issue 3 — Lines not continuous / a line sticking out past a node

**Symptoms (autopilot_interview):** gaps in lane lines between rows; after node `9a42eb20` a stub
line continued past the circle.

**Root causes and fixes (`graph-cell.tsx`):**
- `getLineStartY` started a pass-through at the row center whenever a bend arrived in that lane, even
  if the lane already had a line from above → gap. Now it starts at the center only when
  `isBendOnly && !hasStraightFromAbove(previous, lane)`.
- `renderIncoming` drew a top→center stub for every non-branch-tip node, even when the lane had just
  been opened by the previous row's merge bend → overflow. Now it requires
  `hasStraightFromAbove(props.previous, graph.lane)`.
- `hasStraightFromAbove`: lane is in `previous.passThroughLanes`, or it is previous's own lane with a
  straight edge. No `previous` → assume true.

Warning: continuity and "no overflow" pull in opposite directions; earlier fixes for one broke the
other. Always verify both together on a real repo.

## Issue 4 — Active (HEAD) line must be in the first column

**Fix (core `layout.ts`, `revision-service.ts`):**
- `revision-service` resolves `HEAD^{commit}` (`rev-parse --verify --quiet`) and passes
  `{ priorityId }` to `layoutRevisionGraph` (the log format carries no refs).
- `Priority = { chain }`: HEAD's first-parent chain. Lane 0 (`PRIORITY_LANE`) is reserved while the
  chain is non-empty; **only chain commits write lane 0**, and the chain goes straight down lane 0.
- Other lane allocation starts at lane 1 while the chain is active.
- `isBranchTip` for a chain row = `lanes[0] !== id`.

**Follow-up problem:** bending other branches into lane 0 early made them look like children of the
wrong commit. **Fix:** a branch that forks off the active line further down keeps its own lane and
**joins** at the fork commit's row:
- `GraphRow.joinLanes` / `joinColors`: other lanes waiting for chain commit X are freed at X's row and
  bend into its node.
- Renderer: `renderJoins`, `getArrivalOrJoinPath` (an arrival into a lane that closes at this row
  lands on the node), `getJoinLanesFromAbove` (HEAD below the pseudo rows), join-aware
  `getPseudoLane` / `getHeadPassThrough` / bridges.
- Highlight: `joinRelative` in `relatives.ts`.
- Tests: `describe("layoutRevisionGraph with priorityId ...")` in `layout.test.ts`.

## Issue 5 — Ugly `ba2da55f` → `33e38eeb` line; sharp corners on wide lane changes

**Symptoms (metamask-mobile):** merge `ba2da55f`'s edge to its second parent `33e38eeb` (next
commit on lane 0) was routed to a far lane (lane 13) and back. In dense history, bends crossing many
lanes in one row looked nearly flat with sharp corners.

**Root cause 1:** lane 0 refused every non-chain edge. **Fix:** `waitingLaneOf` is plain
`lanes.indexOf(id)`. Because only the active line writes lane 0, `lanes[0] === X` means X is the next
node down lane 0, so joining there is unambiguous. Result: a direct 2-lane hop.

**Root cause 2:** the layout changes lanes within one row height. **Fix:** new core pass
`computeGraphSpans(rows, { maxLanesPerRow = 2, gap })` in `spans.ts`:
- Only lane changes of **more than 2 lanes** become spans, so short bends are unchanged.
- A span takes about one row per 2 lanes and is drawn as one cubic S-curve (vertical tangents at
  both ends, control points halfway down): `getSpanPath` / `renderSpanSlices`.
- Limits: an edge span stops at the parent's node, before the lane closes with a join, or where
  another edge arrives in a lane it opens (`lastEdgeRow`). A join starts no earlier than the lane's
  own commit or where its line arrived (`firstJoinRow`).
- Clearance: the curve must stay ≥ 0.7 lanes from any node within ±0.35 rows (`isBlocked`,
  `sampleCurve` must match the renderer's curve exactly); otherwise it is shortened, down to the
  normal one-row bend.
- Per-row output (`GraphRowSpans`): `heldEdges`, `heldArrivals`, `heldJoins` (normal drawing
  skipped), `hiddenLanes` (lane opened by the span has no line yet), `topCutLanes`, `bottomCutLanes`.
- `gap` = the pseudo rows (`beforeRow` = HEAD index, `rows`, `lane`). Spans are measured in drawn
  rows (`yOf`), cross the gap, and avoid the pseudo dots. The row directly above the gap is left to
  bridges.
- Grid wiring: `buildGraphSpans` / `getRowSpans` / `getSpanSlices` / `getPseudoRowSpans` /
  `getPseudoSpanSlices` in `revision-grid.tsx`, for commit rows and pseudo rows.
- Tests: `packages/core/test/features/graph/spans.test.ts`.

**Known limitation:** an edge between two consecutive rows (parent directly below) has only one row
of height, so a very wide jump there still looks almost flat. Improving it needs a layout change
(placing such tips closer to their parent), not a rendering one. Example: `814d759e` sits in lane 24
because ~24 lanes are open at that point.

---

## Issue 6 — Uncommitted/Staged rows not connected to HEAD (detached HEAD)

**Symptom:** "Uncommitted changes" / "Staged changes" sat above the top commit (`8ea81ff9`, only
`origin/HEAD`/`origin/main` labels) with no line from the pseudo rows into its node.

**Root cause:** the renderer found HEAD with `findHeadObjectId(refs, currentBranch)`, i.e. the local
branch ref named `currentBranch`, or a ref named `HEAD`. On a detached HEAD there is no current branch
and the ref listing has no `HEAD` entry, so `headId` was `undefined`. `buildGridRows` fell back to
putting the pseudo rows at the top, and `headAdjacent` was false, so the connector wasn't drawn.

**Fix:** `RevisionService.getRevisions` already runs `rev-parse --verify HEAD^{commit}` for the
layout's priority lane. It now also returns that id as `RevisionPage.headId`, which `useRevisions`
exposes as `RevisionsResult.headId`. `browse-window.tsx` uses `page.headId`, falling back to the ref
lookup. The result is published as `BrowseContextValue.headId`, and `revision-grid.tsx` uses that same
value, so row placement and connector drawing always agree. Tests are in
`packages/core/test/services/revision-service.test.ts`.

## How to verify a graph change

1. Unit tests: `cd packages/core && npx vitest run test/features/graph`.
2. Full: `pnpm check` and `pnpm lint:render` (no inline conditions in JSX).
3. Visual check against a real repo (the approach that caught every regression above):
   - Write a temporary `.tsx` vitest harness in `apps/desktop/test/` that runs
     `git log --all --topo-order` on the repo, calls `layoutRevisionGraph` (with `priorityId`) and
     `computeGraphSpans`, renders `GraphCell` rows with `renderToStaticMarkup`, and writes SVGs.
     Also render the pseudo rows and bridges when checking the area around HEAD.
   - Run it with `npx vitest run test/<file>.tsx --config /dev/null --dir test` (the desktop config
     only includes `*.test.ts`).
   - Replace `var(--x, #hex)` with the hex value, make the SVG square, and convert it with
     `qlmanage -t -s 900 -o . file.svg`. Render about 14 rows at a time.
   - To find dense areas, list the rows whose `parentLanes` / `joinLanes` are more than 4 lanes from
     the node.
   - Check: continuous lines, no stub past a node, curves never pass through nodes, short bends
     unchanged, HEAD's line in lane 0, pseudo rows next to HEAD.
   - Delete the harness afterwards (it breaks `pnpm lint:render`).

## Not yet verified

- Classic (non-mac) graph style, and the case with no uncommitted changes.
- Reflog mode and a detached HEAD with the priority lane.
- Whether relatives dimming is fully correct for spans and joins.
