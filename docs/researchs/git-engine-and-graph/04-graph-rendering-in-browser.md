# 4. Drawing the graph in the browser

"Browser" here is Chromium: the Electron renderer (`apps/desktop/src/renderer`) and the VS Code webview
(`apps/vscode/src/webview`). Both draw the graph with the **same core functions**; the VS Code webview
re-exports an explicit allow-list from core (`apps/vscode/src/shared/graph-core.ts`) and ports the desktop
grid code over its own row type (`webview/browse/graph/graph-model.ts`, `graph-cell.tsx`).

There is no `<canvas>`. Each visible row renders **its own small inline `<svg>`**.

## 4.1 Pipeline from rows to pixels

```
GraphRow[] (core, chapter 3)
   │  IncrementalGraphDecorations.update()              packages/core/.../graph/decorations.ts
   ├─► computeGraphSpans   — wide lane changes spread over several rows     spans.ts
   ├─► computeRelatives + highlightRow — which lines belong to the active branch   relatives.ts
   ├─► laneCount (widest row) and indexOf(commitId)
   ▼
 revision-grid.tsx (desktop) / graph-model.ts (VS Code)
   │  buildGridRows: slot "Uncommitted"/"Staged" rows above HEAD
   │  findHeadLine / getBridges / getHeadPassThrough …       (pseudo-row connector)
   ▼
 VirtualGrid (ui-dom)  — only visible rows exist in the DOM
   ▼
 renderGraphColumn → <GraphCell …/>   one <svg> per row   graph-cell.tsx
```

## 4.2 Virtual scrolling

`packages/ui-dom/src/virtual-grid.tsx`

- Keeps `firstRow = floor(scrollTop / rowHeight)` in state. The window only changes when the first visible
  row changes, so React bails out of the ~`rowHeight-1` scroll events out of every `rowHeight` that stay
  inside one row.
- Renders rows `firstRow - overscan … firstRow + ceil(visibleHeight/rowHeight) + 1 + overscan`
  (overscan 8). A body `div` has the **full** height `rowCount × rowHeight`, so the scrollbar is the real
  one for 100k rows. Only ~40–60 `<svg>`s exist at any time.
- `VirtualRow` is `memo`ized; all handlers go through a `latestProps` ref so they never change identity.
- Row height: 24 px (classic) / 32 px (mac skin) — `ROW_HEIGHT`, `MAC_ROW_HEIGHT` in `revision-grid.tsx`.
- `onVisibleRangeChange(first, last)`: the grid asks for more history when `last >= rows.length - 60`
  (`handleVisibleRange`) → `browse.loadMore()` (+1000 rows, chapter 5).

## 4.3 Geometry

`graph-cell.tsx`

| | classic | mac skin |
|---|---------|----------|
| lane spacing | `LANE_WIDTH = 16` | `MAC_LANE_WIDTH = 18` |
| x of lane *n* | `n*16 + 8` | `8 + n*18 + 9` |
| column width | `lanes*16 + 6` | `lanes*18 + 16` |
| dot | circle/square r = 5.5 | circle r = 5.5; HEAD r = 9 with halo |
| stroke | 2 px | 2 px |

`getGraphColumnWidth(laneCount, style)` is the default column width (no cap). If the user shrinks the
column the graph scrolls horizontally inside it (`graph-scroll-viewport`, wheel handler
`handleGraphWheel`, fade masks at the clipped edges) instead of cutting lines dead.

## 4.4 What one row draws (`GraphCell`)

