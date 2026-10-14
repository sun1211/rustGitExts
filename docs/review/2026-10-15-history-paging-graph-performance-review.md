# Performance review: paging the history and drawing the graph, desktop and VS Code (2026-10-15)

**Scope:** everything that runs when the revision grid loads, pages ("load more") and scrolls a long
history, in both apps:

- `git log` and the way pages are read from it;
- graph layout, spans (lines spread over several rows), the active-branch highlight;
- the page sent to the UI (Electron IPC, VS Code `postMessage`);
- row building and drawing in the desktop renderer and the VS Code webview.

**Commit:** `c238886` on `main`, "perf: stream history, page incrementally and draw the graph in
O(page) in desktop and VS Code". Parent: `cdbfe9c`.

**Follows:** [2026-10-02 graph performance review](2026-10-02-graph-performance-review.md). That review
made one page cheap. Its section 4 left "Load more re-sends the whole page" as the next step. This
review makes every page *after* the first cheap, so the cost of a page no longer grows with the number
of rows already loaded.

**Machine and data:** Apple M1, macOS 27, Node 24, Electron 36. Synthetic histories with 8–40
concurrent branches, 10k–200k commits (see section 6). Each "before" number is the parent commit, run
through the same script on the same data.

**Constraint:** the graph must look exactly as before. Every rewritten graph function is checked
against the original over thousands of generated histories, and its output must be identical
(section 7.2).

---

## 1. Results

| Scenario | Before | After |
|---|---|---|
| Desktop, 100k commits, paged to 50k rows | 36.0 s; last page 1,789 ms | 2.4 s; last page 46 ms |
| Desktop, 20k commits, paged to 19k rows | 5.2 s; last page 485 ms | 0.87 s; last page 44 ms |
| Desktop scroll CPU, 6× throttled (20k / 100k) | 5.7 s / 7.3 s | 3.0 s / 3.0 s |
| VS Code webview, 20k commits, paged to 19k rows | 4.9 s; 116 MB over `postMessage` | 0.91 s; 11.6 MB |
| VS Code webview scroll CPU, 6× throttled | 5.3 s | 1.4 s |
| VS Code host, 20k, paged to 20k rows | 1,226 ms; 128 MB of replies (last one 12 MB) | 381 ms; 12.2 MB (≈600 KB a page) |
| VS Code host, 100k without commit-graph, paged to 10k | 4,315 ms (≈430 ms a page); 33.5 MB | 558 ms (401 ms first page, then ≈18 ms); 6.1 MB |
| `RevisionService`, 100k without commit-graph, 20 pages | 8,084 ms (≈390 ms every page) | 642 ms (468 ms first page, then ≈9 ms) |
| `RevisionService`, 100k with commit-graph, 20 pages | 438 ms | 237 ms |

The main gain is in how cost grows, more than in speed at a small size:

- **Before:** page *k* cost O(*k* × page size), so paging to *n* rows cost O(*n*²).
- **After:** page *k* costs O(page size), so paging to *n* rows costs O(*n*).

The "last page" column shows it: 1,789 ms → 46 ms at 50k rows. The time of a page is now about the
same whether it is the 2nd or the 50th.

---

## 2. What was slow and how it was fixed

Each change has a short comment at the point where it happens in the code.

### C1. Every page restarted `git log`, and git re-sorted the whole history

**Cause:**

- `RevisionService` read "load more" as `git log --skip=<rows loaded> -n <page>`, a new process for
  every page.
- The grid uses `--topo-order`. Without git's commit-graph file, `--topo-order` must load and sort
  every commit before it prints the first one, whatever `--skip` is.

  | 100k commits, `--topo-order --all -n 1000` | no commit-graph | with commit-graph |
  |---|---:|---:|
  | `--skip=0` | 0.93 s | 0.01 s |
  | `--skip=19000` | 0.89 s | 0.02 s |

- So every page paid for a full history walk: ~0.4 s per page at 100k, ~0.9 s at 200k.

**Fix:** `packages/core/src/git/log-stream.ts` (new), `GitModule.openLogStream`,
`CliGitRepository.openRevisionStream`, and `StreamedQuery` in `services/revision-service.ts`.

- **One process per query.** A query (filter without `maxCount`) keeps one `git log` open. A bigger page
  reads only the rows it adds, from where the last page stopped. git walks the history once.
- **Backpressure:** between pages nothing reads git's stdout, so git blocks on a full pipe and uses no
  CPU until the next page is read.
- **stderr is drained from the start,** so git never blocks on a full stderr pipe while stdout is paused.
- **Decoding:** records are split on the NUL byte (`-z`) and decoded up to the last complete record. A
  record split across two chunks waits for the rest.
- **Failure:** a non-zero exit becomes a `GitError` with redacted argv and stderr, just like
  `runGit`. A stream closed on purpose is not a failure.
- **Lifetime:**
  - At most 3 queries keep a process open (`MAX_OPEN_QUERIES`): the grid's, and one or two from
    dialogs. The least recently used query is closed.
  - Every repository event except `worktree` closes all streams, because the history may have changed.
  - `RevisionService.dispose()` closes them when the repository is closed (desktop
    `workspace-service.closeRepository`, VS Code `repository-registry` release).
  - A read cut short because an event closed its stream is retried on a fresh stream (up to 3 times),
    so a refresh never returns a truncated page.
- **Fallback:** engines without `openRevisionStream`, and unbounded reads, still use the old cached
  `--skip` path.
- **HEAD lookup:** HEAD is now resolved at the same time as the log is read, not after it. That takes
  one git process off the critical path.

### C2. Every page laid out the whole graph again

**Cause:** `layoutRevisionGraph` ran over every loaded row on every page: 42 ms for the last page at
50k rows, 125 ms at 100k.

**Fix:** `IncrementalGraphLayout` in `features/graph/layout.ts`. The per-row step of the old function
was extracted into `layoutRow` without changing it, and both the full and the incremental layout use it.

- **Reuse:** if the new history starts with the rows of the previous call (same id, parents and
  ref names), those rows are kept as the very same `GraphRow` objects and layout resumes after them.
- **The active-branch lane:** HEAD's line gets the first lane. That line is known only as far as the
  loaded history goes. A row on that line whose first parent is not loaded yet is *fragile*: a longer
  history can change it. The layout saves its state just before the first fragile row and resumes
  from that checkpoint, rebuilding the active line from the longer history.
- **When it starts from 0:** HEAD changed, the history differs in its kept prefix, it got shorter, or
  HEAD was not loaded at all (then no lane was reserved, and a history that includes HEAD would
  reserve it from the first row).
- **Result:** 65.7% of rows were reused as the same objects across the equivalence runs. All pages to
  50k: 1,001 → 59 ms. Last page: 42.3 → 1.1 ms.

### C3. Spans and highlights were recomputed over every row, in both apps

**Cause:**

- The desktop renderer and the VS Code webview each called `computeGraphSpans`,
  `computeRelatives` and `computeGraphHighlight` over all loaded rows whenever the rows changed.
- They also scanned all rows for the graph width and built a row-index map of all rows.
- Profile of the desktop renderer while paging to 50k (49 pages): highlights 580 ms, spans 300 ms,
  commit-info child scan 213 ms, graph width 112 ms, selection lookup 91 ms. Every item grew with each page.

**Fix:** `features/graph/decorations.ts` (new): `IncrementalGraphDecorations`, used by both apps.

- **Spans:** a span reaches only a few rows (about one per `maxLanesPerRow` lanes it crosses). Only a
  window before the first changed row is recomputed, and the result is spliced into the kept prefix.
  The full computation can emit one entry past the last row (an edge into a lane the last commit opens).
  The window keeps that entry too, so the output stays identical.
- **Highlights:** the relatives/highlight pass saves its state every 256 rows
  (`HIGHLIGHT_CHECKPOINT_EVERY`) and resumes from the checkpoint before the first changed row. Reference
  counts of relatives are copied with the state. `relatives.ts` was split into `highlightRow`,
  `createHighlightState` and `copyHighlightState` so the full and incremental passes share the per-row
  code.
