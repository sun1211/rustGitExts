# Performance review: loading and drawing the revision graph (2026-10-02)

**Scope:** every step between opening a repository and scrolling or moving through its history in
the Browse window: `git log`, parsing, graph layout, the IPC page, renderer row building, graph
drawing, the repository watcher, and the per-selection reads (Commit tab, Diff tab).

**Branch:** `perf/graph-load-render`, created from `main` at `b03aff3`.

**Test repository:** `metamask-mobile`: 72,863 commits, ~7,000 refs (6,513 branches, 453 tags),
17k working-tree files, no commit-graph file.

**Constraint:** graph drawing, linking commits, the active-branch colors and the dimming of other
branches all worked and had to stay exactly the same. The layout code
(`packages/core/src/features/graph/layout.ts`) was not changed. The drawing changes produce the
same pixels.

---

## 1. Results

| Measured on metamask-mobile | Before | After |
|---|---|---|
| Open → first rows visible | 2.7 s | 0.4–1.0 s |
| `git log --all --topo-order` for one page (1,000 rows) | 0.7–1.4 s | 0.05–0.13 s |
| 30 × ArrowDown in the grid | 4.4 s | 1.0 s (same as a 195-commit repository) |
| 40 scroll steps (React work in the renderer) | 490 ms | 178 ms |
| 40 scroll steps (native layout/paint) | 600 ms | 315 ms |
| Data sent for a 6,000-row page | 17 MB | 7 MB |
| IPC message copying during open | 584 ms | 39 ms |
| Main-process work while idle | ~400 ms every 2 s | none |

**How it was measured:**

- **Real app, profiled.** Playwright drove the production build and recorded CPU profiles of the
  renderer (DevTools Profiler) and of the main process (`node:inspector`). The run opened the
  repository, scrolled 40 steps and pressed ↓ 30 times.
- **Core steps, timed alone.** `apps/desktop/scripts/bench-graph.mjs` times each core step on its own.

---

## 2. What was slow and how it was fixed

Each change has a short comment at the point where it happens in the code.

### P1. Every IPC response was deep-copied dozens of times

**Cause:**

- The preload passed each message to every subscriber across `contextBridge`, and every crossing
  deep-copies the message.
- Every `useRepoQuery` hook and every pending request subscribed separately.
- So one revisions page (1–17 MB) was cloned once per hook. In the profile this was the largest
  self-time item in the renderer (`(anon) :7`, 584 ms while opening).

**Fix:** `apps/desktop/src/renderer/services.ts`. The renderer now subscribes to the bridge once
and passes messages to its listeners inside the page. Each message crosses the bridge once.

### P2. The working-tree watcher kept the main process busy

**Cause:**

- `PollingFileWatcher` walked the whole working tree every 2 s and awaited one `stat` per file:
  17k stats, about 400 ms of main-process time each pass.
- Electron's main process also routes keyboard and mouse input, so input lagged regularly.

**Fix:** `packages/node/src/native-file-watcher.ts`, used by `apps/desktop/src/main/repo-watcher.ts`.

- **Native notifications:** the watcher uses `fs.watch(root, { recursive: true })`, which is
  FSEvents on macOS, ReadDirectoryChangesW on Windows and inotify on Linux.
- **Batching:** changes within 50 ms are reported as one batch.
- **Start-up window:** events in the first 250 ms are dropped, because macOS replays changes made
  just before the watcher started.
- **Fallback:** if recursive watching is not available, the app goes back to polling.

### P3. Saving a file reloaded the whole history

**Cause:** every watcher tick was reported as `repoChanged`. That invalidated the
`RevisionService` cache and made the renderer re-run `git log` and re-send the whole page, even
when only a working-tree file or the index changed.

**Fix:**

- **New reason:** `RepoChangedReason` has a new value, `worktree`, for a working-tree file change
  or an index-only change. Changes to `HEAD`, refs, `packed-refs` or the reflog stay `watcher`.
- **Burst rule:** if a `watcher` change happens in the same debounce window, the whole burst is
  reported as `watcher`.
