# Rust migration: progress report (trace)

Report date: 2026-12-18. Branch `rust_migrate`. Environment of every run below: Linux container, headless (Xvfb),
no macOS, no Windows. The per-step board is `stages/README.md` §5; this file explains it. Where the two disagree, the
board wins.

## 1. What can go wrong with this status (read first)

1. **Nothing is verified on macOS or Windows.** All GUI runs (E2E, visual) were Linux/Xvfb. The plan's primary
   platform is macOS, so every step marked "mac" is only *Linux-checked*, not accepted.
2. **UI parity with Electron v1.2 is not verified.** No side-by-side comparison has been made yet. Reference
   screenshots of the Electron app are being exported (see `parity/` (`electron-native/` = new layout, `electron-classic/` = old), §5) so that P8-01 and every UI step can
   compare against them.
3. **P4 is only partly finished** (fonts, icons, spacing scale, tooltip hover wiring, grid column resize, split ratio
   persistence, window-state save, native macOS menu, context-menu drawing, message sheets, e2e drag/wheel/fake
   clock-watcher-launcher, fixture repos). Later steps (P5, P6, P8) need several of these; leaving them costs rework.
4. **~660 of the Electron E2E cases are not ported.** Only suites `harness` (20/20), `walking_skeleton` (20/20) and
   `menu_toolbar` (3/3) exist. `apps/gitext/tests/e2e/E2E-REPORT.md` lists the rest per file with its owner step.
5. **No 3-OS CI run has happened** for any step. `cargo nextest` is not available here, so `cargo test` was used.
6. Deviations from the plan that need owner review: screens live in a new L4 crate `crates/screens` (layers forbid egui
   in feature crates); the classic menu strip uses the Windows spec on every OS.

## 2. Done (all committed and pushed, each with `cargo xtask ci` exit 0)

| Area | Steps | Result |
|---|---|---|
| Workspace, layers, CI task | P0-01 | DONE locally; 3-OS CI not run |
| Contracts, git-model, redact, test-support | P1-01, P1-02 | PARTIAL (tests pass, 3-OS not run) |
| Git command builders (120), parsers (16), engine, `CliGitRepository` | P1-03..P1-10 | PARTIAL: argv tables byte-equal with real `$SRC` output; contract suite on real git |
| Libraries: graph, revision-filter, diff-model, settings, hotkeys, scripts, menu, search, repo-model, links, desktop-model | P2-01..P2-06 | PARTIAL: ported cases + differential tests vs `$SRC`; break-it mutants red |
| Platform adapters (runner, fs, KV store, watchers, scanner, askpass, launcher, HTTP, single instance, secure store) | P2-07..P2-10 | PARTIAL, Linux only |
| Kernel + features: settings, hotkeys, scripts, recent, command-log, appearance, workspace, status, revisions | P3-01..P3-04 | PARTIAL (100k-commit <300 ms timed test missing) |
| refs, files, search, operations, commit, branches, stash, history-ops, reset-clean, repo-tools, remote + credential flow, external, updates, integration, safety suite | P3-05..P3-10 | DONE (headless, real git) |
| UI foundation: tokens, i18n, widgets (controls, dialog, list, popover, segmented, tabs, menu, tool strip, tree, split, virtual grid) | P4-01..P4-03 | PARTIAL (see §3) |
| Shell + composition root + feature catalog (173 commands), hotkey routing | P4-04 | PARTIAL |
| Control channel, e2e client, `xtask e2e`, E2E-REPORT | P4-05 | PARTIAL; harness suite 20/20 |
| Walking skeleton: dashboard, open folder, history, restart, Recent | P4-06 | DONE on Linux/Xvfb; 20/20 |
| Menu strip (from menu-model) + toolbar with command mapping | P5-01 | PARTIAL; `menu_toolbar` 3/3 |

Break-it (mutation) checks were run per step with `mutgen.py`; survivors were fixed by adding tests or recorded as
equivalent.

## 3. Not finished inside "started" steps

- P4-01: fonts, icons, spacing scale, CI missing-key check; no mutants on theme/i18n.
- P4-02/03: tooltip not wired to hover; icons are placeholder glyphs; grid column-resize UI; split-ratio persistence.
- P4-04: window-state save on close; native macOS menu; message sheets/pickers; context-menu host drawing.
- P4-05: `ui.drag`, `ui.wheel`, fake clock/watcher/launcher calls, fixture repos, git HTTP server wiring, mac-primary run.
- P5-01: macOS menu spec; enabled rules from repo state/selection/filter; split buttons; branch/repo popovers;
  banners; layout state with remembered splitters; most of the 39 + 39 menu/toolbar E2E cases.