- **`laneCount`:** `laneCountUpTo[i]` holds the lanes needed by rows `0..i`, so a page only extends it.
- **`indexOf`:** the commit-to-row map is extended per page, not rebuilt.
- **Result:** decorations for all pages to 50k: 984 → 91 ms. Last page: 45.6 → 2.1 ms.

### C4. The span clearance check allocated and looped too much

**Cause:** for every candidate length of every wide lane change, `computeGraphSpans` sampled the curve
and checked each sample against every row in between, allocating points as it went. It was most of
the time spent on spans.

**Fix:** `features/graph/spans.ts`.

- A sample lies within `NODE_REACH` (less than half a row) of at most one row, so it is checked only
  against that row's node (`isNearAnyNode`).
- The curve's horizontal ease (`CURVE_EASE`) is computed once, and the vertical offsets once per
  height. The arithmetic is the same as before, so every decision is bit-for-bit the same.
- **Result:** spans in a full recompute are 1.6–2.6× faster, with no allocation per sample.

### C5. Every page re-sent every loaded row

**Cause:**

- Each "load more" returned rows 0..*n*. At 20k rows the VS Code host sent 12 MB in one reply and
  128 MB in total.
- On desktop the reply crosses the context bridge, which copies it.
- In VS Code, `postMessage` turns it into JSON and back.

**Fix:** incremental pages, end to end.

- **Core (`RevisionService`):**
  - Every page sent to an incremental caller gets a `token`.
  - The caller sends back `base: { token, count }`: the page it holds and how many of its rows it kept.
  - The service compares the new page with the page that token names, *by content* (`isSameData`),
    and returns only the rows after the identical leading stretch, plus `reused`.
  - Comparing by content also helps a refresh: it re-reads the history from scratch but usually finds
    the same rows, and then sends nothing new.
- **Token safety:** the token prefix is a timestamp plus a random value per service instance. A token
  from another repository, or from before a host reload, can never match, so rows from another history
  are never reused.
- **React (`packages/react`):** `useRevisions` keeps the last page, passes it as the base, and merges
  the reply (`mergeRevisionPage`). `GitExtServices.getRevisions(filter, incremental?)`.
- **Desktop main:** `service-map.ts` `toIncrementalOptions` validates the untrusted IPC argument. A
  malformed base is treated as "not incremental", and the whole page is sent.
- **VS Code:** see section 3.

### C6. Renderer work that grew with the rows loaded

**Fix:** desktop renderer and `packages/ui-dom`.

- **`VirtualGrid` (`ui-dom`):**
  - Scroll state is kept as the first visible row, not the pixel offset, so most scroll events cause
    no React render at all.
  - Rows are memoized (`VirtualRow`).
  - Row event handlers are stable. They read the latest props from a ref that is set in
    `useLayoutEffect`, so a handler never sees values from a render React has not committed.
- **`revision-grid.tsx`:** uses the shared decorations (`HighlightLookup`, `GraphSpans` with an
  `indexOf` function) and gets its graph width from `laneCount`. `renderCell` dependencies were
  narrowed so a page does not re-render every visible cell. The `selectedIndexes` lookup exits early.
- **`browse-window.tsx`:** `buildCommitRows` reuses the row objects of unchanged revisions, and
  `resolveSelection` exits early.
- **`commit-info.tsx`:** the child-commit lookup is memoized instead of scanning every row on each
  render.

### C7. Commit-graph moved to core and is now written by VS Code too

**Cause:** C1 depends on the commit-graph file, which the desktop main process wrote
(`apps/desktop/src/main/commit-graph.ts`). The VS Code host never wrote it, so a VS Code user without
`git gc`/`git maintenance` paid the full sort on the first page.

**Fix:** `packages/core/src/services/commit-graph.ts`, `ensureCommitGraph(session, fileSystem, now)`.

- The desktop file was deleted. Desktop `main/index.ts` and the VS Code `repository-registry` both call
  the core function, each passing its own file system.
- It writes the file when it is missing or more than 24 hours old.
- It does nothing when `core.commitGraph=false`.
- It finds the file through `rev-parse --git-path`, so it works for linked worktrees and
  `GIT_OBJECT_DIRECTORY`.
- A split graph (`commit-graph-chain`) counts as present.
- One write per repository runs at a time, and it never throws.

---

## 3. VS Code: what applies and how it was applied

Every desktop improvement was checked against `apps/vscode`.

| Improvement | Desktop | VS Code |
|---|---|---|
| One open `git log` per query (C1) | ✅ | ✅ The host uses the same core `RevisionService` |
| Incremental pages (C5) | ✅ | ✅ Contract `RevisionPageBaseModel`, `RevisionPageModel.token/reused`; host `browse-services.ts`; webview `hooks.ts` (`pageBaseOf`, `mergeRevisionPage`) |
| Incremental layout (C2) | ✅ | ✅ Through core |
| Incremental spans and highlights (C3) | ✅ | ✅ `webview/browse/graph/graph-model.ts` uses `IncrementalGraphDecorations` (exported through `shared/graph-core.ts`) |
| Row objects reused across pages | ✅ `buildCommitRows` | ✅ `grid-entries.ts` and `RevisionGrid.tsx` cache entries in a `WeakMap` by revision |
| Rows skip re-rendering while scrolling | ✅ `VirtualGrid` | ✅ `RevisionGrid.tsx`: memoized `GridEntryRow`, memoized `GridContext`, stable handlers |
| Commit-graph written on open (C7) | ✅ (already) | ✅ **New**: `repository-registry.ts` |
| Streams closed when a repository is released | ✅ | ✅ `repository-registry.ts` disposes `revisions` on `releaseSession` |
| `contain: layout style` on rows | ❌ Measured no gain, reverted | ✅ `vscode.css` `.grid-row`: about −20% scroll CPU |

**VS Code-specific host details** (`host/services/browse-services.ts`):

- **`toPageBase(unknown)`** validates the base sent by the webview: an object, a string token, and a
  non-negative integer count. Anything else, `null` included, means "not incremental".
- **`refsKey` guard:** the host turns revisions into row models that include ref labels. A base is only
  used if the refs are the same as when that page was sent. Otherwise rows the webview kept could show
  stale branch or tag labels.
- **`hasMore`** is based on the total number of rows the webview holds, not on the length of the
  incremental reply.

### Bugs found while applying it

**V1. `null` base crashed `getRevisions` (would have broken history in real VS Code).**

- VS Code's `postMessage` uses JSON, which turns `undefined` into `null`. The first page has no base,
  so the host received `null` and crashed with "Cannot read properties of null (reading 'token')".
- The unit-test transport passes `undefined` through, so no unit test saw it. The Chromium webview
  benchmark (section 6, L5), which encodes messages as JSON like VS Code, caught it.
- Fixed by `toPageBase`. A test now covers `null` and malformed bases.

**V2. An automatic selection could replace a row the user had just clicked.**

- When the panel opens, it selects a default row and then jumps to HEAD once HEAD's row is loaded. A
  click made while the first page was arriving could be overridden by that jump.
- Row handlers could also read values from a render React had not committed yet.
- **Fix in `BrowsePanel.tsx`:**
  - `selectionRef` holds the current selection, so the default selection only applies when nothing is
    selected.
  - `userPicks` counts clicks. An automatic reveal notes the count when it is requested and is dropped
    if the user clicked since.
- **Fix in `RevisionGrid.tsx`:** handlers read the latest values from a ref set in `useLayoutEffect`.
- **Result:** the full VS Code suite, run 5 times each, failed in 4 of 5 runs before and 0 of 5 after.

---

## 4. Behavior changes

### B1. `getRevisions` takes an optional incremental argument and may return only new rows

- **Who it affects:** only callers that pass `{ base }`. Without it, a whole page is returned as before.
- **What callers get:** with a base, the reply has `token`, and `reused` when rows were kept. The rows in
  the reply are the rows after `reused`.
- **What callers must do:** keep their first `reused` rows and append the reply (`mergeRevisionPage` in
  both apps does this).

### B2. A `git log` process may stay open between pages

