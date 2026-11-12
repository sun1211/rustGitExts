# Phase R2: Refresh pipeline (watchers, change reasons, what reloads when)

**Goal:**

- **Idle is free:** no timers while nothing changes.
- **Every change is reported with a reason** precise enough that each query reloads only when its
  answer can change.
- **Focus asks before it reloads.**
- **Identical answers don't re-render.**
- **Changes are no longer missed:** external `git fetch`, nested branch names and stash changes are
  detected. They are missed today.

**Gate:**

- R0 `idle`: zero GitExt timer wake-ups in main over 60 s with one repository open. The only
  exception is the fallback poll on a platform without recursive `fs.watch`, and the PR says which
  platform that is.
- R0 `save`: 1 git process per save (status) on a clean repository, from ~11. R0-03 `save-panel-closed` (VS Code): 1.
- R0 `focus` with nothing changed: ≤ 1 git process per focus, and 0 grid row renders.
- R0 `build`: writes under an ignored `dist/` cause 0 git processes.
- New e2e `external-refs.test.ts` (R2-02): a `git fetch`, a commit on `feature/x` and a `git stash`,
  each run in a terminal while the app is open, show up without focus or Refresh.
- e2e `auto-refresh`, `refresh-fetch-and-focus`, `left-panel` (stash rows), `submodules` pass.

**Waves:** **A:** R2-01 · **B:** R2-02 · **C:** R2-03, R2-06, R2-07 · **D:** R2-04, R2-05.

---

### R2-01 · Change reasons: add `config`, and let queries say what they depend on
- **Lane:** CORE-S · **Size:** M · **Agent fit:** any
- **Depends on:** R0-02 · **Unblocks:** R2-02, R2-04, R3-04 · **Parallel-safe with:** R1 cards
- **Read first:** review D1; `packages/core/src/services/repo-changed-bus.ts`; `revision-service.ts:138-144`; `search-service.ts:100-106`; `packages/react/src/hooks.ts:16-110`; `apps/vscode/src/host/extension-host.ts:174-179` (`historyChanged`).
- **Creates / modifies:** `packages/core/src/services/repo-changed-bus.ts`; `revision-service.ts`; `search-service.ts`; `packages/core/src/services/index.ts` (exports); `packages/react/src/hooks.ts`; `apps/vscode/src/host/extension-host.ts`; tests in core and react.
- **Steps:**
  1. **New reason:** `RepoChangedReason` gets `"config"`. It means `.git/config`, `.gitmodules` or the
     linked-worktree list changed. It affects remotes, `user.email`, submodules and worktrees, never
     commits.
  2. **`dependencyOf(reason)` in `repo-changed-bus.ts`:** it maps each reason to a `RepoDependency`:

     | Reason | Dependency |
     |---|---|
     | `worktree` | `"worktree"` |
     | `config` | `"config"` |
     | `watcher` | `"history"` |
     | `operation`, `focus`, `manual` | `"explicit"` |

     It also exports `isHistoryAffecting(reason)`, which is false for `worktree` and `config`.
  3. **Services keep their caches on `config`:** `RevisionService` and `SearchService` currently test
     `event.reason !== "worktree"`. They use `isHistoryAffecting` instead.
  4. **`RepoQueryOptions` gets `dependsOn?: readonly ("history" | "worktree" | "config")[]`.**
     - Default: all three.
     - An `"explicit"` event always reloads.
     - Any other event reloads only if its dependency is in the list.
     - `dependsOn` may also be a function returning the list. It is called when the event arrives,
       so a query can depend on its own last answer (R2-04 uses this for the repository state).
     - `ignoreWorktreeChanges: true` stays as an alias for `["history", "config"]`.
     - Update `useRevisions` and `useRefs` to `dependsOn: ["history"]`, and comment why: refs and
       commits do not depend on config.
  5. **VS Code:** `historyChanged` = `isHistoryAffecting(change.reason)`.
  6. **Nothing emits `config` yet:** that is R2-02 and R2-03. This card only makes the type and the
     consumers ready, so the change is behavior-neutral.
- **Acceptance:**
  - [ ] Core tests: `RevisionService` keeps its open stream on `config` and closes it on `watcher`; `SearchService` keeps its generation on `config`.
  - [ ] Hook tests: the full reason × `dependsOn` table (explicit always reloads; `ignoreWorktreeChanges` alias unchanged).
  - [ ] VS Code unit tests: a `config` change sends `historyChanged: false`.
  - [ ] `pnpm check` passes with no other behavior change (R0 scenarios unchanged within noise).
