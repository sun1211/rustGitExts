# Whole-app performance plan: results (2026-11-12)

**What this is.** The result of plan 4 ([`docs/plan/04-performance`](../plan/04-performance/README.md)) against the
[2026-11-12 review](2026-11-12-whole-app-performance-review.md): the app before any card and the finished app, measured
back to back with the R0 harness. The raw baseline is [`baseline.md`](../plan/04-performance/baseline.md).

**Machine.** machine: Apple M1 · macOS 27.2.1 · node v24.16.0 · git version 2.47.1 · electron 33.4.11  
which git: /opt/homebrew/bin/git

**Method, and its limits.**

- **Same machine, same minute.** The pristine build (a copy of `dist` taken before the first card) and the finished build were
  run alternately, three runs each, on an idle machine; every number is the median. The VS Code numbers come from the same
  harness run on the pristine sources before the first card and on the finished sources.
- **What was not measured.** Real Finder launch (reproduced by launchd's PATH), Windows and Linux (the Windows direct-binary
  path stays off by default until measured there), a real VS Code window's extension host (the host harness stands in), and CPU
  profiles (the card for the main bundle and the renderer bundle used a one-off instrumented start instead).
- **Event-loop lag** is Node's `monitorEventLoopDelay` at a 10 ms resolution: an idle process reads about 15 ms, so subtract
  about 10 ms; only differences between builds mean something. The sampler's 5 s window leaves scenarios shorter than that without
  a figure.
- **The unit and end-to-end suites** are the proof that behaviour did not change (section 6); the numbers below are only about cost.

---

## 1. Results against the plan's targets

| Scenario | Metric | Before | Target | Achieved | |
|---|---|---:|---:|---:|:-:|
| A. Cold start | Process start → first grid row, perf-20k | 508 ms | −30% | 469 ms (-8%) | missed |
| A. Cold start | Same, 100,000 commits and no commit-graph | 941 ms | −30% | 745 ms (-21%) | missed |
| A. Cold start | git processes during open | 22 | ≤ 20 | 23 | missed |
| A. macOS | Mean spawn time of `git --version` through the launchd-PATH `git` | 9.9 ms (Xcode shim) | ≤ 6 ms | 3.5 ms (the real binary) | met |
| B. Idle 10 min | Main-process timer wake-ups | 290 | 0 | 0 | met |
| B. Background tab | git processes in the active tab caused by it | 65 (5 writes) | 0 | 0 | met |
| B. Command log | Output held per entry | whole stdout (28 M chars at 100k rows) | ≤ 20 k chars | at most 20,512 while running, 20,022 stored | met |
| C. Window focus, nothing changed | git processes | 14 | ≤ 1 | 0.4 per focus: one `git status` per 5 s throttle window (2 for five focuses) | met |
| C. Same | Grid rows re-rendered | 46 | 0 | none from focus; 23 once a minute from the relative-date clock (see 2.3) | met (see note) |
| D. One editor save | git processes | 13 | 1 | 1 | met |
| D. Same | Grid rows re-rendered | 46 | ≤ 2 | 0 for every save after the first; the first one adds the "Uncommitted changes" row and shifts the rows once (see 2.3) | met (see note) |
| E. ↓ pressed once | Rows re-rendered | 27.2 | ≤ 2 | 2.6 | close |
| E. 20k rows loaded, viewport at the top, one external commit | Reply bytes of `getRevisions` | 13,626,390 | ≤ viewport + 1 page | 1,369,361 (−90%); commit → settled 2,809 → 845 ms (−70%) | met |
| F. VS Code, one save, panel closed | git processes from GitExt | 7 | 1 | 1 (10 `status` for 10 saves) | met |
| F. VS Code, 30-repository folder | Repositories opened in Source Control, default | 30 | 0 | 0 | met |

**The misses, and why.**

- **First grid row −30% (achieved −8%, −21% for the 100k repository).** Reading the first page now starts about 180 ms before the
  renderer mounts, but the first row is drawn only after the renderer has mounted and asked: about 390 ms of the ~470 ms are
  window creation, the renderer bundle and React's mount, which no card in this plan shortens (the bundle itself loads and
  evaluates in about 95 ms, card R4-04; the main bundle in about 25 ms, card R4-03). Getting to −30% means starting the window
  earlier or painting rows from main's data before React mounts: a different change.
