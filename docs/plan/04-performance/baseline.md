# Baseline: `main` before any R card (R0-02)

The numbers of the app as it was at `d03a88d` (Release 1.0.9), measured with the R0 harness. Every table is the **median of
3 runs**. The harness's own probe is part of this build (it is off unless `GITEXT_PERF_LOG` is set and changes no behaviour);
nothing else differs from `main`.

**How it was measured.** The pristine build is a copy of `apps/desktop/dist` made before the first R card; the finished
build is a second copy. Both were run **back to back on the same idle machine** (`GITEXT_E2E_APP` points the harness at
one or the other), so the "Before" and "After" columns of the results review differ by the code and nothing else. A first
pass made earlier, while other work was loading the machine, was thrown away.

**Machine.** machine: Apple M1 · macOS 27.2.1 · node v24.16.0 · git version 2.47.1 · electron 33.4.11  
which git: /opt/homebrew/bin/git
Fixtures: `perf-20k` (20,001 commits, commit-graph written), `refs-7k` (2,001 commits, 7,007 refs, 17k tracked files),
`nocg-100k` (100,001 commits, no commit-graph), `multi-30` (30 repositories). All from `apps/desktop/scripts/perf/mkrepo.mjs`.

**Reading the numbers.**
- *Event-loop lag* is `monitorEventLoopDelay` with a 10 ms resolution, so even an idle process reports about 15 ms; the
  difference between two builds is what means something, and the sampler's 5 s window means a scenario shorter than that has no lag
  figure.
- A launch from Finder was reproduced by launchd's PATH (`/usr/bin:/bin:/usr/sbin:/sbin`), not by `open -a` on a packaged app.
- The numbers that **confirm the review**: about 13 git processes per save (the review said about 11 plus a second `config`
  read), 14 per focus, 65 processes in the active tab for five writes in a background tab, a 2-second timer that fires about
  290 times per 10 minutes while idle.
- The Xcode shim (finding A1). On this machine `git` on the shell's PATH is Homebrew's, so the ordinary runs do not go through
  the shim. The run "from a launchd PATH" below does: there `git` resolves to `/usr/bin/git`. The probe cannot name that binary
  before R1-03 (discovery returned the bare name `git`, which the probe classifies as `other`), so the evidence is the mean
  `rev-parse` time, and a direct measurement of 50 spawns of `git --version` through each binary (see the results review).

## Desktop

### perf-20k

#### Cold start (`open`: launch with `startWithRecent`, stop 2 s after the first grid row)

| Metric | Median of 3 |
|---|---:|
| Process start → first grid row (ms) | 508.1 |
| Process start → app mounted (ms) | 391.7 |
| First `git log` start relative to the renderer mounting (ms, negative = before) | 22.9 |
| git processes up to 2 s after the first row | 22 |
| git processes over the run | 22 |
| Mean `rev-parse` (ms, under start-up load) | 31.9 |
| Renders: graph cells | 93 |
| IPC bytes | 698,142 |

#### Idle (`idle`: 60 s with one repository open, nothing happening)

| Metric | Median of 3 |
|---|---:|
| Interval-timer ticks in main over 60 s | 29 |
| …per 10 minutes | 290 |
| git processes | 0 |
| Event-loop lag p99 (ms, includes the 10 ms sampling floor) | 15.4 |
| Event-loop lag max (ms) | 34.9 |

#### One editor save (`save`: one tracked file written ten times, one second apart)

| Metric | Median of 3 |
|---|---:|
| git processes in total (10 saves) | 130 |
| git processes per save | 13.0 |
| Graph cells rendered per save | 46.0 |
| Message cells rendered per save | — |
| Grid rows (renderCell calls) per save | 46.0 |
| IPC bytes | 50,360 |

#### A build (`build`: 2,000 files written under the ignored `dist/` in ten bursts)

| Metric | Median of 3 |
|---|---:|
| git processes in total | 130 |
| git processes per burst | 13.0 |
| IPC bytes | 47,250 |
| Event-loop lag max (ms) | 30.1 |

#### Window focus (`focus`: blur and focus five times with nothing changed)

| Metric | Median of 3 |
|---|---:|
| git processes in total | 70 |
| git processes per focus | 14.0 |
| Grid rows (renderCell calls) per focus | 46.0 |
| IPC bytes | 14,485 |

#### A background tab (`bg-tab`: files written in repository A while B is the active tab)

| Metric | Median of 3 |
|---|---:|
| git processes in the ACTIVE repository | 65 |
| git processes in the background repository | 0 |
| IPC bytes | 24,330 |

#### Moving through commits (`arrow`: ↓ pressed 30 times, 100 ms apart)

| Metric | Median of 3 |
|---|---:|
| Graph cells rendered per press | 27.2 |
| Message cells rendered per press | — |
| Grid rows (renderCell calls) per press | 27.2 |

#### Deep history, viewport at the END (`deep-refresh`: 20,000 rows loaded, one external commit)

