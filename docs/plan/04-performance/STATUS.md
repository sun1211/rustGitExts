# Status board (performance plan)

One row per task card. Change **only your row** (AGENT_PROTOCOL §6). Status values: `todo`, `in-progress`, `blocked`, `in-review`, `done`, `dropped`.

Regenerate after adding/editing cards: `python3 docs/plan/01-master-parity/tools/gen_status.py [plan-folder]` (keeps Status/Owner/PR/Notes).

| Phase | Tasks |
|---|---|
| 0 | 3 |
| 1 | 7 |
| 2 | 7 |
| 3 | 7 |
| 4 | 4 |
| 5 | 7 |
| 6 | 4 |
| **Total** | **39** |

## phase-r0-baseline

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| R0-01 | Desktop perf probe, fixture generator and scenario runner | QA | L | local-mac | — | in-review | claude-cli |  | probe, harness, scenarios in the working tree |
| R0-02 | Record the baseline on `main` | QA | S | local-mac | R0-01, R0-03 | in-review | claude-cli |  | baseline.md measured back to back with the finished build |
| R0-03 | VS Code host perf harness | QA | M | any | — | in-review | claude-cli |  | VS Code harness; the test fake grew the missing APIs |

## phase-r1-quick-wins

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| R1-01 | Command log: cap the capture, not just the stored text | DESK | S | any | R0-02 | in-review | claude-cli |  | cap 20,512 chars/stream; heap 34.4 → 30.0 MB at 20k rows |
| R1-02 | Command-log views: incremental polling, paused while hidden | DESK | S | any | R0-02 | in-review | claude-cli |  |  |
| R1-03 | Spawn the real git binary, not a launcher | NODE | S | local-mac | R0-02 | in-review | claude-cli |  | resolves the real git; launchd-PATH spawn 9.9 → 3.5 ms |
| R1-04 | `repoChanged` only reloads the repository it is about | PROTO-APP | S | any | R0-02 | in-review | claude-cli |  | bg-tab: 65 → 0 git processes in the active tab |
| R1-05 | VS Code: don't open every found repository in Source Control by default | VSC | S | any | R0-03 | in-review | claude-cli |  | D1: default off, cap 10 |
| R1-06 | VS Code status bar: a save refreshes only what a save can change | VSC | S | any | R0-03 | in-review | claude-cli |  | VS Code save 7 → 1 with R2-04 |
| R1-07 | VS Code: a hidden Browse panel doesn't reload | VSC | S | any | R0-03 | in-review | claude-cli |  |  |

## phase-r2-refresh-pipeline

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| R2-01 | Change reasons: add `config`, and let queries say what they depend on | CORE-S | M | any | R0-02 | in-review | claude-cli |  |  |
| R2-02 | `GitDirWatcher`: event-driven `.git` watching, with reasons | NODE | M | local-any | R2-01 | in-review | claude-cli |  | also compares with the start snapshot when the settle window ends |
| R2-03 | Use `GitDirWatcher` in both apps; resume and visibility | DESK | M | local-mac | R2-02 | in-review | claude-cli |  |  |
| R2-04 | Queries reload only when their answer can change | DESK | M | any | R2-01, R2-03 | in-review | claude-cli |  | save 13 → 1 git process |
| R2-05 | Focus checks for changes instead of reloading everything | DESK | S | any | R2-03 | in-review | claude-cli |  | focus 14 → 0.4 git processes (one status per 5 s) |
| R2-06 | Same answer, same object: no re-render when nothing changed | CORE-F | S | any | R2-01 | in-review | claude-cli |  |  |
| R2-07 | The working-tree watcher ignores git-ignored folders | NODE | M | local-any | R2-02 | in-review | claude-cli |  | build: 130 → 4 git processes when `dist/` is created after open, 130 → 0 when it existed; re-read on a new top-level folder |

## phase-r3-history-grid

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| R3-01 | `GraphCell` renders only when its row's drawing changes | UI | M | any | R0-02 | in-review | claude-cli |  |  |
| R3-02 | Text cells and pseudo rows: no re-render without a content change | UI | M | any | R3-01, R2-06 | in-review | claude-cli |  | relative dates take a once-a-minute clock prop |
| R3-03 | Browse context: stable commands, split data | UI | M | any | R0-02 | in-review | claude-cli |  | split context + memoized consumers |
| R3-04 | After a history change, reload what the viewport needs | UI | M | any | R2-01 | in-review | claude-cli |  |  |
| R3-05 | `RevisionService`: one `rev-parse` per change, previews only for preview queries | CORE-S | M | any | R0-02 | in-review | claude-cli |  |  |
| R3-06 | Avatars: remember what resolved and what failed | UI | S | any | R0-02 | in-review | claude-cli |  |  |
| R3-07 | The jump to a new HEAD must not take a row the user picked meanwhile | UI | S | any | R3-03 | in-review | claude-cli |  | found by the full e2e run |

## phase-r4-startup

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| R4-01 | Commit-graph: after the first page, incremental, refreshed in long sessions | CORE-S | M | any | R0-02 | in-review | claude-cli |  | D5; commit-graph starts ~2 s after the first row on a 100k repo |
| R4-02 | Start reading history before the renderer asks | DESK | M | local-mac | R0-02 | in-review | claude-cli |  | git log starts ~180 ms before the renderer mounts |
| R4-03 | Main bundle: measure, then defer what start-up doesn't need | INFRA | S | local-mac | R0-02 | in-review | claude-cli |  | measured, no change (numbers in the handoff) |
| R4-04 | Renderer: load dialogs and settings on demand | UI | M | local-any | R0-02 | in-review | claude-cli |  | measured, no change (numbers in the handoff) |

## phase-r5-long-sessions

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| R5-01 | Park background repository tabs | DESK | M | any | R1-04, R2-03 | in-review | claude-cli |  |  |
| R5-02 | Search index: compact holes, yield while building | CORE-S | M | any | R0-02 | in-review | claude-cli |  |  |
| R5-03 | Background git reads never delay the user's | CORE-G | M | any | R4-01 | in-review | claude-cli |  |  |
| R5-04 | UTF-8 decoding without extra copies | NODE | S | any | R0-02 | in-review | claude-cli |  |  |
| R5-05 | Diff viewer: draw only the visible lines (optional) | UI | M | any | R0-02 | in-review | claude-cli |  | content-visibility (diffs over 800 lines) instead of a virtual list: 300 → 205 ms for 5,000 lines; see handoff |
| R5-06 | VS Code: watch the working tree through VS Code's watcher | VSC | M | any | R2-02, R0-03 | in-review | claude-cli |  |  |
| R5-07 | Close-out: measure the plan, write the results | QA | S | local-mac | every non-optional card of R1–R5 | in-review | claude-cli |  | results in docs/review/2026-11-12-performance-plan-results.md |

## phase-r6-utility-process

| ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes |
|---|---|---|---|---|---|---|---|---|---|
| R6-01 | ADR 0020: core in a utility process | DOCS | S | human | R5-07 | in-review | claude-cli |  | ADR 0020 proposed: recommendation is not to start |
| R6-02 | Utility-process host for core | DESK | L | local-mac | R6-01 | todo |  |  | not started: waits for owner decision D7 |
| R6-03 | Renderer talks to the utility process directly | DESK | M | local-mac | R6-02 | todo |  |  | not started: waits for R6-02 |
| R6-04 | Hardening: restart, shutdown, diagnostics | DESK | M | local-mac | R6-03 | todo |  |  | not started: waits for R6-03 |