- **git processes during open ≤ 20 (22 before, 23 after).** Direct-binary resolution and the warm-up change *when* the
  processes run, not how many. The count went up by one: the ignored-folder list (`ls-files`, R2-07) runs once per open, now at background priority so it queues behind the first history page. The
  commit-graph check's two (`config`, `rev-parse`) land near the end of the 2 s the scenario watches. The rest are features of
  the open: the overview (6), the status, the repository state, the commit details of the first selection.
- **↓ re-renders 2.6 rows against ≤ 2.** Two rows flip their selection; the 0.6 is a row entering the window as the grid scrolls.

## 2. What changed, scenario by scenario

### 2.1 perf-20k

**Cold start (`open`: launch with `startWithRecent`, stop 2 s after the first grid row)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Process start → first grid row (ms) | 508.1 | 468.6 | -8% |
| Process start → app mounted (ms) | 391.7 | 409.3 | +4% |
| First `git log` start relative to the renderer mounting (ms, negative = before) | 22.9 | -180.8 | -888% |
| git processes up to 2 s after the first row | 22 | 23 | +5% |
| git processes over the run | 22 | 23 | +5% |
| Mean `rev-parse` (ms, under start-up load) | 31.9 | 15.1 | -53% |
| Renders: graph cells | 93 | 30 | -68% |
| IPC bytes | 698,142 | 698,142 | +0% |

**Idle (`idle`: 60 s with one repository open, nothing happening)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Interval-timer ticks in main over 60 s | 29 | 0 | -100% |
| …per 10 minutes | 290 | 0 | -100% |
| git processes | 0 | 0 |  |
| Event-loop lag p99 (ms, includes the 10 ms sampling floor) | 15.4 | 15.4 | -0% |
| Event-loop lag max (ms) | 34.9 | 32.2 | -8% |

**One editor save (`save`: one tracked file written ten times, one second apart)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| git processes in total (10 saves) | 130 | 10 | -92% |
| git processes per save | 13.0 | 1.0 | -92% |
| Graph cells rendered per save | 46.0 | 2.3 | -95% |
| Message cells rendered per save | — | 2.2 |  |
| Grid rows (renderCell calls) per save | 46.0 | 2.3 | -95% |
| IPC bytes | 50,360 | 13,750 | -73% |

**A build (`build`: 2,000 files written under the ignored `dist/` in ten bursts)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| git processes in total | 130 | 4 | -97% |
| git processes per burst | 13.0 | 0.4 | -97% |
| IPC bytes | 47,250 | 3,192 | -93% |
| Event-loop lag max (ms) | 30.1 | 15.6 | -48% |

**Window focus (`focus`: blur and focus five times with nothing changed)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| git processes in total | 70 | 2 | -97% |
| git processes per focus | 14.0 | 0.4 | -97% |
| Grid rows (renderCell calls) per focus | 46.0 | 4.6 | -90% |
| IPC bytes | 14,485 | 2,138 | -85% |

**A background tab (`bg-tab`: files written in repository A while B is the active tab)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| git processes in the ACTIVE repository | 65 | 0 | -100% |
| git processes in the background repository | 0 | 0 |  |
| IPC bytes | 24,330 | 0 | -100% |

**Moving through commits (`arrow`: ↓ pressed 30 times, 100 ms apart)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Graph cells rendered per press | 27.2 | 2.6 | -90% |
| Message cells rendered per press | — | 0.6 |  |
| Grid rows (renderCell calls) per press | 27.2 | 2.6 | -90% |

**Deep history, viewport at the END (`deep-refresh`: 20,000 rows loaded, one external commit)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Commit → grid settled (ms) | 2,818.9 | 1,336.8 | -53% |
| Reply bytes of `getRevisions` over the run | 13,626,391 | 13,626,391 | +0% |
| Graph cells rendered | 147 | 54 | -63% |

**Memory (`cmdlog`: 20,000 rows read through one stream; main heap after a forced collection)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Main heap (MB) | 34.4 | 30.0 | -13% |
| git processes over the run | 42 | 24 | -43% |
| `rev-parse` processes | 23 | 4 | -83% |


### 2.2 refs-7k (7,000 refs, 17,000 tracked files)