- **How many:** up to 3 per repository.
- **When they stop:**
  - when the history is read to its end;
  - on any repository event other than a working-tree change;
  - when the repository is closed.
- **Cost while open:** none. The process is blocked writing to its pipe.

### B3. The VS Code extension writes git's commit-graph file

This is the same as the desktop app (2026-10-02 review, B3). Opening a repository in VS Code may add or
refresh `.git/objects/info/commit-graph`, the same file `git gc` and `git maintenance` write. Setting
`core.commitGraph=false` turns this off.

### B4. VS Code: a click is never undone by the automatic HEAD jump

See V2.

---

## 5. What was measured and left as it is

| Cost | Size | Why it was left |
|---|---|---|
| Desktop context-bridge copy of a reply | ~8 ms per page | Does not grow with history; the reply is now just the new rows |
| One forced toolbar layout per page (desktop) | ~4.5 ms | Does not grow with history |
| React re-render of the browse window per page (desktop) | ~15 ms | Does not grow with history |
| First page without commit-graph | ~0.4–0.9 s at 100k–200k | git's own sort; C7 writes the file in the background so later opens are fast |
| Full layout when HEAD changes or the history is rewritten | same as before the change, 1.1–1.6× faster | Correctness requires starting from row 0 |
| `contain: layout style` on desktop rows | no measured gain | Reverted (kept in VS Code, where it helped) |

**Correction to an early estimate:** a clean re-run showed the gain for a full layout recompute is
1.1–1.6×, not the 1.3–2× first reported. The gain for highlights is 1.1–1.4×. The large gains come from
the incremental work (C1, C2, C3, C5), not from faster full recomputes.

---

## 6. How it was measured

Five layers. Each layer catches what the one below cannot.

| Layer | What runs | Real git | Real UI | Answers |
|---|---|---|---|---|
| L1 pure functions | `layoutRevisionGraph`, `computeGraphSpans`, `computeGraphHighlight`, incremental classes on generated DAGs | no | no | Algorithm speed and how it scales with commits and branches |
| L2 equivalence | Old and new function on the same input, `JSON.stringify` compared | no | no | Is the output exactly the same? |
| L3 service | `RevisionService` + `CliGitRepository` + `NodeGitRunner` paging a real repository | yes | no | Cost of one page in git, parsing and layout |
| L4 host | VS Code `createBrowseServices` paging like the webview | yes | no | Per-page time and bytes sent (JSON size of each reply) |
| L5 app | Desktop: Playwright + Electron. VS Code: the production webview bundle in Chromium, connected to the real host services | yes | yes | Time per "load more" as the user sees it, and renderer CPU while scrolling |

**Test data:**

- **Generated DAGs (L1, L2):** a main line plus up to *N* open feature branches. At each step a seeded
  random draw picks one of:
  - open a branch (15%);
  - merge one into main (15%);
  - commit on a branch (50%);
  - commit on main (the rest).

  Output is newest first. The sizes used were 10k/8, 50k/8, 50k/40 and 100k/20 (commits/branches),
  with HEAD at the top, deep in the history, or absent.
- **Real repositories (L3–L5):** the same kind of history written with one `git fast-import` run: 20k,
  100k and 200k commits, 12 branches.
- **Commit-graph state:** each repository is named by whether it has a commit-graph file (`nocg-100000`
  has none), and the state is checked with `ls .git/objects/info/` before each run. The file changes
  git's cost by up to 90× (table in C1).

**Calculations:**

| Metric | How it is computed |
|---|---|
| Function time | `performance.now()` around one call; **median of 7** runs |
| Speed-up | old median / new median |
| Per-page time (L3, L4) | one `getRevisions(maxCount = n)` call, paging 1,000 rows at a time, with the previous reply as the base |
| Per-page time (L5) | from setting `scrollTop = scrollHeight` until the grid's row count grows, polled every 2 ms |
| Paging total | sum of per-page times; the **last page** is reported separately to show growth |
| Bytes sent (L4, L5) | `JSON.stringify(reply).length`, which is what `postMessage` serializes |
| Scroll CPU (`busyMs`) | 400 steps of `scrollTop += 7` px, one per animation frame. The CPU is throttled 6× through the DevTools protocol (`Emulation.setCPUThrottlingRate`) and profiled with 200 µs sampling. `busyMs` sums the samples that are not idle. Average of 3 runs (noise is about ±10%) |
| Hot spots | the same profile summed per function (self and inclusive time); anonymous functions grouped by file:line |
| Reuse rate | rows of a new layout that are the same objects (`===`) as the previous layout's, divided by all rows |

The CPU is throttled because an unthrottled M1 keeps up at 60 Hz with either version, so frame times
look the same even when one does twice the work.

**Rules followed:**

- Run A and B through the same script, one after the other, on an idle machine.
- Rebuild right before every measured run. A forgotten rebuild once made an "after" run actually
  "before". It was caught and re-measured.
- Revert a change with no measured gain.
- Compare flaky tests by A/B flake rate.

### 6.1 Pure functions, full recompute (L1, median of 7)

| History | Step | Before (ms) | After (ms) | Speed-up |
|---|---|---:|---:|---:|
| 10k, 8 branches | layout / spans / highlight | 9.4 / 4.7 / 3.4 | 5.8 / 1.8 / 2.6 | 1.6× / 2.6× / 1.3× |
| 50k, 8 branches | layout / spans / highlight | 39.5 / 20.2 / 19.2 | 34.7 / 12.4 / 14.1 | 1.1× / 1.6× / 1.4× |
| 50k, 40 branches | layout / spans / highlight | 74.6 / 81.3 / 32.7 | 67.1 / 36.1 / 30.6 | 1.1× / 2.3× / 1.1× |
| 100k, 20 branches | layout / spans / highlight | 122.4 / 101.5 / 57.7 | 106.3 / 48.0 / 54.2 | 1.2× / 2.1× / 1.1× |

### 6.2 Incremental vs full while paging (L1, 1,000 rows per page)

| History | Layout, all pages | Decorations, all pages | Last page: layout | Last page: decorations |
|---|---:|---:|---:|---:|
| 50k, 8 branches | 1,001 → 59 ms | 984 → 91 ms | 42.3 → 1.1 ms | 45.6 → 2.1 ms |
| 100k, 20 branches | 6,010 → 229 ms | 7,033 → 306 ms | 125.5 → 1.5 ms | 122.3 → 3.1 ms |

### 6.3 Service, host and apps (L3–L5)

See the table in section 1.

---

## 7. Verification

### 7.1 Unit and e2e tests

- **`pnpm check`:** passes (boundaries, typecheck, lint, unit tests, `lint:render`; 28 tasks). It shows
  one dependency-boundaries warning (`e2e/support` circular import), which is also on the parent commit.
- **`check:e2e-coverage`:** its audit failures are the same as on the parent commit.
- **New tests:**
  - `packages/core/test/git/log-stream.test.ts`: records split anywhere, even inside a multi-byte
    character; reads only as far as a page needs; exhaustion; concurrent reads stay in order; git
    failure becomes a `GitError` with stderr; `close()` stops git and is not a failure.
  - `packages/core/test/features/graph/incremental.test.ts`: `IncrementalGraphLayout` and
    `IncrementalGraphDecorations` against the full computations, on growing, re-read, shrinking and
    replaced histories. This is a smaller version of the L2 harnesses.
  - `packages/core/test/services/commit-graph.test.ts`: missing file, fresh and stale files, split
    chain, `core.commitGraph=false`, and failures that must not throw.
  - `packages/core/test/services/revision-service.test.ts`:
    - incremental pages: only the new tail on "load more"; no rows for a refresh that re-read the same
      history; a resend from the first changed row; a whole page for an unknown token; never more
      rows reused than the caller holds;
    - streaming: each "load more" read from the same stream (never `--skip`); the end of the history;
      a fresh stream after a repository event; a few queries kept open; `dispose` stops every
      `git log`.
  - `packages/react/test/hooks.test.tsx`: `mergeRevisionPage`.
  - `apps/vscode/test/webview/revision-page.test.ts`: the webview merge.
  - `apps/vscode/test/unit/browse-services.test.ts`: incremental pages through the host, refs change,
    `null` and malformed base.
  - `apps/desktop/e2e/long-history.test.ts`: 2,600 commits paged in the real app. It checks row order
    across both page seams, a graph on every row, and incremental replies across the real IPC.
