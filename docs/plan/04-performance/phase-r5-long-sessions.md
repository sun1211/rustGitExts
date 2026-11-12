# Phase R5: Background tabs, long sessions, VS Code watcher, close-out

**Goal:**

- **Background tabs cost nothing while in the background,** and give their memory back after a
  while.
- **The search index neither grows without bound nor blocks main.**
- **Background reads never delay the user's.**
- **Decoding copies less.**
- **The VS Code extension stops running a second file watcher.**
- **The plan's result is measured against the baseline and written up.**

**Gate:**

- R0 `bg-tab`: the background repository runs 0 git processes while in the background, even with
  files changing. Switching back to it shows the changes with one reload.
- After 5 minutes in the background, the repository's `git log` processes are gone (`ps`), and its
  search index is released (heap A/B).
- R0-03 `idle` (VS Code): no recursive `fs.watch` opened by GitExt for a workspace-folder repository.
- R5-07's results review is merged, and README §5 has an "Achieved" column.

**Waves:** **A:** R5-02, R5-03, R5-04, R5-05 · **B:** R5-01 (after R2-03, R1-04), R5-06 (after R2-02) · **C:** R5-07.

---

### R5-01 · Park background repository tabs
- **Lane:** DESK · **Size:** M · **Agent fit:** any
- **Depends on:** R1-04, R2-03 · **Unblocks:** — · **Parallel-safe with:** R5-02 … R5-05
- **Read first:**
  - review B2;
  - `apps/desktop/src/main/index.ts:357-389` (`onCurrentChanged`, `repoWatchers`);
  - `packages/core/src/services/workspace-service.ts:122-221` (sessions stay alive; `clearCurrent`);
  - `revision-service.ts` (`dispose` only closes streams: they reopen on demand);
  - `search-service.ts` (`dispose` is final: `isDisposed`).
- **Creates / modifies:** `apps/desktop/src/main/index.ts` (or a new `apps/desktop/src/main/session-parking.ts`, preferred, with tests); `packages/core/src/services/search-service.ts` (`releaseIndex()`); `packages/core/src/services/revision-service.ts` (rename nothing; document that `dispose` is reusable, or add `releaseStreams()` as an alias); tests.
- **Steps:**
  1. **`SessionParking` (`session-parking.ts`)** tracks the current repository through
     `onCurrentChanged`. It has two jobs:
     - **On a switch:** call `pause()` on the previous current session's watcher (R2-03), and
       `resume()` on the new one. `resume` sends one `repoChanged` with the strongest reason held, so
       the tab shows what changed while it was parked.
     - **After `PARK_RELEASE_MS = 5 * 60_000`:** if a session has been in the background that long,
       release its memory:
       - `session.revisions.releaseStreams()` closes its `git log` processes;
       - `session.search.releaseIndex()` drops the index and keeps the service usable.
       The timer is cancelled if the tab becomes current again first.
     - **On the Dashboard (`clearCurrent`),** every session counts as background.
  2. **`SearchService.releaseIndex()`:** clears `indexes`, `builds` and `refsCache`. Unlike `dispose`,
     it keeps the bus subscription and does not set `isDisposed`. The next search rebuilds lazily.
     Test it.
  3. **`RevisionService.releaseStreams()`:** an alias of today's `dispose` body, so the names say
     what happens. `dispose` calls it.
  4. **Comments:** write in `session-parking.ts` why background tabs keep their sessions (switching
     back is instant) but not their processes and indexes.
- **Acceptance:**
  - [ ] Unit tests (fake sessions and watchers): switch A→B pauses A and resumes B; B→A resumes A with one notification when A was dirty, none when clean; the release timer fires after 5 min of background (fake clock) and is cancelled by switching back; the Dashboard parks all.
  - [ ] Core tests: `releaseIndex` then `search` rebuilds and returns the same hits as before.
  - [ ] R0 `bg-tab` A/B, and a check (`ps`) that no `git log` of a 5-minute background tab remains.
  - [ ] e2e repository-tab tests and `smart-search` pass.