**Cold start (`open`: launch with `startWithRecent`, stop 2 s after the first grid row)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Process start → first grid row (ms) | 499.4 | 464.4 | -7% |
| Process start → app mounted (ms) | 380.9 | 410.1 | +8% |
| First `git log` start relative to the renderer mounting (ms, negative = before) | 21.8 | -183.3 | -940% |
| git processes up to 2 s after the first row | 22 | 23 | +5% |
| git processes over the run | 22 | 23 | +5% |
| Mean `rev-parse` (ms, under start-up load) | 31.8 | 28.1 | -12% |
| Renders: graph cells | 116 | 47 | -59% |
| IPC bytes | 2,012,253 | 2,012,253 | +0% |

**Idle (`idle`: 60 s with one repository open, nothing happening)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Interval-timer ticks in main over 60 s | 29 | 0 | -100% |
| …per 10 minutes | 290 | 0 | -100% |
| git processes | 0 | 0 |  |
| Event-loop lag p99 (ms, includes the 10 ms sampling floor) | 15.4 | 15.4 | +0% |
| Event-loop lag max (ms) | 32.9 | 37.4 | +14% |

**One editor save (`save`: one tracked file written ten times, one second apart)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| git processes in total (10 saves) | 130 | 10 | -92% |
| git processes per save | 13.0 | 1.0 | -92% |
| Graph cells rendered per save | 46.0 | 2.3 | -95% |
| Message cells rendered per save | — | 2.2 |  |
| Grid rows (renderCell calls) per save | 46.0 | 2.3 | -95% |
| IPC bytes | 48,350 | 13,740 | -72% |

**A build (`build`: 2,000 files written under the ignored `dist/` in ten bursts)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| git processes in total | 130 | 0 | -100% |
| git processes per burst | 13.0 | 0.0 | -100% |
| IPC bytes | 45,240 | 0 | -100% |
| Event-loop lag max (ms) | 36.0 | 16.0 | -56% |

**Window focus (`focus`: blur and focus five times with nothing changed)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| git processes in total | 70 | 2 | -97% |
| git processes per focus | 14.0 | 0.4 | -97% |
| Grid rows (renderCell calls) per focus | 46.0 | — |  |
| IPC bytes | 6,620,135 | 2,136 | -100% |

**A background tab (`bg-tab`: files written in repository A while B is the active tab)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| git processes in the ACTIVE repository | 65 | 0 | -100% |
| git processes in the background repository | 0 | 0 |  |
| IPC bytes | 23,320 | 0 | -100% |

**Moving through commits (`arrow`: ↓ pressed 30 times, 100 ms apart)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Graph cells rendered per press | 27.2 | 2.6 | -90% |
| Message cells rendered per press | — | 0.6 |  |
| Grid rows (renderCell calls) per press | 27.2 | 2.6 | -90% |

**Deep history, viewport at the END (`deep-refresh`: 20,000 rows loaded, one external commit)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Commit → grid settled (ms) | 1,393.1 | 1,164.5 | -16% |
| Reply bytes of `getRevisions` over the run | 1,349,788 | 1,349,788 | +0% |
| Graph cells rendered | 111 | 45 | -59% |

**Memory (`cmdlog`: 20,000 rows read through one stream; main heap after a forced collection)**

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Main heap (MB) | 10.1 | 9.2 | -8% |
| git processes over the run | 25 | 24 | -4% |
| `rev-parse` processes | 6 | 4 | -33% |


### 2.3 Reading the render numbers