- **Verify:** `pnpm --filter @gitext/core test -- revision-service search-service repo-changed`; `pnpm --filter @gitext/react test`; `pnpm --filter @gitext/vscode test`.
- **Out of scope:** using `dependsOn` in queries (R2-04).

### R2-02 · `GitDirWatcher`: event-driven `.git` watching, with reasons
- **Lane:** NODE · **Size:** M · **Agent fit:** local-any
- **Depends on:** R2-01 · **Unblocks:** R2-03, R2-07, R5-06 · **Parallel-safe with:** R2-06
- **Read first:** review B1 (including the gap list); `apps/desktop/src/main/repo-watcher.ts` (all of it: `resolveGitDir`, snapshots, poll); `packages/node/src/native-file-watcher.ts` (settle window, fallback); `apps/desktop/test/repo-watcher.test.ts`; git docs `gitrepository-layout` (`commondir`, `worktrees/`).
- **Creates / modifies:** `packages/node/src/git-dir-watcher.ts` (new); `packages/node/src/index.ts` (export); `packages/node/test/git-dir-watcher.test.ts` (new); `apps/desktop/e2e/external-refs.test.ts` (new). **Hot files touched:** none.
- **Steps:**
  1. **Locate the directories:** `resolveGitDirs(workingDir)` returns `{ gitDir, commonDir }`.
     - Move `resolveGitDir` here from the desktop watcher, unchanged.
     - Then read `<gitDir>/commondir` when it exists. That is a linked worktree, where refs, config
       and `packed-refs` live in the common dir. Otherwise `commonDir = gitDir`.
     - Comment this: today's watcher reads refs under the worktree's own git dir and misses them.
  2. **`watchGitDirs(dirs, onChange(reason))` opens up to four `fs.watch` handles,** all with
     `persistent: false`:

     | Handle | Covers |
     |---|---|
     | `gitDir`, non-recursive | `HEAD`, `index`, `MERGE_HEAD`, `REBASE_HEAD`, … |
     | `commonDir`, non-recursive | `packed-refs`, `config`, `worktrees` (only when it differs from `gitDir`) |
     | `commonDir/refs`, recursive | every ref, nested names included |
     | `commonDir/logs/refs`, recursive | stash and branch reflogs (only if it exists) |

  3. **`classify(root, relativePath)` → a reason or `undefined`.** It is a pure function, tested with
     a table:

     | Path | Reason |
     |---|---|
     | `HEAD`, `packed-refs`, `refs/**`, `logs/HEAD`, `logs/refs/**` | `watcher` |
     | `MERGE_HEAD`, `CHERRY_PICK_HEAD`, `REVERT_HEAD`, `REBASE_HEAD`, `rebase-merge`, `rebase-apply`, `BISECT_LOG`, `sequencer` | `watcher` |
     | `index` | `worktree` |
     | `config`, `worktrees` (and below) | `config` |
     | `*.lock`, `objects`, `FETCH_HEAD`, `ORIG_HEAD`, `COMMIT_EDITMSG`, `gc.pid`, `hooks`, `info`, `modules`, anything else | `undefined` (ignored) |

     - **Why `FETCH_HEAD` is ignored:** every fetch rewrites it. When a fetch brings something new,
       `refs/remotes/**` or `packed-refs` changes too.
     - **Why `*.lock` is ignored:** lock files are git's temporary files. The rename that completes
       the update produces the real path's event.
  4. **Settle window:** reuse the 250 ms settle window idea from `NativeFileWatcher`. Drop events in
     the first 250 ms (macOS replays).
  5. **Fallback:** if any recursive watch fails (unsupported, or `ENOSPC` on Linux), fall back to a
     poll for that part only. The poll uses a **deep** listing of `refs/` (names and mtimes), so
     nested names are covered, plus the files of step 3. The 2 s interval stays. Report which part
     fell back through an optional `onFallback` callback, for diagnostics only.
  6. **`checkNow()`** is the backstop for focus and resume (R2-03, R2-05). It takes a stat snapshot:
     - `HEAD`, `packed-refs`, `index` and `config` (size and mtime);
     - a deep listing of `refs/` with mtimes;
     - the `logs/HEAD` mtime.
     It compares the snapshot with the one taken at the previous `checkNow` or event, and calls
     `onChange` with the strongest reason found (`watcher` > `config` > `worktree`). It returns
     whether anything changed.
  7. **Stop:** `stop()` closes every handle and the fallback timer.
