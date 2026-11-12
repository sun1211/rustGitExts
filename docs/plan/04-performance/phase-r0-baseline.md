# Phase R0: Measurement harness and baseline

**Goal:** every later card can answer "how many git processes, how much main-thread time, how many
rows re-rendered, before and after" with one command, on the reference repositories of README §7. The
numbers on `main` are recorded before any fix lands.

**Gate:**

- `pnpm --filter @gitext/desktop perf -- --scenario all` runs every desktop scenario of R0-01 on
  `perf-20k` and `refs-7k`, and writes one JSON report.
- `pnpm --filter @gitext/vscode perf` runs the VS Code host scenarios of R0-03.
- [`baseline.md`](baseline.md) holds the numbers for `main` at the commit R0-02 ran on.
- No perf code ships in a production bundle unless it is enabled; the probe is off by default (checked by a test).

**Waves:** **A:** R0-01, R0-03 · **B:** R0-02.

---

### R0-01 · Desktop perf probe, fixture generator and scenario runner
- **Lane:** QA · **Size:** L · **Agent fit:** local-mac
- **Depends on:** — · **Unblocks:** R0-02, every R card's A/B table · **Parallel-safe with:** R0-03
- **Read first:** review §5 ("How to measure the estimates"); 2026-10-15 review §6, §9 and Appendix A (`mkrepo.mjs`, `perf-e2e.test.ts`, `profsum.cjs`); `apps/desktop/scripts/bench-graph.mjs`; `apps/desktop/e2e/support/`; `apps/desktop/src/main/command-log.ts`.
- **Creates / modifies:**
  - `apps/desktop/src/main/perf-probe.ts` (new);
  - `apps/desktop/src/main/create-services.ts` (wrap the runner when the probe is on);
  - `apps/desktop/src/main/index.ts` (forward `repoChanged` and window events to the probe);
  - `apps/desktop/src/renderer/perf-marks.ts` (new);
  - `apps/desktop/scripts/perf/{mkrepo.mjs,run.mjs,summarize.mjs}` (new);
  - `apps/desktop/e2e/perf/scenarios.perf.ts` (new; excluded from the normal e2e run);
  - `apps/desktop/vitest.perf.config.ts` (new);
  - `apps/desktop/package.json` (`perf` script);
  - tests.
  - **Hot files touched:** `apps/desktop/package.json` (append one script).
- **Steps:**
  1. **Probe in main (`perf-probe.ts`).**
     - **Switch:** it is active only when the env `GITEXT_PERF_LOG=<file>` is set.
     - **Records:** it appends JSON lines `{t, kind, ...}`, where `t` is `performance.now()`. The
       kinds are:
       - `git-start` and `git-end`, with only `sub` = argv[0] (the subcommand), `ms` and `code`;
       - `repoChanged`, with `reason` and a hashed `repoId`;
       - `focus`;
       - `window-shown`;
       - `ipc`, with the method name and the reply size in bytes (`JSON.stringify` length).
     - **Never** record argv values, paths or output (rule R4). The wrapper sits just outside
       `NodeGitRunner`, so it sees what actually ran. In `create-services.ts`, wrap the runner only
       when the env is set.
  2. **Event-loop lag:** sample it with `monitorEventLoopDelay` (`node:perf_hooks`) and write p50, p99
     and max every 5 s as `loop` records. That gives main-thread blocking without a profiler.
  3. **Renderer marks (`perf-marks.ts`):**
     - `mark(name)` sends `perf:mark` over the existing preload bridge **only** when
       `window.gitextPerf === true`. Main sets that flag from the env through the preload's
       `additionalArguments`.
     - Marks to add: `app-mounted`, `first-grid-row` (the first render of `RevisionGrid` with rows),
       `grid-settled` (no row render for 300 ms after an event).
     - Count row renders: a `useRenderCount("grid-row")` hook in `VirtualRow`'s caller sends the
       count each second while the probe is on. It is a no-op otherwise.
  4. **Fixture generator (`mkrepo.mjs`):**
     - Port the `git fast-import` generator from the 10-15 review Appendix A.
     - Add the flags `--refs <n>` (remote branches and tags), `--files <n>` (a working tree of n
       small files in nested folders, plus a `dist/` folder listed in `.gitignore`) and `--repos <n>`
       (a parent folder of n repositories).
     - It never writes a commit-graph file. Opening the repository in the app does that.
  5. **Scenario runner (`e2e/perf/scenarios.perf.ts`, Playwright + Electron, like `long-history.test.ts`).** Each scenario starts a fresh app with `GITEXT_PERF_LOG`:

     | Id | Scenario |
     |---|---|
     | `open` | Launch with `startWithRecent`; stop at `first-grid-row` + 2 s |
     | `idle` | Open, wait 60 s doing nothing |
     | `save` | Open, settle, write one tracked file 10 times, 1 s apart |
     | `build` | Open, write 2,000 files under the ignored `dist/` in bursts |
     | `focus` | Open, blur and focus the window 5 times, 2 s apart, with no change |
     | `bg-tab` | Open repository A, then B (A goes to the background), write files in A |
     | `arrow` | Select the first row, press ↓ 30 times at 100 ms |
     | `deep-refresh` | Scroll until 20k rows are loaded, make one commit from a terminal, wait for `grid-settled` |
     | `cmdlog` | Load 20k rows; read the main heap (`process.memoryUsage().heapUsed` through a probe IPC) |

  6. **Summary (`summarize.mjs`):** reads the JSONL and prints one table per scenario:
     - git processes in total and by subcommand;
     - git processes per event;
     - event-loop p99 and max;
     - row renders;
     - time to `first-grid-row`;
     - IPC bytes.
     `--json` writes the same numbers for A/B diffing, and `run.mjs --compare a.json b.json` prints the
     deltas.
  7. **Commands:**
     - `pnpm --filter @gitext/desktop perf -- --scenario <id|all> --repo <path> --label <name>` builds,
       then runs the scenario(s).
     - The perf config is excluded from `test:e2e` and from `pnpm check`.