- P3-03/P3-04: 100k-commit timing test.
- Script-hook bridging deferred.

## 4. Blocked (cannot be done in this container)

| Step | Reason |
|---|---|
| P0-02 Spike A (viewports, native macOS menu) | needs macOS display |
| P0-03 Spike B (100k-commit grid) | needs macOS display |
| P0-04 Spike C (diff viewer) | needs macOS display |
| P0-05 Spike D (control channel on mac) | needs macOS; Linux part done under P4-05 |
| P0-06 Spike E (askpass with the binary) | needs macOS and Windows |
| P0-07 `$SRC` baselines (perf numbers, real v1.2 data files, fixture recipes) | needs `$SRC` running on macOS; `fixtures/data/v1.2` missing |
| P8-04 native macOS skin, P8-06 owner sign-off | macOS + owner |
| P9 Windows/Linux E2E and visual | Windows machine; Linux run possible later |
| P10-01/02/05/06/08 perf, soak, data continuity, installers, release | three OSes, signing, owner |
| Native folder picker, native askpass on macOS | platform code not testable here |

## 5. What is next (recommended order)

1. **Reference material:** Electron screenshots + layout dumps into `parity/` (`electron-native/` = new layout, `electron-classic/` = old) (in progress, see its README).
2. **Close P4 gaps that work on Linux** (context-menu drawing, message sheets, tooltip wiring, column resize, split
   persistence, fonts/icons/spacing, CI key check, e2e drag/wheel), each with mutants.
3. **P5-02..P5-06** (graph cell painter, ref labels, left panel, lower pane, refresh, full dashboard), comparing each
   screen with `parity/` (`electron-native/` = new layout, `electron-classic/` = old) and porting the matching E2E suites.
4. **P6** daily dialogs (commit, branch/tag, stash, fetch/pull/push/clone) and `user_flows` 3×.
5. **P7** remaining dialogs and the 14 settings pages; **P8** parity pass using the screenshots.
6. **Needs other machines:** macOS (P0-02..07, P8-04), Windows (P9-01/03/05), then P10.

Rule kept throughout: each completed step is committed and pushed to `rust_migrate`; commits are Conventional with a
`Refs:` footer and no AI trailer.

## 6. Resource track (added 2026-12-19): memory, idle CPU, start-up, bundle size

Plan: `resource/PLAN.md` (cards `RES-*`, method of the ShareX Rust resource plan, adapted to this app); board and evidence:
`resource/STATUS.md`. **No card is started and nothing about RAM, CPU, start-up or size has been measured on this app yet.**

What can go wrong, first:

1. **Every gate number is a proposal.** They come from ARCHITECTURE §16 where it has one and are estimates otherwise. `RES-M5`
   writes the real baseline; the owner signs the gates (RD1) before any card reports a result.
2. **The machine is not ready for measuring.** On 2026-12-19 the data volume was 97 % used (12 GiB free) and another session's timing
   run was loading the Mac (load average about 3). A release build or a measurement taken now would be wrong or would not fit (STOP-0).
3. **The e2e suites run in the debug profile**, so their memory numbers show growth, not magnitude. Absolute numbers need a plain release
   build; `xtask e2e --release` is part of `RES-M1`.
4. **No release profile exists** (`Cargo.toml` has no `[profile.*]`): the largest cheap size win is untouched, and adding it changes every
   later number, so the baseline binary is frozen first.
5. **The renderer is glow (OpenGL), not wgpu** as ARCHITECTURE SD1 says: an owner decision (RD6) recorded in `stages/README.md` §6.
6. **`$SRC` baselines (P0-07) are BLOCKED**, so "idle memory ≤ `$SRC`" stays NOT VERIFIED (owner).

Decided in the plan: the ShareX "UI stack on demand" design is **not adopted** (GitExt has no tray or resident mode); `P10-01` and `P10-02`
consume the resource track's final report and soak suites instead of building a second harness; the execution contract (EC1-EC15) is
`RULES.md` §7 and the execution mode is direct, without sub-agents (`RULES.md` §6.7).
