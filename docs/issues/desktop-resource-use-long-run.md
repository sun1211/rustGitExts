# Desktop: resource use at start, idle, wake, load and over a long run

Status: fixed (2026-11-21). Scope: `apps/desktop` (main process), `packages/core` (`RevisionService.releaseStreams`).
Machine: Apple M1, 16 GB, macOS 27.2, Electron 33, git 2.47, built app, native (macOS) layout.

## 1. What could go wrong, and what was done

- **The repository on screen never gave anything back.** It kept a paused `git log` process (the whole commit walk, held in
  git; 10–15 MB here, far more on a large repository) and the rows it had read. It also kept the smart-search index (up to
  20,000 commits plus their vectors, about 40 MB in the main process at 50,000 commits) for as long as the app ran. Only
  background tabs were released (docs/plan/04-performance R5-01). **Fixed:** after 5 minutes with no request from the
  window, the current tab's `git log` processes are stopped. After 15 minutes its index is dropped too. The file watcher
  keeps running, so changes still show.
- **The last page sent to the grid kept all loaded rows alive** (20,000 rows: about 22 MB), even after a release.
  **Fixed:** `releaseStreams` forgets that page too.
- **The git command log could hold up to 40 M characters.** It keeps 1,000 entries with up to 20,000 characters of output
  each, on both streams. After 150 selections and a 20,000-row history it held about 11 MB of large strings. **Fixed:**
  at most 1,000,000 output characters are kept across the whole log. The oldest entries lose their output first; their
  command line, duration and exit code stay. The original keeps no output at all (`CommandLog`, 500 entries).
- **Healthy, not changed:**
  - **Idle CPU:** 0.05–0.09 %, with no timer wake-ups in main.
  - **Threads, open files and disk:** threads and open files come back after load, the profile does not grow, and the
    repository grows only by the commit-graph.
  - **Speed:** start to the first grid row in 0.6 s. No latency grew over the run.
- **What is still held, and why it was left:**
  - **Main process:** about 77 MB of native high-water above idle.
  - **Main window renderer:** about 105 MB above idle, with its JS heap back at about 12 MB.
  - **Why:** a heap snapshot after the release shows nothing reachable from JavaScript holding it, so only a new process
    gives it back. Recreating the main window while it is hidden would lose its state (scroll, selection, dialogs); that is
    the owner's call.

## 2. How it was measured

`apps/desktop/e2e/perf/soak.perf.ts` (opt-in, `SOAK=1`) drives the built app over about 2 hours:

- **start:** 5 cold starts into the repository.
- **idle:** 45 minutes.
- **wake:** selections and terminal commits after the idle; simulated suspend/resume and lock/unlock.
- **running:** 30 minutes, one round every 15 s: a selection; every 4th round an editor save and later a terminal
  commit; every 6th a smart search; every 10th three more pages of history; every 15th the second tab and back, and the
  command log window.
- **load:** 10 minutes of the same, back to back, with arrow-key runs, build bursts in an ignored folder and a
  main-thread stall probe.
- **recover:** 20 minutes idle, then the same actions once.

A sampler reads, every 15 s:

- the process tree from `ps` (CPU, resident size, live `git` processes);
- the process types (`getAppMetrics`);
- the main heap, and the main window's JS heap through CDP, plus its DOM size.

On every 4th sample it also reads the macOS footprint per process, threads, open files and disk.

The fixtures are a 50,000-commit and a 5,000-commit repository from `scripts/perf/mkrepo.mjs`. The pure parsers and the
report are unit tested (`test/soak-stats.test.ts`).

The A/B ran the frozen build from before the change and the new build **at the same time** on the same machine
(`GITEXT_E2E_APP`), so both sides saw the same load. The macOS working set drifts with memory pressure, so only a
same-time comparison counts.

Not measured: Windows and Linux; a repository of hundreds of thousands of commits (where the paused `git log` is much
larger); a real Finder launch.

## 3. Results (same-time A/B, 2-hour soak each)

Footprint (MB) at the end of each phase. Recovery is read before the final actions, which reopen what they need.

