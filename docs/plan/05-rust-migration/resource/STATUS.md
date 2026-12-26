# Resource status (RAM, idle CPU, latency, bundle size of the Rust app)

One row per card of `PLAN.md`. States: `NOT STARTED` · `IN PROGRESS` · `DONE` · `PARTIAL <missing>` · `BLOCKED: <reason>` ·
`awaiting-verdict` (numbers written, the owner decides) · `NOT VERIFIED (owner)`. A card is `DONE` only with: tests written first
(red kept), implementation, its real-run proof of `PLAN.md` §10 shown with verbatim output, the EC11 sweep, a break-it run restored
with `diff -q`, and one commit with `Refs: RES-<id>`. Last update: 2026-12-25.

## Where it stands (2026-12-25, `03d60f0`)

**Five of the 20 signed limits are missed**, left open by the owner. The first four are also checked by CI, so its first run will fail.

| Over the limit | Before | Now | Limit |
|---|---|---|---|
| Memory growth after a long working session (T1d) | +270 % (60 to 222 MB) | +66 % (61 to 101 MB) | +10 % |
| Memory growth over 50 open/close cycles (T1e) | 7 MB | 8 MB | 2 MB |
| Memory above the Dashboard after those cycles (T1e) | 13 MB | 13 MB | 10 MB |
| Threads with a repository open (T2d) | 23 | 17 | 12 |
| First status with 10,000 files (T3c) | 219 ms | 212 ms | 150 ms |

| Within the limit | Before | Now | Limit |
|---|---|---|---|
| Memory on the Dashboard | 57 MB | 54 to 57 MB | 80 MB |
| Memory with a small repository open | 65 MB | 61 to 65 MB | 20 MB above the Dashboard |
| CPU when idle | 0 to 0.05 % | 0 to 0.05 % | 0.05 % |
| Threads on the Dashboard | 12 | 7 | 8 |
| Start until the first frame | 229 ms | 199 to 229 ms | 500 ms |
| First rows of 100,000 commits | 124 ms | 107 to 117 ms | 300 ms |
| Opening a 5 MB diff | 54 ms | 41 ms | 200 ms |
| Time per frame while scrolling 100,000 commits | 94 ms | 3.7 ms | 16.7 ms |
| Git processes in 5 idle minutes | not measured | 5 | 5 |
| Program size | 20.9 MB | 16.5 MB | 16.6 MB |

Memory after scrolling through 100,000 commits (no limit of its own): 1,200 to 160 MB. Every limit is in "Final measurement"; the raw files are in
[`docs/review/2026-12-25_1410_resource-results-macos/`](../../../review/2026-12-25_1410_resource-results-macos/README.md).

**Next (proposed, NOT STARTED):**

1. Find what holds the extra 40 MB after a long session. The app: fix it. macOS, which was seen counting freed memory after one large repository was closed:
   change the limit. For the whole session this was not looked at.
2. Threads with a repository open; part of it is RES-C5 on the "later" list.

## Linux (2026-12-25, app code of `e5c7d23`)

Machine: cloud container, 4 cores of an Intel Xeon 2.1 GHz, Ubuntu 24.04, X11 on a virtual display, **no graphics card**: Mesa draws in software inside the app's process. Release build, medians of 3 runs
(10 for start-up, second launch and the 5 MB diff), idle window 120 s, four idle apps side by side. Raw files: [`linux-e5c7d23/`](../../../review/2026-12-26_1223_resource-results-linux/linux-e5c7d23/report.txt).

**Ten of the 21 limits were missed; nine after the memory fix, three after the second round, both below.** The limits were signed for the Mac; the owner has not set any for Linux.

| Over the limit | Linux | Limit | What is known |
|---|---|---|---|
| Memory growth after a long working session (T1d) | +210 % (50 to 155 MB) | +10 % | 119 MB when glibc is told to give free memory back; the rest is not explained |
| Memory growth over 50 open/close cycles (T1e) | 13 MB | 2 MB | 1.6 MB with the same glibc setting: kept by glibc, not by the app |
| Memory above the Dashboard after those cycles (T1e) | 19 MB | 10 MB | 8 MB with the same setting |
| Bytes for each loaded commit (T1c) | 1,163 | 1,000 | not looked at |
| CPU when idle, repository open (T2a) | 0.125 % | 0.05 % | of 71 ms in 60 s, 62 ms were Mesa's software drawing; the app's own threads used 8 ms (0.014 %) |
| Wake-ups when idle (T2b) | 2.5 a second | 1 | 2 a second are one thread of the `blocking` library (500 ms timer), which the accessibility and password libraries bring in |
| Threads: Dashboard / repository (T2d) | 13 / 24 | 8 / 12 | 4 of them are Mesa's software drawing, 5 more with a repository are file watchers |
| Opening a 5 MB diff (T3d) | 223 ms | 200 ms | not looked at |
| Program size (T4a) | 25.5 MB | 16.6 MB | the limit is the Mac program's size |

| Within the limit | Linux | Limit |
|---|---|---|
| Memory: Dashboard / small repository / 100,000 commits | 40 / 49 / 49 MB | 80 MB / +20 MB / – |
| CPU when idle on the Dashboard | 0.008 % | 0.05 % |
| Start to the first frame | 74 ms | 500 ms |
| First rows of 100,000 commits | 137 ms | 300 ms |
| First status with 10,000 files | 119 ms | 150 ms |
| Second launch shows its repository | 27 ms | 300 ms |
| Time per frame while scrolling 100,000 commits | 7.9 ms | 16.7 ms |

