# Phase R4: Cold start

**Goal:** the first grid rows appear sooner after launch. git starts working while the window and
the bundle are still loading. The commit-graph write no longer competes with the first page. Start-up
parses only the code it needs.

**Gate:**

- R0 `open` (Finder launch, `startWithRecent` on, `perf-20k` and a fresh `nocg-100k`): time from process
  start to `first-grid-row` down by ≥ 30% against R0-02 (README §5). Together with R1-03, git processes
  during open ≤ 20.
- On `nocg-100k`, the first page and the commit-graph write no longer overlap in the probe's
  timeline. The write starts after `first-grid-row`.
- e2e `session-restore`, `dashboard`, `packaged-app`, `browse` pass. The packaged app starts on macOS
  (and on Windows/Linux in CI if available).

**Waves:** **A (all parallel):** R4-01, R4-02, R4-03, R4-04.

---

### R4-01 · Commit-graph: after the first page, incremental, refreshed in long sessions
- **Lane:** CORE-S · **Size:** M · **Agent fit:** any
- **Depends on:** R0-02 · decision D5 · **Unblocks:** R5-03 (sets its priority) · **Parallel-safe with:** R4-02 … R4-04
- **Read first:** review A4; `packages/core/src/services/commit-graph.ts`; `packages/core/src/git/commands/read.ts:285` (`writeCommitGraph`); `apps/desktop/src/main/index.ts:383`; `apps/vscode/src/host/repositories/repository-registry.ts:83`; git docs `git-commit-graph` (`--split`, `--size-multiple`, chain layout); `packages/core/test/services/commit-graph.test.ts`.
- **Creates / modifies:** `packages/core/src/git/commands/read.ts`; `packages/core/src/services/commit-graph.ts`; `packages/core/src/services/revision-service.ts` (`firstPageServed`); `apps/desktop/src/main/index.ts`; `apps/vscode/src/host/repositories/repository-registry.ts`; core tests.
- **Steps:**
  1. **Command:** `writeCommitGraph({ split?: boolean })`. With `split`, the argv is
     `commit-graph write --reachable --split --size-multiple=4 --no-progress`. It is built with the
     builder, with an argv test.
  2. **When to write, in `ensureCommitGraph`:**

     | Graph state | What to do |
     |---|---|
     | No graph (no file and no chain) | Full write, as today |
     | Exists, last check over 1 h ago, and history changed since the last write | `split` write: it only appends the new commits |
     | Otherwise | Nothing |

     - **Last-checked time and generation:** per repository, in memory, in the same module as
       `inFlight`. The generation is bumped by `isHistoryAffecting` events (R2-01; until it lands, by
       `reason !== "worktree"`).
     - **Comment:** a split write costs about the size of the new commits, not the whole history,
       which is why it can run after fetches.
  3. **Signal for the first page:** `RevisionService.firstPageServed(): Promise<void>`. It resolves
     the first time `getRevisions` returns a page for this session, or never if none is asked.
  4. **Callers** (desktop `main/index.ts`, VS Code `repository-registry.ts`):
     - **At open:** run `ensureCommitGraph` after
       `Promise.race([session.revisions.firstPageServed(), delay(5000)])`, then a 2 s pause. Comment
       why: the first page and a full write both walk every commit; one after the other, the page
       wins.
     - **After history events:** subscribe the session bus to history-affecting events and call
       `ensureCommitGraph` debounced by 10 s. The 1-hour rule above keeps it cheap.
  5. **Validity test:** in a temp repository with a single-file graph, a `split` write leaves a graph
     that `git commit-graph verify` accepts and that `git log --topo-order` uses. Use
     `GIT_TRACE2_PERF` or timing, or simply check that `commit-graph-chain` exists and `verify` exits 0.
- **Acceptance:**
  - [ ] Core tests: the table in step 2 (missing → full; fresh → nothing; stale + changed → split; stale + unchanged → nothing); `core.commitGraph=false` still disables everything; never throws.
  - [ ] Real-git test: `verify` passes after a full write followed by a split write.
  - [ ] R0 `open` on fresh `nocg-100k`: timeline shows `commit-graph` starting after `first-grid-row`; time to `first-grid-row` A/B.