| Metric | Median of 3 |
|---|---:|
| Commit → grid settled (ms) | 2,818.9 |
| Reply bytes of `getRevisions` over the run | 13,626,391 |
| Graph cells rendered | 147 |

#### Memory (`cmdlog`: 20,000 rows read through one stream; main heap after a forced collection)

| Metric | Median of 3 |
|---|---:|
| Main heap (MB) | 34.4 |
| git processes over the run | 42 |
| `rev-parse` processes | 23 |

### refs-7k (7,000 refs, 17,000 files)

#### Cold start (`open`: launch with `startWithRecent`, stop 2 s after the first grid row)

| Metric | Median of 3 |
|---|---:|
| Process start → first grid row (ms) | 499.4 |
| Process start → app mounted (ms) | 380.9 |
| First `git log` start relative to the renderer mounting (ms, negative = before) | 21.8 |
| git processes up to 2 s after the first row | 22 |
| git processes over the run | 22 |
| Mean `rev-parse` (ms, under start-up load) | 31.8 |
| Renders: graph cells | 116 |
| IPC bytes | 2,012,253 |

#### Idle (`idle`: 60 s with one repository open, nothing happening)

| Metric | Median of 3 |
|---|---:|
| Interval-timer ticks in main over 60 s | 29 |
| …per 10 minutes | 290 |
| git processes | 0 |
| Event-loop lag p99 (ms, includes the 10 ms sampling floor) | 15.4 |
| Event-loop lag max (ms) | 32.9 |

#### One editor save (`save`: one tracked file written ten times, one second apart)

| Metric | Median of 3 |
|---|---:|
| git processes in total (10 saves) | 130 |
| git processes per save | 13.0 |
| Graph cells rendered per save | 46.0 |
| Message cells rendered per save | — |
| Grid rows (renderCell calls) per save | 46.0 |
| IPC bytes | 48,350 |

#### A build (`build`: 2,000 files written under the ignored `dist/` in ten bursts)

| Metric | Median of 3 |
|---|---:|
| git processes in total | 130 |
| git processes per burst | 13.0 |
| IPC bytes | 45,240 |
| Event-loop lag max (ms) | 36.0 |

#### Window focus (`focus`: blur and focus five times with nothing changed)

| Metric | Median of 3 |
|---|---:|
| git processes in total | 70 |
| git processes per focus | 14.0 |
| Grid rows (renderCell calls) per focus | 46.0 |
| IPC bytes | 6,620,135 |

#### A background tab (`bg-tab`: files written in repository A while B is the active tab)

| Metric | Median of 3 |
|---|---:|
| git processes in the ACTIVE repository | 65 |
| git processes in the background repository | 0 |
| IPC bytes | 23,320 |

#### Moving through commits (`arrow`: ↓ pressed 30 times, 100 ms apart)

| Metric | Median of 3 |
|---|---:|
| Graph cells rendered per press | 27.2 |
| Message cells rendered per press | — |
| Grid rows (renderCell calls) per press | 27.2 |

#### Deep history, viewport at the END (`deep-refresh`: 20,000 rows loaded, one external commit)

| Metric | Median of 3 |
|---|---:|
| Commit → grid settled (ms) | 1,393.1 |
| Reply bytes of `getRevisions` over the run | 1,349,788 |
| Graph cells rendered | 111 |

#### Memory (`cmdlog`: 20,000 rows read through one stream; main heap after a forced collection)

| Metric | Median of 3 |
|---|---:|
| Main heap (MB) | 10.1 |
| git processes over the run | 25 |
| `rev-parse` processes | 6 |


### Cold start from a launchd PATH (finding A1)

| Metric | Median of 3 |
|---|---:|
| git binary the app resolved | other |
| Mean `rev-parse` while opening (ms) | 33.5 |
| Process start → first grid row (ms) | 503.0 |
| git processes over the run | 22 |

### Cold start, 100,000 commits and no commit-graph

| Metric | Median of 3 |
|---|---:|
| Process start → first grid row (ms) | 940.5 |
| Commit-graph write started after the first grid row (ms; negative = before) | -609.2 |
| git processes over the run | 23 |

### Deep history with the viewport back at the top (`deep-refresh-top`, perf-20k)

| Metric | Median of 3 |
|---|---:|
| Commit → grid settled (ms) | 2,809.5 |
| Reply bytes of `getRevisions` | 13,626,390 |

## VS Code host (`pnpm --filter @gitext/vscode perf`, perf-20k and multi-30)

| Metric | Median of 3 |
|---|---:|
| Save, panel closed: git processes per save | 7 |
| Save, panel hidden: git processes per save | 10 |
| Save, panel hidden: webview requests while hidden (10 saves) | 10 |
| 30-repository folder: repositories opened in Source Control, default settings | 30 |
| Idle 60 s: interval-timer ticks | 30 |
| Idle 60 s: recursive `fs.watch` handles opened | 1 |

The VS Code baseline was taken from the pristine sources before the first R card (the same harness, three runs).