- **Memory is not the same measure as on macOS:** private dirty pages and swap (`/proc/<pid>/smaps_rollup`). `Rss`, which most Linux tools show, is 127 MB on the Dashboard and 138 MB with a repository; it counts shared libraries too.
- **Not measured:** a hidden window (`idle-hidden`, `idle-matrix`: App Nap is macOS's), a computer with a graphics card, code by crate.
- The glibc check in the first table is one run each with `MALLOC_ARENA_MAX=1 MALLOC_TRIM_THRESHOLD_=131072 MALLOC_MMAP_THRESHOLD_=131072`; the app itself does not set this.

### Memory fix (2026-12-25)

**Cause:** not a leak. At rest after the session the app's blocks in use were 53.8 MB, before it 51.7 MB, but glibc kept 120 MB that had been freed, spread over 32 stores (`malloc_info`). **Fix:** all threads take their memory
from one store (`share_one_store`, set before the first thread), and when the last worker thread of a pool leaves after its 30 s without work it has glibc return what is free (`return_free_memory`). No new wake-up or timer.
macOS is unchanged. Medians of 3 runs, raw files in [`linux-after-memory-fix/`](../../../review/2026-12-26_1223_resource-results-linux/linux-after-memory-fix/report.txt):

| | Before | After | Limit |
|---|---|---|---|
| Memory after a long working session (T1d) | 155 MB (+210 %) | **56 MB (+20 %)** | +10 %: still over |
| Growth over 50 open/close cycles (T1e) | 13 MB | **3.7 MB** | 2 MB: still over |
| Above the Dashboard after those cycles (T1e) | 19 MB | **4 MB** | 10 MB: within |
| Small repository open | 49 MB | 46 MB | within |

- **Measured again** (code of `ee29305`, [`linux-ee29305/`](../../../review/2026-12-26_1223_resource-results-linux/linux-ee29305/report.txt)): 56 MB (+19 %), growth 3.3 MB, 4 MB above the Dashboard; Dashboard 39 MB, small repository 47 MB, idle 0 % and 0.125 %, first
  frame 73 ms, first rows 137 ms, 5 MB diff 225 ms, scrolling 8.6 ms a frame. The same nine limits are missed.
- **Price:** old and new program in turn, 4 rounds of 6 starts: the first rows of 100,000 commits come about 10 ms later (225 against 235 ms from the start). Scrolling, the 5 MB diff and a burst of git runs: no difference above the noise.
- **Red first:** without the return the kernel's test reads `3 -> Some(102) MB at rest`; without the shared store a block of another thread lies outside the first one.
- **What is left of T1d:** free pieces smaller than a page between blocks in use, by the look of the regions; not proven. T1c, T2, T3d and T4a are not touched by this.

### Second round of fixes (2026-12-26, app code of `82a9dc8`)

**Three of the 21 limits are still missed: threads (two limits) and the size of the program.** Same machine, no `--check` table: the runs were made in groups. Raw files: [`linux-82a9dc8/`](../../../review/2026-12-26_1223_resource-results-linux/linux-82a9dc8/).

| | Before | After | Limit | What was done |
|---|---|---|---|---|
| Memory after a long working session (T1d) | +19 % | **+6.2 %** (47.4 to 50.6 MB; 3 runs, 6.1 to 7.2 %) | +10 % | equal texts of the command log are in memory once |
| Growth over 50 open/close cycles (T1e) | 3.3 MB | **1.3 and 1.4 MB** (2 runs) | 2 MB | the same |
| Bytes for each loaded commit (T1c) | 1,132 | **960** | 1,000 | author and committer names are in memory once |
| CPU when idle, repository open (T2a) | 0.12 % | **0 %** | 0.05 % | the grid draws again when a date on screen changes, not every minute |
| Wake-ups when idle, repository open (T2b) | 2.5 a second | **0** | 1 | `blocking` pinned below 1.7, which kept a 500 ms timer for ever |
| Opening a 5 MB diff (T3d) | 225 ms | **142 ms** (3 runs, 139 to 159) | 200 ms | **the measurement was wrong, the app is not faster:** the wait before the click was counted too |
| Threads: Dashboard / repository (T2d) | 13 / 24 | 12 to 14 / 19 to 23: **still over** | 8 / 12 | one watcher thread for each repository instead of one for each folder. At least 9 threads are Mesa's software drawing; the app's own on the Dashboard are 3 |
| Program size (T4a) | 25.5 MB | 25.5 MB: **still over** | 16.6 MB | nothing: the limit is the size of the Mac program. No symbols are left in it, 18.5 MB is code |

- **Price: scrolling got slower.** 100,000 commits, old and new program in turn: about 13 ms a frame before the names were shared, about 15 ms after (p95, 6 pairs). In the final runs 16.1 ms (15.6 to 17.0) with a limit of 16.7, so little is
  left. This machine was also slower than the day before (the old program: 13 ms, then 8.6). The cause is not known: not copying the rows a second time changed nothing and was taken back.
- **Decided** (owner, 2026-12-26): the memory saving stays, with the slower scrolling.
- **The owner decides:** a limit for threads that leaves out software drawing, and a size limit for Linux.

## Board

| Card | Status | Evidence |
|---|---|---|
| RES-M0 pre-flight, frozen red list, tools | **DONE** (2026-12-25) | pre-flight green; the red list is in "Final test run" below |
| RES-M1 `cargo xtask resource` (+ fixtures, `e2e --release`) | **DONE** (2026-12-25) | 5 unit tests (red first); every scenario ran once on the real release or e2e-release app; 19 of 19 gates get a number; `xtask e2e --release --suite harness` 12/12 |
| RES-M2 perf marks `GITEXT_PERF_LOG` | **DONE** (2026-12-25) | `e2e_perf_marks` 4/4 (3 red with the marks off); real release launch below |
| RES-M3 app counters (`app.metrics`, e2e) | **DONE** (2026-12-25) | `e2e_harness` 12/12 on the release-profile e2e build (2 red first); shipped build: `strings … \| grep -c app.metrics` → `0` |
| RES-M4 allocation tracer ≥ 1 MiB | **DONE** (2026-12-25) | 2 unit tests (red first; threshold 0 breaks the second); traced runs of the Dashboard, `linear-100k` and the 5 MB diff: every block has an owner; without the feature `cargo tree -p gitext -f '{p} [{f}]'` shows `gx-platform … []` and the program has 0 tracer symbols |
| RES-M5 baseline on frozen `$BASE` (RD1 asked here) | **PARTIAL** (one pass instead of two, owner; `idle-matrix` stopped before it ran); limits signed by the owner 2026-12-25 | column "before" of the table below |
| RES-M6 start-up profile (xctrace) | **DONE** (2026-12-25) | `xctrace` Time Profiler on a line-tables build: the 250 ms to the first frame in six steps without a gap; every git process of a start named by `GIT_TRACE`, counted by `kidwatch` |
| RES-M7 final measurement and report | **PARTIAL** (one pass; no `idle-matrix`; five limits missed, left open by the owner) | "Final measurement" below |
| RES-L1 memory per loaded commit | **DONE** (2026-12-25) | 11,400 → **about 1,000 B** a commit in the app's footprint, 941 B counted (limit 1,000, goal 500 not reached); 100,000 commits scrolled: 1,200 → **162 MB**; frame p95 94 → **3.8 ms** |
| RES-L2 texture and avatar budget | **LATER** (owner, 2026-12-25) | – |
| RES-L3 diff view memory | **DONE with one BLOCKED line** (2026-12-25) | six of the nine copies of a 5 MB diff are gone; the app frees all of it (13.48 → 40.5 → 13.45 MB in use); **BLOCKED:** the system goes on charging about 15 to 20 MB more, see RES-L4 |
| RES-L4 memory returns when a session closes or parks | **DONE with one BLOCKED line** (2026-12-25) | a closed 100,000-commit repository: 58 → 63 MB within 35 s (limit +10), 0 sessions, 0 watchers; **BLOCKED:** after scrolling all of it macOS keeps about 50 MB of empty pages for more than a minute; +5 MB over 50 cycles (limit 2) |
| RES-L5 small-allocation diet | **LATER** (owner, 2026-12-25) | – |
| RES-C1 `cargo xtask idle-audit` | **DONE** in warning mode (2026-12-25) | 4 unit tests (3 red first); a 20 ms sleep added to `libs/graph` is named and `--enforce` exits 1; 24 short waits found, 5 with a reason, **19 offenders**, all repaints of open dialogs, running operations or animations; `--enforce` goes into `ci` with the card that removes the last one |
| RES-C2 repaint contract (incl. kit spinner) | **DONE** | `e2e_repaint` 3/3 (2 red first), `a_finished_job_wakes_the_window_once_its_result_is_there` (red first); `idle-audit` 0 offenders, now enforced in `ci` |
| RES-C3 lazy worker pools | **DONE** (T2c with a repository still over: see detail) | 6 pool tests (4 red first), kernel invariants 44/44 unedited; Dashboard 12 → 8 threads |
| RES-C4 watcher cost at idle | **DONE**, measured, no change (2026-12-25) | one refresh in 5 idle minutes; 0 % CPU; 1.3 thread switches a second in the whole app; no fallback to polling |
| RES-C5 background QoS (verdict item) | **LATER** (owner, 2026-12-25) | – |
| RES-S1 start path: child processes and ordering | **DONE** (2026-12-25) | first frame 259 / 233 → 228 / 214 ms (two rounds of 10, alternating); `pm_06` red first; error box without git seen on the real screen |
| RES-S2 nothing optional before the first frame (a-e) | **LATER** (owner, 2026-12-25) | – |
| RES-G1 renderer options written down and measured | **LATER** (owner, 2026-12-25) | – |
| RES-G2 texture memory | **LATER** (owner, 2026-12-25) | – |
| RES-G3 hidden / occluded window, App Nap | **LATER** (owner, 2026-12-25) | – |
| RES-Z1 size, crates and ratchet | **DONE** (2026-12-25); the ratchet itself is not set (a person does it) and the CI step has not run (nothing is pushed) | 2 unit tests, red first; inverted comparison → `the_ratchet_rejects_growth_and_accepts_shrinking` fails; `--scenario size --by-crate` on the real release program |
| RES-Z2 release profile matrix | **DONE** (2026-12-25) | stripped program 20.86 → **16.49 MB** (gzip 9.23 → 8.18 MB); first frame about 10 % sooner; `harness` 12/12 and `walking_skeleton` 1/1 on it |
| RES-Z3 dependency diet | **LATER** (owner, 2026-12-25) | – |
| RES-Z4 assets and fonts | **LATER** (owner, 2026-12-25) | – |
| RES-Z5 `.app` and disk image | NOT VERIFIED (owner): needs P10-06 | – |
| RES-X1 budgets file and CI job | **DONE** (2026-12-25), the CI job itself NOT VERIFIED (nothing is pushed) | `scope = "ci"` for 9 gates; `resource --check --ci` fails on those and only warns on timing (`a_ci_scope_row_fails_the_job_and_a_local_scope_row_only_warns`); the size gate bites once a person sets the ratchet |
| RES-X2 guardrail checks | **DONE** (2026-12-25), enforcing in `cargo xtask ci` | `no-bare-repaint` 35 found, `no-unnamed-thread` 14, `bounded-caches` 1, each with a reason; `no-egui-extras-io` 0; 5 unit tests |
| RES-X3 soak and idle-release suites | **DONE with one BLOCKED line** (2026-12-25) | `e2e_idle_release` 2/2: memory near the Dashboard and 0 frames at rest after a close; the soak is `resource --scenario session-soak` (RES-M7); **BLOCKED:** a test for "at most 2 MB over 50 cycles" would be red (5 MB, RES-L4) |
| RES-X4 docs upkeep | **DONE** (2026-12-25) | ARCHITECTURE §16 and SD1, RULES §2.3, PROGRESS-REPORT, `parity/README.md`; `ci` was run as its parts, not as one command |

**Owner, 2026-12-25: measure while the Mac is in normal use; no quiet hour is needed.** The load part of STOP-0 is gone (`PLAN.md` §0.1 point 3 says
how numbers are taken now). No card is on hold for load; they start after the P8 sign-off in the plan's order. The disk rule (15 GiB) is met: 70 GiB free on 2026-12-25.

Closed by rule, not cards: **design B** (resident core, UI on demand) is not adopted (`PLAN.md` §0.4, RD3).

## STOP-0 re-checks and the owner's instruction (2026-12-22)

The owner wrote: "Resource track: RES-M0 is blocked by the stop rule (STOP-0), and RES-M1…RES-X4 are not started. and unblock all to fully
implement". What that changes and what it does not:

- **Owner decisions RD1–RD8** (`PLAN.md` §9). The message does not answer them one by one, so the plan's own defaults apply, as §9 says
  for an unanswered question: RD1 gates as proposed (asked again with the real baseline at RES-M5, before any card reports a result), RD2
  freeze the red list, RD3 design B not adopted, RD4 perf marks yes, RD5 `panic = "abort"` no, RD6 record glow without a spike, **RD7 no
  deletion of rebuildable artifacts in `target/`** (nothing under `target/` has been deleted; the disk is now above the limit anyway),
  RD8 direct execution. If the owner meant a different answer to any of them, that is a one-line change here and at `PLAN.md` §9.
- **STOP-0 is a rule about the machine, not a decision of the owner's that can be lifted by saying so.** Its triggers (`PLAN.md` §11:
  less than 15 GiB free, load average above 1.5 over 1 min, another session's timing run or build active, the Mac locked or asleep) are
  facts about this Mac. A measurement taken while another session's tests run would be wrong, which is what the rule protects. The other
  session's processes are not mine and are not stopped.
- **Checks, each verbatim (read-only commands):**

| When | Disk (rule: ≥ 15 GiB) | Load (rule: ≤ 1.5 over 1 min) | Another session's run (rule: none) | Verdict |
|---|---|---|---|---|
| 2026-12-22 03:34 | `/dev/disk4s5 367Gi 296Gi 44Gi 87%` green | `load averages: 17.28 19.93 14.24` red (partly my own e2e runs) | `xtask-P705 resource --scenario peak-real --runs 3 …` and `P7-05-run-script.sh` of the ShareX project red | blocked |
| 2026-12-22 06:05 | `/dev/disk4s5 367Gi 302Gi 39Gi 89% 3.4M 408M 1% /System/Volumes/Data` green | `load averages: 4.82 5.45 6.13` red | `cargo test --profile e2e -p sharex-desktop --features e2e --test history_window -- --test-threads=1` red | blocked |
| 2026-12-22 08:27 | `/dev/disk4s5 367Gi 303Gi 36Gi 90% 3.4M 378M 1% /System/Volumes/Data` green | `load averages: 3.65 4.38 4.81` red | `cargo test --profile e2e -p sharex-desktop --features e2e --test recording_bar -- --test-threads=1` and `target/debug/xtask e2e` whose working directory is `/Users/tam/data/ai/shareX_Rust` (checked with `lsof -d cwd`: not this repository's) red | blocked |
| 2026-12-22 11:01 | `/dev/disk4s5 367Gi 305Gi 34Gi 91% 3.5M 355M 1% /System/Volumes/Data` green | `load averages: 13.86 15.29 17.60` red | at 09:40 another project's `xtask-P705 resource --scenario idle-real` (script `F7-01-idle-script.sh`) was timing a run and at 11:01 its `cargo`/`rustc` builds were running; all with working directory `/Users/tam/data/ai/shareX_Rust` (checked with `lsof -d cwd`: not this repository's), red | blocked (4th check, after P7-01d) |
| 2026-12-22 15:04 | `/dev/disk4s5 367Gi 325Gi 13Gi 97% 3.5M 136M 3% /System/Volumes/Data` **red** (the rule is 15 GiB; it was 34 GiB at 11:01; after I deleted 2.8 GiB of my own scratch build copies in the session's scratchpad it read `16Gi 96%`; this repository's `target/` is 41 GB and was not touched, RD7) | `load averages: 16.82 52.10 74.45` red (peak 214 at 14:57 while another project's builds and a profiler ran) | `docs/plan/v6/rev7/evidence/F7-03-profile-script.sh` with `xtask-P705 resource --scenario idle-window` and `xctrace record` attached to `sharex-desktop-f703p`, all of the ShareX project (`/Users/tam/data/ai/shareX_Rust`), red | blocked (5th check, after P7-02a) |
| 2026-12-22 17:11 | `/dev/disk4s5 367Gi 324Gi 13Gi 97% 3.6M 138M 3% /System/Volumes/Data` **red** (rule 15 GiB; `target/` of this repository, 41 GB at the last look, was not touched, RD7; this card's builds grow it) | `load averages: 5.22 3.05 3.96` red (the 1-minute figure; the sweep of P7-02b had just ended, the 15-minute figure of the sweep was 90) | no `xtask`, `cargo` or `rustc` of another project running; `DTService` (Instruments' helper) and a `claude` session still have `/Users/tam/data/ai/shareX_Rust` as working directory (checked with `lsof -d cwd`), another project's `claude`, `caffeinate` and `word_form` run in `/Users/tam/data/ai/viewDocs`; none of them is this repository's and none was touched; yellow | blocked (6th check, after P7-02b: disk and load still red) |
| 2026-12-22 23:46 | `/dev/disk4s5 367Gi 270Gi 68Gi 80% 3.4M 711M 0% /System/Volumes/Data` green (rule 15 GiB; it read 13 GiB at 17:11, the free space grew without any deletion by me: `target/` of this repository was not touched, RD7) | `load averages: 3.67 4.00 16.23` red (the 15-minute figure is my own 9-minute e2e batch that had just ended, the 1-minute figure is the other project's run) | `pgrep -fl` shows `/Users/tam/sharex-v7-bins/xtask-P705 resource --scenario idle-real --runs 1 --quiet-wait 0 --quiet-window 3 …`, the app it started (`sharex-desktop-f702 -silent`) and `K7-03-ab-script.sh` of the ShareX project red | blocked |
| 2026-12-23 08:19 (end of cards P7-03b … P7-04c and the batch sweep 15) | `/dev/disk4s5 367Gi 277Gi 60Gi 83% 3.5M 626M 1% /System/Volumes/Data` green | `load averages: 36.08 15.80 11.22` red (the sweep of this repository had ended minutes before; the 1-minute figure is somebody else's work) | `pgrep -fl "xtask|sharex|xctrace|DTService|cargo|rustc"` found nothing; `lsof -d cwd` showed a `caffeinate` (pid 51131) and a `claude` session (pid 65668) whose working directory is `/Users/tam/data/ai/shareX_Rust` (another project, not touched) | blocked (load) |
| 2026-12-23 12:18 (end of cards P7-05a … P7-05c and the batch sweep 16) | `/dev/disk4s5 367Gi 289Gi 44Gi 87% 3.5M 466M 1% /System/Volumes/Data` green | `load averages: 3.93 5.31 10.78` red (the sweep of this repository had ended minutes before; the 15-minute figure is its tail) | `pgrep -fl` found `cargo test --profile e2e -p sharex-desktop --features e2e,host-own --test ui_lifecycle` and its `rustc`, whose working directory is `/Users/tam/data/ai/shareX_Rust` (checked with `lsof -a -d cwd -p`: not this repository's), and a `caffeinate -d` (pid 39009, cwd `/Users/tam`): red | blocked |
| 2026-12-23 15:39 (end of cards P7-06a … P7-06c and the batch sweep 17) | `/dev/disk4s5 367Gi 290Gi 43Gi 88% 3.5M 450M 1% /System/Volumes/Data` green | `load averages: 10.47 11.54 11.35` red (the sweep of this repository had ended minutes before; its own e2e runs are part of the 15-minute figure, and a window opened by another project is the rest) | `pgrep -fl "sharex|xtask-P|xctrace|caffeinate"` found three `caffeinate` processes: pid 90671 has `/Users/tam/data/ai/shareX_Rust` as working directory (another project, not touched), pids 39009 and 96207 belong to `/Users/tam` and to this repository (not started by me, not touched); no `xtask`, `cargo` or `rustc` of another project was found: red on the load figure | blocked (load) |
| 2026-12-24 01:38 (end of cards P7-08a … P7-09b and the batch sweep 18) | `/dev/disk4s5 367Gi 302Gi 36Gi 90% 3.6M 378M 1% /System/Volumes/Data` green | `load averages: 2.74 2.92 3.17` red, read two and a half minutes after my last e2e run had ended; `top` then listed `Finder` at 75 % and `Code Helper (Renderer)` at 27 % as the top consumers (desktop activity of the person, not a build) | `ps` showed no `cargo`, `rustc`, `xtask`, `xctrace` or `sharex` process; only the two `caffeinate` processes that are not mine (pids 39009 and 56265) | blocked (the load trigger holds; the other two are green) |

- **What this means for the board:** RES-M0 stays `BLOCKED: STOP-0` (the disk trigger of 2026-12-19 is gone, the other two hold). No
  cards were started: every card from RES-M1 on needs a release build and a real measurement, and RES-M0's pre-flight (PF-1…PF-12)
  must be green first. The check is repeated at the end of every card of the product track; the first time all three lines are green,
  RES-M0 starts (red-list freeze, tools, PF table), then RES-M1 onward in the waves of `PLAN.md` §10.
- **Nothing was done "as if unblocked".** No figure of this track is claimed, and none of its cards is marked started.

## Gates (`PLAN.md` §1.2): today

Every "today" value is **NOT VERIFIED** until RES-M5. The gate numbers are proposals (RD1), not results.

## Pre-flight facts found while writing the plan (2026-12-19, read-only)

| Fact | Evidence (verbatim) | Consequence |
|---|---|---|
| Data volume nearly full | `/dev/disk4s5   367Gi   327Gi    12Gi    97%    3.3M  130M    3%   /System/Volumes/Data` | below the 15 GiB rule: STOP-0 at RES-M0 unless space is freed (RD7); variants are built one at a time and deleted |
| `target/` of the repo is large | `18G	target` | debug build products; not touched by this plan without RD7 |
| Another session is timing its own app on this Mac | `uptime`: `load averages: 2.94 3.27 6.33`; `pgrep -fl` showed an e2e test run and a `sharex-desktop -multi -NSAppSleepDisabled YES` process of a different project | no release build and no measurement was started for this plan; every real run needs a quiet machine (STOP-0); that session's processes are never touched |
| Tools for the real-run proofs exist | `command -v` found `footprint vmmap heap top lsof xctrace swiftc clang atos` | PF-1 passes; PF-2/3/4/6-10 run at RES-M0 |
| The workspace test run at the plan's base commit | `cargo test --workspace --no-fail-fast` (UI-S15 run, `../parity/STATUS.md`): 2147 passed, 30 failed = 17 mac baselines + 2 watcher + 2 `compose` + 9 `gx-feature-status` that fail only from `target/debug/deps` | frozen as the comparator by RES-M0 (RD2); not fixed by this plan |

## Code facts the plan rests on (read from the tree at `05cbc1f`)

| Fact | Where |
|---|---|
| No `[profile.*]` section: cargo's default release | `Cargo.toml`, `.cargo/config.toml` |
| eframe features `glow x11 wayland default_fonts accesskit`; egui `default-features = true` | `apps/gitext/Cargo.toml:16`, `crates/ui-kit/Cargo.toml:13` |
| Fonts: 3 Inter faces `include_bytes!`, egui defaults kept behind them | `crates/ui-kit/src/fonts.rs:16-18`, `definitions()` |
| Pools: 4 io + 2 cpu threads started at boot | `apps/gitext/src/compose.rs:124-125`, `crates/kernel/src/jobs.rs` |
| Repaint: 16 ms while pending; sleeps to the next timer otherwise | `crates/shell/src/app.rs:92-98` |
| `egui::Spinner` repaints every frame | `egui-0.31.1/src/widgets/spinner.rs:40` |
| Bare repaints | `ui-kit/src/widgets/sheet.rs:202,231`, `screens/src/settings_dialog.rs:727`, `apps/gitext/src/main.rs:103` |
| Single-instance accept blocks; the 50 ms retry is the second launch's | `crates/platform/src/single_instance.rs:141-150,169` |
| Git-dir watcher polls every 2 s only after a fallback; polling watcher walks the root | `crates/platform/src/watch/git_dir.rs`, `watch/polling.rs` |
| Command log capped (1000 entries, 1,000,000 stored output chars) | `features/core/command-log/src/log.rs:12-14` |
| `app.metrics` = `{frames, pendingJobs}`; nothing reads `GITEXT_PERF_LOG` | `apps/gitext/src/e2e.rs:309-311` |
| One production `catch_unwind` (kernel job runner) | `crates/kernel/src/kernel.rs:474` |
| `xtask e2e` runs `cargo test -p gitext --features e2e` (debug profile) | `xtask/src/main.rs` |
| Lock file: `aws-lc-rs` + `ring`, 3 × `quick-xml`, 2 × `png`, 2 × `objc2` | `Cargo.lock` |
| `GITEXT_IDLE_RELEASE_MS` is not read by any Rust code | `grep -rn GITEXT_IDLE` → none |

## Flakes

None recorded yet. Format: test id · command · `N of 10 green` · date.

## Findings outside cards

None yet.

## RES-M0 detail (2026-12-25)

| # | Result on the day |
|---|---|
| PF-1 | `footprint vmmap heap top lsof xctrace swiftc clang atos`: all found |
| PF-3 | `preflight` → `screen_recording_granted=true`, `accessibility_trusted=true` |
| PF-4 | `display 2: 2560x1440 scale=1.0 main=true`, `display 1: 1080x1920 scale=1.0 main=false` |
| PF-5 | `/dev/disk4s5 367Gi 268Gi 69Gi 80%` |
| PF-10 | self-test of `kidwatch` on `sh -c 'sleep 0.2; /bin/date; sleep 0.2'` → `children_seen=3 watched_ms=1001`; the app itself: not run yet |
| PF-12 | `load averages: 13.28 7.93 5.68` (this repository's own test rounds and release build were running) |
| PF-2, PF-6 | first release build of `0164166`: `Finished release … in 2m 26s` (part of the libraries was built already), 26,039,072 bytes, sha256 `cd1a0e0d…2183b`; it starts, `footprint` and `vmmap` read it |

## Three full rounds of the app's suites (2026-12-25, code of `c4afb58`)

55 suites, three times, three at once on a busy Mac: round 1 54/55, round 2 55/55, round 3 55/55. The one red is a flake:

| Flake | Seen | Alone |
|---|---|---|
| `e2e_command_log` `cl_01_to_05_lists_the_commands_with_their_output_and_clears`: "timed out waiting for the output of git remote -v" | round 1 | 10 of 10 passed |

Later code (icon, scroll fix `e3a58fa`) is not in these rounds.

## RES-M1 detail (2026-12-25)

- `cargo test -p xtask resource`: 5 failed against empty functions, then 5 passed.
- `cargo xtask resource fixtures` → `linear-10k: 10000 commits`, `linear-100k: 100000 commits`, `wide-10k-files: 1 commits, 10000 files`, `demo: 6 commits` (the
  repository of the parity pictures; the plan says 8), `big-diff-5mb: 2 commits`.
- Same second, Dashboard at +30 s: harness `footprint_mb_30s 61.000`, by hand `manual at 00:30: phys_footprint: 61 MB`.
- `--check` on that run: `resource: T2d-s0 is 12.000, over its hard limit 8`, exit 1.
- The hidden state is made like ⌘H (System Events, this process only), not by bringing the Finder forward: that leaves the window partly visible.
- The tests are in `xtask/src/resource/tests.rs`, not `xtask/tests/`: xtask is a program, its parts cannot be reached from there.

First number of every gate: **one run each on a busy Mac (load 20 to 76), windows of 10 s; not the baseline** (`cargo xtask resource --check`):

| Gate | Measured | Hard | |
|---|---|---|---|
| T1a Dashboard | 61 MB | 80 | pass |
| T1b small repository over it | -2 MB | 20 | pass |
| T1c per commit | **11,188 B** | 1,000 | over |
| T1d after a working session | **+49 %** (61 → 91 MB) | 10 | over |
| T1e growth, 1st to 50th open and close / over the Dashboard at the end | **7 MB / 13 MB** | 2 / 10 | over |
| T2a CPU, idle | 0 % | 0.05 | pass |
| T2b wake-ups, idle | 0 | 1 | **not proven**, see below |
| T2d threads, Dashboard / repository | **12 / 23** | 8 / 12 | over |
| T3a first frame | 263 ms | 500 | pass |
| T3b first rows, 100,000 commits | **648 ms** | 300 | over |
| T3c first status, 10,000 files | **1,396 ms** | 150 | over |
| T3d 5 MB diff | ~~70 ms~~ 44 ms | 200 | pass; the first number was wrong, see below |
| T3e second launch | 24 ms | 300 | pass |
| T3f frame time at the end of 100,000 commits | **105 ms** | 16.7 | over |
| T3g CPU until the first frame | 140 ms | 500 | pass |
| T4a stripped program | 20,840,312 B | set by RES-Z1 | – |

- **T1c is measured differently from PLAN.md §1.2.** The plan subtracts two idle windows (10,000 and 100,000 commits). The app reads the history in pages of
  1,000 since `c6358f2`, so both hold the same rows and the difference says nothing (63 and 68 MB). The gate now uses the commits that scrolling loaded:
  79 MB → 1,146 MB for 100,000 rows. The limit is unchanged.
- **T2b: `IDLEW` of `top` stands still on a busy machine** for every program (Finder at 16 % CPU: 15295 → 15295), so its 0 is no proof. The harness also reads
  context switches (`CSW`), an upper limit that grows under any load: first look, 36 in 20 s for the idle app.
- `diff-5mb` and `start-wide` are not in the card's list; T3d and T3c need them.
- **T3d was measured wrongly until 2026-12-25 08:11.** The scenario clicked a file while the list still showed the commit before, so the big diff was not what
  it timed (a pass of the baseline even gave -108 ms, and the memory did not move). It now waits until `large.txt` is listed and takes the first `diff_ready`
  after its click; no mark is an error. Three runs: 44 ms (39 to 62), memory 67 → 88 MB. The soak had the same hasty click and now waits too, so its
  +49 % above is not a valid number either.
- Found by the soak: the scroll position of one repository moved another's history. Fixed in `e3a58fa` (P5-02).

## RES-C1 detail (2026-12-25)

The 19 offenders, all `request_repaint_after` below one second (`cargo xtask idle-audit`):

| File | Lines |
|---|---|
| `apps/gitext/src/main.rs` | 224 |
| `crates/screens/src/archive_dialog.rs` | 502 |
| `crates/screens/src/branch_dialogs.rs` | 308 |
| `crates/screens/src/menu_dialogs.rs` | 265, 510 |
| `crates/screens/src/merge_dialog.rs` | 331 |
| `crates/screens/src/native_window.rs` | 251 |
| `crates/screens/src/notes_dialog.rs` | 163 |
| `crates/screens/src/patch_dialogs.rs` | 483, 682, 884 |
| `crates/screens/src/process_sheet.rs` | 394 |
| `crates/screens/src/repo_banner.rs` | 532 |
| `crates/screens/src/repo_tools_dialogs.rs` | 258, 462, 475, 647 |
| `crates/screens/src/search_panel.rs` | 279 |
| `crates/shell/src/app.rs` | 94 |

The audit reads source text: a wait whose length is computed (`deadline - now`) or whose constant lives in another file is not listed.

## RES-M4 detail (2026-12-25)

Built with `--features e2e,alloc-trace` and line tables, names from `atos` (`tools/owners.py <program> <trace>`). Frames innermost first.
The tracer is in `crates/platform/src/native/`, not directly in `src/` as the card says: `RULES.md` allows `unsafe` only there.

**Dashboard, and `linear-100k` opened to its first screen: the same three blocks, nothing else ≥ 1 MiB.**

| Blocks | Owner, top 6 frames |
|---|---|
| 1 × 2.0 MiB | the font picture: `TextureAtlas::new` ← `FontsImpl::new` ← `Fonts::new` ← `BTreeMap::Entry` ← `egui::Context::begin_pass` ← `Context::run` |
| 1 × 2.0 MiB | its copy for the graphics card: `TextureAtlas::take_delta` ← `Fonts::font_image_delta` ← `Context::end_pass` ← `Context::run` ← `EpiIntegration::update` ← `GlowWinitApp` |
| 1 × 2.0 MiB | the same picture turned into colours: `Vec::from_iter` ← `egui_glow::Painter::set_texture` ← `Painter::paint_and_update_textures` ← `GlowWinitApp` ← `with_event_loop_context` ← `winit::EventLoop` |

**The 5 MB diff, beside those three:**

| Blocks | Owner, top 6 frames |
|---|---|
| 4, up to 8.0 MiB, 15.0 together (one growing list) | git's output: `StdGitRunner::run` closure ← `spawn_and_pump` ← `StdGitRunner` ← `CountingGitRunner` ← `LoggingGitRunner` ← `git_engine::run_git` |
| 1 × 4.8 | the command log takes the whole output although it keeps 20,000 characters: `OutputCapture::push` ← `LoggingGitRunner` ← `run_git` ← `GitModule::execute` ← `run_accepting` ← `get_diff_content` |
| 1 × 4.8 | the answer: `files::patch_output` ← `files::Read` job ← `Kernel::start_job` ← worker thread |
| **6 × 4.8, 28.6 together** | **the kernel's safety copy of the whole files state before a command: `String::clone` ← `RawTable<(…, Answer)>::clone` ← `FilesState::clone_box` ← `Ctx::touch` ← `Ctx::session_mut` ← `files::Read::run` (3) and `files::Answered::run` (3)** |
| 4, up to 8.0 MiB, 15.0 together (one growing list) | the lines: `parse_unified_diff` ← `commit_patch::Prepared::new` ← `file_viewer::draw` ← `diff_tab` ← `lower_pane` ← `native_window` |
| 1 × 4.8 | the text once more: `commit_patch::Prepared::new` ← `file_viewer::draw` ← `diff_tab` ← `lower_pane` ← `native_window` ← `Ui::push_id` |

So one 5 MB text is copied nine times. An answer behind an `Arc` would make the six copies of the kernel free (RES-L3).
The long history shows no large block at its first screen: what it needs per commit is many small ones (RES-L1, `heap`).

## RES-M6 detail (2026-12-25)

`xcrun xctrace record --template 'Time Profiler' --time-limit 5s --launch -- gitext` on the Dashboard, read with `tools/timeline.py <export.xml> <ms>`. Time
from the first sample of the main thread; "running" is the time it had samples, the rest is waiting. `main_entered` to `first_frame` was 241 ms in this run.

| From-to, ms | Running | What the main thread does |
|---|---|---|
| 0-8 | 8 | macOS loads the program (`dyld`) |
| **8-50** | **0** | **waits for `git version`, twice, one after the other (`discover_system_git`)** |
| 50-60 | 2 | builds the kernel |
| 60-125 | 19 | `NSApplication`: mostly waits for the window server |
| 125-200 | 65 | launch finished: menu of the toolkit, OpenGL choice, `NSWindow` (26), OpenGL functions |
| 200-250 | 38 | first frame: app icon (about 4), menu bar (about 4), font picture, drawing, hand-over to the screen |

Without the profiler git takes 23 to 24 ms and the first frame comes after 227 ms (median of 10).

**Git processes.** Dashboard: 2 (`git version` twice). With a repository (`linear-10k`): 33 in 4 s, 2 of them before the window; the first of the other 31 starts
only after the first frame, so the rows come 97 ms after it. Asked more than once within 2.5 s: `rev-parse --git-dir` (2), `rev-parse --abbrev-ref HEAD` (2),
`git status` (2), `config --list … --show-origin` (2, and once with `--local`).

For RES-S1: the wait for git (about 24 ms) can run beside the window's creation, and the repository can be opened before the first frame.

## RES-C2 detail (2026-12-25)

**Found: while a command ran, the app drew about 600 frames per second** (603 with a fetch waiting for its remote, 557 with the Refresh spinner; release-profile
e2e build, window behind others). egui takes the time of one frame off every delay, so `request_repaint_after(16 ms)` means "now", and a window that no display
slows down draws without a pause.

| | Before | After | Limit |
|---|---|---|---|
| A job runs, nothing moves | 603 per second | 9.5 | 12 |
| The Refresh spinner turns | 557 | 18 | 22 |
| Idle 5 s: Dashboard, a repository, Settings open | 0 | 0 | 0 |

- One place decides the pace: `gx_ui_kit::repaint` (`while_waiting` 100 ms, `spinner_at` 50 ms, both with the frame's time added first). 17 places in 11 screens
  that asked for a frame every 50 to 100 ms use it, and all four spinners.
- Finished jobs did not wake the window; only the 16 ms loop made their results show. Now they do (`Kernel::start_job`), so a result is not up to 100 ms late.
- The other direct `request_repaint()` calls (28) were read one by one: each answers one event, none can repeat by itself.
- The test channel itself forced a frame after every frame while a job ran; it now waits for the job's own wake-up.
- Round over all 56 app suites: 55 passed. The red one, `gc_03`, is not from this card: 60 runs each, side by side, gave 3 failures with it and 2 without. Its
  commits took the time of the clock, and a tick before the last one gives a graph of two lanes instead of three; with fixed dates 90 of 90 pass.
- Not measured: dialogs other than Settings at rest. A dialog with the text cursor in a box draws for the cursor's blinking.

## RES-C3 detail (2026-12-25)

Workers start when a task finds nobody waiting, never more than 4 (io) and 2 (cpu), and end after 30 s without work. The tests pass the 30 s in as a
parameter instead of a fake clock: the wait is the system's own.

| Threads at rest | Before | After | Limit |
|---|---|---|---|
| Dashboard | 12 | **8** | 8 |
| `linear-10k` open | 23 | **17 to 18** | 12: still over |

Round over all 56 app suites with it: 55 passed. The red one was RES-C2's own idle test, not the pool: a repository looks at its commit graph once, 5 s after it
opened or 10 s after its last change, which is one frame, and the test began to count after 3 s. It now waits for both first; the limit of 0 frames is unchanged.

Who the 18 are (`sample`, 75 s after the open; no pool thread among them): main, the second-launch listener, 5 of macOS itself, **5 file-event threads (one per watched
folder)**, 3 watcher threads, 3 for the paused `git log`. The file-event threads are the question for RES-C4.

## RES-S1 detail (2026-12-25)

**Step 0** (`kidwatch`): four git processes before the first frame, one after the other: `git --version`, `git --exec-path`, and the same two of the real git behind
the launcher. They are still run, but on a thread of their own (`LateGitRunner`); the first command that needs git waits for them.

| Median of 10, plain release build, alternating | Before | After |
|---|---|---|
| `kernel_ready` | 35 / 33 ms | 8 / 7 ms |
| **`first_frame`** | **259 / 233 ms** | **228 / 214 ms** |

**A gap closed on the way:** without git the app only wrote a line to the terminal, so a start from the Dock seemed to do nothing. It now shows the original's error box
("git was not found on this system…") and ends, as `main/index.ts` does. The original shows it before any window; here the empty window can appear just before it.

`pm_01` expected `git_found` as the second mark. This card's spec moves it, so the test now wants it once, at any moment of the start.

## RES-C4 detail (2026-12-25)

`linear-10k`, one app, no other window of a test run, 335 s, release build:

- **T2e: one refresh, at 300 s, as planned. It is five short git processes and not one**: `status`, `cat-file --batch-check`, `bisect log`, `am --show-current-patch`,
  `rev-parse --abbrev-ref HEAD`. The limit of "≤ 1 process" counts the refresh as one process, so its number has to be set again with RD1. 0 left running.
- Processor 0.0 %, 153 thread switches in 120 s for the whole app. `watcher_fallbacks` is 0 (`e2e_harness`): nothing polls.
- The first tries gave more (git at 151 s, status at odd moments). Those were other windows of mine: a second app on the same repository, and the status read when a
  window gets the focus back.
- The app has five file-event threads, one per watched folder. They sleep; sharing one would save threads (T2c is 17, limit 12) and no processor time.

## RES-L1 step 1 (2026-12-25)

| 100,000 commits scrolled from end to end | Before | After | Limit |
|---|---|---|---|
| Memory afterwards | 1,200 MB | **297 MB** (296 to 297, 3 runs) | – |
| Per commit (T1c, from 70 MB before the scroll) | 11,400 B | **2,300 B** | 1,000 B: **not met** |
| Frame time p95 (T3f) | 94 ms | **6.4 ms** | 16.7 ms |
| Processor time of the scroll | 18.7 s | **2.8 s** | – |

- A commit is in memory once and shared by the pages; before, every further 1,000 copied all of them (`a_bigger_page_shares_the_commits_of_the_one_before`, red first).
- Layout and highlights read only the new rows (`grow`, `update_with`; the original's recorded cases pass for them, the old differential test is unedited).
- A frame no longer walks all rows: the graph's rows are asked for one by one (`GraphRows`), the selected ones are looked up (`slot_of`).
- What is left per commit is mostly ids kept as text of 40 characters: about eight of them per commit, each its own allocation. That is step 2.

## RES-L1 step 0 (2026-12-25, read from the code, nothing changed yet)

What grows with the repository, and whether a named limit holds it:

| Structure | Where | Limit |
|---|---|---|
| Commits read so far, one `GitRevision` each | `revisions/src/cache.rs` `Rows::rows` | none (3 open queries: `MAX_OPEN_QUERIES`) |
| **The same commits copied into the page**, all of them again at every further 1,000 | `Query::take` → `Page::revisions` | none |
| Commit ids and parents, a third copy | `libs/graph` `IncrementalGraphLayout::commits` | none |
| Graph rows (shared, not copied), each with its id as text and up to 6 small lists | `Page::graph` | none |
| Highlight flags and lane spans of every row | `revision_grid.rs` `Decorations` | none |
| Command log | `command-log/src/log.rs` | 1,000 entries, 1,000,000 characters |
| Drawn lines of a diff, blame or grep result | `diff_layout.rs`, `blame_dialog.rs`, `grep_dialog.rs` | 5,000 lines |
| File read for the viewer | `files/src/lib.rs` | 8 MiB |

Work that grows with the history, on the drawing thread:

- **Every frame:** `row_graphs` and `head_line` go over all loaded rows, although about 20 are drawn.
- **Every page of 1,000:** `refresh_decorations` starts a new `IncrementalGraphDecorations`, so it works out all rows again instead of the new ones.

These are the candidates for T1c (11,188 bytes per commit) and T3f (105 ms per frame). The share of each is not measured yet.

## RES-L1 step 2 (2026-12-25)

`heap` after the scroll showed nine copies of ids for each commit (44 MB), a span list with twice the room it needs (34 MB), and a full set of lists for every graph
row (22 MB) although most rows look alike. Now:

- The layout keeps only the commits that a longer history can change; the id table points at the rows; the highlight remembers only the relatives still to come.
- Rows of the same look share one `GraphShape`; the span and highlight lists grow by exactly what is added.

| 100,000 commits, 3 runs | Step 1 | Step 2 |
|---|---|---|
| Memory after the scroll | 297 MB | **162 MB** (160 to 162) |
| Counted bytes per commit (`a_100k_history_stays_under_the_per_commit_budget`) | 1,798 | **941** |
| Frame time p95 | 6.4 ms | **3.8 ms** |

- T1c by footprint: (162 - 70 MB) / 99,000 commits = 0.93 to 0.97 KB; close to the limit. What is left is the commit itself: 368 B, three ids, names and mail addresses.
- Red checks: the budget test on the code of `7477710` gives 1,798 B; a fourth open query fails `every_session_cache_has_a_named_limit`.
- The original's recorded graph cases pass with the test unedited. Two helpers in unit tests build a row with `GraphRow::new` now; no expectation changed.
- No limit by design: the commits read so far (the person scrolled to them); at most three queries keep them.
- 9 suites with the grid pass (56 tests). `idle-audit --enforce` was red since `1b4044c` because of a sleep in a unit test there; it is on the list with its reason now.

## Final measurement (RES-M7, 2026-12-25)

Program: `ac7c933`, shipped profile. Before: the program frozen before the first change. Mac in normal use, macOS 27.3 arm64. Medians of 3 runs, 10 for start-up;
idle windows 60 s. One run only: after-numbers of `idle-linear-100k`, `idle-wide-10k-files`, `idle-hidden`. Two runs: both `session-soak` numbers.

| Gate | Before | After | Limit | Result |
|---|---|---|---|---|
| T1a Dashboard | 57 MB | 57 MB | 80 | PASS |
| T1b small repository over it | 8 MB | 8 MB | 20 | PASS |
| T1c per commit | 11,188 B (an early run) | 954 B | 1,000 | PASS |
| T1d after a working session | +270 % (60 to 222 MB) | +66 % (61 to 101 MB) | 10 % | **FAIL** |
| T1e growth over 50 open and close | 7 MB | 8 MB | 2 | **FAIL**, no gain |
| T1e over the Dashboard at the end | 13 MB | 13 MB | 10 | **FAIL**, no gain |
| T2a CPU, idle | 0 to 0.05 % | 0 to 0.03 % | 0.05 | PASS |
| T2b wake-ups, idle | 0 | 0 | 1 | reads PASS, **not proven** on a busy Mac (see above) |
| T2d threads, Dashboard | 12 | 7 | 8 | PASS |
| T2d threads, repository | 23 | 17 | 12 | **FAIL** (RES-C5 and the rest are on the "later" list) |
| T2e git processes in 5 idle min | not measured | 5 | 5 (was 1; owner) | PASS: one refresh is five short processes (RES-C4) |
| T3a first frame | 229 ms | 208 and 229 ms (two passes) | 500 | PASS |
| T3b first rows, 100,000 commits | 124 ms | 117 ms | 300 | PASS |
| T3c first status, 10,000 files | 219 ms | 212 ms | 150 | **FAIL**, no gain |
| T3d 5 MB diff | 54 ms | 41 ms | 200 | PASS |
| T3e second launch | 24 ms | 23 ms | 300 | PASS |
| T3f frame time while scrolling 100,000 commits (p95) | 94 ms | 3.7 ms | 16.7 | PASS |
| T3g CPU until the first frame | 140 ms | 150 ms | 500 | PASS |
| T4a program, stripped | 20,889,992 B | 16,493,192 B (79 %) | see below | accepted |
| T4b gzip / xz | 9,253,149 / 6,034,772 B | 8,179,985 / 5,501,056 B | none | recorded |

Memory after scrolling through 100,000 commits: 1,200 to 160 MB. CPU for it: 18.7 to 2.4 s.

- **The soak stopped on its own mistake until now** ("timed out waiting for widget row-commit labelled Commit 10000"). The window plays a wheel turn out over some
  frames; the soak closed the repository at once and the rest of the turn scrolled the next one. 3 of 3 with a 3 s pause pass, 4 of 4 without fail. The soak
  now pauses. The app did this to a user too: **fixed** in `e37dc79` (`rt_06`).
- **Fast switching:** a second repository chosen before the first has opened: the first still comes to the front when it is ready. Seen once in 373 quick
  switches, and never in 350 when each open was waited for. **Fixed** in `e37dc79` (`rt_07`).

## Final test run (2026-12-25, `ac7c933`)

- App suites, three rounds of 56: 591 of 591, 591 of 591, 590 of 591.
- The one failure: `closing_a_100k_session_returns_the_footprint_near_the_dashboard`, "frames drawn at rest", 3 instead of 2; six repeats passed. Cause of the extra
  frame **unknown**; the test is unchanged.
- Other crates: 2,664 passed, 5 failed. This is the red list:

| Test | Why |
|---|---|
| `scripts_differential_execution_plans_equal_src` | **our own change `226a244`**: a commit's text can no longer add arguments to a script; the original lets it. Found only now. Owner to decide |
| `reads_the_template_a_relative_path_names_and_nothing_when_unset_or_missing` | this Mac's global git settings name a template; 22 of 22 with `GIT_CONFIG_GLOBAL=/dev/null` |
| `clone_over_http_asks_for_the_password_and_a_wrong_one_fails` | known; "timed out waiting for the clone prompt", cause not known |
| `a_graph_just_under_a_day_old_is_still_fresh`, `at_open_a_day_old_graph_gets_a_split_write_never_a_full_rewrite` | known; "Permission denied" when the test changes a file |

- **Since 2026-12-26 (`e0cb0a3`) this list is empty on GitHub's Mac** (3,008 passed, 0 failed): the clone test was answered by the keychain in git's system settings and has settings of its own now; the
  graph tests opened a read-only file for writing. The four watcher tests that failed there were a bug of the app: changes in a linked worktree were not noticed on macOS.
- `gx-platform` and `gx-feature-status`: only unit tests were run: `gx-platform` 4 of 4, `gx-feature-status` has none. Their integration tests hang inside `target/` and were not run.
- fmt, clippy (all targets), layers, idle-audit and resource-rules: clean.

## After the owner's answers (2026-12-25, code of `03d60f0`)

- **Limits signed** as they are, T2e at 5; the five misses stay open (T1d, T1e twice, T2d with a repository, T3c).
- **Size accepted:** 16,542,984 bytes, written with `--update-ratchet` on the owner's approval; CI allows 100,000 more. That is 49,792 more than the
  program measured above: Quick Look, the Dock badge and the edited dot.
- Measured again on this program (one run for idle, windows of 20 s): first frame 199 and 211 ms, first rows 317 ms, Dashboard 54 MB and 7 threads, small
  repository 61 MB and 13 threads, 0 to 0.05 % CPU. The other rows were not measured again.
- Other crates: 2,668 passed, 4 failed: the red list above without the script test, whose difference is now an intended one.
- App suites: one round of 57: 595 of 596 tests. The one failure, `an_idle_window_draws_no_frame_in_5_seconds`, came from this Mac's display, which had become 1080
  points wide: the window started narrower and the Settings button was cut (the program from before all changes starts the same way). The test now sets its
  window size like the other suites; what it expects is unchanged; the suite then passed 3 of 3 (once).

## Scope change (owner, 2026-12-25)

The owner approved moving nine cards to "later" (RES-L2, L5, C5, S2, G1, G2, G3, Z3, Z4) and one "before" pass instead of two. Two known misses stay: 17 threads
with a repository open (T2c, limit 12) and a program of 79 % of its first size (goal 75 %).

## RES-L4 and RES-L3 detail (2026-12-25)

What the app has in use (`heap`) and what the system charges it for (`footprint`):

| | In use | Charged |
|---|---|---|
| Dashboard | 12.4 MB | 58 MB |
| `linear-100k` opened, closed, after 5 / 35 / 60 s | 13.5 MB | 76 / **63** / 63 MB |
| the same, scrolled to the end first, after 60 s | 13.4 MB | 112 MB |
| 5 MB diff: before / open / another commit, 20 s later | 13.5 / 40.5 / 13.5 MB | 66 / 85 / 81 MB |

- **The app gives everything back.** What stays charged are pages of the system's allocator with nothing in them, which macOS takes back when it wants to.
- Tried and taken out again: `malloc_zone_pressure_relief` after a close. It returns 0 bytes on macOS 27.3, in the app and in a C program that frees 1.2 million blocks.
  The router for large blocks that the plan names would not help: these are small blocks. Another allocator would be a new dependency; not done without the owner.
- `closing_a_100k_session_returns_the_footprint_near_the_dashboard` is green on today's code, as the premise check foresaw. A stricter version of it that scrolled to
  the end first was red (54 → 123 MB); the card does not ask for that, so the case is a line of this table and not a test.
- T1e over 50 cycles of `linear-10k`: growth 5 MB (before 7; limit 2: **not met**), 12 MB over the Dashboard after a minute (before 13; limit 10: **not met**).
- One run of `open-close-50` ended with "timed out waiting for widget row-commit" while two other apps ran. Two more runs of it and 820 opens in loops of their own
  did not show it again; the cause is unknown.
- `closing_a_5_mb_diff_returns_the_footprint_to_within_5_mb` is not written: it would be red for the reason above.
- The six copies were the kernel's safety copy of the files state (RES-M4); an answer is shared now (`a_copy_of_the_state_shares_the_text`). T3d 40 → 42 ms, within the
  spread of the runs.

## RES-Z2 detail (2026-12-25)

Each variant alone (app code of `1b4044c`), stripped with `strip`:

| Variant | Stripped | gzip -9 | Kept? |
|---|---|---|---|
| cargo's default | 20,856,968 | 9,226,743 | – |
| (a) `strip = true` | 20,856,472 | 9,226,226 | yes: the built file itself is 26.06 → 20.86 MB |
| (b) `lto = "thin"` | 21,213,048 | 9,437,994 | no: bigger than the default |
| (b) `lto = "fat"` | 17,522,264 | 8,612,833 | yes |
| (c) `codegen-units = 1` | 18,291,224 | 8,716,982 | yes |
| (b) + (c) | 16,858,440 | 8,365,618 | yes |
| (e) `-dead_strip_dylibs` | 20,856,968 | 9,226,721 | no: not one byte smaller |
| (f) `panic = "abort"` | 16,848,872 | 7,882,646 | no (RD5): `i9_a_panicking_job_ends_once_as_failed_and_the_kernel_keeps_working` **fails** with it, the other 5 `i9_*` pass |

Variants that passed the size rule, on the code of `93cf51b`, medians (10 starts each, 5 diffs, 2 scrolls; Mac in normal use):

| | Default | fat + 1 unit | and (d) `opt-level = "s"` for 17 cold crates |
|---|---|---|---|
| Stripped / gzip | 20,859,120 / 9,228,236 | 16,858,568 / 8,366,019 | **16,495,768 / 8,182,192** |
| First frame | 229 ms | 206 ms | 205 and 209 ms |
| T3b first rows of 100,000 commits, from process start | 352 ms | 329 ms | 329 and 322 ms |
| T3c status of 10,000 files, from process start | 426 ms | 414 ms | 409 ms |
| T3d 5 MB diff | 40.4 ms | 39.8 ms | 39.2 ms |
| T3f frame p95 of the long scroll | 6.0 ms | 5.8 ms | 5.9 ms |

- Kept: (a) + (b, fat) + (c) + (d). The shipped file is **16,493,168 B**, gzip 8,181,745, xz 5,501,556: 79 % of the default. The goal of 75 % is not reached; RES-Z3 goes on.
- A release build takes 2 min 53 s here. Debug and test profiles are untouched.
- `harness` and `walking_skeleton` ran on a program with the kept profile. The other suites run with cargo's default optimisation, to build in reasonable time.
- The CI size step keeps the symbols (`CARGO_PROFILE_RELEASE_STRIP=false`), because `--by-crate` needs them. The step has not run in CI (nothing is pushed).

## RES-Z1 detail (2026-12-25)

Cargo's default release profile, app code of `e3a58fa` (`cargo xtask resource --scenario size --by-crate`):

| What | Bytes |
|---|---|
| Program as built | 26,090,064 |
| **Stripped (T4a)** | **20,889,992** |
| gzip -9 / xz -9e of it (T4b) | 9,253,149 / 6,034,772 |
| Code, `__text` | 13,089,528 |
| Read-only data, `__const` | 3,537,688 |
| Unwind tables: `__eh_frame`, `__gcc_except_tab`, `__unwind_info` | 1,751,384 + 618,616 + 300,528 |

The largest crates by code: `core` 2,184,612, `gx_screens` 1,174,348, not Rust 1,151,596, `alloc` 1,069,656, `serde_json` 946,124, `egui` 604,072,
`std` 446,140, `gx_kernel` 360,256, `rustls` 351,780. A generic function counts for the crate that wrote it, so `core`, `alloc` and `serde_json` hold code
that our own types caused. `zune_jpeg` (252,176) and `tiff` (106,120) are picture formats: a question for RES-Z3.

A person accepts a size with `cargo xtask resource --update-ratchet`; from then on `--check` fails when the stripped program grows by more than 100,000 bytes.

## RES-M2 detail (2026-12-25)

Real release launch with a 100,000-commit repository (`cat perf.txt`; milliseconds of system time):

```
main_entered 1798157490179.033
git_found 1798157490201.466
kernel_ready 1798157490201.815
window_created 1798157490378.134
first_frame 1798157490420.745
repo_opened 1798157490420.785
status_ready 1798157490531.242
first_rows 1798157491068.559
```

Marks with `/` or `=`: 0. Without the variable: no file. `first_frame` is written when the frame is drawn, just before the system shows it.
One run each, busy Mac, not the baseline: first frame 263 ms after the start, second launch 24 ms, **first rows 648 ms after the open (gate T3b: 300 ms)**.

## RES-M3 detail (2026-12-25)

- On the Dashboard every counter reads 0. After opening the demo repository: `sessions_open` 1, `watchers_running` 1, and `git_processes_started` equals the
  number of entries in the Command log (**23** git processes for one open), counted by two separate wrappers.
- `watcher_fallbacks` counts the git dir's watch only (the callback the card names); the working tree's own fallback to polling is not counted.
- `frame_time_ms_p95` is processor time of the newest 240 frames, not the time between two pictures on the screen.
