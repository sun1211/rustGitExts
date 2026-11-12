# Plan 4: Whole-app performance (`R` cards)

> Part of the plan set in [`../README.md`](../README.md). Protocol, card format and hot-file rules:
> [`../01-master-parity/AGENT_PROTOCOL.md`](../01-master-parity/AGENT_PROTOCOL.md),
> [`../01-master-parity/README.md`](../01-master-parity/README.md) §5–§6.
> Card ids are `R<phase>-<nn>` ("R" for runtime). Handoff notes go to [`handoffs/`](handoffs/README.md).
>
> **Source:** [`docs/review/2026-11-12-whole-app-performance-review.md`](../../review/2026-11-12-whole-app-performance-review.md)
> (findings A1–A4, B1–B6, C1, D1–D2, E1–E4, F1–F4, X1). Every card names the finding it implements.

## 1. Why

The two earlier performance passes (2026-10-02, 2026-10-15) made **one page of history** cheap and
**paging** linear. The 2026-11-12 review looked at everything else the app does:

- cold start;
- sitting idle, or open for days;
- coming back to the window;
- editing files while the app is open;
- long sessions with a deep history;
- the VS Code extension.

The cost there is dominated by **work that does not need to happen**:

| Situation | Unneeded work today |
|---|---|
| Every editor save | About 11 git processes, most of whose answers cannot have changed |
| Every window focus | About 12 git processes, after the watchers already caught every change |
| Every change in a background tab | A reload of the active tab |
| Every git process | A full copy of its output in the always-on command log |
| Every arrow-key press | A re-render of every visible grid row |
| Every 2 seconds, per open repository | A poll of `.git`, forever |

This plan removes that work card by card. Each card is small and measured, and none of them changes
what the user sees, except where §6 lists a decision for the owner.

## 2. Goal and non-goals

**Goal.** For each scenario, the number of git processes, the main-thread time and the re-render
count drop to the targets in §5. The only behavior changes are the ones §6 lists, each accepted by the
owner.

**Non-goals.**

- **No change to graph output.** Layout, spans, colors and highlights stay byte-identical. The
  2026-10-15 equivalence harnesses must still print "identical" after any card that touches
  `features/graph` or the grid.
- **No new git behavior.** Every argv still comes from `core/git/commands` (CLAUDE.md rule 2). A card
  that needs new argv adds a command builder with its own tests.
- **No weakening of safety.** Auto-stash, confirmations and `index.lock` avoidance stay as they are
  (rule 3).
- **No new runtime dependencies.** If a card thinks it needs one, it stops and asks the owner.
- **Out of this plan:**
  - `core.fsmonitor` and untracked-cache tuning (a product decision: it starts a git daemon per
    repository);
  - web, mobile and agent apps;
  - a new graph renderer (canvas/WebGL).

## 3. Rules for every R card

| # | Rule |
|---|---|
| R1 | **Measure before and after.** Every card's PR has a before/after table, made with the R0 harness (`R0-01`, `R0-03`) at the PR's parent commit and at its head, on the same machine and repository. A card with no measurable gain is reverted, the same rule the 10-15 review followed. |
| R2 | **One finding, one card.** Don't widen a card. Something new found along the way becomes a new card in the right phase file (AGENT_PROTOCOL §4.3). |
| R3 | **Shared packages may change, carefully.** Unlike plan 03's isolation contract, R cards may edit `packages/*`. The change must keep **both** apps (desktop and VS Code) working, and the card lists each consumer it touched. A card that changes a shared signature updates every caller in the same PR. |
| R4 | **Rules 1–8 of `CLAUDE.md` hold.** Especially rule 7: perf logs and the harness record **subcommand names, counts and timings only**. Never record argv values, paths, stdout or commit content. |
| R5 | **Tests come with the change.** Every card adds unit tests for its logic. Where it changes an observable count (git processes per event, rows re-rendered), it also adds a regression test that pins the new count, so it cannot grow back unnoticed. |
| R6 | **Full suites before ready.** `pnpm check`, the desktop e2e suite, and the VS Code unit suite. Compare failures with `main` (the e2e suite has known flaky tests; see the 10-15 review §7.1). Report any new failure. |

## 4. Phases and waves