- **Verify:** `pnpm --filter @gitext/desktop test -- session-parking`; `pnpm --filter @gitext/core test -- search-service`.
- **Out of scope:** closing background sessions entirely (a UX change).

### R5-02 · Search index: compact holes, yield while building
- **Lane:** CORE-S · **Size:** M · **Agent fit:** any
- **Depends on:** R0-02 · **Unblocks:** — · **Parallel-safe with:** R5-01, R5-03 … R5-05
- **Read first:** review B6; `packages/core/src/services/search-service.ts` (`refresh`, `addBatch`, `removeDoc`, the vector build); `packages/core/src/features/search/{bm25,vector,hash-embedding,limits}.ts`; ADR 0019; `packages/core/src/ambient.d.ts` (`setTimeout` is available in core).
- **Creates / modifies:** `search-service.ts`; `features/search/bm25.ts` (and `vector.ts` if needed for re-numbering); `features/search/limits.ts` (`SEARCH_COMPACT_HOLE_RATIO = 0.25`, `SEARCH_YIELD_EVERY = 100`); core tests.
- **Steps:**
  1. **Measure first:** time the first build of a 20k-commit index, with and without semantic search,
     with `performance.now()` in a core benchmark test on the `perf-20k` fixture (through
     `@gitext/node`'s search integration test setup). Record the longest synchronous stretch.
  2. **Yield:** `addBatch` and the vector build yield to the event loop every `SEARCH_YIELD_EVERY`
     documents with `await new Promise((resolve) => setTimeout(resolve, 0))`. Comment why: this runs
     on the Electron main thread, which also routes input.
  3. **Compact:** after `refresh` removes documents, if `holes / docs.length > SEARCH_COMPACT_HOLE_RATIO`,
     rebuild the scope's index from its live documents. Re-add them to a fresh `Bm25Index` and
     re-number the vectors. This needs no git read. Results must not change: BM25 statistics depend
     only on the live documents, and the hits are ids, not ordinals.
  4. **Abort:** a newer search's `latestSignal` stops a yielded build at the next yield. The shared
     `builds` promise stays correct, and the test covers it.
- **Acceptance:**
  - [ ] Test: 30% of documents removed → compaction runs; the same queries return the same hits (ids and order) before and after.
  - [ ] Test: during a 5,000-document build, a `setTimeout(0)` callback queued at the start runs before the build ends (proves yielding).
  - [ ] Benchmark numbers (longest synchronous stretch, before/after) in the PR.
  - [ ] e2e `smart-search` passes; `packages/node` `search-integration` passes.
- **Verify:** `pnpm --filter @gitext/core test -- search`; `pnpm --filter @gitext/node test -- search-integration`.
- **Out of scope:** moving search off the main thread (R6).

### R5-03 · Background git reads never delay the user's
- **Lane:** CORE-G · **Size:** M · **Agent fit:** any
- **Depends on:** R4-01 · **Unblocks:** — · **Parallel-safe with:** R5-01, R5-02, R5-04, R5-05
- **Read first:** review E4 (read priority); `packages/core/src/git/module.ts:49-140` (`ReadSlots`, `execute`); `packages/core/src/engines/git-repository.ts` and `engines/cli.ts` (how services reach `execute`); the background callers: `services/commit-graph.ts`, `services/search-service.ts` (index reads), the Dashboard probe (`workspace.probe`).
- **Creates / modifies:** `packages/core/src/git/module.ts`; `packages/core/src/engines/{git-repository,cli}.ts` (`background()`); `commit-graph.ts`; `search-service.ts`; core tests.
- **Steps:**
  1. **Two priorities in `ReadSlots`:** `"normal"` (the default) and `"background"`.
     - `background` waiters are served only when no `normal` waiter is queued.
     - At most `MAX_BACKGROUND_READS = 2` background reads run at once.
     - Total concurrency stays at 8.
     - A background read already running is never killed.
  2. **`execute` option `priority?: "normal" | "background"`.** The log stream (`openLogStream`) is
     unchanged: it never takes a slot.
  3. **`GitRepository.background()`:** returns a view of the same repository whose `execute` (and
     every read helper built on it) passes `priority: "background"`. `CliGitRepository` implements it
     by wrapping its module with a default option. This keeps the change additive: no service
     signature changes.
  4. **Callers:** `ensureCommitGraph` and `SearchService`'s index reads use
     `session.repository.background()`. The Dashboard probe can too, when it calls git.
  5. **Comment on the queue:** the user's reads (history page, commit details, diff) are `normal` and
     overtake queued background work.
- **Acceptance:**
  - [ ] Tests: with 8 background reads queued and a `normal` read arriving, the `normal` read starts next; never more than 2 background reads run; FIFO within each priority; a background-only workload still completes.
  - [ ] R0 `open` on fresh `nocg-100k` with search opened right after: commit details of the first selection are not delayed by index reads (timeline).
- **Verify:** `pnpm --filter @gitext/core test -- module read-slots commit-graph search-service`.
- **Out of scope:** OS-level process priority (`nice`).

### R5-04 · UTF-8 decoding without extra copies
- **Lane:** NODE · **Size:** S · **Agent fit:** any
- **Depends on:** R0-02 · **Unblocks:** — · **Parallel-safe with:** every R5 card
- **Read first:** review E4 (decoding); `packages/node/src/iconv-text-codec.ts`; `apps/vscode/src/host/composition/text-codec.ts` and `iconv-entry.ts`; `packages/core/src/git/execution.ts:11-26`; `packages/node/test/iconv-text-codec.test.ts`.
- **Creates / modifies:** `packages/node/src/iconv-text-codec.ts`; `apps/vscode/src/host/composition/text-codec.ts` (same fast path); tests in both.
- **Steps:**
  1. **`decode` fast path:** when `encoding` normalizes to UTF-8 (`utf-8`, `utf8`, case-insensitive),
     return `Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString("utf8")`. That is
     a view, not a copy. Other encodings keep `iconv.decode`, but also through a view instead of
     `Buffer.from(bytes)`.
  2. **Parity:** output must equal `iconv.decode(..., "utf-8")` byte for byte for valid UTF-8, invalid
     sequences (replacement characters), a leading BOM (iconv-lite strips it by default; match that:
     strip `﻿` at index 0) and an empty input. A property test over 1,000 random byte arrays
     checks it.
  3. **VS Code:** apply the same change to its codec, with the port header updated.
- **Acceptance:**
  - [ ] Parity property test passes in both packages.
  - [ ] Micro-benchmark in the PR: decoding a 20 MB `git log` output, before/after.
- **Verify:** `pnpm --filter @gitext/node test -- iconv-text-codec`; `pnpm --filter @gitext/vscode test -- text-codec`.
- **Out of scope:** `readAllBytes` concatenation (one copy is needed to decode a whole output).

### R5-05 · Diff viewer: draw only the visible lines (optional)
- **Lane:** UI · **Size:** M · **Agent fit:** any
- **Depends on:** R0-02 · **Unblocks:** — · **Parallel-safe with:** every R5 card
- **Read first:** review E4 (diff viewer); `apps/desktop/src/renderer/browse/diff/file-viewer.tsx:370-560` (`MAX_RENDERED_DIFF_LINES = 5000`, hunks, intra-line highlights, line selection for staging); `packages/ui-dom/src/virtual-grid.tsx`.
- **Creates / modifies:** `file-viewer.tsx`; possibly a `VirtualLines` component in `packages/ui-dom` (new); tests.
- **Steps:**
  1. **Measure first:** time to display a 5,000-line diff, and the scroll frame time, with the R0
     probe's marks. If both are under 100 ms and 16 ms, close the card as "measured, no change".
  2. **Virtualize:** flatten the hunks into a row list (hunk header rows plus line rows) and render it
     with a fixed-row-height virtual list. Keep line selection for staging (the selected ranges live
     in state, not in the DOM), and keep keyboard navigation.
  3. **Raise the cap:** with virtualization, raise `MAX_RENDERED_DIFF_LINES` to 50,000. Keep the cut,
     because the patch text still crosses IPC.
- **Acceptance:**
  - [ ] e2e `native-diff`, `patches`, `lower-pane` (stage lines) pass.
  - [ ] A/B numbers in the PR.
- **Verify:** `pnpm --filter @gitext/desktop test:e2e -- native-diff patches lower-pane`.
- **Out of scope:** side-by-side diff layout changes.

### R5-06 · VS Code: watch the working tree through VS Code's watcher
- **Lane:** VSC · **Size:** M · **Agent fit:** any
- **Depends on:** R2-02, R0-03 · **Unblocks:** — · **Parallel-safe with:** R5-01 … R5-05
- **Read first:** review F3; `apps/vscode/src/host/repositories/repo-watcher.ts` (after R2-03); VS Code API `workspace.createFileSystemWatcher`, `RelativePattern` (watchers inside workspace folders share VS Code's out-of-process watcher and honor `files.watcherExclude`).
- **Creates / modifies:** `apps/vscode/src/host/repositories/repo-watcher.ts`; `apps/vscode/test/unit/repo-watcher.test.ts`.
- **Steps:**
  1. **Working tree:** replace `NativeFileWatcher` with
     `vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(vscode.Uri.file(workingDir), "**/*"))`.
     Feed `onDidCreate`, `onDidChange` and `onDidDelete` into the same debounce (reason `worktree`;
     `config` for `.gitmodules`).
     - **Ignore** URIs under `.git/` (VS Code reports some) and under the R2-07 ignored folders.
  2. **Outside the workspace:** when `workingDir` is outside every workspace folder (a repository
     opened by hand), keep `NativeFileWatcher`. VS Code would start a separate recursive watcher for it
     anyway. Comment this.
  3. **Git dir:** keep `GitDirWatcher` (R2-02) for the git dir. It watches a few files and the
     `refs/` tree, which is cheap. VS Code's watcher excludes parts of `.git` by default.
- **Acceptance:**
  - [ ] Unit test (fake `vscode.workspace`): a workspace-folder repository creates one VS Code watcher and no `NativeFileWatcher`; an outside repository uses `NativeFileWatcher`; `.git/` URIs are ignored; dispose disposes the watcher.
  - [ ] R0-03 `idle`: no recursive `fs.watch` from GitExt for a workspace-folder repository.
- **Verify:** `pnpm --filter @gitext/vscode test -- repo-watcher`.
- **Out of scope:** the built-in Git extension API.

### R5-07 · Close-out: measure the plan, write the results
- **Lane:** QA · **Size:** S · **Agent fit:** local-mac
- **Depends on:** every non-optional card of R1–R5 (R5-05 and R4-03/R4-04 may be closed as "measured, no change") · **Unblocks:** R6-01 · **Parallel-safe with:** —
- **Read first:** README §5; [`baseline.md`](baseline.md); the handoff notes of every R card.
- **Creates / modifies:** `docs/review/<date>-performance-plan-results.md` (new); `docs/plan/04-performance/README.md` (§5 "Achieved" column); `docs/plan/README.md` (plan state).
- **Steps:**
  1. Re-run every R0 scenario (3 runs, medians) on the same machine and repositories as R0-02, on the merge commit of the last card.
  2. Measure VS Code in a real window: "Developer: Show Running Extensions", profile the extension host for 60 s idle and during 10 saves in `multi-30`. This was an open item since the 10-15 review.
  3. Write the results review in the house style (the 10-02 and 10-15 reviews): results table, what changed per card, what was measured and left, behavior changes (from README §6), how to reproduce.
  4. Fill README §5 "Achieved" and mark any missed target with the reason.
  5. Report the main-thread time that is left (event-loop p99 and max per scenario). That is the input for decision D7 (R6).
- **Acceptance:**
  - [ ] Results review merged; README §5 complete; `docs/plan/README.md` row updated.
- **Verify:** reviewer re-runs one scenario and gets numbers within ±15%.
- **Out of scope:** new fixes (new cards if needed).