| Phase | Before: total | After: total | Before: main process | After: main process | Before: git | After: git |
|---|---:|---:|---:|---:|---:|---:|
| Idle (45 min) | 187 | 174 | 60 | 55 | 10 (1 process) | 0 |
| Running (30 min) | 331 | 341 | 138 | 141 | 14 | 15 |
| Load (10 min) | 516 | 602 | 208 | 195 | 14 | 15 |
| Recover (20 min) | 415 | **377** | 160 | **132** | 10 | **0** |

The main window renderer is 170 MB at the end of recovery on both builds, and the GPU process 62 MB on both. Load
footprints are single readings of a busy app and swing by tens of MB.

Main process, heap after a forced GC (probe of the same steps, 50,000 commits, after 30 s of quiet past the release):

| | Before | After |
|---|---:|---:|
| Heap after selections, commits, a smart search and 20,000 rows | 53.4 MB | 52.7 MB |
| After the quiet wait | 53.4 MB | **8.2 MB** (opened: 8.1) |
| Strings over 8 KB (command log output) | 10.9 MB | 3.9 MB |
| Live git processes | 1 | 0 |

The 22 MB `external` counter stays on both builds after a search. A heap snapshot shows no native node reachable from
JavaScript, so it is allocator high-water, not something the app holds.

CPU: idle 0.09 % (before) and 0.05 % (after); running 2.1 % and 2.2 %; load 42 % and 41 %. CPU in the 10 s after
resume and unlock: 0.2–0.6 % on both builds.

## 4. What the release costs

Medians from the same A/B. Everything during use and load is unchanged:

- **During use and load:** selections 33 ms, terminal commit to grid 0.83 s, a smart search 0.35–0.87 s, the main-thread
  stall p95 28 ms.
- **First actions after a release:**

| First action after a release | Before | After |
|---|---:|---:|
| Terminal commit → grid (the `git log` is reopened, the page is sent whole) | 0.87 s | 1.33 s |
| Selecting a commit | 63 ms | 90 ms |
| Smart search after the index was dropped | 0.85 s | 1.85 s |

The A/B dropped the index after 5 minutes. Because the measured cost of that was about a second on the first search,
the index now waits 15 minutes (`INDEX_IDLE_FACTOR`); the `git log` process still goes after 5. The unit and E2E tests
cover the two stages. The 2-hour A/B was run with the single 5-minute stage, so its index numbers are the earlier variant.

## 5. Files

| File | Change |
|---|---|
| `apps/desktop/src/main/session-parking.ts` | `onActivity()`; the current tab's two-stage idle release (`IDLE_RELEASE_MS` 5 min, index at `INDEX_IDLE_FACTOR` × 3) |
| `apps/desktop/src/main/ipc-transport.ts` | `tapRequests`: every request from the window marks the tab as in use |
| `apps/desktop/src/main/index.ts` | wiring; `GITEXT_IDLE_RELEASE_MS` shortens the delay for tests (0 turns it off) |
| `apps/desktop/src/main/command-log.ts` | `MAX_STORED_OUTPUT_CHARS` (1,000,000) over the whole log, oldest output dropped first |
| `packages/core/src/services/revision-service.ts` | `releaseStreams` also forgets the last page sent |
| `apps/desktop/e2e/perf/soak.perf.ts`, `soak-stats.ts` | the soak and its report |
| tests | `test/session-parking.test.ts`, `test/command-log.test.ts`, `test/soak-stats.test.ts`, core `revision-service.test.ts`, `e2e/idle-release.test.ts` (fails on the build before the change) |

## 6. Re-running

```
node apps/desktop/scripts/perf/mkrepo.mjs <dir>/soak-50k 50000 --refs 500 --files 3000
node apps/desktop/scripts/perf/mkrepo.mjs <dir>/soak-side 5000 --files 300
cd apps/desktop && pnpm build
SOAK=1 SOAK_REPO=<dir>/soak-50k SOAK_SIDE=<dir>/soak-side npx vitest run --config vitest.perf.config.ts soak   # SMOKE=1: ~8 minutes
```

For an A/B, copy `dist` before the change (for example to `perf-results/dist-before`). Then run two soaks at once, each
with `GITEXT_E2E_APP=<copy>/main/index.mjs` and its own `SOAK_LABEL`. Reports go to `perf-results/soak/<run>/report.md`
(git-ignored). Do not run anything memory-heavy beside a soak you compare against another run.