- **Full desktop e2e suite:** 662 passed, 10 failed. The parent commit fails the same 9 tests
  identically on this machine, so these are not regressions:
  - About dialogs;
  - mac-design toolbar, tooltip and settings;
  - native toolbar;
  - command log;
  - settings checklist.
- **VS Code suite flake rate:** 4/5 runs with a failure before, 0/5 after (V2).

### 7.2 Equivalence: the graph is exactly the same

Before editing, the original graph modules were copied aside. Each harness imports old and new side
by side and compares `JSON.stringify` output, which also compares key order and array lengths.

| Harness | Compares | Cases | Result |
|---|---|---:|---|
| `equiv.ts` | `layoutRevisionGraph` and `computeGraphSpans`, old vs new. 60 histories × 3 HEAD positions × 2 page cuts × 3 gap variants × 3 `maxLanesPerRow` | 3,240 | identical |
| `equiv-hl.ts` | `computeGraphHighlight`, with and without spans | 200 | identical |
| `equiv-inc.ts` | `IncrementalGraphLayout` on a growing history vs a full layout of the same rows. Also re-read, shrunk and replaced histories | 6,200 | identical; 65.7% of rows reused |
| `equiv-deco.ts` | `IncrementalGraphDecorations` vs full spans, relatives, highlight, lane count and row index; with and without the gap, highlight on and off | 11,232 | identical (after fixing the one-past-end span entry, C3) |

---

## 8. Changed files

| Area | Files |
|---|---|
| Core git | `git/log-stream.ts` (new), `git/module.ts` (`openLogStream`), `git/parsers/log.ts` (`parseLogRecord` exported), `git/index.ts`, `engines/cli.ts` and `engines/git-repository.ts` (`openRevisionStream`) |
| Core graph | `features/graph/layout.ts` (`layoutRow`, `IncrementalGraphLayout`), `features/graph/spans.ts` (clearance check), `features/graph/relatives.ts` (per-row highlight), `features/graph/decorations.ts` (new), `features/graph/index.ts` |
| Core services | `services/revision-service.ts` (streams, incremental pages, `dispose`), `services/commit-graph.ts` (new, moved from desktop), `services/workspace-service.ts`, `services/index.ts` |
| React | `context.tsx`, `hooks.ts` (`mergeRevisionPage`, base passing) |
| ui-dom | `virtual-grid.tsx` |
| Desktop main | `index.ts`, `service-map.ts` (`toIncrementalOptions`), `commit-graph.ts` (deleted) |
| Desktop renderer | `browse/browse-window.tsx`, `browse/commit-info/commit-info.tsx`, `browse/revision-grid/revision-grid.tsx` |
| VS Code host | `host/repositories/repository-registry.ts`, `host/services/browse-services.ts`, `host/services/view-models.ts`, `shared/service-contract.ts`, `shared/graph-core.ts` |
| VS Code webview | `webview/browse/BrowsePanel.tsx`, `RevisionGrid.tsx`, `graph/graph-model.ts`, `grid/grid-entries.ts`, `hooks.ts`, `webview/vscode.css` |
| Tests | listed in section 7.1 |

43 files, +2,487 / −504 lines.

---

## 9. How to reproduce

The benchmark scripts are not in the repository. Their full source is in Appendix A. Copy them into a
scratch folder outside the checkout (`$BENCH`). `$GX` is this checkout. Every script is TypeScript,
bundled on the fly with the repository's esbuild, so it imports source directly and needs no build of
its own.

```bash
pnpm i
# Electron binary incomplete after a fresh install? (dist/ is ~256 KB, no path.txt)
unzip -q ~/Library/Caches/electron/*/electron-v36.9.5-darwin-arm64.zip -d node_modules/electron/dist
printf "Electron.app/Contents/MacOS/Electron" > node_modules/electron/path.txt

bundle() { $GX/node_modules/.bin/esbuild "$1" --bundle --platform=node --format=esm --outfile="${1%.ts}.mjs" \
  --log-level=error --banner:js="import { createRequire } from 'module'; const require = createRequire(import.meta.url);"; }

# Snapshot the old graph modules (from the parent commit) for L1/L2
for m in branch-family index layout relatives spans; do
  git -C $GX show cdbfe9c:packages/core/src/features/graph/$m.ts > $BENCH/orig/$m.ts
done
sed -i '' "s#\"../../domain/#\"$GX/packages/core/src/domain/#g" $BENCH/orig/*.ts

# L1 + L2
bundle ab.ts && node ab.mjs                    # table 6.1
bundle equiv.ts && node equiv.mjs              # each equiv-* must print "identical"
bundle equiv-hl.ts && node equiv-hl.mjs
bundle equiv-inc.ts && node equiv-inc.mjs
bundle equiv-deco.ts && node equiv-deco.mjs
bundle bench-deco.ts && node bench-deco.mjs    # table 6.2

# Real repositories
node mkrepo.mjs $BENCH/repos/perf-20000 20000
node mkrepo.mjs $BENCH/repos/nocg-100000 100000   # never open it in the app: keeps it without a commit-graph

# L3: service, stream vs the old --skip path in the same build
bundle svc.ts && node svc.mjs $BENCH/repos/nocg-100000 20000 stream && node svc.mjs $BENCH/repos/nocg-100000 20000 skip

# L4: VS Code host; run the same script in a worktree of cdbfe9c for "before"
node vscode-host.mjs $BENCH/repos/perf-20000 20000 new-20k

# L5 desktop: copy perf-e2e.test.ts to apps/desktop/e2e/zz-perf.test.ts (never commit it)
pnpm --filter @gitext/desktop... build
cd apps/desktop && PERF_COMMITS=100000 PERF_LOAD_TO=50000 PERF_LABEL=new-100k \
  npx vitest run --config vitest.e2e.config.ts e2e/zz-perf.test.ts
# PERF_PROFILE_PAGING=1 also writes paging-profile.json → node profsum.cjs paging-profile.json 40

# L5 VS Code: production webview bundle in Chromium, real host in Node
(cd apps/vscode && node esbuild.mjs)
node vscode-webview.mjs $BENCH/repos/perf-20000 19000 new-19k
```

For an A/B run: rebuild A, run A, rebuild B, run B, on an idle machine. Never leave a scratch test in
`e2e/` during a full-suite run.

---

## 10. Possible next steps

- **Fixed per-page costs (desktop):** about 27 ms in total (bridge copy, toolbar layout, browse-window
  re-render). Most of it is the re-render; narrowing what a new page invalidates in `browse-window.tsx`
  would reduce it.
- **First page on a repository never opened before:** it still pays git's full sort when there is no
  commit-graph. The file is written in the background, so only the first open is slow. Showing the
  first rows sooner would mean reading in git's default order (no `--topo-order`), which git can
  print before walking everything. That changes the order of the rows and the graph, so it is a
  product decision.
- **Measuring inside a real VS Code window:** VS Code was measured in Chromium with the real host code.
  Inside VS Code the message channel adds its own cost, but it scales with bytes sent, and those fell 10×.

---

## Appendix A — benchmark sources

The exact scripts that produced the numbers in this review. They live outside the repository (a scratch folder, `$BENCH`): copy them there, replace `/path/to/gitextension` with this checkout and `/path/to/scratch` with `$BENCH`, then run them as in section 9. `orig/` is the snapshot of the old graph modules made in section 9.

### A.1 `gen.ts` — generated DAG (L1, L2)

