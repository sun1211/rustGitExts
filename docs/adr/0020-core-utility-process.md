# ADR 0020: Core in an Electron utility process

**Status:** Proposed (owner decides, plan 4 decision D7). **Recommendation: do not start now.** **Plan:** [`docs/plan/04-performance` phase R6](../plan/04-performance/phase-r6-utility-process.md).

## Context

Everything GitExt does in the desktop app runs on the Electron main thread, the thread that also routes every key press and
mouse event: it spawns git, parses logs, diffs and status, lays out the graph, builds the search index and serves the IPC
(finding X1 of the [2026-11-12 review](../review/2026-11-12-whole-app-performance-review.md)). Moving `@gitext/core` and the
runner into a `utilityProcess`, with the renderer talking to it over a `MessagePort`, would let a long parse never delay input.

Phases R1 to R5 removed most of the work that landed on that thread: no timers while idle, one git process per save, none per
focus, nothing for a background tab, graph and text cells that render only when their content changed. R5-07 measured what is left
(see [the results](../review/2026-11-12-performance-plan-results.md), section 3):

- With the probe's floor taken off, saving, building, focusing and a background tab keep main within about 5 ms of an idle process
  (before: up to 17 ms above it).
- **Idle** shows a 32–37 ms maximum in both builds, unchanged by the plan.
- **Loading 20,000 rows through one stream** blocks main for about 70 ms, the cost of structured-cloning a 13.6 MB reply.

R6's gate was a p99 of at most 5 ms and a maximum of at most 30 ms in every scenario.

## Decision (proposed)

**Do not do R6 now.** Reasons:

1. Against the gate, every measured scenario passes except loading a very deep history, and that stall comes from the size of one IPC
   reply. Smaller pages (or a transferable buffer) fix it without a new process.
2. The move is large. `main/index.ts` reads settings, hotkeys, history and the workspace **synchronously** today: the native menu is built
   from the keymap and the interface style, the Dock menu from the recent list, the theme and window title from settings and the current
   branch, the watchers, session parking and the commit-graph schedule from the workspace's sessions. With core in another process each of
   those becomes an asynchronous request or a replicated copy in main. About 20 of the 178 service-map methods are Electron-bound
   (`dialog`, `shell`, `app`, the window, the hooks) and several mix both (open a path after resolving a session's path).
3. A new process costs about 30–50 MB, a second place to debug, and changes to the e2e harness (credential prompts, `before-quit`, the
   command log would all cross a process boundary).

If the owner decides to go ahead anyway, the layout the plan describes still holds: main keeps windows, menus, Dock, the updater, the
secure store and the credential prompt UI; the utility process hosts the composition root; ports are created per renderer load; a crash
restarts the utility process (at most 3 times a minute) and every renderer gets a new port and a `manual` `repoChanged`.

## Alternatives considered

- **`worker_threads` in main.** Shares main's memory limit and crashes with it; does not remove `spawn` time from the main thread
  unless the runner moves too, which is the same rewrite.
- **A worker for parsing only.** Does not fix `spawn` time (about 8 ms of main-thread time per process before R1-03, about 3.5 ms now).
- **Smaller pages for very deep histories.** Cheapest fix for the one remaining stall; not part of plan 4.

## Consequences

If rejected (as recommended): R6-02, R6-03 and R6-04 become `dropped` (only the owner sets that). Nothing else changes.
If accepted: one more process (30–50 MB), the start-up starts it in parallel with the window, the e2e suites need a way to reach it,
and `main/index.ts` stops owning `AppServices`.
