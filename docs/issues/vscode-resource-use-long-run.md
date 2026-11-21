# VS Code: resource use of the extension host over a long run

Status: fixed (2026-11-21). Scope: `apps/vscode` (extension host). Machine: Apple M1, 16 GB, macOS 27.2, Node 24, VS Code
1.10x for the webview check.

## 1. What could go wrong, and what was done

The extension runs in VS Code's extension host, which every extension of the window shares. What it keeps, the whole
window keeps.

- **The active repository never gave anything back.** It kept a paused `git log` (one process, about 22 MB here; much
  more on a large repository) and its search index (about 25 MB of heap at 50,000 commits) for as long as the window was
  open. In the baseline soak the host's heap ends 29 MB above idle and one git process stays alive.
  **Fixed:** with no request from the Browse panel, the session's `git log` is stopped after 5 minutes
  (`IDLE_RELEASE_MS`). Its index is dropped after 15 minutes (`INDEX_IDLE_FACTOR` × 3). The watcher keeps running.
- **Every repository ever made active kept its index.** Switching stopped the old session's `git log` but not its index,
  and the workspace caches the session. **Fixed:** a repository left behind drops its index 5 minutes after it stopped being
  active, unless it comes back first. Dropping it at once was tried and measured: every search after switching back then
  rebuilt the index (search median under load 68 → 635 ms), so it waits.
- **The hidden Browse webview (`retainContextWhenHidden`) was checked and kept.** Its renderer is 108 MB while shown and
  76 MB hidden behind another tab. With the panel closed, VS Code's webview process still stays at 66 MB. Dropping
  `retainContextWhenHidden` would save about 10 MB, and the cost is a reload and a lost scroll position on every tab
  switch.
- **The command log was already bounded** (500 entries, no output kept): unlike the desktop's, nothing to fix.
- **Healthy:** idle CPU about 0.2 % (of a test process that also runs the sampler). No latency grows over the run.

## 2. How it was measured

`test/perf/host-soak.perf.ts` (opt-in, `SOAK=1`) runs the real `ExtensionHost` against the `vscode` stand-in of the unit
tests. The fixtures are a 50,000-commit and a 5,000-commit repository. It is driven the way the Browse panel drives it,
through the same transport and typed client:

- **idle:** 20 minutes.
- **running:** 20 minutes, one round every 10 s: a history page with the selected commit's details. Every 4th round an
  editor save, and two rounds later a terminal commit. Every 6th a search, every 10th the history grown by pages, every
  15th the other repository and back.
- **load:** 10 minutes of the same, back to back, with an event-loop lag probe.
- **recover:** 15 or 20 minutes idle, then the same actions once.

Every 15 s it reads the process's heap after a forced GC, external memory, resident size and CPU, and the live `git`
processes; every 4th sample also the macOS footprint. The stand-in records every posted message and output line; the
soak empties those records before each reading, so they are not counted as the extension's memory.

The hidden-webview check used the real VS Code (the E2E harness): the 50,000-commit repository, six pages of history, 20
selections, the panel hidden for 60 s, then closed.

Not measured: Windows and Linux; a real VS Code over hours (the host soak stands in for the host; the webview was
measured separately); a repository of hundreds of thousands of commits.

## 3. Results

The baseline and the final code were run one after the other, not side by side. The heap and git numbers do not depend on
the machine's memory pressure; footprints do, so they are only indicative.

Recovery, while idle and before the final actions:

| | Baseline | Final code |
|---|---:|---:|
| Heap after a forced GC (idle: 28 MB) | 56.8 MB, the whole recovery | 54.8 MB until 15 min, then **29.6 MB** |
| External | 8.2 MB | **3.8 MB** after 15 min |
| Resident size | 130 MB | **85 MB** after 15 min |
| Live git processes | 1 (21.8 MB) | **0** from 5 min |

During use the heap rises to 53–64 MB on both builds, the same during use.

Latency, medians. Use and load are unchanged:

| Step | Baseline | Final code |
|---|---:|---:|
| History page and details (running) | 68.5 ms | 67.4 ms |
| Terminal commit → page | 1.00 s | 1.00 s |
| Search (load) | 67.7 ms | 66.2 ms |
| Switch repositories and back (load) | 102 ms | 109 ms |
| Event-loop stall p95 (load) | 45 ms | 57 ms |
| **First search after 15 idle minutes** (the index is rebuilt) | 69 ms | **695 ms** |
| First page after the release (the `git log` is reopened, the page is sent whole) | 140 ms | 298 ms |

## 4. Files

| File | Change |
|---|---|
| `src/host/repositories/repository-registry.ts` | `noteActivity()`, the two-stage idle release, the delayed index drop of a repository left behind |
| `src/host/webviews/browse-panel.ts` | `onRequest`: every request from the page is activity |
| `src/host/extension-host.ts` | wiring; `GITEXT_IDLE_RELEASE_MS` shortens the delay for tests (0 turns it off) |
| `packages/core` (shared with the desktop) | `RevisionService.releaseStreams` also forgets the last page sent (see the desktop issue) |
| `test/perf/host-soak.perf.ts` | the soak |
| tests | `test/unit/registry-and-log.test.ts` (stages, deadlines, the parked index, off), `test/unit/extension.test.ts` (a quiet panel releases, the next request is served as before; fails on the code before the change) |

## 5. Re-running

```
node apps/desktop/scripts/perf/mkrepo.mjs <dir>/soak-50k 50000 --refs 500 --files 3000
node apps/desktop/scripts/perf/mkrepo.mjs <dir>/soak-side 5000 --files 300
cd apps/vscode
SOAK=1 SOAK_REPO=<dir>/soak-50k SOAK_SIDE=<dir>/soak-side npx vitest run --config vitest.perf.config.ts host-soak   # SMOKE=1: ~5 minutes
```

Reports go to `perf-results/soak/<run>/report.md` (git-ignored).
