# Performance review: the whole app, every scenario (2026-11-12)

**Scope:** desktop (Electron main, preload, renderer) and the VS Code extension (host and webview), in
every situation the app lives through, not just "load a page of history":

| Scenario | What it covers |
|---|---|
| A. Cold start | Boot → git discovery → services → window → renderer bundle → first rows |
| B. Idle, and open for a long time | Timers, watchers, background tabs, memory that only grows |
| C. Idle → active | Window focus, wake from sleep, coming back from another app |
| D. Editing files while the app is open | Every editor save, a build, `npm install` |
| E. Large history | Scrolling, moving through commits, refresh with many rows loaded |
| F. VS Code extension | The same scenarios inside VS Code |

**Commit:** `d03a88d` on `main` (Release 1.0.9).

**Follows:** [2026-10-02 graph performance review](2026-10-02-graph-performance-review.md) and
[2026-10-15 history paging review](2026-10-15-history-paging-graph-performance-review.md). Section 1
checks that their fixes are still in the code. It does not review them again. Section 2 onward lists only
new findings.

**Method, and its limits:**

- **Code reading** of every path above, with file and line for each finding.
- **Two measurements on this machine** (Apple M1, macOS 27, Node 24):
  - the cost of spawning git through each binary;
  - a micro-benchmark of the command-log wrapper on a `git log` stream.
- **The app was not profiled this round.** Where a cost is not measured, it is marked
  **estimate**, and section 5 says how to measure it. Do not quote an estimate as a result.

---

## 0. Summary: what to do first

Ranked by gain against effort. "S" is under a day, "M" a few days, "L" a structural change.

