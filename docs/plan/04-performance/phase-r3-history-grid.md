# Phase R3: History and grid (re-renders, deep-history refresh, main-process memory)

**Goal:**

- **Moving the selection, a save or a refresh re-renders only the rows whose content changed.**
- **A commit or fetch with a deep history loaded reads about one viewport of rows, not everything
  scrolled so far.**
- **Main stops holding data no one asks for:** full commit messages, and one `rev-parse` per page.

**Gate:**

- R0 `arrow`: ≤ 2 `GraphCell` renders and ≤ 2 heavy cell renders per ↓ press, from ~56 rows.
- R0 `save`: 0 commit-row renders, ≤ 2 pseudo-row renders.
- R0 `deep-refresh` (20k loaded, one external commit): rows read by git ≤ viewport + 1 page; time to
  `grid-settled` down by at least 50%.
- **Graph output unchanged:**
  - the 2026-10-15 equivalence harnesses (`equiv*.ts`) print "identical";
  - the desktop visual suite (`pnpm --filter @gitext/desktop test:visual`) shows no pixel difference;
  - e2e `graph-highlight`, `revision-grid`, `long-history`, `head-jump-on-checkout` pass.

**Waves:** **A:** R3-01, R3-03, R3-05, R3-06 · **B:** R3-02 (after R3-01, R2-06), R3-04 (after R2-01) · **C:** R3-07 (after R3-03).

---

### R3-01 · `GraphCell` renders only when its row's drawing changes
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** R0-02 · **Unblocks:** R3-02 · **Parallel-safe with:** R3-03, R3-05, R3-06
- **Read first:**
  - review E1;
  - `apps/desktop/src/renderer/browse/revision-grid/graph-cell.tsx:110-220` (props, `GraphCell`);
  - `revision-grid.tsx:286-322` (`renderCell`) and `:900-1100`. These are the per-cell getters, and
    several build new values on every call: `getPreviousGraph` (a new object), `getBridges`
    (`flatMap`), `getSpanSlices` / `toSpanSlices` (`map`), `getJoinLanesFromAbove` (`filter`),
    `getHeadPassThrough` (`map`).
- **Creates / modifies:** `graph-cell.tsx`; `revision-grid.tsx`; `apps/desktop/src/renderer/browse/revision-grid/graph-cell-props-cache.ts` (new); `apps/desktop/test/graph-cell-props-cache.test.ts` (new).
- **Steps:**
  1. **Wrap `GraphCell` in `memo`** with the default shallow comparison. Keep the function body
     unchanged.
  2. **Make every prop stable for an unchanged row.** Add a `GraphCellPropsCache` that builds the
     derived values **once per (row, inputs)** and returns the same object or array on later calls.
     - **Keys:** a `WeakMap` keyed by the row's `GraphRow` object (stable since the 10-15 review's C2)
       for the per-row values (`previous`, `spanSlices`, `bridges`, `joinLanesFromAbove`).
     - **Reset:** the cache is replaced whenever one of its inputs changes identity: `graphSpans`,
       `highlights`, `head`, `dimGraph`, the rows array. A `useMemo` in `RevisionGrid` creates it with
       those dependencies.
     - **Comment:** say that correctness relies on resetting on every input, not on comparing values.
  3. **`isSelected` stays a `GraphCell` prop.** It only changes the node stroke. With the memo, a
     selection change re-renders only the two rows whose `isSelected` flipped.
  4. **Dev-only invariant test:** render `RevisionGrid` twice with the same inputs and assert that every
     `GraphCell` prop is `===` between the two renders (spy through a test-only `onRender` prop or the
     React Profiler API).
  5. **Pixels:** run the visual suite and the equivalence harnesses. Drawing code is untouched, so
     both must pass with no difference.