```ts
// Synthetic history: a main line, many concurrent feature branches forking from main and merging back.
export interface Rev { objectId: string; parentIds: string[]; refs: never[]; [k: string]: unknown }
function rng(seed: number) { return () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; }; }
let n = 0;
const id = () => (n++).toString(16).padStart(40, "0");
export function generate(total: number, concurrency: number, seed = 1): Rev[] {
  const r = rng(seed);
  const created: Rev[] = [];
  const mk = (parents: string[]) => { const rev = { objectId: id(), parentIds: parents, refs: [] as never[], subject: "s", authorUnixTime: 0, commitUnixTime: 0 }; created.push(rev); return rev.objectId; };
  let main = mk([]);
  const branches: string[] = [];
  while (created.length < total) {
    const p = r();
    if (branches.length < concurrency && p < 0.15) { branches.push(main); continue; }
    if (branches.length > 0 && p < 0.3) { const i = Math.floor(r() * branches.length); main = mk([main, branches[i]!]); branches.splice(i, 1); continue; }
    if (branches.length > 0 && p < 0.8) { const i = Math.floor(r() * branches.length); branches[i] = mk([branches[i]!]); continue; }
    main = mk([main]);
  }
  // git log order: newest first
  return created.reverse().map((rev) => ({ ...rev, objectId: rev.objectId, parentIds: rev.parentIds })) ;
}
export const headOf = (revs: Rev[]) => revs.find((r) => true)!.objectId;
```

### A.2 `mkrepo.mjs` — real repository via `git fast-import`

```js
import { execFileSync } from "node:child_process"; import { mkdirSync } from "node:fs";
const [dir, totalArg] = process.argv.slice(2); const TOTAL = Number(totalArg);
mkdirSync(dir, { recursive: true }); execFileSync("git", ["init", "-q", "-b", "main", dir]);
let seed = 7; const r = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
const out = []; let mark = 0, time = 1_600_000_000;
const commit = (parents) => { mark++; time += 60; const msg = `Commit ${mark} subject line with some words`;
  out.push("commit refs/heads/tmp", `mark :${mark}`, `committer P <p@example.com> ${time} +0000`, `data ${msg.length}`, msg);
  if (parents[0] !== undefined) out.push(`from :${parents[0]}`); for (const p of parents.slice(1)) out.push(`merge :${p}`);
  out.push("M 644 inline f.txt", `data ${String(mark).length}`, String(mark), ""); return mark; };
let main = commit([]); const branches = [];
while (mark < TOTAL) { const p = r();
  if (branches.length < 12 && p < 0.15) { branches.push(main); continue; }
  if (branches.length > 0 && p < 0.3) { const i = Math.floor(r() * branches.length); main = commit([main, branches[i]]); branches.splice(i, 1); continue; }
  if (branches.length > 0 && p < 0.8) { const i = Math.floor(r() * branches.length); branches[i] = commit([branches[i]]); continue; }
  main = commit([main]); }
out.push("reset refs/heads/main", `from :${main}`, ""); branches.forEach((b, i) => out.push(`reset refs/heads/feature/b${i}`, `from :${b}`, ""));
out.push("reset refs/heads/tmp", "from 0000000000000000000000000000000000000000", "");
execFileSync("git", ["fast-import", "--quiet"], { cwd: dir, input: out.join("\n") + "\n", maxBuffer: 1 << 30 });
execFileSync("git", ["reset", "-q", "--hard"], { cwd: dir });
```

### A.3 `ab.ts` — old vs new, median of 7 (table 6.1)

```ts
import { generate } from "./gen.ts";
import * as O from "./orig/index.ts";
import * as N from "/path/to/gitextension/packages/core/src/features/graph/index.ts";
const RUNS = 7;
function median(f: () => unknown): number {
  const times: number[] = [];
  for (let i = 0; i < RUNS; i++) { const s = performance.now(); f(); times.push(performance.now() - s); }
  times.sort((a, b) => a - b); return times[Math.floor(RUNS / 2)]!;
}
const out: string[] = ["| History | Step | Original (ms) | Current (ms) | Speed-up |", "|---|---|---:|---:|---:|"];
for (const [total, conc] of [[10000, 8], [50000, 8], [50000, 40], [100000, 20]] as const) {
  const revs = generate(total, conc) as any[];
  const head = revs[0].objectId;
  const rowsO = O.layoutRevisionGraph(revs, undefined, { priorityId: head });
  const rowsN = N.layoutRevisionGraph(revs, undefined, { priorityId: head });
  const spansO = O.computeGraphSpans(rowsO), spansN = N.computeGraphSpans(rowsN);
  const rel = N.computeRelatives(revs, head);
  const steps: [string, () => unknown, () => unknown][] = [
    ["layout", () => O.layoutRevisionGraph(revs, undefined, { priorityId: head }), () => N.layoutRevisionGraph(revs, undefined, { priorityId: head })],
    ["spans", () => O.computeGraphSpans(rowsO), () => N.computeGraphSpans(rowsN)],
    ["highlight", () => O.computeGraphHighlight(revs, rowsO, rel, spansO), () => N.computeGraphHighlight(revs, rowsN, rel, spansN)],
  ];
  for (const [name, o, n] of steps) {
    const a = median(o), b = median(n);
    out.push(`| ${total / 1000}k commits, ${conc} branches | ${name} | ${a.toFixed(1)} | ${b.toFixed(1)} | ${(a / b).toFixed(1)}× |`);
  }
}
console.log(out.join("\n"));
```

### A.4 `equiv-deco.ts` — equivalence of incremental decorations (section 7.2)

```ts
import { generate } from "./gen.ts";
import { IncrementalGraphLayout, IncrementalGraphDecorations, computeGraphSpans, computeRelatives, computeGraphHighlight } from "/path/to/gitextension/packages/core/src/features/graph/index.ts";
let checks = 0, windowed = 0;
const strip = (v: unknown) => JSON.stringify(v);
for (let seed = 1; seed <= 60; seed++) {
  const revs = generate(1500 + seed * 61, 1 + (seed % 30) * 2, seed) as any[];
  for (const headIdx of [0, 7, Math.floor(revs.length * 0.6), -1]) {
    const head = headIdx === -1 ? undefined : revs[headIdx].objectId;
    for (const gapMode of ["none", "head"] as const) {
      for (const highlight of [true, false]) {
        const layoutInc = new IncrementalGraphLayout();
        const deco = new IncrementalGraphDecorations();
        let n = 0; const step = 150 + (seed % 5) * 120;
        while (n < revs.length) {
          n = Math.min(revs.length, n + step);
          const page = revs.slice(0, n);
          const layout = layoutInc.layout(page, { priorityId: head });
          const headRow = head === undefined ? -1 : layout.findIndex((r) => r.objectId === head);
          const gap = gapMode === "head" && headRow > 0 ? { beforeRow: headRow, rows: 2, lane: layout[headRow]!.lane + 1 } : undefined;
          const got = deco.update({ commits: page, layout, headId: head, highlight, gap });
          const wantSpans = computeGraphSpans(layout, { gap });
          if (strip(got.spans) !== strip(wantSpans)) {
            const diff = got.spans.rows.findIndex((r, i) => strip(r) !== strip(wantSpans.rows[i]));
            console.log("SPANS MISMATCH", { seed, headIdx, gapMode, n, diff, rows: layout.length, lanes: got.laneCount, gapDiff: strip(got.spans.gap) !== strip(wantSpans.gap) });
            console.log(got.spans.rows.length, wantSpans.rows.length, Object.keys(got.spans), strip(got.spans).length, strip(wantSpans).length); for (let i = 0; i < Math.max(got.spans.rows.length, wantSpans.rows.length); i++) { const a = strip(got.spans.rows[i]), b = strip(wantSpans.rows[i]); if (a !== b) { console.log("row", i, a?.slice(0, 300), b?.slice(0, 300)); break; } }
            if (diff >= 0) { console.log("got ", strip(got.spans.rows[diff]).slice(0, 700)); console.log("want", strip(wantSpans.rows[diff]).slice(0, 700)); }
            process.exit(1);
          }
          const rel = head === undefined ? undefined : computeRelatives(page, head);
          const wantHl = highlight && rel !== undefined ? computeGraphHighlight(page, layout, rel, wantSpans) : undefined;
          if (strip(got.highlights) !== strip(wantHl)) { console.log("HIGHLIGHT MISMATCH", { seed, headIdx, gapMode, n, highlight }); process.exit(1); }
          let lanes = 0; for (const r of layout) lanes = Math.max(lanes, r.laneCount, r.lane + 1, ...r.parentLanes.map((l) => l + 1), ...r.joinLanes.map((l) => l + 1));
          if (got.laneCount !== lanes) { console.log("LANES MISMATCH", seed, n, got.laneCount, lanes); process.exit(1); }
          for (let i = 0; i < layout.length; i += 97) if (got.indexOf(layout[i]!.objectId) !== i) { console.log("INDEX MISMATCH"); process.exit(1); }
          if (got.spans.rows[0] === (deco as any).spans.rows[0]) windowed++;
          checks++;
        }
      }
    }
  }
}
console.log(`identical in ${checks} updates`);
```