- **Verify:** `pnpm --filter @gitext/core test -- commit-graph`.
- **Out of scope:** `--changed-paths` (11 s to write, per the 10-02 review).

### R4-02 · Start reading history before the renderer asks
- **Lane:** DESK · **Size:** M · **Agent fit:** local-mac
- **Depends on:** R0-02 · **Unblocks:** — · **Parallel-safe with:** R4-01, R4-03, R4-04
- **Read first:**
  - review A2;
  - `apps/desktop/src/main/index.ts:400-420,484`;
  - `apps/desktop/src/renderer/browse/browse-window.tsx:50` (`PAGE_SIZE`) and `:680-700`
    (`toRevisionFilter`);
  - `apps/desktop/src/renderer/browse/browse-types.ts:37` (`DEFAULT_FILTER_STATE`);
  - `packages/core/src/features/revision-filter/*` (`buildLogOptionsFromFilter`);
  - `packages/core/src/services/revision-service.ts` (`StreamedQuery`, `baseKey`; after R3-05 the key
    includes `preview`).
- **Creates / modifies:** `packages/core/src/features/revision-filter/grid-filter.ts` (new); its export; `browse-window.tsx`; `apps/desktop/src/main/index.ts`; core and desktop tests.
- **Steps:**
  1. **Move the default grid filter into core:**
     - `GRID_PAGE_SIZE = 1000`.
     - `defaultGridRevisionFilter(pageSize)` returns exactly what `toRevisionFilter(DEFAULT_FILTER_STATE,
       pageSize)` returns today: `{ allBranches: true, firstParentOnly: false, maxCount: pageSize,
       previewBodies: true }`.
     - In the renderer, `toRevisionFilter` starts from it, and `PAGE_SIZE` imports `GRID_PAGE_SIZE`.
     - **Test:** both produce the same `buildLogOptionsFromFilter` output and the same JSON.
  2. **Warm the stream in main:** in `main/index.ts`, right after the start-up `openRepository`
     (CLI path or `startWithRecent`), call
     `void session.revisions.getRevisions(defaultGridRevisionFilter(GRID_PAGE_SIZE)).catch(() => undefined)`
     with no `incremental`. This opens the grid's `StreamedQuery` and reads the first page while the
     window and bundle load.
     - **Why it is safe:** the renderer's first `getRevisions` (with an incremental base of
       `undefined`) reaches the same `StreamedQuery`. `take(1000)` then returns rows already read, and
       the reply is a full page with a token, exactly as without the warm-up. Comment that.
     - **Not on the Dashboard path:** no repository, no warm-up.
  3. **Open requests too:** do the same for `openRepositoryAndNotify` (Dock drop, second instance).
     The renderer's request then usually finds rows ready.
  4. **Refs and status: measure first.** Use the R0 `open` timeline to see whether `getRefs` or
     `getStatus` sit on the critical path after this card. If either does, add a short-lived (10 s)
     "warm promise" in `service-map.ts` that the first renderer call consumes, as a sub-step. Otherwise
     write in the handoff that they don't.
- **Acceptance:**
  - [ ] Core test: `defaultGridRevisionFilter(1000)` equals the renderer's default filter (shared test fixture), and their `baseKey`s are equal.
  - [ ] Core test: a warm `getRevisions` followed by an incremental first call returns the same rows and runs `git log` once.
  - [ ] R0 `open` A/B: time to `first-grid-row`, and the timeline shows `git log` starting before `app-mounted`.
  - [ ] e2e `session-restore`, `browse`, `head-jump-on-checkout` pass.
- **Verify:** `pnpm --filter @gitext/core test -- grid-filter revision-service`; `pnpm --filter @gitext/desktop perf -- --scenario open`.
- **Out of scope:** VS Code (its webview opens on demand; revisit only if R0-03 shows a gap).