- **Reason forwarded:** the main process sends the reason to the renderer with `repoChanged`.
- **Cache kept:** `RevisionService` keeps its cache on `worktree` changes.
- **Hook option:** `useRepoQuery` has a new `ignoreWorktreeChanges` option. `useRevisions` and
  `useRefs` use it. Status and every other hook still refresh.

### P4. Moving through commits started 5–7 git processes per row

**Cause:**

- **Commit tab:** each selection called `getCommitDetails`, which runs `log -1`, `notes show`,
  `branch --contains`, `tag --contains` and `describe`.
- **Diff tab:** it loaded the file list and the line counts.
- **Nothing was debounced,** so holding ↓ queued hundreds of `git` processes.
- **Each spawn blocked the main thread** for about 8 ms. That was 1.47 s of `spawn` time in a 3.5 s
  profile.

**Fix:**

- **Burst guard:** `apps/desktop/src/renderer/app/load-burst.ts`. A single change loads at once. A
  change that follows another within 250 ms waits 150 ms, and a newer change cancels the wait, so
  a superseded load never starts.
- **Where it applies:**
  - the Commit tab details (`commit-info.tsx`, through a new `delayMs` option on `useAsyncValue`)
  - the Diff tab file list and line counts (`diff-tab.tsx`)

### P5. `git log --topo-order` sorted the whole history for every page

**Cause:**

- Without git's commit-graph file, `--topo-order` loads and sorts every commit before it prints
  the first one.
- Many clones never get the file, because only `git gc` or `git maintenance` write it.
- On metamask-mobile a 1,000-row page took 0.8–1.4 s, against 0.14 s without `--topo-order`.

**Fix:** `apps/desktop/src/main/commit-graph.ts` and `commands.writeCommitGraph()`. When a repository
opens, `git commit-graph write --reachable --no-progress` runs in the background (about 1 s for
73k commits) if:

- the file is missing, or is more than 24 hours old, and
- `core.commitGraph` is not `false`.

Results:

- **One page:** 1,000 rows take 0.05 s and 6,000 rows take 0.16 s.
- **What the write changes:** it only adds a cache file under `objects/info`. Refs, history and
  the working tree are not touched.
- **Changed-path filters skipped:** `--changed-paths` was left out because it took 11 s to write.

### P6. Full commit messages were sent for every row

**Cause:** the messages made up 11 of the 17 MB of a 6,000-row page. The grid only shows subjects
and a hover preview of up to 5 lines.

**Fix:**

- **Preview on request:** with `RevisionFilter.previewBodies`, `RevisionService` sends each message
  cut by `previewRevisionBody`. The cut is at 8 lines and 800 characters, and the revision is
  flagged `isBodyTruncated`. The cache keeps the full messages.
- **Where it is on:** only the Browse grid asks for the preview. Dialogs that work on full messages
  (rebase, file history, pickers) still get them.
- **Reading the full message:** where a row was cut, the Commit tab and "Copy message (full)" (in
  the context menu and the Copy menu) read the commit itself through `loadFullMessage`. The hover
  card adds "…" when the message was cut.

### P7. The graph drew one SVG element per lane per row

**Cause:**

- A wide graph has about 100 lanes, and every pass-through lane was its own `<line>`.
- 40 visible rows therefore meant about 4,000 elements to create and compare on each scroll step.

**Fix:** `graph-cell.tsx`. `getPassThroughSegments` collects the vertical pieces, and
`renderSegments` draws all the pieces of one color as one `<path>`, one `M x y1 V y2` per piece.
The pixels are the same: the same 2 px stroke and butt caps, and lanes never overlap because each
lane has its own x.

### P8. Graph spans and highlights were recomputed on every status refresh

**Cause:** the grid rows are rebuilt whenever the status changes. That re-ran `computeGraphSpans`
and `computeGraphHighlight` over all loaded rows, about 60 ms at 6,000 rows, even though the
commits had not changed.