### A.5 `bench-deco.ts` — incremental vs full while paging (table 6.2)

```ts
import { generate } from "./gen.ts";
import { IncrementalGraphLayout, IncrementalGraphDecorations, layoutRevisionGraph, computeGraphSpans, computeRelatives, computeGraphHighlight } from "/path/to/gitextension/packages/core/src/features/graph/index.ts";
for (const [total, conc] of [[50000, 8], [100000, 20]] as const) {
  const revs = generate(total, conc, 3) as any[]; const head = revs[0].objectId;
  const li = new IncrementalGraphLayout(); const deco = new IncrementalGraphDecorations();
  const t = { incLayout: 0, fullLayout: 0, incDeco: 0, fullDeco: 0 }; let lastInc = 0, lastFull = 0, lastIncL = 0, lastFullL = 0;
  for (let n = 1000; n <= total; n += 1000) {
    const page = revs.slice(0, n);
    let s = performance.now(); const layout = li.layout(page, { priorityId: head }); lastIncL = performance.now() - s; t.incLayout += lastIncL;
    s = performance.now(); const full = layoutRevisionGraph(page, undefined, { priorityId: head }); lastFullL = performance.now() - s; t.fullLayout += lastFullL;
    s = performance.now(); deco.update({ commits: page, layout, headId: head, highlight: true }); lastInc = performance.now() - s; t.incDeco += lastInc;
    s = performance.now(); const sp = computeGraphSpans(full); computeGraphHighlight(page, full, computeRelatives(page, head), sp); lastFull = performance.now() - s; t.fullDeco += lastFull;
  }
  const f = (x: number) => x.toFixed(0);
  console.log(`${total / 1000}k/${conc}: paging to the end, total ms — layout full ${f(t.fullLayout)} vs incremental ${f(t.incLayout)}; decorations full ${f(t.fullDeco)} vs incremental ${f(t.incDeco)}; last page: layout ${lastFullL.toFixed(1)} vs ${lastIncL.toFixed(1)}, decorations ${lastFull.toFixed(1)} vs ${lastInc.toFixed(1)}`);
}
```

### A.6 `svc.ts` — service-level paging, stream vs skip (section 1)

```ts
// Service-level paging benchmark: the real RevisionService + CliGitRepository + NodeGitRunner on a repo,
// paging like the grid does (1000 rows per page, incremental base), timing each page and its parts.
import { CliGitRepository } from "/path/to/gitextension/packages/core/src/engines/cli.ts";
import { RevisionService } from "/path/to/gitextension/packages/core/src/services/revision-service.ts";
import { NodeGitRunner } from "/path/to/gitextension/packages/node/src/node-git-runner.ts";
import { iconvTextCodec } from "/path/to/gitextension/packages/node/src/iconv-text-codec.ts";
import { discoverGit } from "/path/to/gitextension/packages/node/src/git-discovery.ts";

const [repoDir, loadToArg, mode] = process.argv.slice(2);
const loadTo = Number(loadToArg ?? "20000");
const git = await discoverGit();
const runner = new NodeGitRunner({ gitPath: git!.path, platform: "darwin", gitVersion: git!.version });
const repository = new CliGitRepository({ runner, codec: iconvTextCodec, workingDir: repoDir! });
// `skip` mode hides the stream capability so the service pages with --skip (the old path)
if (mode === "skip") (repository as unknown as { openRevisionStream?: unknown }).openRevisionStream = undefined;
const service = new RevisionService(repository);
const times: number[] = [];
let base: { token: string; count: number } | undefined;
for (let n = 1000; n <= loadTo; n += 1000) {
  const t = performance.now();
  const page = await service.getRevisions({ maxCount: n, previewBodies: true }, undefined, { base });
  times.push(Math.round(performance.now() - t));
  base = { token: page!.token!, count: (page!.reused ?? 0) + page!.revisions.length };
}
service.dispose();
console.log(JSON.stringify({ mode: mode ?? "stream", pages: times.length, total: times.reduce((a, b) => a + b, 0), first: times[0], last: times.at(-1), times }));
```

### A.7 `vscode-host.ts` — VS Code host paging and wire bytes (section 1)
`REPO` is replaced with the checkout under test before bundling, as in A.8.

```ts
// VS Code host paging benchmark: the extension host's real `getRevisions` (createRealHost: real git, real
// services) paged like the webview does — 1000 rows more per request, sending the held page as `base` when the
// host supports it. Reports per-page time and the JSON size of each reply (what postMessage serializes).
// Usage: node vscode-host.mjs <repo> <loadTo> <label>
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createRealHost } from "REPO/apps/vscode/test/support/real-host.ts";
import { DEFAULT_REVISION_FILTER } from "REPO/apps/vscode/src/shared/service-contract.ts";

const [repo, loadToArg, label] = process.argv.slice(2);
const host = await createRealHost(repo!, mkdtempSync(join(tmpdir(), "gx-bench-")));
const times: number[] = []; const bytes: number[] = [];
let held: { rows: unknown[]; token?: string } | undefined;
for (let n = 1000; n <= Number(loadToArg); n += 1000) {
  const base = held?.token === undefined ? undefined : { token: held.token, count: held.rows.length };
  const t = performance.now();
  const reply = (await (host.browse.getRevisions as (...a: unknown[]) => Promise<any>)({ ...DEFAULT_REVISION_FILTER, scope: "all", maxCount: n }, base));
  const json = JSON.stringify(reply);
  times.push(Math.round(performance.now() - t));
  bytes.push(json.length);
  const reused = reply.reused ?? 0;
  held = { rows: [...(held?.rows ?? []).slice(0, reused), ...reply.rows], token: reply.token };
}
const sum = (a: number[]) => a.reduce((x, y) => x + y, 0);
console.log(JSON.stringify({ label, pages: times.length, totalMs: sum(times), firstMs: times[0], lastMs: times.at(-1), totalMB: +(sum(bytes) / 1e6).toFixed(1), lastPageKB: Math.round(bytes.at(-1)! / 1e3), rows: held?.rows.length }));
process.exit(0);
```

### A.8 `vscode-webview.ts` — VS Code webview in Chromium with the real host (section 1)
`REPO` is replaced with the checkout under test before bundling (`sed "s#REPO#$GX#g"`). Playwright is imported from the gitextension checkout; if its browser build is missing, pass `executablePath` of the cached Chromium to `chromium.launch`. The page-wait loop gives up after 5 s without growth (end of history).