A row is `height = rowHeight`, `centerY = height/2`. The SVG has `overflow: visible` so the sub-pixel
sliver of a curve that anti-aliasing pushes past the row seam is not clipped (otherwise a hairline gap
shows between two rows' curves). Layers, back to front:

1. `renderPassThrough` — vertical lines for `passThroughLanes`. All segments of one color are merged into a
   **single `<path>`** (`M x y1 V y2 …`) — with ~100 lanes, one `<line>` each meant thousands of elements per
   scroll step.
2. `renderIncoming` — straight stub from the top edge to the dot, unless the commit is a branch tip, or the
   row above only just bent into this lane (then the arrival curve already lands on the dot).
3. `renderArrivals` — the **second half** of the S-curves of the row above's bending edges.
4. `renderJoins` — lines ending at this commit (`joinLanes`), from the lane at the top edge into the dot.
5. `renderBridges` / `renderSpanSlices` — slices of long curves (4.5, 4.7), each in a nested clipped `<svg>`
   extended ½ px above/below to hide anti-aliasing seams.
6. `renderForcedArrival`, `renderOutgoing` — this row's **first half** of each edge to a parent.
7. `renderNode` — the dot.

### The two-halves trick for lane changes

A parent edge whose lane differs from the commit's lane is a single cubic Bézier from the dot
(`ownX, centerY`) to the parent's lane **one row lower** (`parentX, centerY + height`). Rows are
independent SVGs, so it is cut at its midpoint `t = 0.5` (de Casteljau), which is always exactly
`(midX, height)`:

```
getOutgoingPath  (this row, bottom half):
  M ownX centerY  C cp1X centerY+h/4, cp2X centerY+3h/8, midX h
getArrivalPath   (next row, top half):
  M midX 0        C cp1X centerY/4,   cp2X centerY/2,     parentX centerY
```

Straight edges (same lane) are plain `L` lines. `tangentSlide(dx, height)` slides the control points'
X toward the midpoint only when the lane shift is wider than the row is tall (ratio > 1), giving a gentler
diagonal instead of "almost flat, then a sharp hook next to the dot", without moving the split point so the
two halves still meet.

## 4.5 Spreading wide lane changes: `computeGraphSpans`

`features/graph/spans.ts`. A lane change crossing many lanes inside one row squeezes the whole horizontal
distance into one row height. The span pass lets a change take about **one row per `maxLanesPerRow`
(default 2) lanes crossed**; changes of ≤2 lanes keep the single-row bend.

For every edge/join the pass chooses `toRow` such that:

- it does not run past `lastEdgeRow` (the parent's node row, the row before the lane closes, or where
  another edge lands in a lane this edge opens);
- it shortens until the curve passes at least `NODE_CLEARANCE = 0.7` lanes from any dot in rows it
  crosses (`isBlocked`). The curve is sampled 48 times with the **same** Bézier (vertical tangents,
  control points halfway down) the renderer draws, so clearance decisions match pixels.

It returns, per row, which edges/joins/arrivals are "held" (drawn by the span instead of the in-row bend),
which lanes are hidden or cut at the row centre (`hiddenLanes`, `topCutLanes`, `bottomCutLanes`) and the
`GraphSpan` objects crossing it. `GraphCell` turns a `GraphSpan` into one smooth path per row slice
(`getSpanPath`: `M fromX startY C fromX midY, toX midY, toX endY`, clipped to the row).

`isNearAnyNode` was the hot spot: it checks each sample only against the one row offset nearest to it
(a sample can only be within `NODE_REACH = 0.35` of one row) and uses precomputed ease/Y tables.

## 4.6 The active-branch highlight ("draw non-relatives gray")

`features/graph/relatives.ts`, from the original's `IsRelative`/`MakeRelative`.

- **Relatives** = HEAD and every commit reachable from it through parents among the loaded rows
  (`computeRelatives`, one pass because parents come after children). If HEAD is not loaded it returns
  `undefined` and **nothing is dimmed** rather than everything turning gray.
- `highlightRow` walks rows top to bottom with `laneRelative: Map<lane, boolean>`. A line takes the
  relativity of the **child** that started it (as in the original); a lane reached by several children is
  relative if any is. Joins and pass-throughs get their own flags (`joinRelative[]`,
  `passThroughRelative[]`). A span landing in an already-occupied lane defers its relativity until the row
  where it lands (`deferred`).
- The UI maps relative → `getLaneColor(slot)`, not relative → `--gitext-app-graph-non-relative-branch`
  (`#d3d3d3` fallback). `nonRelativeDimmingOf(settings)` switches dimming of graph / ref labels / messages.

## 4.7 The "Uncommitted changes" and "Staged changes" rows

They are not commits and have no layout row. `buildGridRows` (`browse-window.tsx`) inserts them
**directly above the HEAD commit's row** (wherever HEAD sits in a date-mixed list; at index 0 when HEAD is
not loaded). In the graph:

- They draw dots in `head.pseudoLane` — HEAD's lane, or an adjacent free lane if HEAD's lane is busy.
  Working tree = hollow dashed circle, index = solid dot.
- `getHeadPassThrough` **borrows HEAD's pass-through lanes** and draws them straight through the pseudo rows,
  because HEAD sits in exactly the same set of lanes directly below. The original treats them as literal
  graph nodes, so unrelated branches pass them naturally; borrowing reproduces that without teaching the
  layout about synthetic rows.
- The commit directly above the pseudo rows has its lane-changing edges drawn as a **bridge**
  (`GraphBridge`): one S-curve from that node to HEAD's row, crossing the pseudo rows, each crossed row
  drawing its slice (`getBridgePath`). The `GraphSpanGap { beforeRow, rows, lane }` tells
  `computeGraphSpans` about the extra drawn rows so spans cross them correctly.
- `forceIncoming`, `forceOutgoing`, `forcedOutgoingLane`, `forcedArrivalLane` handle the connector between
  pseudo rows and HEAD, drawn dashed in the classic style, solid in the mac style.

## 4.8 Node shapes and states

- Commit with a branch or tag (`hasRefs`) → **rounded square**; otherwise circle (the original's rule).
- HEAD: classic = a 2 px outline in the text color; mac = larger circle with a halo.
- Selected: a white node stroke (classic).
- The merge/commit distinction is **not** shown by shape; only refs change it.
- Ref badges (branch/tag/remote chips) are in the message column (`ref-labels.tsx`), not in the graph.

## 4.9 Colors and themes

Slot → CSS color in `getLaneColor(slot)`:

- Slots 0–6: `var(--gitext-app-graph-branch-N, <fallback hex>)` (theme-written by `theme.ts`, derived from
  the original's `AppColor.GraphBranch1..7`).
- Slots 7–15 (families): `var(--gitext-branch-family-<name>, <fallback>)`.
- Non-relative: `--gitext-app-graph-non-relative-branch`.

Hex fallbacks exist so the graph is never uncolored before the theme is applied.

## 4.10 How the renderer avoids redoing work

- **`IncrementalGraphDecorations`** (module-level singleton per app; one grid on screen) updates spans,
  highlights, widest-lane count and the id → row index map only for rows that changed. Rows are compared by
  object identity (`countSameRows`); it re-does a short stretch before the first changed row because a span
  reaches only a few rows back. Highlight state is checkpointed every 256 rows (`HIGHLIGHT_CHECKPOINT_EVERY`)
  so an update resumes near its first changed row. `incremental.test.ts` asserts equality with the full
  computation row by row.
- **Row objects reused:** `buildCommitRows` returns the previous `GridRow` when revision and graph are the
  same objects, so "load more" allocates only the new rows.
- **Memoized `renderCell`**: depends only on what cells show, not the whole `BrowseContext` (which is a new
  object each render).
- Measured (review doc 2026-10-15): decorations for all pages to 50k rows 984 → 91 ms; last page 45.6 →
  2.1 ms; renderer-side items that grew with rows (highlights 580 ms, spans 300 ms, …) became flat.

## 4.11 VS Code differences

- Same `GraphCell` drawing and the same core calls, but the webview cannot import `@gitext/core` in general
  (ESLint rule `vscode-webview-is-browser-only`); only the `graph-core.ts` allow-list.
- Refs reach the webview as `GridRefModel` (name, kind, isCurrent, family) built by the host
  (`view-models.ts`); `GridRowModel.graph` is the core `GraphRow` sent as JSON.
- The webview holds the previous page and passes `{ token, count }` as `base`; the host sends only changed
  rows (chapter 5).