- **Acceptance:**
  - [ ] Unit test: with `GITEXT_PERF_LOG` unset, the runner is not wrapped and `perf-marks.mark` sends nothing.
  - [ ] Unit test: a probe record never contains an argv value other than argv[0]. Feed it a URL with a password, a path and a message, and assert none of them appear.
  - [ ] `pnpm --filter @gitext/desktop perf -- --scenario all --repo <perf-20k>` completes and prints the summary tables.
  - [ ] `--compare` prints the deltas for two runs.
  - [ ] `pnpm check` and `test:e2e` are unaffected (perf files not collected).
- **Verify:** `pnpm --filter @gitext/desktop test -- perf-probe`; `pnpm --filter @gitext/desktop perf -- --scenario open --repo $FIX/perf-20k --label smoke`.
- **Out of scope:** CPU profiles (use the 10-15 `PERF_PROFILE_PAGING` approach by hand when needed); VS Code (R0-03).
- **Notes:** keep the probe at least as cheap as the code it measures: one `fs.appendFile` per batch of records, flushed every 250 ms.

### R0-02 · Record the baseline on `main`
- **Lane:** QA · **Size:** S · **Agent fit:** local-mac
- **Depends on:** R0-01, R0-03 · **Unblocks:** R5-07 · **Parallel-safe with:** R1 cards (they must not merge before this card's numbers are taken)
- **Read first:** README §5, §7.
- **Creates / modifies:** `docs/plan/04-performance/baseline.md` (new).
- **Steps:**
  1. Generate `perf-20k`, `nocg-100k` (keep a pristine copy; scenarios that open it get a fresh copy each run), `refs-7k`, `multi-30`.
  2. On `main` (record the commit), run every desktop scenario 3 times on `perf-20k` and `refs-7k`, plus `open` on a fresh copy of `nocg-100k`. Report the median.
  3. Launch from Finder (`open -a` on the packaged app from `pnpm --filter @gitext/desktop dist:mac:dir`) for the `open` scenario on macOS, to capture the real launchd `PATH` (finding A1). Record which git binary ran (probe: `discovered.path` class only: `shim` / `xcode` / `homebrew` / `other`).
  4. Run the R0-03 VS Code scenarios.
  5. Fill `baseline.md`: machine, OS, Electron, git version, then one table per scenario with the R0-01 summary columns, and fill the "Baseline" column of README §5 from it.
- **Acceptance:**
  - [ ] `baseline.md` has every scenario, with medians of 3 runs, for each reference repository.
  - [ ] README §5 "Baseline" column holds measured numbers (estimates replaced).
- **Verify:** re-run one scenario; its numbers fall within ±15% of the recorded median.
- **Out of scope:** fixing anything.
- **Notes:** if a measured baseline contradicts the review (for example a finding costs much less than estimated), say so in `baseline.md` and lower that card's priority in the PR's "Plan updates".

### R0-03 · VS Code host perf harness
- **Lane:** QA · **Size:** M · **Agent fit:** any
- **Depends on:** — · **Unblocks:** R0-02, R1-05, R1-06, R1-07, R5-06 · **Parallel-safe with:** R0-01
- **Read first:** review F1–F4; `apps/vscode/test/unit/browse-services.test.ts` (real repository through the host services); `apps/vscode/src/host/extension-host.ts`; `apps/vscode/src/host/repositories/{repository-registry,repo-watcher}.ts`.
- **Creates / modifies:** `apps/vscode/test/perf/host.perf.ts` (new); `apps/vscode/vitest.perf.config.ts` (new); `apps/vscode/package.json` (`perf` script); a counting `GitRunner` wrapper in `apps/vscode/test/perf/counting-runner.ts`.
- **Steps:**
  1. Build the host's services as `extension-host.ts` does, against the `vscode` module fake used by the unit tests, with the runner wrapped in a counter (subcommand counts only).
  2. Scenarios:
     - `save-panel-closed`: active repository, no webview, write a tracked file 10 times 1 s apart; count git processes.
     - `save-panel-hidden`: same, with a webview transport attached but marked hidden.
     - `discover-multi`: run discovery on `multi-30`; count `openInSourceControl` calls (the fake `vscode.commands.executeCommand("git.openRepository")` records them).
     - `idle`: 60 s, count timer ticks of the repo watcher.
  3. Print one table per scenario; `--json` for A/B.
- **Acceptance:**
  - [ ] `pnpm --filter @gitext/vscode perf` prints the four tables on `perf-20k` / `multi-30`.
  - [ ] Not collected by `pnpm check`.
- **Verify:** `pnpm --filter @gitext/vscode perf -- --repo $FIX/perf-20k`.
- **Out of scope:** a real VS Code window (the review's §1.3 open item; measure it by hand with "Developer: Show Running Extensions" in R5-07).