| Phase | File | Theme | Cards |
|---|---|---|---|
| R0 | [`phase-r0-baseline.md`](phase-r0-baseline.md) | Measurement harness and baseline numbers | 3 |
| R1 | [`phase-r1-quick-wins.md`](phase-r1-quick-wins.md) | Small, independent, high-gain fixes | 7 |
| R2 | [`phase-r2-refresh-pipeline.md`](phase-r2-refresh-pipeline.md) | Watchers, change reasons, what reloads when | 7 |
| R3 | [`phase-r3-history-grid.md`](phase-r3-history-grid.md) | Grid re-renders, deep-history refresh, main-process memory | 6 |
| R4 | [`phase-r4-startup.md`](phase-r4-startup.md) | Cold start: overlap git with window start-up, lighter bundles | 4 |
| R5 | [`phase-r5-long-sessions.md`](phase-r5-long-sessions.md) | Background tabs, long sessions, VS Code watcher, close-out | 7 |
| R6 | [`phase-r6-utility-process.md`](phase-r6-utility-process.md) | **Optional:** run core outside the Electron main thread | 4 |

**Order of work (waves).** A card may start once everything in its **Depends on** is `done`.

```
Wave 0   R0-01 ─► R0-02 (baseline on main)          R0-03 (VS Code harness)
Wave 1   R1-01  R1-02  R1-03  R1-04  R1-05  R1-06  R1-07            (all parallel)
Wave 2   R2-01 ─┬─► R2-02 ─┬─► R2-03 ─┬─► R2-04
                │          │          └─► R2-05
                │          └─► R2-07
                └─► R2-06
Wave 3   R3-01 ─► R3-02 (also after R2-06)    R3-03    R3-04 (after R2-01)    R3-05    R3-06
Wave 4   R4-01  R4-02  R4-03  R4-04                                  (all parallel)
Wave 5   R5-01 (after R1-04, R2-03)   R5-02   R5-03 (after R4-01)   R5-04   R5-05   R5-06 (after R2-02)
         R5-07 close-out (after every non-optional card)
Wave 6   R6-01 ADR ─► R6-02 ─► R6-03 ─► R6-04                       (only if the owner accepts R6-01)
```

R0-02 records the baseline on `main` **before** any R1 card merges. After that, each card still
measures its own A/B (rule R1), and R5-07 measures the whole plan against R0-02.

## 5. Targets

They were checked by R5-07 with the R0 harness on the reference repositories (§7); the numbers are in
[`baseline.md`](baseline.md) and the [results review](../../review/2026-11-12-performance-plan-results.md). A miss is reported,
not hidden.