- **Acceptance:**
  - [ ] Cache tests: same inputs → same references; any input changed → new references for affected rows only.
  - [ ] Invariant test above passes.
  - [ ] Visual suite: 0 pixel difference. e2e `graph-highlight`, `revision-grid` pass.
  - [ ] R0 `arrow` A/B: `GraphCell` renders per ↓ ≤ 2 (renders counted via the R0 probe's `useRenderCount("graph-cell")`).
- **Verify:** `pnpm --filter @gitext/desktop test -- graph-cell`; `pnpm --filter @gitext/desktop test:visual`; `pnpm --filter @gitext/desktop perf -- --scenario arrow`.
- **Out of scope:** the text cells (R3-02); changing how the graph is drawn.

### R3-02 · Text cells and pseudo rows: no re-render without a content change
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** R3-01, R2-06 · **Unblocks:** — · **Parallel-safe with:** R3-04
- **Read first:** review E1 (steps 1, 3, 4); `revision-grid.tsx:115-127` (`remoteColors`, `rowStyle`), `:1100-1187` (message, author, date and id cells, `RefLabels`, `Avatar`); `browse-window.tsx:83-90` (`commitRows`, `buildGridRows`); `packages/ui-dom/src/virtual-grid.tsx:135-215`.
- **Creates / modifies:** `revision-grid.tsx`; `apps/desktop/src/renderer/browse/revision-grid/grid-cells.tsx` (new: memoized cell components moved out of `revision-grid.tsx`); `packages/ui-dom/src/virtual-grid.tsx` (optional third argument to `renderCell`); tests in ui-dom and desktop.
- **Steps:**
  1. **Pass the selection through `VirtualGrid`.** `renderCell(column, index, rowState)` receives a
     third argument, `{ isSelected }`, from `VirtualRow`, which already has it. The parameter is
     optional, so other `VirtualGrid` users compile unchanged. Remove `selectedIndexes` from
     `renderCell`'s dependency list and use `rowState.isSelected`. A selection change then re-renders
     only the two `VirtualRow`s whose `isSelected` prop flipped. `VirtualRow`'s memo already compares
     it.
  2. **Memoized cell components.** Move the message (with `RefLabels`), author (with `Avatar`), date
     and id cells into `memo` components in `grid-cells.tsx`. Their props are per-row values:
     - the revision;
     - `refsByObjectId.get(id)`: a stable array when refs are unchanged, thanks to R2-06;
     - `currentBranch`;
     - `tracking` and `remoteColors`: stable when the overview is unchanged, thanks to R2-06;
     - `dateFormat`;
     - `isMac`.
     Rows outside a change then bail out even when `renderCell` itself is new.
  3. **Pseudo rows.** `buildGridRows` returns a new array whenever `status` changes. Keep
     `renderCell`'s dependency on the commit rows (`commitRows`, unchanged by a save), and pass the
     pseudo-row inputs (`hasUncommitted`, `headAdjacent`, file counts) to the pseudo-row cells only.
     The commit rows' cells then receive identical props on a save. Write each new dependency
     boundary as a comment in `renderCell`.
  4. **`renderCell` dependencies.** Remove values that only some cells use (`tracking`,
     `remoteColors`, `dateFormat`) from `renderCell`'s own dependency list, and read them from a
     `useRef` that is set in `useLayoutEffect` (the pattern `VirtualGrid` already uses for handlers).
     The memoized cells receive the *values* as props, so they still update when a value changes.
- **Acceptance:**
  - [ ] ui-dom test: `renderCell` third argument carries `isSelected`; a selection change re-renders exactly 2 `VirtualRow`s.
  - [ ] Desktop test: a status change (new `status` array, same commits) renders 0 commit-row cells and ≤ 2 pseudo-row cells (Profiler count).
  - [ ] Visual suite and e2e `revision-grid`, `lower-pane`, `graph-highlight`, `toolbars` pass.
  - [ ] R0 `arrow` and `save` A/B in the PR (targets in the phase gate).
- **Verify:** `pnpm --filter @gitext/ui-dom test -- virtual-grid`; `pnpm --filter @gitext/desktop test -- grid-cells`; `pnpm --filter @gitext/desktop test:visual`.
- **Out of scope:** VS Code webview grid (already memoizes rows per the 10-15 review; check it with R0-03 only if R5-07 shows a gap).

### R3-03 · Browse context: stable commands, split data
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** R0-02 · **Unblocks:** — · **Parallel-safe with:** R3-01, R3-05, R3-06
- **Read first:** review E3; 2026-10-15 review §10 (fixed per-page cost); `apps/desktop/src/renderer/browse/browse-window.tsx:387-430` (`context`); `apps/desktop/src/renderer/browse/browse-context.ts*` (`useBrowse`); every `useBrowse()` consumer (`grep -rn "useBrowse()" apps/desktop/src/renderer`).
- **Creates / modifies:** `browse-window.tsx`; `browse-context.ts(x)`; the consumers that only need commands (the grid's `handleVisibleRange`, toolbars, the left panel's actions). The list is in the PR.
- **Steps:**
  1. **Split the context into three:**
     - **`BrowseCommandsContext`:** callbacks only (`selectRows`, `goToRevision`, `goToRef`,
       `loadMore`, `refresh`, `setFilter`, `activateRow`, `notifyError`, `commands`, …). Built once
       with `useMemo([])`; each callback calls the latest implementation through a ref set in
       `useLayoutEffect`.
     - **`BrowseRowsContext`:** `rows`, `selectedRows`, `primaryRow`, `hasMore`, `rowsLoading`,
       `headId`, `focusRequest`. Memoized on those values.
     - **`BrowseRepoContext`:** `refs`, `refsByObjectId`, `status`, `overview`, `repoState`,
       `currentBranch`, `settings`, `filter`, `columns`, the repo-tab props. Memoized.
  2. **Compatibility:** `useBrowse()` keeps returning the merged object (memoized on the three), so no
     consumer breaks. Add `useBrowseCommands()`, `useBrowseRows()` and `useBrowseRepo()`, and move
     the hot consumers to the narrowest one:
     - the revision grid: rows + commands, plus refs where it shows labels;
     - toolbars: repo + commands;
     - the left panel: repo + commands;
     - commit info: rows + repo.
  3. **`handleVisibleRange`** (`revision-grid.tsx:182`) depends on commands only.
- **Acceptance:**
  - [ ] Test: changing `status` does not re-render a component that uses only `useBrowseCommands()` + `useBrowseRows()` (Profiler).
  - [ ] Test: `useBrowseCommands()` returns the same object across 10 renders with changing data.
  - [ ] R0: per-page fixed cost (paging to 5k in `deep-refresh` setup) A/B; React commit time of `BrowseWindow` per page down (10-15 review measured ~15 ms).
  - [ ] Full desktop e2e: same failures as `main` only.
- **Verify:** `pnpm --filter @gitext/desktop test -- browse-context`; `pnpm --filter @gitext/desktop test:e2e`.
- **Out of scope:** moving state out of `BrowseWindow` into a store library (no new dependency).

### R3-04 · After a history change, reload what the viewport needs
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** R2-01 · decision D3 · **Unblocks:** — · **Parallel-safe with:** R3-02
- **Read first:** review E2; `browse-window.tsx:58-66` (`limit`, `useRevisions`), `:110-235` (HEAD jump, `locateRevision`), `:280-330` (`refresh`, `refreshAndFocusHead`); `revision-grid.tsx:182-190` (`handleVisibleRange`); `packages/react/src/hooks.ts` (`useRevisions`, `useRepoQuery`); `packages/core/src/services/revision-service.ts` (`toIncrementalPage`: a smaller page against a larger base is valid).
- **Creates / modifies:** `packages/react/src/hooks.ts` (`useRevisions` option); `browse-window.tsx`; `revision-grid.tsx` (report the visible range to the window); `packages/react/test/hooks.test.tsx`; `apps/desktop/e2e/long-history.test.ts` (new case).
- **Steps:**
  1. **`useRepoQuery` option `manualReload?: boolean`:** events never call `load`, and the caller
     reloads with `refetch`. `useRevisions(filter, { onRepoChanged })` uses it. It subscribes itself,
     and for every event its `dependsOn: ["history"]` would accept, it calls
     `onRepoChanged(reason)`. Without the option, behavior is the same as today.
  2. **Keep the last visible range:** `BrowseWindow` keeps the grid's last visible range in a ref.
     `handleVisibleRange` already receives `(first, last)`; forward it through a new command
     `reportVisibleRange`.
  3. **`onRepoChanged` in `BrowseWindow`** computes the rows still needed:

     `needed = max(PAGE_SIZE, last + PAGE_SIZE, highestSelectedIndex + 1)`, rounded up to a whole
     page.

     - If `needed < limit`: `setLimit(needed)`. The filter key changes, so `useRevisions` reloads.
     - Otherwise: `revisions.refetch()`.
     - Comment why: the user is looking at the viewport and the selection; rows far below them are
       re-read on scroll.
     - The selected rows are always included, so the selection survives (D3).
  4. **Explicit refreshes stay as they are:** Refresh and `refreshAndFocusHead` still call
     `revisions.refetch()` with the current limit. Only automatic reloads shrink.
  5. **Incremental pages:** the smaller page is still sent incrementally. `toIncrementalPage`
     compares at most `min(base.count, previous length)` rows; add a test with a 2k page against a
     20k base.
- **Acceptance:**
  - [ ] Hook tests: `manualReload` never calls `load` on events and calls `onRepoChanged` with the reason; `dependsOn` filtering still applies.
  - [ ] Core test: a 2k page after a 20k base returns `reused` ≤ 2k and the right rows.
  - [ ] e2e `long-history`: scroll to 2,600 rows, commit in a terminal, the new commit appears at the top, the selection stays, scrolling back down loads the older rows again in order.
  - [ ] e2e `head-jump-on-checkout`, `refresh-fetch-and-focus` pass.
  - [ ] R0 `deep-refresh` A/B: rows read and time to `grid-settled`.
- **Verify:** `pnpm --filter @gitext/react test`; `pnpm --filter @gitext/core test -- revision-service`; `pnpm --filter @gitext/desktop test:e2e -- long-history head-jump refresh-fetch`.
- **Out of scope:** keeping the old stream for the unchanged tail (a rewrite of `StreamedQuery`; only if R5-07 shows this card is not enough).

### R3-05 · `RevisionService`: one `rev-parse` per change, previews only for preview queries
- **Lane:** CORE-S · **Size:** M · **Agent fit:** any
- **Depends on:** R0-02 · **Unblocks:** — · **Parallel-safe with:** R3-01, R3-03, R3-06
- **Read first:** review B5, E4 (`rev-parse` per page); `packages/core/src/services/revision-service.ts` (all); `packages/core/src/features/revision-filter/*` (`buildLogOptionsFromFilter`: `previewBodies` is not a log option, so it is not in `baseKey`); `packages/core/src/domain/models/revision.ts` (`previewRevisionBody`).
- **Creates / modifies:** `packages/core/src/services/revision-service.ts`; `packages/core/test/services/revision-service.test.ts`.
- **Steps:**
  1. **HEAD cache:** `headCache: { id; valid: boolean }`. The bus listener invalidates it on every
     history-affecting event (`isHistoryAffecting`, R2-01, or `reason !== "worktree"` if R2-01 is not
     merged yet). `resolveHead()` runs `rev-parse` only when the cache is invalid. Concurrent callers
     share one in-flight promise. Comment why it is safe: HEAD can only move through a ref or HEAD
     change, and those always raise a non-worktree event (watcher or operation).
  2. **Preview queries:** the query key becomes
     `JSON.stringify({ ...baseOptions, preview: filter.previewBodies === true })`, so grid (preview)
     and dialog (full) queries never share a `StreamedQuery`.
  3. **Store only the preview:** a preview query's `StreamedQuery.take` maps each new revision through
     `previewOf` **as it is read** and keeps only the preview. The full message is never retained.
     The `previews` WeakMap is then needed only for the non-streamed `--skip` path; keep it there.
  4. **`lastSent`:** it holds the sent (preview) arrays, as today.
- **Acceptance:**
  - [ ] Test: 5 "load more" calls with no repository event run `rev-parse` once; after a `watcher` event, once more; after a `worktree` event, not again.
  - [ ] Test: a preview query and a full query with the same options open two streams; the preview query's stored rows have `isBodyTruncated` set and bodies ≤ the preview limit.
  - [ ] Test: two concurrent first calls run one `rev-parse`.
  - [ ] R0 `cmdlog` scenario (20k rows): main heap A/B in the PR.
- **Verify:** `pnpm --filter @gitext/core test -- revision-service`.
- **Out of scope:** removing `%B` from the log format (the body preview needs it).

### R3-06 · Avatars: remember what resolved and what failed
- **Lane:** UI · **Size:** S · **Agent fit:** any
- **Depends on:** R0-02 · **Unblocks:** — · **Parallel-safe with:** every R3 card
- **Read first:** review E4 (avatars); `apps/desktop/src/renderer/browse/revision-grid/avatar.tsx`; `packages/core/src/features/avatars/avatar-sources.ts`; `apps/vscode/src/webview/browse/CommitInfo.tsx` (check whether it uses the same candidate logic).
- **Creates / modifies:** `apps/desktop/src/renderer/browse/revision-grid/avatar-cache.ts` (new); `avatar.tsx`; `apps/desktop/test/avatar-cache.test.ts` (new); the VS Code webview avatar component if it has the same pattern (port, header comment per plan-03 rule I5).
- **Steps:**
  1. **`avatarCache`:** a module-level `Map<string, number>`, keyed by `email|size`, with the index of
     the first candidate that has not failed. `"none"` (stored as `candidates.length`) means initials.
     Cap it at 2,000 entries, least recently used.
  2. **Candidates:** memoize `getAvatarUrlCandidates(email, size)` per key, so the MD5 is computed
     once per author.
  3. **`AvatarBody`:**
     - initial `failedCount` = the cached index;
     - `onError` and the identicon check update the cache as well as the state.
     A remounted row then starts at the right candidate, or at initials, with no request.
  4. **Offline:** when `navigator.onLine === false`, render initials without trying. Clear the
     entries that failed through `onError` when the `online` event fires, so pictures come back.
- **Acceptance:**
  - [ ] Unit tests: a failure is remembered across mounts; a resolved index is reused; the LRU cap holds; `online` clears the network failures only.
  - [ ] e2e: scroll the grid down and back (fixture with no-avatar emails): the network log shows each avatar URL requested at most once (Playwright `page.on("request")`).
- **Verify:** `pnpm --filter @gitext/desktop test -- avatar-cache`.
- **Out of scope:** a disk cache of avatar images (Chromium's HTTP cache already does that for successes).

### R3-07 · The jump to a new HEAD must not take a row the user picked meanwhile
- **Lane:** UI · **Size:** S · **Agent fit:** any
- **Depends on:** R3-03 · **Unblocks:** — · **Parallel-safe with:** every R3 card
- **Found while verifying:** the full desktop e2e run. `mac-design` > "lists changed files…" failed in 4 of 6 runs on the working tree and 0 of 5 on the pristine build.
- **Cause:** after a commit made outside the app, the grid selects the new HEAD. That jump waits until the revision page *and* the overview have both settled, because it needs the branch and the commit to agree, and the overview (about 150 ms here, `git submodule` alone is about 130 ms) can settle after a click made in the meantime. Unlike Refresh's own jump request, the HEAD-change jump was not cancelled by a user pick. Faster reads from R1/R5 show the clicked row sooner and so make the click land before the settle more often; the hazard itself is older.
- **Read first:** `apps/desktop/src/renderer/browse/browse-window.tsx` (the effect around `headKey`, `selectRows`).
- **Creates / modifies:** `apps/desktop/src/renderer/browse/head-jump-guard.ts` (new); `browse-window.tsx`; `apps/desktop/test/head-jump-guard.test.ts` (new).
- **Steps:**
  1. **`HeadJumpGuard`:** `headChanged()` clears the pick flag, `userPicked()` sets it, `allowsJump()` is `!picked`. Until `openingFinished()` (the first HEAD has settled) `headChanged()` does nothing, so a row picked while the repository is still opening is kept too (found by `native-diff`, which clicks the Uncommitted-changes row as soon as it appears, and then read the HEAD commit's file list).
  2. **`BrowseWindow`:** an effect declared before the jump effect calls `headChanged()` whenever the branch or HEAD changes in the loaded data; `selectRows` calls `userPicked()`; the `headKey` branch of the jump effect only starts a jump when `allowsJump()`.
- **Acceptance:**
  - [x] Unit tests: a pick after the change keeps the selection; a change after a pick still jumps (a commit made in the Commit dialog selects the new commit); a second change forgets the pick; the open-time jump is allowed when nothing was picked and skipped when a row was picked while opening.
  - [x] `mac-design` passes 5 of 5 consecutive runs apart from the Settings case, which also fails on the pristine build.
  - [x] `head-jump-on-checkout` and the other e2e that rely on the jump are unchanged.
- **Verify:** `pnpm --filter @gitext/desktop test -- head-jump-guard`; `pnpm --filter @gitext/desktop test:e2e -- mac-design`.
- **Out of scope:** making the overview faster (`git submodule` is the cost); jumping before the overview settles.