```ts
// VS Code webview benchmark: the production webview bundle (dist/webview) in Chromium, talking to the real
// extension-host services (createRealHost: real git) in Node. Every message is JSON-encoded both ways, as
// VS Code's postMessage does. Measures each "load more" page (scroll to the end → rows grow) and renderer
// CPU while scrolling with the CPU throttled 6×. Usage: node vscode-webview.mjs <repo> <loadTo> <label>
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright";
import { createRealHost } from "REPO/apps/vscode/test/support/real-host.ts";

const ROOT = "REPO/apps/vscode";
const [repo, loadToArg, label] = process.argv.slice(2);
const loadTo = Number(loadToArg);
const host = await createRealHost(repo!, mkdtempSync(join(tmpdir(), "gx-wv-")));
const dir = mkdtempSync(join(tmpdir(), "gx-wv-page-"));
writeFileSync(join(dir, "index.html"), `<!doctype html><html><head><link rel="stylesheet" href="file://${ROOT}/dist/webview/index.css"></head>
<body style="margin:0;height:100vh"><div id="root" style="height:100vh"></div>
<script>window.acquireVsCodeApi = () => ({ postMessage: (m) => window.__toHost(JSON.stringify(m)), getState: () => undefined, setState: () => {} });</script>
<script src="file://${ROOT}/dist/webview/index.js"></script></body></html>`);
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
let wireBytes = 0;
await page.exposeFunction("__toHost", async (json: string) => {
  const message = JSON.parse(json);
  if (message.kind !== "request") return;
  let reply;
  try {
    const result = await (host.browse as Record<string, (...args: unknown[]) => Promise<unknown>>)[message.method]!(...message.params);
    reply = JSON.stringify({ kind: "response", id: message.id, result });
  } catch (error) {
    reply = JSON.stringify({ kind: "response", id: message.id, error: { message: String(error) } });
  }
  wireBytes += reply.length;
  await page.evaluate((text) => window.dispatchEvent(new MessageEvent("message", { data: JSON.parse(text) })), reply);
});
const t0 = Date.now();
await page.goto(`file://${join(dir, "index.html")}`);
const grid = page.locator("[data-testid=grid-scroll]");
const rows = (): Promise<number> => grid.evaluate((el) => Math.round(el.scrollHeight / 32));
while ((await page.locator("[data-testid^=row-]").count()) < 5) await new Promise((r) => setTimeout(r, 5));
const openMs = Date.now() - t0;
const pageTimes: number[] = [];
while ((await rows()) < loadTo) {
  const before = await rows();
  const t = Date.now();
  await grid.evaluate((el) => { el.scrollTop = el.scrollHeight; });
  while ((await rows()) <= before) await new Promise((r) => setTimeout(r, 2));
  pageTimes.push(Date.now() - t);
}
const cdp = await page.context().newCDPSession(page);
await cdp.send("Emulation.setCPUThrottlingRate", { rate: 6 });
await cdp.send("Profiler.enable");
await cdp.send("Profiler.setSamplingInterval", { interval: 200 });
await cdp.send("Profiler.start");
const scroll = await grid.evaluate(async (el) => {
  el.scrollTop = el.scrollHeight / 2;
  await new Promise((r) => requestAnimationFrame(() => r(undefined)));
  const frames: number[] = []; let last = performance.now();
  for (let i = 0; i < 400; i++) { el.scrollTop += 7; await new Promise((r) => requestAnimationFrame(() => r(undefined))); const now = performance.now(); frames.push(now - last); last = now; }
  frames.sort((a, b) => a - b);
  return { median: Math.round(frames[200]! * 10) / 10, p95: Math.round(frames[380]! * 10) / 10, over20: frames.filter((f) => f > 20).length } as Record<string, number>;
});
const { profile } = (await cdp.send("Profiler.stop")) as { profile: { nodes: { id: number; callFrame: { functionName: string } }[]; samples: number[]; timeDeltas: number[] } };
const names = new Map(profile.nodes.map((n) => [n.id, n.callFrame.functionName]));
let busy = 0;
profile.samples.forEach((id, i) => { if (names.get(id) !== "(idle)") busy += profile.timeDeltas[i] ?? 0; });
scroll["busyMs"] = Math.round(busy / 1000);
const sum = (a: number[]) => a.reduce((x, y) => x + y, 0);
console.log(JSON.stringify({ label, openMs, pages: pageTimes.length, totalMs: sum(pageTimes), first: pageTimes[0], last: pageTimes.at(-1), wireMB: +(wireBytes / 1e6).toFixed(1), scroll }));
await browser.close();
process.exit(0);
```

### A.9 `perf-e2e.test.ts` — desktop Electron paging and scroll (section 1)
Copied into `apps/desktop/e2e/` only while measuring; never committed.

```ts
// Copied into apps/desktop/e2e/ only while measuring (see the methodology doc); never committed.
import { execFileSync } from "node:child_process";
import { existsSync, writeFileSync } from "node:fs";
import { afterAll, beforeAll, describe, it } from "vitest";
import type { ElectronApplication, Page } from "playwright";
import { launchApp, openRepo } from "./support/harness.js";

const S = "/path/to/scratch";
const TOTAL = Number(process.env["PERF_COMMITS"] ?? "20000");
const LOAD_TO = Number(process.env["PERF_LOAD_TO"] ?? String(TOTAL));
const REPO = `${S}/repos/perf-${TOTAL}`;

describe("perf", () => {
  let app: ElectronApplication; let page: Page;
  beforeAll(async () => {
    if (!existsSync(REPO)) execFileSync("node", [`${S}/bench/mkrepo.mjs`, REPO, String(TOTAL)]);
    ({ app, page } = await launchApp());
    const t = Date.now();
    await openRepo(page, REPO);
    (globalThis as Record<string, unknown>)["openMs"] = Date.now() - t;
  }, 300_000);
  afterAll(async () => { await app.close(); });
  it("measures", async () => {
    const grid = page.locator("[data-testid=revision-grid]");
    const count = async () => Number(await grid.getAttribute("aria-rowcount"));
    const pageTimes: number[] = [];
    const pcdp = await page.context().newCDPSession(page);
    if (process.env["PERF_PROFILE_PAGING"] === "1") {
      await pcdp.send("Profiler.enable");
      await pcdp.send("Profiler.setSamplingInterval", { interval: 100 });
      await pcdp.send("Profiler.start");
    }
    while ((await count()) < LOAD_TO) {
      const before = await count();
      const t = Date.now();
      await grid.evaluate((el) => { el.scrollTop = el.scrollHeight; });
      while ((await count()) === before) await new Promise((r) => setTimeout(r, 2));
      pageTimes.push(Date.now() - t);
    }
    if (process.env["PERF_PROFILE_PAGING"] === "1") {
      const { profile } = (await pcdp.send("Profiler.stop")) as { profile: { nodes: { id: number; callFrame: { functionName: string; url: string; lineNumber: number } }[]; samples: number[]; timeDeltas: number[] } };
      writeFileSync(`${S}/paging-profile.json`, JSON.stringify(profile));
    }
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Emulation.setCPUThrottlingRate", { rate: 6 });
    await cdp.send("Profiler.enable");
    await cdp.send("Profiler.setSamplingInterval", { interval: 200 });
    await cdp.send("Profiler.start");
    const scroll = await grid.evaluate(async (el) => {
      el.scrollTop = el.scrollHeight / 2;
      await new Promise((r) => requestAnimationFrame(() => r(undefined)));
      const frames: number[] = []; let last = performance.now();
      for (let i = 0; i < 400; i++) { el.scrollTop += 7; await new Promise((r) => requestAnimationFrame(() => r(undefined))); const now = performance.now(); frames.push(now - last); last = now; }
      frames.sort((a, b) => a - b);
      return { median: frames[200], p95: frames[380], max: frames[399], over20: frames.filter((f) => f > 20).length } as Record<string, number | undefined>;
    });
    const { profile } = (await cdp.send("Profiler.stop")) as { profile: { nodes: { id: number; callFrame: { functionName: string } }[]; samples: number[]; timeDeltas: number[] } };
    const names = new Map(profile.nodes.map((n) => [n.id, n.callFrame.functionName]));
    let busy = 0;
    profile.samples.forEach((id, i) => { if (names.get(id) !== "(idle)") busy += profile.timeDeltas[i] ?? 0; });
    scroll["busyMs"] = Math.round(busy / 1000);
    await cdp.send("Emulation.setCPUThrottlingRate", { rate: 1 });
    // A refresh that changes nothing (F5-like repoChanged): time until the grid is quiet again
    const label = process.env["PERF_LABEL"] ?? "run";
    writeFileSync(`${S}/perf-${label}.json`, JSON.stringify({ commits: TOTAL, openMs: (globalThis as Record<string, unknown>)["openMs"], pageTimes, total: pageTimes.reduce((a, b) => a + b, 0), scroll }));
  }, 900_000);
});
```

### A.10 `profsum.cjs` — sum a CPU profile per function

```js
// Sums a V8 CPU profile (from CDP Profiler.stop) by function: self time and inclusive time (ms).
const p = require(process.argv[2]); const top = Number(process.argv[3] ?? 30);
const byId = new Map(p.nodes.map((n) => [n.id, n])); const parent = new Map();
for (const n of p.nodes) for (const c of n.children ?? []) parent.set(c, n.id);
const self = new Map(), total = new Map();
p.samples.forEach((s, i) => {
  const d = p.timeDeltas[i] ?? 0; const key = (n) => `${n.callFrame.functionName || "(anon)"}`;
  self.set(key(byId.get(s)), (self.get(key(byId.get(s))) ?? 0) + d);
  const seen = new Set(); for (let cur = s; cur !== undefined; cur = parent.get(cur)) { const k = key(byId.get(cur)); if (!seen.has(k)) { seen.add(k); total.set(k, (total.get(k) ?? 0) + d); } }
});
for (const [m, t] of [[self, "self"], [total, "inclusive"]]) { console.log(`== ${t}`); [...m].sort((a, b) => b[1] - a[1]).slice(0, top).forEach(([k, v]) => console.log((v / 1000).toFixed(0).padStart(6), k)); }
```

### A.11 `profanon.cjs` — anonymous hot spots by file:line

```js
// Anonymous-function self time in a V8 CPU profile, by file:line and the three callers above it.
const p = require(process.argv[2]); const byId = new Map(p.nodes.map((n) => [n.id, n])); const parent = new Map();
for (const n of p.nodes) for (const c of n.children ?? []) parent.set(c, n.id);
const m = new Map();
p.samples.forEach((s, i) => { const n = byId.get(s); if (n.callFrame.functionName) return; const d = p.timeDeltas[i] ?? 0;
  let cur = parent.get(s); const chain = []; while (cur !== undefined && chain.length < 3) { chain.push(byId.get(cur).callFrame.functionName || "?"); cur = parent.get(cur); }
  const k = `${n.callFrame.url.split("/").pop() || "native"}:${n.callFrame.lineNumber} <- ${chain.join(" <- ")}`; m.set(k, (m.get(k) ?? 0) + d); });
