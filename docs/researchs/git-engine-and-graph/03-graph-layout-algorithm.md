# 3. Computing the graph: the lane layout

File: `packages/core/src/features/graph/layout.ts` (540 lines), helper `branch-family.ts`.
It is **pure** (commits in, rows out), has no DOM and no Node, and is shared by the desktop renderer, the
desktop main process (which runs it) and the VS Code host/webview. The renderer never decides which
column a commit sits in; it only draws what this module returns.

## 3.1 Input and output

**Input:** `GitRevision[]` in the order `git log --topo-order` printed them: *every child before its
parents*. This ordering is the single precondition. The layout reads only `objectId` and `parentIds`
(and `refs` for color families). No timestamps are used.

**Output:** one `GraphRow` per commit:

| Field | Meaning |
|-------|---------|
| `lane` | the commit's column (0 = left) |
| `parentLanes[i]` | the lane the edge to `parentIds[i]` goes to, in parent order |
| `passThroughLanes` | other lanes with a line running straight through this row (no dot) |
| `joinLanes` | other lanes that **end** at this commit, bending into its dot |
| `isBranchTip` | no earlier row expects this commit: nothing enters from above |
| `laneCount` | lanes in use at this row (drives the canvas width, shrinks again when branches converge) |
| `nodeColor` | color slot of the dot and the line entering it |
| `parentColors[i]` | slot of each edge to a parent (first parent keeps the node's color) |
| `passThroughColors[i]` | slot of each pass-through line |
| `joinColors[i]` | slot of each join line |

Colors are **slots** (small integers), not CSS colors. The UI maps slot → theme color (chapter 4).

## 3.2 The core idea: lanes that "wait" for a commit

The algorithm walks the commits top to bottom and keeps `lanes: (ObjectId | undefined)[]`. `lanes[i]` is
the id that lane `i` is **waiting to see next**, or `undefined` if the lane is free. A parallel array
`laneColors[i]` stores each lane's color.

For each commit, `layoutRow()`:

1. **Find its lane.** If a lane is already waiting for this id (`waitingLaneOf` = `lanes.indexOf(id)`),
   the commit sits in that lane. Otherwise it is a **branch tip** (`isBranchTip = true`) and gets a newly
   allocated lane.
2. **Snapshot pass-throughs *before* connecting parents.** Every other lane that currently waits for
   something is a straight vertical line crossing this row: `passThroughLanes`/`passThroughColors`.
3. **Connect parents** (`connectParents`), which both fills `parentLanes` and updates `lanes` for the
   next row:
   - **First parent:** normally continues straight down in the commit's own lane (`lanes[own] = parent`),
     keeping the color. *Exception:* if another lane is *already* waiting for that same parent (a sibling
     branch reached it first), the edge bends into that lane and the commit's own lane is freed — otherwise
     two lanes would wait for the same commit forever and one would end at a dot drawn in the other lane.
   - **Other parents (merges):** each gets a lane. If one already waits for that parent it is reused
     (and keeps its color); otherwise a new lane is allocated **next to the merge commit** (`hint =
     ownLane`) so the fan-out is a short hop, and it gets a fresh color.
4. **Root commit** (no parents): its lane is freed immediately.
5. `laneCount` = one past the highest lane still waiting for something (plus any joining lanes). Freed
   slots are marked `undefined` and reused, never popped, so `lanes.length` only grows — hence
   `highestActiveLane()` instead of `lanes.length`. This is fix "C2": without it the graph stayed as wide
   as its widest point ever, long after those branches ended.

### Lane allocation (`allocateLane`)

- Picks the **free slot closest to a hint**, ties to the lower index (`nearestFreeLane`). The hint for a
  fresh branch tip is the lane where its first parent is already expected (`getLaneHint`). This keeps the
  later bend between the tip's lane and the parent short; without it the edge became a long diagonal.
- Otherwise appends a new lane at the end.
- While the active line is reserved (3.4), lane 0 is never offered to anyone else.

## 3.3 Colors

Colors follow the original app's `LaneInfo.GetColor` idea: every *new* line gets a slot that differs from
its neighbours, so adjacent lines are always distinguishable.

- `colorCount` = `DEFAULT_GRAPH_COLOR_COUNT = 7` (the original's seven `GraphBranch1..7` colors).
- **Seed:** `seedOf(id) ^ seedOf(firstParentId)` where `seedOf` is **FNV-1a 32-bit** of the hex string.
  The original seeds from `ObjectId.GetHashCode()`, which is not stable between runs; FNV-1a is, so a
  repository always looks the same.
- `pickLaneColor(seed, count, neighbors, derivedFrom)`: start at `seed % count`, increment until the color
  is not used by the nearest occupied lane on the left, the nearest on the right (`neighborColors`), or
  (for a merge lane) the color of the lane it merges from. With ≥4 colors at most 3 are excluded, so the
  loop always ends.
- A **branch tip** takes a new color; everything else continues the color of its lane.
- Branch **families** (`feature/*`, `hotfix/*`, `main`, …) are meant to claim fixed slots
  `7 + familyIndex` (appended after the 7 hashed ones), trading the neighbour guarantee for "a feature
  branch is the same color everywhere". The code path exists (`colorForBranchTip` →
  `classifyTipFamily` reads `revision.refs`) but see finding F1: `refs` is always empty on revisions
  coming from the parser, so in practice this path does not trigger today.

## 3.4 The active branch is the left spine (`priorityId`)

`GraphLayoutOptions.priorityId` is the checked-out commit. `RevisionService` passes `headId` (from
`rev-parse HEAD^{commit}`), resolved in parallel with the log read.

`buildPriority()` walks **first parents only** from HEAD through the loaded commits and stores the ids in a
`Set` (`chain`). While `chain` is non-empty, **lane 0 is reserved for that chain**:

- Commits on the chain always take lane 0 and put their first parent into lane 0.
- Nobody else may take lane 0 (`allocateLane` starts from lane 1).
- A branch that forked from a chain commit keeps its own lane beside the spine and bends into lane 0
  **exactly at the fork commit's row** via `joinLanes` (`findJoinLanes`) — never earlier, where it would
  look like a child of an unrelated commit on the spine.
- When the chain ends (root, or the next commit is not loaded yet), `chain.clear()` and lane 0 becomes an
  ordinary lane.

Result: the branch you are working on reads as a straight vertical line on the left and everything else
hangs off to its right.

## 3.5 Worked example (real output)

A throw-away repository (`main`, `feature/login`, `develop`) was laid out with the real
`commands.log`, `parseLogOutput` and `layoutRevisionGraph(…, { priorityId: <merge commit> })`:

```
* 2eb044d dev work              (develop)
*   30f19a6 Merge feature/login  (main, checked out)
|\
| * d4bd8c6 login validate
| * 8bc21b1 login form
* | bbdeae3 main hotfix
|/
* e45c08e init
```

Layout returned (`parents` shortened, `join`/`pass` are lane numbers):

| Row | Commit | lane | parentLanes | passThrough | join | tip |
|-----|--------|------|-------------|-------------|------|-----|
| 0 | dev work | 1 | [1] | – | – | yes |
| 1 | Merge feature/login | 0 | [0, 1] | – | [1] | yes |
| 2 | login validate | 1 | [1] | [0] | – | no |
| 3 | login form | 1 | [1] | [0] | – | no |
| 4 | main hotfix | 0 | [0] | [1] | – | no |
| 5 | init | 0 | – | – | [1] | no |

Reading it:

- **Row 0** `dev work` has no child → tip. Lane 0 is reserved for the chain
  (`Merge → main hotfix → init`), so the new tip goes to lane 1. Its parent is the merge; lane 1 now
  waits for it.
- **Row 1** the merge is on the chain → lane 0. Lane 1 was waiting for exactly this commit → it ends
  here: `join [1]` (the line from `dev work` bends into the merge's dot). First parent `main hotfix` →
  lane 0. Second parent `login validate` is a merge parent with no waiting lane → allocated the free
  lane 1 next to the merge → `parentLanes [0,1]`.
- **Rows 2–3** commits in lane 1; lane 0 is a pass-through line (the spine waiting for `main hotfix`).
- **Row 4** `main hotfix` returns to lane 0; lane 1 is a pass-through (it waits for `init`).
- **Row 5** `init` is on the chain; lane 1 also waits for it → `join [1]`; no parents → lane 0 freed.

Schematic of that table (● node, │ line, ╯ line bending into the dot):

```
lane  0   1
          ●      dev work
      ●──╯╲      Merge          join from lane 1; 2nd parent edge leaves into lane 1
      │   ●      login validate
      │   ●      login form
      ●   │      main hotfix
      ●──╯       init           lane 1 joins here
```

## 3.6 `IncrementalGraphLayout`: growing the history without redoing it

`layoutRevisionGraph` is O(rows × lanes). Redoing it on every page was cost "C2": 42 ms for the last page at
50k rows, 125 ms at 100k. `IncrementalGraphLayout` returns the **same rows** (same objects) for the rows it
already has and only lays out what was added:

- It saves `state` (lanes + colors + remaining chain) after the last row.
- A row depends only on the rows above it, **except** the active line: `priorityId`'s chain is known only
  as far as history is loaded. Where the chain leaves the loaded rows (its next commit is not read yet),
  lane 0 is given back to other branches — which a longer history, where the line continues, would *not*
  do. So the **first such "fragile" row** (`isFragileRow`) is remembered as a `checkpoint` (state saved
  right before it) and a longer history is laid out again from there. With no fragile row, layout resumes
  from the end.
- `resumeIndex()` returns 0 (lay out everything) when `priorityId` changed, nothing was laid out before,
  the head was missing from the first layout (`isPriorityMissing`), the new list is shorter than the
  resume point, or any kept row differs (`isSameRevisionForLayout`: id, parents, ref names).
- `stateAt()` rebuilds the chain from the new rows when resuming at the checkpoint.

Result per `docs/review/2026-10-15-…`: 50k rows total 1,001 → 59 ms; last page 42.3 → 1.1 ms; and a test
asserts the result equals the full `layoutRevisionGraph` row for row.

## 3.7 Complexity and limits

- Per row: `waitingLaneOf` is `indexOf` over lanes, the pass-through scan and `nearestFreeLane` are
  O(lanes). With the usual few dozen lanes this is cheap; a repository with ~100 simultaneous lanes makes
  it ~100 comparisons per row.
- The file header says it is a simplified, from-scratch port: the original's lane-sharing algorithm is
  "considerably more elaborate". Observable consequences: a non-first parent always gets its own lane
  unless one is already waiting; there is no lane-compaction pass that shifts lines left when a gap opens
  in the middle.
- Octopus merges (≥3 parents) work: every extra parent goes through the same "reuse waiting lane or
  allocate near the merge" branch.
- Order dependence: the algorithm assumes children come before parents. `--topo-order` guarantees that
  (default `git log` date order does not), so it is a hard requirement of the git command (chapter 2). The
  reflog view is the one exception, and it opts out of the graph entirely.