| # | Finding | Scenario | Effort | Gain |
|---:|---|---|:-:|---|
| 1 | [B3](#b3-the-command-log-copies-the-whole-stdout-of-every-git-process) The command log copies the whole stdout of every git process, including the long-lived `git log` | B, E | S | Measured: 28 M chars held and one 107 ms main-thread stall at 100k rows |
| 2 | [A1](#a1-on-macos-the-app-runs-git-through-the-xcode-shim) On macOS the app runs git through the Xcode shim `/usr/bin/git` | all | S | Measured: 12.6 → 5.1 ms per git process |
| 3 | [D1](#d1-one-editor-save-starts-about-eleven-git-processes) One editor save starts about 11 git processes | D | S | About 11 → 1 process per save (clean repository) |
| 4 | [B2](#b2-background-repository-tabs-reload-the-active-one) A change in a background tab reloads the active tab | B, D | S | Removes all cross-tab reloads |
| 5 | [C1](#c1-every-window-focus-re-reads-refs-status-and-the-overview) Every window focus re-reads refs, status and the overview | C | S–M | About 12 processes → 0–1 per focus; no re-render when nothing changed |
| 6 | [F1](#f1-showallrepositoriesinsourcecontrol-defaults-to-on) VS Code: `showAllRepositoriesInSourceControl` defaults to on | F | S | VS Code's own Git stops tracking N repos |
| 7 | [F2](#f2-the-status-bar-runs-five-git-calls-about-7-processes-on-every-save) VS Code: the status bar runs 5 git calls (~7 processes) on every save | F | S | ~7 → 1 per save |
| 8 | [E1](#e1-a-selection-change-re-renders-every-visible-row) A selection change re-renders every visible row and its graph | E | M | **Estimate:** ↓ re-renders 2 rows instead of ~50 |
| 9 | [B1](#b1-a-2-second-poll-of-git-per-open-repository-forever) A 2-second poll of `.git` per open repository, forever | B | M | The main process can sleep while idle; external fetches get noticed (B1 also fixes a detection gap) |
| 10 | [E2](#e2-any-ref-change-re-reads-every-loaded-row) Any ref change re-reads every loaded row | B, E | M | At 50k rows: 50k → ~1k rows read per refresh |
| 11 | [A2](#a2-the-first-git-log-starts-only-after-the-renderer-has-mounted) The first `git log` starts only after the renderer has mounted | A | M | **Estimate:** first rows 0.2–0.5 s sooner |
| 12 | [A4](#a4-the-commit-graph-write-competes-with-the-first-page) The commit-graph write competes with the first page and is a full rewrite every day | A, B | S | Less CPU contention when a repository opens; much cheaper daily refresh |
| 13 | [X1](#x1-all-git-work-runs-on-the-electron-main-thread) All git work runs on the Electron main thread | all | L | Input never waits for git, parsing or search indexing |

---

## 1. Status of the earlier reviews

Each item was checked in the current code (`d03a88d`). "In code" means the mechanism is still there
and wired up. The numbers were not measured again.

### 1.1 2026-10-02 graph performance review

| Item | What it fixed | Status | Where it is now |
|---|---|---|---|
| P1 | IPC message deep-copied once per subscriber | ✅ In code | `renderer/services.ts:91` `subscribeRenderer`: one bridge subscription |
| P2 | Working-tree polling walk | ✅ In code | `packages/node/src/native-file-watcher.ts` (`fs.watch` recursive) |
| P3 | A save reloaded the whole history | ✅ In code | `worktree` reason; `useRevisions` and `useRefs` set `ignoreWorktreeChanges` (`packages/react/src/hooks.ts:137,180`) |
| P4 | 5–7 git processes per row while moving through commits | ✅ In code | `app/load-burst.ts`; `commit-info.tsx:87` `delayMs` |
| P5 | `--topo-order` sorting the whole history per page | ✅ In code, moved to core | `core/services/commit-graph.ts` (see A4 for what is still costly) |
| P6 | Full messages in every row | ✅ In code | `previewBodies`, `RevisionService.previewOf` |
| P7 | One SVG element per lane per row | ✅ In code | `graph-cell.tsx:292,300` `getPassThroughSegments` |
| P8 | Spans and highlights recomputed on every status refresh | ✅ In code, superseded by C3 | `IncrementalGraphDecorations` |
| Round 2 | `refsExist`, read limiter (8), `locateRevision`, `getRefsContaining`, `GIT_OPTIONAL_LOCKS=0`, Dashboard HEAD-file read | ✅ All in code | `core/git/module.ts:50,53,204,352`; `main/head-branch.ts` |

### 1.2 2026-10-15 history paging review

| Item | What it fixed | Status |
|---|---|---|
| C1 | One open `git log` per query | ✅ In code: `log-stream.ts`, `StreamedQuery`, `MAX_OPEN_QUERIES = 3` |
| C2 | Incremental layout | ✅ In code: `IncrementalGraphLayout` |
| C3 | Incremental spans, highlights, lane count, row index | ✅ In code, desktop and VS Code |
| C4 | Span clearance check | ✅ In code |
| C5 | Incremental pages end to end | ✅ In code: `toIncrementalPage`, `mergeRevisionPage`, `toIncrementalOptions`, VS Code `toPageBase` |
| C6 | `VirtualGrid` memoized rows and first-row scroll state | ✅ In code. E1 shows what still re-renders every row |
| C7 | Commit-graph written by VS Code too | ✅ In code: `repository-registry.ts:83` |
| VS Code `contain: layout style` | Scroll CPU | ✅ In code: `webview/vscode.css:337` |

### 1.3 "Next steps" the earlier reviews left open

| From | Next step | Status |
|---|---|---|
| 10-15 §10 | Fixed per-page cost (~27 ms), mostly the browse-window re-render | ❌ **Not done.** The `BrowseContextValue` is still a new object on every render (`browse-window.tsx:387`). See E3 |
| 10-15 §10 | First page of a never-opened repository without commit-graph | ❌ Not done (needs a product decision). A2 and A4 reduce it without changing the order |
| 10-15 §10 | Measure inside a real VS Code window | ❌ Not done. F1–F4 make it more urgent |

---

## 2. New findings by scenario

Each finding has the same parts:

- **Where:** file and line.
- **What happens.**
- **Cost:** measured, or marked as an estimate.
- **Fix.**

### A. Cold start (boot → first rows)

#### A1. On macOS the app runs git through the Xcode shim

**Where:** `packages/node/src/git-discovery.ts:58-60`, used for every process by `NodeGitRunner`.

**What happens:**

- Discovery tries `git` on `PATH` first.
- An app started from Finder, the Dock or Spotlight gets launchd's minimal `PATH`
  (`/usr/bin:/bin:/usr/sbin:/sbin`).
- So `git` resolves to `/usr/bin/git`, the `xcode-select` shim. The shim runs `xcrun`, which then
  starts the real git.
- Every git process the app starts pays for that extra step.

**Cost (measured on this machine, 50 runs of `git --version` each):**

| Binary | Time per spawn |
|---|---:|
| `/usr/bin/git` (shim) | 12.6 ms |
| `/Applications/Xcode.app/Contents/Developer/usr/bin/git` (the real one) | 5.1 ms |
| `/opt/homebrew/bin/git` | 5.5 ms |

The app starts 30+ git processes when it opens a repository, about 11 per save (D1) and about 12 per
focus (C1). At +7.5 ms each that adds up to:

- **about 0.25 s** at open;
- **about 75 ms** per save;
- **about 80 ms** per focus.

Part of this is spent on the main thread (the 2026-10-02 review measured ~8 ms per `spawn`).

**Fix:**

1. After discovery, resolve the real binary once and spawn that path from then on. Two ways:
   - Run `git --exec-path` and use `<exec-path>/git`. `libexec/git-core/git` is the same binary,
     so the version stays the same.
   - On darwin, if the result is `/usr/bin/git`, use `xcrun --find git`.
2. Keep `/usr/bin/git` as the fallback.
3. **Windows:** `cmd\git.exe` is also a launcher that starts `mingw64\bin\git.exe`. On Windows,
   starting a process is expensive, so this extra hop costs more. Spawning the inner binary directly
   needs the same `PATH` additions that the launcher makes (`mingw64\bin`, `usr\bin`) for ssh and the
   credential helpers. Measure it there before changing anything.

**Effort:** S.

#### A2. The first `git log` starts only after the renderer has mounted

**Where:**

- `main/index.ts:403-416` opens the last repository before the window exists;
- `main/index.ts:484` creates the window;
- `renderer/App.tsx:85` calls `getCurrentRepoPath`;
- `browse-window.tsx:66-72` mounts the queries.

**What happens:** the start-up is a chain where each step waits for the one before it:

1. `whenReady`
2. `discoverGit` (one spawn)
3. create the services
4. create the window
5. load and evaluate the 660 KB renderer bundle
6. React mounts
7. IPC `getCurrentRepoPath`
8. `BrowseWindow` mounts
9. only then are `getRevisions`, refs, status and the overview requested

Main already knows the repository at step 3, and git sits idle for the whole time the window and
bundle take to load.

**Cost (estimate):** 0.2–0.5 s of git work that could overlap window creation. More on a slow disk
or a cold cache.

**Fix:** right after `openRepository` at start-up, main warms up the reads:

- **History:** it calls `session.revisions.getRevisions(defaultGridFilter)` for the first page. The
  `StreamedQuery` for that `baseKey` keeps the rows. When the renderer asks with the same filter, it
  gets them from the open stream at once (`take` reads nothing new).
- **Refs and status:** the same idea, through a short-lived "warm" cache that the first
  renderer request consumes.
- **Filter:** the default filter must be built by the same core function the renderer uses, so the
  two `baseKey`s match.

**Effort:** M.

#### A3. Start-up evaluates code that is not needed yet

**Where:** `apps/desktop/dist/main/index.mjs` (1.65 MB, minified), and the renderer bundle
`index-*.js` (660 KB, one chunk).

**What happens:**

- **Main bundle:** about 600 KB of its source is `electron-updater` and its dependencies (`js-yaml`,
  `semver`, `builder-util-runtime`, `fs-extra`, `sax`, `lodash.isequal`, `graceful-fs`, `debug`). They
  are imported statically, so all of it is parsed and evaluated before the first window. The updater
  only runs from `maybeCheckWeekly` after the window is shown, or from a menu click.
- **Renderer bundle:** it includes every dialog, settings page and utility page. A plain open shows
  only the Browse window.

**Cost (estimate):** tens of ms on an M1, more on a low-end Windows machine. Measure with
`--cpu-prof` on main and the Performance panel on the renderer.

**Fix:**

- **Main:** use `await import("electron-updater")` inside `UpdateService` the first time it is needed.
  This needs esbuild `splitting: true` with ESM output, or a second entry.
- **Renderer:** `React.lazy` for dialogs, settings and utility pages. The `vite.config.ts` comment
  that says splitting "saves no download time" is right, but splitting still saves parse and compile
  time at start-up.

**Effort:** S (main), M (renderer).

#### A4. The commit-graph write competes with the first page

**Where:**

- `main/index.ts:383`, `vscode/.../repository-registry.ts:83` (when it runs);
- `core/services/commit-graph.ts:42-45` (when it rewrites);
- `core/git/commands/read.ts:285` (the command).

**What happens:**

- `ensureCommitGraph` starts at the same moment as the first page.
- It runs `config --list`, then `rev-parse`, then possibly `commit-graph write --reachable`. That
  write walks every commit. The 2026-10-02 review measured ~1 s at 73k commits; it grows with the
  history.
- Without a graph file, the first `git log --topo-order` walks every commit too, at the same time. The
  two compete for CPU and disk.
- The write is a `read`-kind command, so it holds one of the 8 read slots (`module.ts:50`) for its
  whole run.
- Once the file is older than 24 h, it is **rewritten in full**, not extended.
- It runs once per session. An app left open for weeks never refreshes it, even after fetches that
  add thousands of commits.

**Fix:**

1. Start it after the first page has been delivered, or after a 2–3 s idle delay.
2. When a graph already exists, write incrementally:
   `commit-graph write --reachable --split --size-multiple=4`. This appends only the new commits,
   the same thing `git maintenance` does.
3. Re-check after a `fetch` or `pull` that changed refs, not only on open.
4. Give it its own `kind` (`background`) so it never takes a read slot from the user's work.

**Effort:** S.

### B. Idle, and open for a long time

#### B1. A 2-second poll of `.git` per open repository, forever

**Where:** `apps/desktop/src/main/repo-watcher.ts:16-20,56-77,111`; the same code in
`apps/vscode/src/host/repositories/repo-watcher.ts:117`.

**What happens:**

- Every open session gets a `setInterval` that runs every 2 s and does:
  - 3 `stat` calls;
  - 3 `readdir` calls;
  - 1 `stat` of the index;
  - a sort and join of the ref names.
- It runs for every tab (`main/index.ts:381`) the whole time the app runs, including:
  - when the window is minimized or hidden;
  - when the Mac is idle;
  - when no repository is visible (Dashboard).
- Each tick is cheap. The problem is the 2-second wake-up of the main process: it keeps macOS from
  putting the app in App Nap and shows up in Activity Monitor's energy impact.

**It also misses changes (a correctness gap):** the `readdir` is shallow.

| Change | Why the poll misses it |
|---|---|
| External `git fetch` | Updates `refs/remotes/origin/*`. The listing of `refs/remotes` is just `origin`, so it never changes |
| A branch named `feature/x` that moves | Its file is in a subdirectory |
| `refs/stash` changes | Not watched at all |

These changes appear only after the next focus refresh or a manual Refresh.

**Fix:**

1. Replace the poll with `fs.watch` on the git directory, which is cheap and event-driven:
   - non-recursive on the git dir itself (`HEAD`, `packed-refs`, `index`, `FETCH_HEAD`, `config`);
   - recursive on `refs/` and on `logs/`.
   Keep the poll only as the fallback, as `NativeFileWatcher` already does.
2. If the poll stays, pause it while every window is hidden or minimized, and on `powerMonitor`
   `suspend` and `lock-screen`. On `focus` or `resume`, run one tick immediately; this replaces part
   of C1.
3. Map the paths to reasons:
   - `refs/**`, `packed-refs`, `HEAD`, `logs/HEAD` → `watcher`;
   - `index` → `worktree`;
   - `config` → a new `config` reason (see D1);
   - `refs/stash`, `logs/refs/stash` → `watcher` (stash list).

**Effort:** M.

#### B2. Background repository tabs reload the active one

**Where:**

- `main/index.ts:373` publishes `repoChanged` with `repoId` for every session;
- `packages/react/src/hooks.ts:64-92`: `useRepoQuery` never looks at `repoId`;
- `service-map.ts` `requireSession(services)` always answers for the current session.

**What happens:**

- Repo tab B is in the background, and a build or an editor writes files in it.
- B's watcher raises `repoChanged {repoId: B}`.
- Every `useRepoQuery` in tab A's Browse window reloads: status, repo state, overview (6 processes),
  config entries, and refs and revisions too when the reason is `watcher`. **All of them read
  repository A.**
- Each background tab also keeps everything it holds:
  - its native watcher and its 2-second poll;
  - up to 3 `git log` processes paused on a full pipe;
  - its search index (up to 20,000 documents, plus 256-float vectors once semantic search is used).

**Cost:** while a build runs in any background tab, the active tab repeats D1 (about 11 processes)
every 400 ms or so, on a repository where nothing changed.

**Fix:**

1. **Filter by repository:** `useRepoQuery` ignores events whose `repoId` is not the repository it
   reads. The desktop client knows the current repository path; pass it through `GitExtProvider` or a
   hook parameter.
2. **Park background sessions:** stop their poll (B1), keep only a "dirty" flag from their watcher,
   and refresh once when the tab becomes current again.
3. **Release memory after some idle time** (for example 5 min in the background):
   - close the open `git log` streams (`revisions.dispose()`; they reopen on demand);
   - drop the search index (`search.dispose()`; it is rebuilt lazily).

**Effort:** S (filter), M (parking).

#### B3. The command log copies the whole stdout of every git process

**Where:** `apps/desktop/src/main/command-log.ts:95-113` (`LoggingGitRunner.run`), `:52` (`finish`).
It wraps **every** process (`create-services.ts:47`), whether or not the log window was ever opened.

**What happens:**

- For each stdout chunk, the wrapper decodes it to a string and appends it to `stdout`, with no limit.
- The cap of 20,000 characters (`MAX_OUTPUT_CHARS`) is applied only in `finish`. By then
  `redactUrlsInText` has already run a regular expression over the **whole** output.
- For the long-lived grid `git log` (C1 of the 10-15 review):
  - the string grows with every page loaded;
  - it is kept until the stream closes, which can be hours later;
  - then it is scanned in one blocking call on the main thread.
- Diffs, `cat-file`, blame and search's `git log` of 20,000 commits are copied the same way.
- **A correctness bug:** one `TextDecoder` with `{stream: true}` is shared by stdout and stderr.
  Interleaved chunks can corrupt a multi-byte character split at a chunk boundary.

**Cost (measured):** micro-benchmark of the same decode, append and redact on synthetic `git log`
records of ~300 bytes (`$SCRATCH/bench-log.mjs`, source in Appendix A):

| Rows read through one stream | String held in main | Tee decode, total | Redact at exit (one blocking call) |
|---:|---:|---:|---:|
| 10,000 | 2.8 M chars | 2 ms | 11 ms |
| 50,000 | 14.1 M chars | 4 ms | 54 ms |
| 100,000 | 28.3 M chars | 9 ms | 107 ms |

Real records carry full bodies (`%B`), typically 2–5× larger, so expect 2–5× these numbers.

On top of this, the log holds up to 1,000 entries of up to 2 × 20,000 characters each (stdout and
stderr). That is up to ~80 MB of strings in a long session. It is also repository content held in
memory and shown in the UI. The VS Code host's command log already avoids this: it keeps only the
first line of stderr, never stdout (`apps/vscode/.../command-log.ts:9`).

**Fix:**

1. Stop appending once `MAX_OUTPUT_CHARS` is reached. Count the rest, but do not keep it.
2. Redact only the slice that is kept. Take a few hundred extra characters, so a URL cut at the
   boundary is still redacted, then truncate.
3. Use one `TextDecoder` per stream.
4. Consider keeping stdout only for commands that failed, or only while the command-log window is
   open, as VS Code does.

**Effort:** S. This is the best gain for the effort in this review.

#### B4. The command-log dialog re-downloads the whole log every second

**Where:** `renderer/dialogs/misc-dialogs.tsx:22,30`.

**What happens:** `getCommandLog()` is called with no `afterId` every 1 s. Every call structured-clones
all entries (up to MBs, see B3) across IPC. The utility-window page already asks incrementally.

**Fix:**

- Pass the last id and append (same as `command-log-page.tsx`).
- Stop polling while `document.hidden`.

**Effort:** S.

#### B5. Main keeps full messages for every loaded row

**Where:**

- `core/git/formats.ts:23` (`%B` in `LOG_RECORD_FORMAT`);
- `revision-service.ts:80,98-100` (`StreamedQuery.rows`);
- `revision-service.ts:122` (the `previews` WeakMap).

**What happens:**

- The grid's stream keeps every row read with its full body.
- The preview copy (P6) is also kept, through the WeakMap.
- The renderer gets only previews, and the Commit tab reads the full message on demand
  (`loadFullMessage`). So main holds full bodies that no one asks for.
- Memory grows with how far the user scrolled and is freed only by a ref change or closing the tab.
  Commit messages with long logs or changelogs make it much worse.

**Fix:** include `previewBodies` in the query key, and in a preview query keep only the preview. The
`baseKey` must then differ for preview and full callers. Today dialogs use other filters anyway, so
they already get their own stream.

**Effort:** S–M.

#### B6. The search index only grows, and is built on the main thread

**Where:** `core/services/search-service.ts:320-335` (`addBatch`), `:267` (removal), and
`ScopeIndex.docs` ("ordinals are never reused").

**What happens:**

- **Holes:** a rebase or a deleted branch leaves `undefined` holes in `docs`, and new commits are
  appended. A session open for weeks, with many rebases, keeps growing the array and the BM25
  postings. Nothing compacts them.
- **Blocking build:** the first search tokenizes and indexes up to 20,000 commits, and with semantic
  search embeds 20,000 texts of up to 4,000 characters each. This runs on the Electron main thread,
  in 500-row batches, with no yield inside a batch.

**Cost (estimate):** the build has not been measured. With the hashing embedding of 256 dimensions,
expect hundreds of ms of main-thread time on the first semantic search.

**Fix:**

- Compact (renumber) when holes are more than 25% of `docs`.
- Yield (`setImmediate`) every ~100 documents.
- Better: run search in the utility process of X1.

**Effort:** S (compact and yield).

### C. Idle → active (focus, wake from sleep)

#### C1. Every window focus re-reads refs, status and the overview

**Where:** `browse-window.tsx:371-377` (the `focus` listener), `:280-286` (`refresh`).

**What happens:**

- Every time the window gains focus (Cmd+Tab back, clicking the window, closing a sheet), the
  window refetches revisions, refs, status, repo state and the overview. That is about 12 git
  processes:

  | Query | Git processes |
  |---|---:|
  | Revisions | 1 `rev-parse` |
  | Refs | 1 `for-each-ref`: 150–600 ms with 7,000 refs (10-02 review) |
  | Status | 1 `status` |
  | Repo state | 3 (`cat-file`, `bisect log`, `am --show-current-patch`) |
  | Overview | 6 |

- The watchers (B1 and the native one) already catch everything that changed while the app was in
  the background. So in the common case all of this finds nothing new.
- Each reply is a new object, even when the content is the same:
  - `refs` → `refsByObjectId` → the left panel tree for 7,000 refs and every visible ref label
    re-render;
  - `overview` → `remoteColors` → every visible grid row re-renders (E1).
- **Wake from sleep:** nothing handles `powerMonitor` `resume`, so the watcher burst and the focus
  refresh both fire.

**Fix:**

1. **Skip when nothing changed:** a focus asks main to run the cheap `.git` metadata check at once
   (B1). Main raises `repoChanged` only if something differs. No unconditional refetch.
2. **Keep the same object when the data is the same:** in `useRepoQuery`, keep the previous `data`
   when the new data is deeply equal. `isSameData` already exists in `revision-service.ts:354`; move
   it to core `features/` and share it. A cheaper option: main hashes the reply and answers
   "unchanged".
3. **Throttle:** at most one focus refresh every ~5 s.
4. **Wake from sleep:** on `resume`, run one refresh, the same way as focus.

**Effort:** S–M.

### D. Editing files while the app is open

#### D1. One editor save starts about eleven git processes

**Where:**

- `browse-window.tsx:70-72`: status, repo state, overview;
- `revision-grid.tsx:118`: `getConfigEntries`;
- `commit-dialog.tsx:81-83`, when that dialog is open;
- `repository-info-service.ts:48-57`: the overview is 6 processes.

**What happens:**

- A `worktree` event (any saved file, debounced 400 ms) reloads every `useRepoQuery` that did not opt
  out.
- Only revisions and refs opted out. The following still reload on every save:

  | Query | Git processes |
  |---|---:|
  | Status | 1 |
  | Repo state (`cat-file`, `bisect log`, `am --show-current-patch`) | 3 |
  | Overview: current branch, tracking, remotes, stashes, submodules, worktrees | 6 |
  | `config --list` (for the "highlight my commits" email) | 1 |

  That is 11 processes, plus more while the commit dialog is open.
- Most of these answers cannot change on a working-tree save. Each new answer also re-renders every
  visible grid row (E1).

**Cost:**

- About 11 spawns per save, each ~8 ms on the main thread (10-02 review), so about 90 ms.
- Plus A1's +7.5 ms each on a Finder-launched Mac.

**Fix:**

- Status and repo state keep reloading on `worktree`.
- The overview, config entries and the commit dialog's overview and config set
  `ignoreWorktreeChanges`.
- For that to be safe, B1 must report the things they depend on:
  - `refs/stash` → `watcher` (stash list);
  - `.git/config` → a new `config` reason (remotes, `user.email`);
  - `.gitmodules` → keep `worktree`, or give submodules their own query.

**Effort:** S.

#### D2. The watcher reports build output and ignored files

**Where:** `packages/node/src/native-file-watcher.ts:48`. It ignores only `.git` and `node_modules`.

**What happens:**

- A build writes thousands of files under folders such as `dist/`, `build/`, `target/`, `.next/`,
  `DerivedData/`, `Pods/`, `.gradle/` or `.venv/`. All of them are git-ignored.
- Each pause in the build longer than 400 ms triggers D1 (about 11 processes and a status of the whole
  tree), and the result is the same status as before.
- **On Linux,** Node's recursive `fs.watch` adds an inotify watch for every directory, including
  `node_modules`. Filtering events in JS does not prevent that. A large repository can hit
  `fs.inotify.max_user_watches`, and then the watcher falls back to polling.
- **On macOS,** FSEvents delivers every `node_modules` event to the main process, which then splits
  and filters each path in JS. That is busy work during `npm install`.

**Fix:**

1. At open, read git's ignored directories once: `git status --ignored=matching --porcelain=2 -z`,
   keeping directory entries only, or `git ls-files -o -i --exclude-standard --directory`.
   Add their top-level names to `WatchOptions.ignore`. Refresh the list when `.gitignore` changes.
2. When a batch contains only paths under ignored folders, skip it.
3. On Linux, watch per directory without the ignored directories, or rely on git's
   `core.fsmonitor`.
4. Optional, behind a setting: run status with `-c core.untrackedCache=true -c core.fsmonitor=true`.
   This makes status 5–10× faster on large trees (git's numbers), but it starts a git daemon per
   repository, so it is a product decision.

**Effort:** M.

### E. Large history: scrolling, moving through commits, refresh

#### E1. A selection change re-renders every visible row

**Where:**

- `revision-grid.tsx:286-322`: `renderCell` and its dependency list;
- `graph-cell.tsx:216`: `GraphCell` is not memoized.

**What happens:**

- `renderCell` depends on `selectedIndexes`, `rows`, `remoteColors`, `tracking`, `graphScroll` and
  more. `VirtualRow` is memoized on `renderCell`, so a new `renderCell` re-renders every visible row.
- That happens on each of these:

  | Change | How often |
  |---|---|
  | Selection | Every ↑ or ↓, every click |
  | Status refresh | Every save: `rows` is rebuilt for the pseudo rows |
  | Overview refresh | Every save and focus |
  | Config refresh | Every save |
  | Horizontal graph scroll | Every step |

- Each re-render covers all visible rows (~40, plus 2 × 8 overscan), each with 5 cells. That
  includes building every row's graph SVG paths again (`GraphCell` → `renderSegments`, bridges, spans).
- The 2026-10-02 review measured 30 × ArrowDown at 1.0 s, about 33 ms per step. Most of that is this
  re-render, plus the details load.

**Fix:**

1. **Selection:** `VirtualRow` already receives `isSelected`. Pass it to `renderCell` as a third
   argument and remove `selectedIndexes` from `renderCell`'s dependencies.
2. **Graph cell:** wrap `GraphCell` in `memo`. Its props are row data (stable objects since C2 and C3)
   and a few numbers.
3. **Pseudo rows:** keep the identity of `rows` for the commit rows. Pass the pseudo rows (worktree,
   index) as a separate small input, so a status change re-renders only those 1–2 rows.
4. **Overview:** take `remoteColors` and `tracking` out of `renderCell`'s dependencies. Pass them
   through a context or ref that ref labels read, or make them stable with C1's deep-equality step.

**Expected gain (estimate):** ↑/↓ re-renders 2 rows instead of ~56; a save re-renders 0–2 rows.

**Effort:** M.

#### E2. Any ref change re-reads every loaded row

**Where:**

- `revision-service.ts:138-144`: every non-`worktree` event closes all streams;
- `browse-window.tsx:59`: `limit` is never reduced.

**What happens:**

- The user has scrolled to 50,000 rows. Then a commit, checkout or fetch happens, either in the app or
  from a terminal through the watcher.
- The grid asks for `maxCount = 50,000` again, from a new `git log`:
  1. git outputs 50k records;
  2. main parses them all;
  3. main lays them out again (in full when HEAD moved);
  4. `isSameData` deep-compares up to 50k rows against the base page.
- An app left open for a long time and scrolled deep pays this on every external commit or fetch.

**Fix:**

- After a history-changing event, read back only what the viewport needs:
  `limit = max(PAGE_SIZE, roundUp(firstVisibleRow + visibleRows + PAGE_SIZE))`.
- Grow again on scroll, as usual.
- The selection and the HEAD jump already reload as far as they need (`locateRevision`).

**Effort:** M.

#### E3. The browse window's context is a new object on every render (left open by the 10-15 review)

**Where:** `browse-window.tsx:387` (`const context: BrowseContextValue = {...}`).

**What happens:**

- Every state change in `BrowseWindow` gives every `useBrowse()` consumer a new context. That
  includes a hover, a loading flag and a toast.
- The consumers are the grid, the left panel, the commit info, the toolbars and the diff tab. All of
  them re-render.
- `handleVisibleRange` (`revision-grid.tsx:182`) depends on `browse`, so it changes on every render
  too.

**Fix:**

- Wrap the context in `useMemo`.
- Better: split it into a stable "commands" context (callbacks read through refs) and data contexts
  (rows and selection; refs; status), so a status change does not re-render the toolbar or the
  left panel.

**Effort:** M.

#### E4. Smaller items on the history path

| Item | Where | What | Fix |
|---|---|---|---|
| `rev-parse HEAD` per page | `revision-service.ts:164,334` | One more git process for every "load more" and every refresh | Cache it until the next non-`worktree` event |
| Avatar failures not remembered | `avatar.tsx:66-67` | The "this candidate failed" state lives in the component. A row scrolled out and back requests GitHub again: 420 px identicon downloaded, then rejected. Then it requests Gravatar (404). Offline, every remount retries. The URL and its MD5 are also recomputed on every render | A module-level cache `email → url \| "none"` |
| Interactive reads wait behind background reads | `module.ts:56-82` (FIFO `ReadSlots`) | Opening the details of the selected commit waits behind a slow `status` or a commit-graph write | Two priorities: the user's own selection jumps the queue |
| Diff viewer not virtualized | `file-viewer.tsx:378` | Up to 5,000 lines of DOM with intra-line highlights | Use `VirtualGrid` for diff lines |
| Decoding copies the bytes | `iconv-text-codec.ts:9`, `execution.ts:11-26` | `Buffer.from(Uint8Array)` copies once more after the chunks are concatenated | UTF-8 fast path: `Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength)`, or `TextDecoder` |

### F. VS Code extension

#### F1. `showAllRepositoriesInSourceControl` defaults to on

**Where:**

- `apps/vscode/package.json:1220` (default `true`);
- `extension-host.ts:355-361` (`openInSourceControl([...found, ...manual])`).

**What happens:**

- Release 1.0.9 opens every repository GitExt finds in VS Code's built-in Git.
- That extension then watches each of them and runs `git status` on each, at start-up and after
  changes.
- In a workspace that is a "projects" folder with dozens of repositories, VS Code itself becomes
  slow. Users will blame GitExt.

**Fix:**

- Default it to `false`, or open at most ~10 and show a notice for the rest.
- Never re-open repositories on every `discover()`.

**Effort:** S.

#### F2. The status bar runs five git calls (about 7 processes) on every save

**Where:** `extension-host.ts:174-179` (every `onDidChangeRepo`, `worktree` included, calls
`scheduleState`), and `browse-state.ts:50-56`.

**What happens:**

- On every change it runs: current branch, tracking (`for-each-ref`), state (`cat-file`), status and
  `stash list`.
- It does this whether or not the GitExt panel is open. VS Code's own Git runs status at the same
  moment.

**Fix:**

- On `worktree`, refresh only the status and reuse the rest.
- On history changes, refresh everything.
- Consider the built-in Git API (`vscode.git` → `repository.state`) for the branch, ahead/behind and
  counts when it is available.

**Effort:** S.

#### F3. A second recursive watcher and a 2 s poll in the extension host

**Where:** `vscode/.../repo-watcher.ts:117,154`.

**What happens:**

- VS Code already runs a file watcher out of process, which respects `files.watcherExclude`.
- GitExt adds its own recursive `fs.watch` and the 2 s poll (B1) inside the extension host. The
  extension host is shared by every extension.

**Fix:**

- Use `vscode.workspace.createFileSystemWatcher(new RelativePattern(repoUri, "**/*"))` for the
  working tree.
- Use a `RelativePattern` on the git directory for `HEAD`, `refs/**`, `packed-refs`, `index` and
  `config`.
- Or subscribe to the built-in Git API's `onDidChange`.

**Effort:** M.

#### F4. The hidden webview keeps reloading

**Where:** `browse-panel.ts:70` (`retainContextWhenHidden: true`), `:91-93`. Events are forwarded
whether or not the panel is visible.

**What happens:** with the panel in a background tab, every `repoChanged` still reaches the webview.
The webview then asks the host for revisions and the other data, which starts git processes and
React work for a panel no one sees.

**Fix:**

- While `!panel.visible`, hold back events and set a dirty flag.
- On `onDidChangeViewState` → visible, send one `repoChanged`.

**Effort:** S.

### X. Across the whole app

#### X1. All git work runs on the Electron main thread

**What happens:** the Electron main process also routes every keyboard and mouse event. Today it also
does all of this:

- spawns every git process (~8 ms of main-thread time each, 10-02 review);
- parses every log, diff and status;
- lays out the graph;
- compares incremental pages;
- builds the search index (B6);
- runs the command-log redaction (B3).

Each finding above is a symptom of this.

**Fix:**

- Host core, meaning `WorkspaceService` and the runner, in an Electron `utilityProcess`.
- Connect it to the renderer with a `MessagePort`, so replies do not pass through main.
- Main keeps the windows, menus and OS integration.
- The protocol layer (`serveServices` over a `Transport`) already makes this a transport swap, not a
  rewrite.

**Effort:** L. Do it after the S items. It removes a whole class of input lag.

---

## 3. Behavior changes these fixes would cause

| Fix | Visible change |
|---|---|
| D1 (overview, config ignore `worktree`) | None, if B1 reports `refs/stash` and `config`. Without that, an external `git stash` or `git remote add` shows up only on focus or Refresh |
| C1 (focus only when something changed) | None in the common case. A change the watchers missed (for example on a network drive) needs Refresh |
| E2 (reload only the viewport after a ref change) | Rows far below the viewport are dropped and reloaded when scrolled to |
| A4 (`--split` commit-graph) | git writes `commit-graphs/commit-graph-chain` instead of a single file (the `git maintenance` layout) |
| F1 (default off) | Repositories appear in Source Control only when VS Code's Git finds them itself, or the user turns the setting on |
| B3 (no stdout for successful commands) | The command-log window shows output only for failed commands |

---

## 4. Measured, and left as it is

| Item | Finding | Why it was left |
|---|---|---|
| Read limiter (8) | `git log` streams correctly bypass it (`module.ts:309-313`) | Correct |
| `GitLogStream` backpressure | Bounded by the pipe and the Node stream high-water mark | Correct |
| `useRepoQuery` coalescing (250 ms) and the watcher debounce (400 ms trailing) | A continuous burst is held until it stops | Correct: saves work during builds |
| `RevisionService.latestSignal` | Never cancels anything over IPC (the signal is always `undefined`, `service-map.ts:522`) | Harmless: the renderer keeps only its newest answer. Worth deleting or documenting |

---

## 5. How to measure the estimates

Use the harness of the 10-15 review (its Appendix A). Add these:

| Finding | Measure |
|---|---|
| A1 | Launch the packaged app from Finder. Log `discovered.path` and count the git processes in the command log over one open plus 10 saves. Compare with the resolved binary |
| A2, A3 | `ELECTRON_RUN_AS_NODE= electron --cpu-prof dist/main/index.mjs`, plus the renderer Performance panel. Time from process start to the first grid row (`performance.mark` in `RevisionGrid`'s first non-empty render) |
| B1 | `powermetrics --samplers tasks -i 5000` with the app idle, with and without the poll |
| B2, D1, C1 | Count `CommandLog` entries per event: 1 save, 1 focus, 1 save in a background tab |
| E1 | React Profiler: commits and rendered components per ↓ press, at 6× CPU throttle |
| E2 | L5 harness: scroll to 50k, make one external commit, time until the grid settles |
| B6 | `performance.now()` around the first `search()` with semantic search on, on a 20k-commit repository |
| F1–F4 | Extension host CPU profile ("Developer: Show Running Extensions" → profile) in a 30-repository folder, idle and while saving |

---

## Appendix A — `bench-log.mjs` (B3)

```js
// Simulates LoggingGitRunner on a git log stream: per-64KB-chunk decode + string append, then redact + truncate at exit
const rec = "a".repeat(40)+"\n"+"b".repeat(40)+"\n"+"c".repeat(40)+"\n1700000000\n1700000000\nJane Doe\njane@example.com\nJane Doe\njane@example.com\nfix: something in https://github.com/org/repo/pull/123\n\nBody line one\nBody line two\n\0";
const chunk = new TextEncoder().encode(rec.repeat(Math.ceil(65536/rec.length)));
for (const rows of [10000, 50000, 100000]) {
  const chunks = Math.ceil(rows*rec.length/chunk.length);
  const dec = new TextDecoder(); let s = "";
  const t0 = performance.now();
  for (let i=0;i<chunks;i++) s += dec.decode(chunk,{stream:true});
  const t1 = performance.now();
  const red = s.replace(/\b([a-z][a-z0-9+.-]*:\/\/)[^\s/@]+@/gi, "$1***@");
  const t2 = performance.now();
  console.log(`${rows} rows: ${(s.length/1e6).toFixed(1)}M chars held; tee decode ${(t1-t0).toFixed(0)} ms; redact at exit ${(t2-t1).toFixed(0)} ms (one blocking call)`);
}
```

A1 was measured with a shell loop that runs `<binary> --version` 50 times per binary and divides the
wall time by 50.