**Fix:** `revision-grid.tsx`. `buildGraphSpans` and `buildHighlights` reuse their last result
while the layout rows are the same objects and the same pseudo-row gap and HEAD apply.

---

## 3. Behavior changes

### B1. Refresh no longer takes away a row the user just picked

**Problem:** F5 / ⌘R ("Refresh fetches all remotes and returns to the checked-out commit") jumped
back to HEAD when the fetch ended. If the user clicked a row while the fetch was still running,
the jump took that selection away. The faster watcher made this easy to hit, and it was the cause
of the flaky `lower-pane` e2e test.

**Fix:** `browse-window.tsx`.

- **During the fetch:** Refresh only jumps if the selection didn't change while it was fetching.
- **While waiting for data:** a row the user picks cancels any automatic jump that is still waiting
  for its data. That covers both Refresh's return to HEAD and the open-time jump.
- **Explicit jumps stay:** a "go to commit/branch" jump that the user asked for still happens.

### B2. The grid row's message is a preview

Code that reads `revision.body` from a Browse grid row must check `isBodyTruncated` and read the
commit (`loadFullMessage`) when the body was cut.

### B3. The app writes git's commit-graph file

Opening a repository may add or refresh `.git/objects/info/commit-graph`, the same file
`git gc` and `git maintenance` write. Setting `core.commitGraph=false` turns this off.

---

## 4. What was measured and left as it is

| Step | Cost on metamask-mobile | Why it was left |
|---|---|---|
| `layoutRevisionGraph` | 3 ms (1,000 rows), 25 ms (6,000 rows) | Already linear enough |
| `computeGraphSpans` | 5 ms (1,000 rows), 55 ms (6,000 rows) | Now runs once per page load |
| `computeRelatives` and `computeGraphHighlight` | under 16 ms at 6,000 rows | Already cheap |
| `getRefs` (7,000 refs) | 150–600 ms | Runs on open and on ref changes only |
| Left panel tree for 7,000 refs | about 12 ms | Already cheap |
| "Load more" | re-sends the whole page | The page is smaller now, and the git side only reads the new tail. A diff-only protocol would be the next step |

---

## 5. Verification

- **Unit tests:** all pass: core 617, node 15, react 5, protocol 5, ui-dom 82, desktop 36.
- **New unit tests:**
  - `previewRevisionBody`
  - `RevisionService`: keeps its cache on a `worktree` change, and handles `previewBodies`
  - `NativeFileWatcher`: batches changes, ignores `.git` and `node_modules`, and drops events in
    the start-up window
  - `createLoadBurst`
- **Desktop unit suite:** `file-viewer-split` used to fail on import because `window` was missing.
  It runs now, because the bridge subscription is lazy.
- **Other checks:** typecheck, lint, `lint:render`, dependency boundaries and
  `check:e2e-coverage` pass. The last one was failing on `main` because the settings-help test
  built its test ids from a template string; it now uses literal ids.
- **Full e2e suite:** no new failures compared with `main`. These fail the same way on `main`:
  - left-panel (9)
  - mac-design (8; the failing set varies from run to run)
  - revision-grid multi-select and find (5)
  - settings Hotkeys (2)
  - command log (8)
  - user flows (4)
  - Dashboard (mac-components 2, native-menu 1)
  - menu-strip "Go to merge base", tool-dialogs commit status strip, toolbars advanced filter
- **`lower-pane`:** flaky on `main`; with fix B1 it now passes 3 runs out of 3.

---

## 5b. Round 2: the other flows (open, refresh, Dashboard)

Measured on `metamask-mobile` (7k refs) by counting and timing the git processes each flow starts.