- **Acceptance:**
  - [ ] Unit: `classify` table, including Windows separators.
  - [ ] Unit (temp repos made with real `git`): `git branch feature/x` → `watcher`; `git update-ref refs/remotes/origin/a HEAD` → `watcher`; `git stash` → `watcher` (and `worktree` for the index, merged by the caller's debounce); `git config user.email x` → `config`; `git add` → `worktree`; `git gc` (packs refs) → one `watcher`, no error.
  - [ ] Unit: linked worktree (`git worktree add`): a commit in the worktree and a branch created in the main checkout are both reported.
  - [ ] Unit: `checkNow()` after a change made while the watcher was stopped returns `true` with the right reason; with no change, `false`.
  - [ ] Unit: forcing the recursive watch to throw uses the deep poll and still reports `refs/remotes/origin/feature/x`.
  - [ ] e2e `external-refs.test.ts` (runs once R2-03 wires it; written in this card, marked `it.todo` until then): fetch / nested branch / stash appear without focus or Refresh.
- **Verify:** `pnpm --filter @gitext/node test -- git-dir-watcher`.
- **Out of scope:** the working-tree watcher (unchanged here; see R2-07); wiring into the apps (R2-03).

### R2-03 · Use `GitDirWatcher` in both apps; resume and visibility
- **Lane:** DESK · **Size:** M · **Agent fit:** local-mac
- **Depends on:** R2-02 · **Unblocks:** R2-04, R2-05, R5-01 · **Parallel-safe with:** R2-06, R2-07
- **Read first:** review B1, C1 (wake from sleep); `apps/desktop/src/main/repo-watcher.ts`; `apps/desktop/src/main/index.ts:357-389`; `apps/desktop/src/main/platform-service.ts:75-110` (window focus and blur hooks); `apps/vscode/src/host/repositories/repo-watcher.ts` (a port of the desktop file).
- **Creates / modifies:** `apps/desktop/src/main/repo-watcher.ts`; `apps/desktop/src/main/index.ts`; `apps/desktop/test/repo-watcher.test.ts`; `apps/vscode/src/host/repositories/repo-watcher.ts`; its test; `apps/desktop/e2e/external-refs.test.ts` (enable).
- **Steps:**
  1. **`watchRepoForChanges`:**
     - Replace `watchGitMetadata` and its snapshots with `watchGitDirs(await resolveGitDirs(...))`.
     - Keep the working-tree `NativeFileWatcher` and the 400 ms debounce with its "strongest reason
       in the burst" rule. Extend the rule to three reasons: `watcher` > `config` > `worktree`.
     - In the working-tree listener: when any path in the batch is `.gitmodules`, report `config`.
       Otherwise report `worktree`.
  2. **The return value** becomes `{ stop, checkNow, pause, resume }` instead of a bare function.
     Update the caller (`repoWatchers` map in `main/index.ts`).
     - `pause()`: events set a `dirty` flag instead of notifying.
     - `resume()`: if dirty, notify once with the strongest held reason.
     - R5-01 uses pause and resume. This card only adds them, with tests.
  3. **Sleep and lock (`main/index.ts`):**
     - **On `powerMonitor` `resume` and `unlock-screen`:** call `checkNow()` on the current session's
       watcher. FSEvents and inotify may coalesce or drop events across sleep.
     - **On `suspend`:** nothing; the watchers cost nothing while idle.
  4. **Fallback poll and visibility:** when R2-02 fell back to polling for a part, pause that poll
     while no GitExt window is visible (`BrowserWindow.getAllWindows().every(w => !w.isVisible() ||
     w.isMinimized())`). When a window shows again, run `checkNow()`.
  5. **VS Code:** port the same change to `apps/vscode/src/host/repositories/repo-watcher.ts`. Update
     the port header to the new desktop commit. Wake from sleep is not available in the extension
     host, so call `checkNow()` on `vscode.window.onDidChangeWindowState` → focused, throttled to once
     every 5 s.
  6. **Enable the tests:** turn on `external-refs.test.ts`.
- **Acceptance:**
  - [ ] Existing `repo-watcher.test.ts` cases pass (HEAD change, linked worktree, no change → nothing), adapted to the new return type.
  - [ ] New tests: `.gitmodules` edit → `config`; burst of `worktree` + `watcher` → one `watcher`; `pause` + change + `resume` → one notification; no notification after `stop`.
  - [ ] e2e `external-refs` passes; `auto-refresh` passes.
  - [ ] R0 `idle` A/B: GitExt timer wake-ups 300 → 0 per 10 min (macOS).
- **Verify:** `pnpm --filter @gitext/desktop test -- repo-watcher`; `pnpm --filter @gitext/desktop test:e2e -- external-refs auto-refresh`; `pnpm --filter @gitext/vscode test -- repo-watcher`.
- **Out of scope:** pausing background sessions (R5-01); VS Code's working-tree watcher (R5-06).

### R2-04 · Queries reload only when their answer can change
- **Lane:** DESK · **Size:** M · **Agent fit:** any
- **Depends on:** R2-01, R2-03 · **Unblocks:** — · **Parallel-safe with:** R2-05, R2-06
- **Read first:** review D1 (table); `apps/desktop/src/renderer/browse/browse-window.tsx:66-72`; `revision-grid.tsx:118`; `dialogs/commit-dialog.tsx:54,81-83`; `packages/core/src/services/repository-info-service.ts:48-57` (what the overview reads).
- **Creates / modifies:** `browse-window.tsx`; `revision-grid.tsx`; `commit-dialog.tsx`; `packages/react/src/hooks.ts` (`useRepoState`); `apps/vscode/src/host/services/browse-state.ts`; a regression test in `apps/desktop/e2e/perf-counts.test.ts` (new, normal e2e suite: counts git processes through `getCommandLogChanges` from R1-02, or through the command log list when R1-02 is not merged yet).
- **Steps:**
  1. **Change these queries:**

     | Query | Where | `dependsOn` |
     |---|---|---|
     | Overview (branch, tracking, remotes, stashes, submodules, worktrees) | `browse-window.tsx:72` | `["history", "config"]` |
     | Config entries (author email) | `revision-grid.tsx:118` | `["config"]` |
     | Overview | `commit-dialog.tsx:81` | `["history", "config"]` |
     | Config entries | `commit-dialog.tsx:82` | `["config"]` |
     | Repo state | browse window (`useRepoState`), commit dialog | `() => lastState is clean ? ["history"] : all` |
     | Status | browse window and commit dialog | unchanged (all) |

     Next to each one, write a one-line comment that names what the answer depends on, so a future
     reader knows why it skips saves.
  2. **Why repo state may skip saves on a clean repository:** its three probes (`cat-file` of
     `MERGE_HEAD` and the other markers, `bisect log`, `am --show-current-patch`) can only change when a
     marker file appears in the git dir, and R2-02 reports those as `watcher`. While an operation is in
     progress, its `hasConflicts` follows the index, so it then reloads on every save as today. Add this
     as a comment at the query. `useRepoState` in `packages/react` gets the same function.
  3. **VS Code status bar:** in `browse-state.ts` (from R1-06), skip the state read on a `"work"` scope
     when the previous state is `clean`, for the same reason. A save is then 1 process (status).
  4. **Check each dependency is covered by R2-02 and R2-03:**
     - stashes → `refs/stash` and `logs/refs/stash` (`watcher`);
     - remotes → `config`;
     - submodules → `.gitmodules` (`config`) and `config`;
     - worktrees → `worktrees/` (`config`);
     - current branch and tracking → `HEAD` and refs (`watcher`);
     - repo state markers (`MERGE_HEAD`, `rebase-merge/`, `BISECT_LOG`, `rebase-apply/applying`) → `watcher`.
  5. **Pin the count:** `perf-counts.test.ts` opens a fixture, waits until it settles, writes one
     tracked file, waits for the debounce, and asserts that the new command-log entries are exactly
     one `status`. A second case starts a conflicted merge, then saves a file, and asserts `status`
     plus the repo-state probes run (the banner must still follow conflict resolution). This test stays in the normal e2e suite to pin the
     count.
- **Acceptance:**
  - [ ] `perf-counts` passes (1 process per save on a clean repository; state still reloads during a merge).
  - [ ] e2e `left-panel` (stash rows after `git stash` in a terminal), `submodules`, `remote-dialogs` (remote added in a terminal shows up), `commit` pass.
  - [ ] e2e `history-operations` (merge/rebase banners, conflict resolution) passes.
  - [ ] R0 `save` A/B: ~11 → 1 per save; R0-03 `save-panel-closed`: 4 → 1.
- **Verify:** `pnpm --filter @gitext/desktop test:e2e -- perf-counts left-panel submodules remote commit`.
- **Out of scope:** dialogs that load once with `useAsyncValue` (they don't reload on events today).

### R2-05 · Focus checks for changes instead of reloading everything
- **Lane:** DESK · **Size:** S · **Agent fit:** any
- **Depends on:** R2-03 · decision D4 · **Unblocks:** — · **Parallel-safe with:** R2-04, R2-06
- **Read first:** review C1; `browse-window.tsx:280-286,371-377`; `apps/desktop/src/main/service-map.ts` (where `refresh`-type methods live); `apps/desktop/e2e/refresh-fetch-and-focus.test.ts`, `auto-refresh.test.ts`.
- **Creates / modifies:** `apps/desktop/src/main/service-map.ts` (`checkRepoNow`); `apps/desktop/src/main/index.ts` (pass the watcher map to the service map); `apps/desktop/src/renderer/services.ts` (typing); `browse-window.tsx`; `apps/desktop/e2e/perf-counts.test.ts` (focus case).
- **Steps:**
  1. **`checkRepoNow()` (service-map):** it calls `checkNow()` on the current session's watcher and
     returns whether the git dir changed. When it did, the watcher already raised `repoChanged` with the
     right reason, so the queries reload through the normal path. When it did not, `checkNow()` raises one
     `worktree` event (one `git status`): the working tree has no snapshot to compare, and a file the OS
     watcher missed (network or shared drive, VM folder, polling fallback, sleep) would otherwise show only
     on Refresh. While the repository is paused (a background tab) the event is held until `resume`.
  2. **`browse-window.tsx`:** the `focus` listener calls `desktopServices.checkRepoNow()` instead of
     `refreshRef.current()`. It is throttled: at most one call per `FOCUS_CHECK_MIN_INTERVAL_MS =
     5000`. Comment why: the watchers already caught what changed while the window was in the
     background; this is only a backstop for missed events.
  3. **Unchanged:** the toolbar Refresh, ⌘R, F5 and the View menu keep `refreshAndFocusHead`.
  4. **Pin the count:** add a `perf-counts` case. Focus the window 3 times with no change and assert
     exactly one new `git status` (the throttle lets one check through; the stat snapshot needs no git).
- **Acceptance:**
  - [ ] `perf-counts` focus case: one `git status` for 3 focuses with nothing changed.
  - [ ] e2e `refresh-fetch-and-focus` and `auto-refresh` pass unchanged.
  - [ ] Test: a commit made in a terminal while the watcher is paused (simulate a missed event) appears after focus.
  - [ ] R0 `focus` A/B: ~12 → ≤ 1 git process per focus (the plan's gate in README §5: ≤ 1).
- **Verify:** `pnpm --filter @gitext/desktop test:e2e -- perf-counts refresh-fetch-and-focus auto-refresh`.
- **Out of scope:** the re-render that a real change causes (R2-06, R3).

### R2-06 · Same answer, same object: no re-render when nothing changed
- **Lane:** CORE-F · **Size:** S · **Agent fit:** any
- **Depends on:** R2-01 · **Unblocks:** R3-02 · **Parallel-safe with:** R2-02 … R2-05
- **Read first:** review C1 (step 2); `packages/core/src/services/revision-service.ts:353-368` (`isSameData`); `packages/react/src/hooks.ts:39-55`; `apps/desktop/src/renderer/app/async-ui.tsx:49-110` (`useAsyncValue`, `keepPrevious`).
- **Creates / modifies:** `packages/core/src/features/data/same-data.ts` (new; `isSameData` moved here); `packages/core/src/features/index.ts` (export); `revision-service.ts` (import it); `packages/react/src/hooks.ts`; `apps/desktop/src/renderer/app/async-ui.tsx`; tests.
- **Steps:**
  1. **Move `isSameData`:** move it unchanged to `features/data/same-data.ts`, with its tests, and
     export it from `@gitext/core/features`. It stays pure: no platform API.
  2. **`useRepoQuery`:** when a load resolves, keep `previous.data` if `isSameData(previous.data,
     next)`. Only clear `isLoading` then. The `data` reference stays the same, so every
     `useMemo`/`memo` downstream bails out (refs → `refsByObjectId` → left tree and ref labels;
     overview → `remoteColors`).
  3. **`useAsyncValue` with `keepPrevious`:** the same rule.
  4. **Cost guard:** comment that the comparison is O(size of the answer). Measure the worst case in
     a unit benchmark: 7k refs and 17k status entries must compare in under 5 ms on CI hardware.
     `useRevisions` is excluded: its incremental merge already returns the same object when nothing
     changed (`mergeRevisionPage`).
- **Acceptance:**
  - [ ] Hook test: two loads returning equal data → one data reference, `load` called twice, render count of a memoized child = 1.
  - [ ] Benchmark test: 7k refs equal-compare < 5 ms (log the number; fail only above 20 ms to avoid CI flakiness).
  - [ ] Core `revision-service` tests pass unchanged.
- **Verify:** `pnpm --filter @gitext/core test -- same-data revision-service`; `pnpm --filter @gitext/react test`.
- **Out of scope:** hashing answers in main to skip the IPC transfer (only if R5-07 shows IPC bytes still matter).

### R2-07 · The working-tree watcher ignores git-ignored folders
- **Lane:** NODE · **Size:** M · **Agent fit:** local-any
- **Depends on:** R2-02 · **Unblocks:** — · **Parallel-safe with:** R2-03 … R2-06
- **Read first:** review D2; `packages/node/src/native-file-watcher.ts`; `packages/core/src/interfaces` (`WatchOptions`); `packages/core/src/git/commands/read.ts` (how read commands are built); git docs `git-ls-files` (`--others --ignored --exclude-standard --directory`).
- **Creates / modifies:**
  - `packages/core/src/git/commands/read.ts` (`listIgnoredDirectories`) with its parser and tests;
  - `packages/core/src/git/module.ts` and `engines` (`getIgnoredDirectories()`);
  - `packages/core/src/interfaces/*` (`WatchOptions.ignorePaths`, additive);
  - `packages/node/src/native-file-watcher.ts`;
  - `apps/desktop/src/main/repo-watcher.ts`;
  - `apps/vscode/src/host/repositories/repo-watcher.ts`;
  - tests.
- **Steps:**
  1. **Core command:** `listIgnoredDirectories()` runs
     `git ls-files -z --others --ignored --exclude-standard --directory`. It is a read command, built
     with `GitArgumentBuilder`.
     - The parser keeps entries ending in `/` (whole ignored folders), at most
       `MAX_IGNORED_DIRECTORIES = 500`, shortest paths first.
     - Comment why only folders: `--directory` lists a folder whole only when nothing in it is
       tracked, so a tracked file inside an ignored folder is never skipped.
  2. **`WatchOptions.ignorePaths?: readonly string[]`:** relative folder prefixes, matched on whole
     path segments. `NativeFileWatcher` drops an event whose path starts with one of them. The
     existing `ignore` (names) keeps working.
  3. **`watchRepoForChanges`:**
     - after the watcher starts, run `getIgnoredDirectories()` in the background (through
       `repository.background()`, so it queues behind the first history page at open);
     - pass the result to the working-tree watcher;
     - re-run it (debounced 2 s) when a batch contains a path ending in `.gitignore`, or
       `.git/info/exclude` changes, **or when a batch names a top-level folder that did not exist at the
       last read** (`ls-files --directory` only lists folders that exist, so a `dist/` or `target/` made
       by a build that started after the repository was opened is otherwise never skipped). One read per
       new folder name, not per event.
     Until the first result, nothing is ignored, so the behavior is the same as today.
     The logic is shared in `packages/node/src/ignored-folders.ts` (`IgnoredFolders`), used by both apps.
     Folders deeper than the top level that appear after open are picked up at the next rules change.
  4. **Linux note, in a code comment:** recursive `fs.watch` still registers the ignored folders with
     inotify. This card removes the git processes they trigger, not the inotify watches. Track a
     per-directory watcher as a follow-up only if R0 shows `ENOSPC` fallbacks.
- **Acceptance:**
  - [ ] Core test: parser on a fixture output (folders kept, files dropped, cap applied).
  - [ ] Node test: an event under `dist/` is dropped when `dist/` is in `ignorePaths`; `distribution/x` is not (segment match).
  - [ ] Desktop test: after the ignored list loads, writing `dist/a.js` causes no notification; writing a tracked file does; editing `.gitignore` re-reads the list.
  - [ ] Unit + desktop/VS Code tests: a top-level folder created after open makes one (debounced) re-read and its later writes are skipped; a folder that existed at open, a path of one segment and `.git` make none; the read goes through `background()`.
  - [ ] R0 `build` A/B: writes under `dist/` cause 0 git processes when `dist/` existed at open, and one status per burst until the re-read (about 2 s) when the build creates it.
- **Verify:** `pnpm --filter @gitext/core test -- ignored`; `pnpm --filter @gitext/node test -- native-file-watcher`; `pnpm --filter @gitext/desktop test -- repo-watcher`.
- **Out of scope:** `core.fsmonitor` / untracked cache (README §2 non-goals).