| Scenario | Metric | Baseline (measured, R0-02) | Target | Achieved (R5-07) |
|---|---|---|---|---|
| A. Cold start, Finder launch, `startWithRecent` on | Process start → first grid row | 508 ms (perf-20k), 941 ms (100k, no commit-graph) | −30% | **missed:** 469 ms (−8%), 745 ms (−21%) |
| A. Same | git processes during open | 22 | ≤ 20 | **missed:** 23 |
| A. macOS | Mean spawn time (`git --version`) | 9.9 ms (Xcode shim, measured) | ≤ 6 ms | 3.5 ms (the real binary) |
| B. Idle 10 min, one repository, window visible | Main-process wake-ups from GitExt timers | 290 (one per 2 s) | 0 | 0 |
| B. Idle, background tab | git processes in the active tab caused by a background tab's change | 65 for 5 writes (13 per burst) | 0 | 0 |
| B. 100k rows read through one stream | Command-log memory held | 28 M chars (review's measurement) | ≤ 20 k chars per entry | 20,512 while running, 20,022 stored |
| C. Window focus, nothing changed | git processes | 14 | ≤ 1 (or 0 when throttled) | 0.4 per focus (one `git status` per 5 s) |
| C. Same | Grid rows re-rendered | 46 | 0 | none from focus (the once-a-minute date clock redraws 23) |
| D. One editor save | git processes | 13 (status 1, repo state 3, overview 6, config 3) | 1 (status) on a clean repository; ≤ 4 while a merge/rebase is in progress | 1; during a merge the status plus the repository-state probes (pinned by `perf-counts`) |
| D. Same | Grid rows re-rendered | 46 | ≤ 2 | 0 after the first save (which shifts the rows once) |
| E. ↓ pressed once | Grid rows re-rendered | 27.2 | ≤ 2 | 2.6 |
| E. 20k rows loaded, viewport at the top, one external commit | Reply bytes of `getRevisions` | 13.6 MB (all rows read back) | ≤ viewport + 1 page | 1.4 MB (−90%); settle 2.8 s → 0.8 s |
| F. VS Code, one save, panel closed | git processes from GitExt | 7 | ≤ 4 after R1-06; 1 after R2-04 | 1 |
| F. VS Code, 30-repository folder | Repositories opened in built-in Git by GitExt | 30 | 0 (default) | 0 |

## 6. Decisions for the owner (answer before the card starts)

Each card that depends on a decision says so under **Depends on**, as `decision Dn`.

> **Status (2026-11-12):** the owner asked for the plan to be implemented in full, which this plan reads as accepting
> the recommendation of D1–D6. **D7 is not decided:** ADR 0020 puts the measured main-thread time next to R6's gate and
> recommends not starting R6; R6-02..04 stay `todo` until the owner decides.

| # | Question | Recommendation | Cards |
|---|---|---|---|
| D1 | VS Code `gitext.showAllRepositoriesInSourceControl`: default off, or keep on with a cap? | **Default off.** If on, open at most 10 and say so in the output channel | R1-05 |
| D2 | Command log: keep stdout (capped) for every command, or only for failed commands like VS Code? | **Keep capped stdout for all** (no visible change). Only-failures is a later, separate decision | R1-01 |
| D3 | After a commit, checkout or fetch with a deep history loaded, may rows far below the viewport be dropped and re-read on scroll? | **Yes.** The visible rows and the selection are always kept | R3-04 |
| D4 | Focus no longer reloads blindly. It asks main to compare `.git`'s metadata and to run one `git status` for the working tree (which has no snapshot to compare), and reloads the rest only on a change. OK? | **Yes.** The manual Refresh button is unchanged | R2-05 |
| D5 | Commit-graph refresh with `--split` (git writes `commit-graphs/commit-graph-chain`, the `git maintenance` layout) | **Yes** | R4-01 |
| D6 | Split the renderer bundle (`React.lazy` for dialogs, settings and utility pages)? | **Yes**, measure first: keep it only if start-up improves by ≥ 30 ms | R4-04 |
| D7 | Run core in an Electron `utilityProcess` (phase R6)? | **Decide after R5-07**, using the measured main-thread time that is left | R6-01 |

## 7. Reference repositories and machine

| Name | What | How to get it |
|---|---|---|
| `perf-20k` | 20k commits, 12 branches, with commit-graph | `node apps/desktop/scripts/perf/mkrepo.mjs <dir> 20000` (R0-01) |
| `nocg-100k` | 100k commits, **no** commit-graph (never open it in the app) | `mkrepo.mjs <dir> 100000` |
| `refs-7k` | 2k commits, 7,000 refs (6.5k remote branches, 450 tags), 17k working-tree files | `mkrepo.mjs <dir> 2000 --refs 7000 --files 17000` (R0-01) |
| `multi-30` | A folder with 30 small repositories (VS Code) | `mkrepo.mjs <dir> 200 --repos 30` |

Measure on an idle machine and rebuild right before each run (10-15 review §6). Record the machine,
OS and Electron versions in every table.

## 8. Phase gates

A phase is done when every card in it is `done` **and** its gate (top of the phase file) passes. Gates
are checked by the last card of the phase, or by the owner.

## 9. Where things are

| Need | Path |
|---|---|
| Findings with file and line | [`docs/review/2026-11-12-whole-app-performance-review.md`](../../review/2026-11-12-whole-app-performance-review.md) |
| Earlier fixes (do not redo) | [`2026-10-02`](../../review/2026-10-02-graph-performance-review.md), [`2026-10-15`](../../review/2026-10-15-history-paging-graph-performance-review.md) |
| Status board | [`STATUS.md`](STATUS.md) (regenerate with `python3 docs/plan/01-master-parity/tools/gen_status.py docs/plan/04-performance`) |
| Handoff notes | [`handoffs/`](handoffs/README.md) |