| Flow | Finding | Fix |
|---|---|---|
| Repository state (`getState`) | 5–7 git processes per call (one per pseudo-ref such as `MERGE_HEAD`) | One `cat-file --batch-check` for the four pseudo-refs (`GitModule.refsExist`) |
| Open | ~34 read processes at once; the history, the one the user waits for, finished last | Per-repository read limiter (`MAX_CONCURRENT_READS = 8`); mutations and network commands are never limited. 4 was tried and made a stage-then-commit click race with the status refresh, so it is 8 |
| Refresh / operations | One action raised several `repoChanged` events, each reloading every query | `useRepoQuery`: explicit events (refresh, operation, focus) reload at once; file-watcher bursts share one trailing reload (250 ms) |
| Jump to HEAD | Widened the page one step at a time, re-reading the history each time | `locateRevision` asks `rev-list` where the commit sits, then loads exactly that many rows in one read; the first selection waits for it instead of reading the newest commit's details only to drop them |
| Commit details | `branch -a --contains` and `tag --contains`: two history walks per selected commit (0.9 s on 7k refs) | One `for-each-ref --contains` over heads, remotes and tags (`getRefsContaining`): 0.16 s |
| Locks | A background read could refresh the index and hold `index.lock`, so a user's own stash/checkout failed with "Unable to create index.lock" | Every read command runs with `GIT_OPTIONAL_LOCKS=0` (same as `--no-optional-locks`) |
| Branch click | A Refresh's or the open-time return to HEAD, still waiting for its data, fired after the click and pulled the selection back | A branch/tag click cancels pending automatic jumps |
| Commit & push | Stage followed at once by Commit said "no staged changes" while the list had not caught up | Commit asks git for the staged files before refusing |
| `git grep`, blame, file history | Measured: grep 0.13 s warm (the 1 s was a cold disk cache), blame 0.7 s, `log --follow` 0.18 s | No change needed |
| Dashboard | One `git` process per recent repository, all at once, for the current branch | The branch is read from `.git/HEAD` (worktree and submodule pointer files followed); git is only asked for unusual layouts; at most 6 repositories at a time |

Banner: the operation strip (merge/rebase/cherry-pick/revert/am/bisect) follows the design's "Banner — operation strip": content is centered (the buttons no longer sit lower than the icon and text), the text column wraps without crowding the buttons, and the bisect dot strip shares the text's line.

Test notes: unit tests now cover the read limiter, the pseudo-ref probe, `revListIds`, `catFileBatchCheck`, `refsContaining`, the read environment, the repoChanged coalescing and the Dashboard HEAD-file lookup. The e2e runner uses 3 workers (as fast as 4 here, and steadier). `e2e/revision-dialogs`, `toolbars` and `native-diff` now wait for asynchronously loaded data instead of reading it on the first frame; `ui-dom` native-menu tests expect the item `key`. The e2e suites were flaky on `main` already (the left-panel stash test fails about 1 run in 8 there).

---

## 6. Changed files

| Area | Files |
|---|---|
| Core | `domain/models/revision.ts` (`previewRevisionBody`, `isBodyTruncated`), `features/revision-filter/filter.ts` (`previewBodies`), `git/commands/read.ts` (`writeCommitGraph`), `services/repo-changed-bus.ts` (`worktree` reason), `services/revision-service.ts` |
| Node | `native-file-watcher.ts` (new), `index.ts` |
| React | `hooks.ts` (`ignoreWorktreeChanges`) |
| Desktop main | `index.ts`, `repo-watcher.ts`, `commit-graph.ts` (new) |
| Desktop renderer | `services.ts`, `app/load-burst.ts` (new), `app/async-ui.tsx`, `browse/browse-window.tsx`, `browse/browse-command-handlers.ts`, `browse/commit-info/commit-info.tsx`, `browse/diff/diff-tab.tsx`, `browse/revision-grid/{graph-cell,revision-grid,commit-hover-card}.tsx`, `browse/revision-grid/grid-context-menu.ts` |
| Tools and tests | `apps/desktop/scripts/bench-graph.mjs` (new), the new unit tests above, `e2e/settings-help.test.ts` |

To benchmark another repository:

```sh
pnpm --filter @gitext/core build && pnpm --filter @gitext/node build
node apps/desktop/scripts/bench-graph.mjs <repo> [pageSize=1000] [pages=1,6]
```