### R4-03 · Main bundle: measure, then defer what start-up doesn't need
- **Lane:** INFRA · **Size:** S · **Agent fit:** local-mac
- **Depends on:** R0-02 · **Unblocks:** — · **Parallel-safe with:** R4-01, R4-02, R4-04
- **Read first:** review A3; `apps/desktop/build.config.mjs`; `apps/desktop/src/main/updater.ts:115` (already a dynamic `import("electron-updater")`); `apps/desktop/electron-builder.yml` (`files: dist/**/*`).
- **Creates / modifies:** `apps/desktop/build.config.mjs` (only if step 2 says so); `apps/desktop/src/main/*` (only the lazily loaded modules); the handoff note with the measurements.
- **Steps:**
  1. **Measure what really runs.** The updater is already imported dynamically, and esbuild without
     `splitting` usually wraps a dynamically imported CommonJS package in a lazy initializer. If so, it
     is parsed but not evaluated at start. Check this in `dist/main/index.mjs` (look for the
     `__commonJS` wrapper around `electron-updater`).
     Then measure with `electron --cpu-prof` from process start to `app.whenReady`, and to
     `createWindow`: total main-script compile and evaluate time, and the top modules.
  2. **Decide from the numbers:**
     - **If parse and evaluate before the first window is under 20 ms:** change nothing in the build.
       Record the numbers in the handoff and close the card as "measured, no change" (rule R1).
     - **Otherwise:** turn on esbuild `splitting: true` (needs `outdir` instead of `outfile`; keep
       `dist/main/index.mjs` as the entry name so `package.json` `main` and `electron-builder.yml`
       still match). Make the heaviest start-up-irrelevant imports dynamic: the updater, scan
       repositories, utility windows. Check the packaged app still starts (`dist:mac:dir`).
- **Acceptance:**
  - [ ] Handoff note has the `--cpu-prof` numbers before (and after, if changed).
  - [ ] If changed: e2e `packaged-app` passes; the update check still works (unit tests of `updater.ts`); start-up A/B in the PR.
- **Verify:** `pnpm --filter @gitext/desktop build && pnpm --filter @gitext/desktop test:e2e -- packaged-app`.
- **Out of scope:** V8 snapshots or code cache for main.

### R4-04 · Renderer: load dialogs and settings on demand
- **Lane:** UI · **Size:** M · **Agent fit:** local-any
- **Depends on:** R0-02 · decision D6 · **Unblocks:** — · **Parallel-safe with:** R4-01 … R4-03
- **Read first:** review A3; `apps/desktop/vite.config.ts` (the "no splitting" comment); `apps/desktop/src/renderer/dialogs/*` (how dialogs are opened: `ui.dialogs.*` / the dialog registry); `apps/desktop/src/renderer/settings/*`; `apps/desktop/src/renderer/utility/*`; `apps/desktop/src/renderer/index.html` (CSP: `script-src 'self'` allows same-origin chunks).
- **Creates / modifies:** the module(s) that map a dialog id to its component (lazy imports); `apps/desktop/src/renderer/app/lazy-dialog.tsx` (new: `Suspense` wrapper with the existing `LoadingBlock`); `vite.config.ts` (update the comment); tests.
- **Steps:**
  1. **Measure first.** Use the R0 `open` timeline (`app-mounted`) and the renderer Performance
     panel: how long the 660 KB bundle takes to compile and evaluate before `App` mounts.
  2. **Split:** make the dialog components, the settings dialog and the utility pages `React.lazy`
     imports behind one `LazyDialog` boundary. The fallback is the existing `LoadingBlock`, shown only
     after 150 ms (reuse `useDelayedFlag`).
  3. **Preload when idle:** after `first-grid-row`, call `requestIdleCallback` to import the dialog
     chunks. The first dialog then opens as fast as today. Comment why: start-up stays lean, and
     no click waits on a chunk.
  4. **Keep only with a gain:** keep the change only if `app-mounted` improves by ≥ 30 ms (D6).
     Otherwise revert, and record the numbers in the handoff.
- **Acceptance:**
  - [ ] R0 `open` A/B: `app-mounted` and `first-grid-row` (median of 3).
  - [ ] Full desktop e2e: same failures as `main` only (dialogs still open; the idle preload makes first opens instant).
  - [ ] The CSP is unchanged and no chunk is loaded from outside `dist/renderer`.
- **Verify:** `pnpm --filter @gitext/desktop build && pnpm --filter @gitext/desktop test:e2e`.
- **Out of scope:** splitting the Browse window itself.