- **A save.** The first save of a clean repository adds the "Uncommitted changes" row at the top, which moves every visible row down
  by one; each visible row therefore draws once (23 rows, hence 23 graph cells and 22 message cells over the ten saves). Every later
  save draws none: `e2e/render-counts` pins it (0 message cells, at most the pseudo rows' graph cells).
- **A focus.** The 23 row renders in the focus window are the once-a-minute clock that keeps "11 minutes ago" current
  (card R3-02), not the focus itself: focus runs one `git status` (none when throttled) and sends about 2 KB over IPC (it was 14 processes and 14,485 bytes).
- **↓.** 2.6 graph cells per press, from 27.2 (the review estimated about 56 rows; the scenario's window draws about 23).

### 2.4 Cold start

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Process start → first grid row (ms), perf-20k | 508.1 | 468.6 | -8% |
| Same, refs-7k | 499.4 | 464.4 | -7% |
| Same, nocg-100k | 940.5 | 744.8 | -21% |
| First `git log` relative to the renderer mounting (ms) | 22.9 | -180.8 | -888% |
| Commit-graph write relative to the first grid row, nocg-100k (ms) | -609.2 | 2,010.4 | -430% |
| Mean `rev-parse` from a launchd PATH (ms) | 33.5 | 16.9 | -50% |

The commit-graph write on a repository that has none used to start about 600 ms **before** the first row, competing with it; it now starts
about 2 s **after** (the table's signs: negative = before). The launchd-PATH run resolves to Xcode's own `git` instead of the
shim (spawn 9.9 → 3.5 ms measured over 150 spawns each).

### 2.5 Deep history, viewport at the top

| Metric | Before | After | Change |
|---|---:|---:|---:|
| Commit → grid settled (ms) | 2,809.5 | 844.8 | -70% |
| Reply bytes of `getRevisions` | 13,626,390 | 1,369,361 | -90% |

With the viewport at the END of 20,000 loaded rows the old and new builds read the same rows (the viewport needs them all): the saving is
for the common case of looking at the top of a deep history. That is decision D3.

### 2.6 VS Code host

| Metric | Before | After | Change |
|---|---:|---:|---:|
| git processes per save, panel closed | 7.0 | 1.2 | -83% |
| git processes per save, panel hidden | 10.0 | 1.2 | -88% |
| Webview requests while the panel is hidden (10 saves) | 10 | 0 | -100% |
| Repositories opened in Source Control, default settings | 30 | 0 | -100% |
| Same with the setting on, 30 repositories | 30 | 10 | -67% |
| Interval-timer ticks in 60 s idle | 30 | 0 | -100% |
| Recursive `fs.watch` handles on the working tree | — | 0 |  |

The 1.2 git processes per save in the closed-panel run are 10 `status` plus the two processes of the background commit-graph check
that fall in the window. Two recursive handles remain, on the git dir's small `refs/` and `logs/refs/` trees. The baseline did not split
working tree from git dir: its one recursive handle was the working tree.

---

## 3. Main-thread time that is left (input for decision D7)

The probe's event-loop lag has a floor: a process doing nothing reads about 15.4 at p99 (idle row above), so the p99 of every other
scenario (15.3–15.8) is **indistinguishable from an idle process**, before and after. The maxima are what moved:

| Scenario (perf-20k) | Maximum, before | Maximum, after |
|---|---:|---:|
| save | 27.6 ms | 15.8 ms |
| build | 30.1 ms | 15.6 ms |
| focus | 27.5 ms | 15.6 ms |
| background tab | 31.9 ms | 15.5 ms |
| idle | 34.9 ms | 32.2 ms |
| 20,000 rows loaded through one stream | 87.9 ms | 86.2 ms |

With the floor (about 15 ms) taken off, save, build, focus and the background tab stay within 5 ms of an idle process (they were up to
17 ms above it). Two figures did not move: **idle** shows a 32–37 ms maximum in both builds (a start-up or collector pause inside the
window; its source was not investigated), and **loading a very deep history** blocks main for about 70 ms during the run that loads 20,000 rows, the
cost of serializing a multi-megabyte reply across IPC (13.6 MB for 20,000 rows).

R6's gate was a p99 of at most 5 ms and a maximum of at most 30 ms in every scenario. With this sampler's floor the gate cannot be read off
exactly, but taking the floor off nothing exceeds 30 ms except the deep-history load. **ADR 0020 therefore recommends not starting R6**:
moving core to a utility process would cost a rewrite of `main/index.ts` (menus, Dock, theme and window title read settings, hotkeys and
history synchronously today) for a stall that smaller pages would address more cheaply. The decision is the owner's.

## 4. What changed, per card

| Card | What changed |
|---|---|
| R0-01 | Desktop perf probe (off unless `GITEXT_PERF_LOG`), renderer marks and render counts, fixture generator, scenario runner, summary and compare. |
| R0-02 | `baseline.md`, measured back to back with the finished build. |
| R0-03 | VS Code host harness; the `vscode` test fake grew `extensions`, window state, watchers and panel visibility (which also fixed 25 `extension.test.ts` failures that already failed on `main`). |
| R1-01 | The command log keeps at most 20,512 characters per stream while a process runs, one decoder per stream. |
| R1-02 | Both command-log views poll for what changed since a revision, and not at all while hidden. |
| R1-03 | The real git binary is spawned instead of a launcher, accepted only when its version and exec-path match. |
| R1-04 | `repoChanged` for another repository does not reload the visible tab. |
| R1-05 | VS Code mirrors repositories into Source Control only on request, at most 10, never twice. |
| R1-06 | VS Code's status bar re-reads only what a save can change. |
| R1-07 | A hidden Browse panel holds events back and gets one merged event when shown. |
| R2-01 | A `config` reason; queries declare what they depend on. |
| R2-02, R2-03 | Event-driven `.git` watching with reasons, in both apps; wake from sleep and window visibility handled; no 2 s timer. |
| R2-04 | Overview, config and repository-state queries skip saves (the state while a merge or rebase is in progress still follows them). |
| R2-05 | Focus asks main to look instead of reloading everything: the git dir by a few `stat`s, the working tree by one `git status`, throttled to once per 5 s (a first version skipped the working tree: a file the OS watcher missed then showed only on Refresh). |
| R2-06 | A reload that returns equal data keeps the previous object. |
| R2-07 | The working-tree watcher ignores git-ignored folders. The list is read again when a build creates a new top-level folder after the repository was opened (`ls-files` lists only folders that exist), and it is read at background priority. |
| R3-01, R3-02 | A graph cell and the text cells render only when their row's content changed; selection no longer re-renders the grid. |
| R3-03 | The browse context is split into commands, rows and repo; the heavy consumers are memoized. |
| R3-04 | After a history change only the viewport plus a page and the selection are read back. |
| R3-05 | One `rev-parse` per change; a preview query keeps only previews. |
| R3-06 | Avatars remember what failed and what resolved. |
| R3-07 | (Found by the full e2e run, not in the original 38.) The jump to a new HEAD no longer takes a row the user picked after the new HEAD arrived. |
| R4-01 | The commit-graph check runs after the first page, writes split graphs, and runs again after history changes. |
| R4-02 | Main reads the grid's first page while the window loads. |
| R4-03, R4-04 | Measured, no change (numbers in the handoffs). |
| R5-01 | Background tabs are parked: watcher paused at once, git logs and search index released after 5 minutes. |
| R5-02 | The search index is compacted when a quarter of its ordinals are holes and builds in slices of 100. |
| R5-03 | Background git reads queue behind the user's, two at a time. |
| R5-04 | UTF-8 decodes through a view: 21 MB in 12 ms instead of 33 ms. |
| R5-05 | `content-visibility: auto` on the lines of a diff over 800 lines: a 5,000-line diff shows in about 205 ms instead of 300 ms. A small diff is drawn whole (a first version applied it to every diff and an e2e test then read an empty line). |
| R5-06 | VS Code watches a workspace-folder repository through VS Code's own watcher. |
| R6 | Not started (D7). |

## 5. Behaviour changes (README section 6)

| Change | What the user sees |
|---|---|
| D1 | VS Code no longer opens every repository in Source Control by default; at most 10 with the setting on. |
| D2 | None: the command log shows capped output for every command, as before. |
| D3 | After a change with a deep history loaded, rows far below the viewport are dropped and read again when scrolled to. |
| D4 | Focus no longer reloads everything. It compares the git dir's metadata (a few `stat` calls, no process) and asks git for one `status` of the working tree, at most once per 5 s: the working tree has no snapshot to compare, and the OS watcher can miss a saved file (a network or shared drive, a VM or Docker folder, the polling fallback, a sleep). Wake from sleep and unlock do the same. A change the watcher missed shows after the next focus or wake, or Refresh. |
| D5 | git writes `commit-graphs/commit-graph-chain` for incremental updates. |
| D6 | No bundle split (measured below the threshold). |
| Found along the way | A change made in the first 250 ms after a repository opens is now reported (the old poll caught it; a first version of the new watcher dropped it, found by the full e2e run). |
| Found along the way | After a commit made outside the app, the grid selects the new HEAD once the overview has settled (a few hundred ms). A row you click in that time now keeps the selection; before, the jump landed on top of the click (a timing hazard the plan's faster reads made likelier, R3-07). A commit made in the Commit dialog still selects the new commit. |

## 6. What was verified

- **Unit suites.** `pnpm check` (boundaries, typecheck, lint, every package's unit tests, the render lint) exits 0: core 927, node 170,
  react 37, ui-dom 86, protocol 5, tokens 14, i18n 7, desktop 188, VS Code 467. dependency-cruiser reports one warning, an import cycle between
  two e2e support files that was there before. New tests in every package (core, node, react, ui-dom, desktop, VS Code); each handoff note names its own.
- **End to end, the whole desktop suite.** On the pristine build the suite fails 13 tests in each of 3 runs: five that fail for reasons unrelated
  to this work in this environment (About shows no Electron/License rows in the dialog and the window, the Git command log menu entry, the settings
  checklist, the Settings nav-rail page) and the eight new tests of this work, which are meant to fail there (`perf-counts` ×3, `render-counts` ×2,
  `external-refs`, `avatar-requests`, and the deep-history case in `long-history`). On the working tree, the last three runs failed 3, 4 and 5 tests:
  always a subset of those five (the command log entry and the Settings nav-rail page pass in some runs here and never on the pristine build; I did
  not find out why), never anything else. 700+ tests pass in each run. The visual suite fails 7 of 7 on the pristine build (this machine's rendering
  differs from the recorded baselines), so it cannot gate.
- **Graph pixels.** Because the visual suite cannot run here, the grid was screenshotted in both builds on the same fixture (classic and
  native layouts, top and mid-history, with the uncommitted rows and a selection) and compared at threshold 0: **0 pixels differ** in all four.
- **What the full runs found, and what was done** (each is a card or a note in its handoff):
  - The first `GitDirWatcher` dropped changes made in the first 250 ms (`auto-refresh` failed). Fixed, with two tests.
  - After a commit made outside the app, the jump to the new HEAD could land on top of a row the user had just clicked, in about 4 of 6 `mac-design`
    runs on the working tree and none on the pristine build; the same at repository open (`native-diff`). Fixed in R3-07 (`HeadJumpGuard`).
  - `content-visibility: auto` on every diff line made a line's text read as empty before the browser had laid it out (`browse` failed in 1 of 6
    runs). It now applies only to diffs over 800 lines, where it was measured (R5-05), with an e2e for both sizes.
  - Two tests in the existing suite click a commit's row right after a refresh and are sensitive to when the grid settles: `revision-grid`
    ("fixup / squash / amend") and `revision-dialogs` ("Reset another branch"). Their traces show a history read landing between two external
    commits and inserting a row above the one being clicked. They now wait for the final state (the staged-changes row, or the newest commit's row)
    and select the row with the retrying `selectRow` helper before acting. This changes those two tests, not the app: the old watcher's two-second poll
    had been hiding the race, the event-driven one (R2-02) shows it.
- **Seen once, not reproduced after.** `native-diff` "Stage all" (an external `git reset` right before the click: the list was still the old
  one), `toolbars` "File Explorer reveals the repository", `native-dashboard` "folder is gone" row, `native-diff` "Unified and Split" at repository
  open (the open-time jump above; not seen again after R3-07). Each passes alone and was not seen again in the last runs, but they are timing-sensitive
  tests that were not hardened.
- **Not passing before this work and not fixed here.** `pnpm check:e2e-coverage` fails on the committed tree: the test ids `dashboard-favorite`
  and `refresh-banner` have no e2e coverage and are not on the allow-list.

## 6b. Follow-up: a review of the commit (2f91afa)

A review of the first commit found two real problems, one small one and four partial or cosmetic items. All are fixed on the same
branch; the measurements below are medians of 3 runs on perf-20k and refs-7k.

| # | Finding | What was done | Measured |
|---|---|---|---|
| 1 | **Ignored folders were skipped only if they existed when the repository opened** (R2-07): `ls-files --directory` lists only folders that exist, and the list was read again only when `.gitignore` changed, so a `dist/` or `target/` created by a build after open was never skipped. The earlier "130 → 10" in the `build` scenario came from R2-04, not from R2-07. | The list is read again, debounced, when a batch names a top-level folder that did not exist at the last read (`IgnoredFolders`, one read per new name; shared by both apps). | `build`, `dist/` created during the run (perf-20k): 130 → 10 → **4** processes (3 statuses before the re-read, 1 `ls-files`). `dist/` present at open (refs-7k): 130 → 0, as before. |
| 2 | **Focus and wake checked only `.git`, never the working tree** (R2-05, both apps): a file the OS watcher missed (network or shared drive, VM folder, polling fallback, sleep) showed only on Refresh, where focus used to reload the status. | `checkNow()` also raises one `worktree` event when the git dir had no difference: one `git status`; held while the repository is parked. D4 reworded. | `focus`: 14 → **0.4 git processes per focus** (one status per 5 s; 70 → 2 for five focuses), within the plan's gate of ≤ 1. An earlier version of this document and the commit message said 0, which was only true because the working tree was not checked. |
| 3 | The ignored-folder `ls-files` ran at normal priority and competed with the first page at open. | It runs through `repository.background()`. | Process count unchanged (23). First row: no difference outside the noise of one session (perf-20k: pristine 531 / 496 ms, before the change 482 / 474, after 468 / 502; 100k repo: 1012 / 938, 771 / 737, 736 / 794). The −8% / −21% figures stand; this changes the order of the reads, not the time. |
| 4 | **The context split was used only by the grid.** | Left panel, toolbars (and their repo and branch popovers), repo-state banner, selection boundary, commit info, file tree and diff tab read the narrow hooks; `Toolbars` reads its own context and is memoized, which needed a memoized `useLayoutState`. | ↓ pressed six times renders the left panel, the toolbars and the banner **0 times**. With the left panel on the merged context it rendered 6 times, so the e2e can fail (the toolbars and the banner were not run that way). Commit info, the file tree and the diff tab still render on a selection or status change, which they must. |
| 5 | The once-a-minute clock kept running in a hidden window. | `MinuteTicker` pauses on `visibilitychange` and catches up when shown (unit-tested). | 0 renderer wake-ups a minute in a hidden window. |
| 6 | The commit-graph `states` map was never pruned. | Bounded to 200 repositories, least recently used first (unit-tested). | — |
| 7 | 36 handoff notes still said "nothing is committed yet / working tree on `main`". | Updated to the branch; the three not-started notes say so. | — |

Also fixed on the way: a timing guard on `isSameData` took one sample and failed once while the other packages' tests ran at the same
time; it now takes the best of five. `pnpm check` also failed once on `PollingFileWatcher` "reports a created file on the next poll"
(a 60 ms wait for a 20 ms poll, not touched by this work); it passed three times alone.

## 7. Left as it is

- R4-03, R4-04: no change, by measurement. R5-05: a CSS rule on the lines of diffs over 800 lines instead of a virtual list (scrolling was already at frame rate).
- R6: not started; decision D7 is the owner's (ADR 0020).
- A real Finder launch, a real VS Code window, Windows and Linux were not measured.
- An ignored folder created after open *below* the top level (`packages/core/dist` in a monorepo) is skipped only after the next change of the
  ignore rules; detecting it would need the directory tree.
- Commit info, the file tree and the diff tab render when any field of the repo part changes (they read one field of it); narrowing that would
  need per-field subscriptions. The VS Code webview's avatars and state have their own logic.

## 8. How to reproduce

```
node apps/desktop/scripts/perf/mkrepo.mjs $FIX/perf-20k 20000
node apps/desktop/scripts/perf/mkrepo.mjs $FIX/refs-7k 2000 --refs 7000 --files 17000
node apps/desktop/scripts/perf/mkrepo.mjs $FIX/nocg-100k 100000
node apps/desktop/scripts/perf/mkrepo.mjs $FIX/multi-30 200 --repos 30
pnpm --filter @gitext/desktop perf -- --scenario all --repo $FIX/perf-20k,$FIX/refs-7k --label after --runs 3
pnpm --filter @gitext/desktop perf -- --compare before.json after.json
pnpm --filter @gitext/vscode perf -- --repo $FIX/perf-20k --multi $FIX/multi-30
```

To measure an earlier build, copy its `dist` and pass `--app <copy>/dist/main/index.mjs`.