[...m].sort((a, b) => b[1] - a[1]).slice(0, Number(process.argv[3] ?? 15)).forEach(([k, v]) => console.log((v / 1000).toFixed(0).padStart(5), k));
```

### A.12 `equiv.ts` — equivalence: old vs new layout and spans (section 7.2)

```ts
import { generate } from "./gen.ts";
import * as O from "./orig/index.ts";
import * as N from "/path/to/gitextension/packages/core/src/features/graph/index.ts";
let checked = 0;
const time = { o: 0, n: 0, os: 0, ns: 0 };
for (let seed = 1; seed <= 60; seed++) {
  const total = seed <= 50 ? 300 + seed * 37 : 30000;
  const conc = 1 + (seed % 25) * 2;
  const revs = generate(total, conc, seed) as any[];
  // HEAD: newest, or some commit in the middle (exercises the priority chain ending mid-page / truncated pages)
  for (const headIdx of [0, Math.floor(revs.length / 3), -1]) {
    const head = headIdx === -1 ? undefined : revs[headIdx].objectId;
    for (const sliceTo of [revs.length, Math.floor(revs.length * 0.6)]) {
      const page = revs.slice(0, sliceTo);
      let t = performance.now(); const a = O.layoutRevisionGraph(page, undefined, { priorityId: head }); time.o += performance.now() - t;
      t = performance.now(); const b = N.layoutRevisionGraph(page, undefined, { priorityId: head }); time.n += performance.now() - t;
      if (JSON.stringify(a) !== JSON.stringify(b)) { console.log("LAYOUT MISMATCH", seed, headIdx, sliceTo); process.exit(1); }
      const headRow = head === undefined ? -1 : a.findIndex((r: any) => r.objectId === head);
      for (const gap of [undefined, headRow > 0 ? { beforeRow: headRow, rows: 2, lane: a[headRow].lane + 1 } : undefined, headRow > 0 ? { beforeRow: headRow, rows: 1, lane: a[headRow].lane } : undefined]) {
        for (const maxLanesPerRow of [2, 1, 3]) {
          t = performance.now(); const sa = O.computeGraphSpans(a, { gap, maxLanesPerRow }); time.os += performance.now() - t;
          t = performance.now(); const sb = N.computeGraphSpans(b, { gap, maxLanesPerRow }); time.ns += performance.now() - t;
          if (JSON.stringify(sa) !== JSON.stringify(sb)) { console.log("SPANS MISMATCH", seed, headIdx, sliceTo, gap, maxLanesPerRow); process.exit(1); }
          checked++;
        }
      }
    }
  }
}
console.log("identical across", checked, "span layouts");
console.log("layout old/new ms", time.o.toFixed(0), time.n.toFixed(0), " spans old/new ms", time.os.toFixed(0), time.ns.toFixed(0));
```

### A.13 `equiv-hl.ts` — equivalence: old vs new highlight (section 7.2)

```ts
import { generate } from "./gen.ts";
import * as O from "./orig/index.ts";
import * as N from "/path/to/gitextension/packages/core/src/features/graph/index.ts";
let n = 0;
for (let seed = 1; seed <= 50; seed++) {
  const revs = generate(300 + seed * 37, 1 + (seed % 25) * 2, seed) as any[];
  for (const headIdx of [0, Math.floor(revs.length / 3)]) {
    const head = revs[headIdx].objectId;
    const rows = N.layoutRevisionGraph(revs, undefined, { priorityId: head });
    const spans = N.computeGraphSpans(rows);
    const rel = N.computeRelatives(revs, head);
    for (const s of [undefined, spans]) {
      if (JSON.stringify(O.computeGraphHighlight(revs, rows, rel, s)) !== JSON.stringify(N.computeGraphHighlight(revs, rows, rel, s))) { console.log("MISMATCH", seed); process.exit(1); }
      n++;
    }
  }
}
console.log("highlight identical across", n, "cases");
```

### A.14 `equiv-inc.ts` — equivalence: incremental layout vs full layout (section 7.2)

```ts
import { generate } from "./gen.ts";
import { IncrementalGraphLayout, layoutRevisionGraph } from "/path/to/gitextension/packages/core/src/features/graph/layout.ts";
let checks = 0, reusedRows = 0, totalRows = 0;
for (let seed = 1; seed <= 80; seed++) {
  const revs = generate(2000 + seed * 53, 1 + (seed % 30) * 2, seed) as any[];
  for (const headIdx of [0, 5, Math.floor(revs.length / 2), revs.length - 3, -1]) {
    const head = headIdx === -1 ? undefined : revs[headIdx].objectId;
    const inc = new IncrementalGraphLayout();
    let n = 0;
    const step = 100 + (seed % 7) * 150;
    while (n < revs.length) {
      n = Math.min(revs.length, n + step);
      // Every few pages the history is "re-read": equal content, new objects
      const page = n % (step * 3) === 0 ? revs.slice(0, n).map((r) => ({ ...r, parentIds: [...r.parentIds] })) : revs.slice(0, n);
      const before = (inc as any).rows as readonly unknown[];
      const got = inc.layout(page, { priorityId: head });
      const want = layoutRevisionGraph(page, undefined, { priorityId: head });
      if (JSON.stringify(got) !== JSON.stringify(want)) { console.log("MISMATCH seed", seed, "head", headIdx, "n", n); process.exit(1); }
      let same = 0; while (same < before.length && got[same] === before[same]) same++;
      reusedRows += same; totalRows += got.length; checks++;
    }
    // Shrinking and a different history fall back to a full layout, still exact
    for (const page of [revs.slice(0, 50), generate(500, 5, seed + 1000) as any[]]) {
      if (JSON.stringify(inc.layout(page, { priorityId: head })) !== JSON.stringify(layoutRevisionGraph(page, undefined, { priorityId: head }))) { console.log("FALLBACK MISMATCH", seed); process.exit(1); }
      checks++;
    }
  }
}
console.log(`identical in ${checks} layouts; ${(100 * reusedRows / totalRows).toFixed(1)}% of rows reused as the same objects`);
```
