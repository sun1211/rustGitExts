# Rust migration: progress report

Report date: 2026-12-25. Branch `rust_migrate`. Evidence below comes from the real app on macOS (arm64), driven by the e2e suites. The board per step is
`stages/README.md` §5; where the two disagree, the board wins. Evidence per card: `parity/STATUS.md`. Test cases: `apps/gitext/tests/e2e/E2E-REPORT.md`.
(The report of 2026-12-18, Linux only, is in git history.)

## 1. What can go wrong with this status (read first)

1. **macOS only.** Windows, Linux and the classic (Windows-style) look are on hold (owner). Nothing in this report is about them.
2. **The app is not packaged.** It runs from a build folder: no installer, no signing, no Finder "open with", no `gitext://` links (P10-06).
3. **Not tried by hand:** a press on the system menu bar, real Finder drag, the system's own file panels, opening the real Finder, Terminal and browser,
   VoiceOver. The tests use stand-ins for them.
4. **Memory, CPU and start-up time are not measured** (§4).
5. **Known red tests, none in the app suites:** two `commit_graph` tests and the HTTP clone test in core; the compose and file-watcher tests hang when run from
   inside `target/` and are not run.

## 2. Status

| Part | Status |
|---|---|
| P1 to P4 (git layer, core, platform, UI kit) | DONE for macOS; "PARTIAL" on the board means the runs on three systems, which are on hold |
| P5 Browse window | DONE for the native look; find bar deferred (owner) |
| P6 Commit, stash, branches, pull, push, clone | DONE for the native look |
| P7 All other dialogs, settings, hotkeys, scripts, search | DONE for the native look, with the differences in §3 |
| P8-01, P8-02 Pictures, window sizes | DONE |
| P8-03 Classic look | ON HOLD (owner) |
| P8-04 Native look compared with the original | DONE except the Dock badge, the edited dot and Quick Look: BLOCKED, they need the `objc2` library |
| P8-05 Keyboard and accessibility | DONE by test; VoiceOver NOT TRIED |
| P8-06 Owner's sign-off | APPROVED by the owner, 2026-12-25 (native look, light and dark) |
| Resource track | STARTED 2026-12-25; board in `resource/STATUS.md` |
| P9 Windows and Linux | ON HOLD (owner) |
| P10 Release | NOT STARTED |

## 3. Differences from the original that stay unless the owner says otherwise

- Avatars are initials; pictures are not downloaded (owner). "Check for updates" is hidden (owner). About and Changelog are dialogs.
- A commit diff whose old text cannot be read is an error; the original shows the whole file as added (owner).
- File lists select one file, the original several; their rows have no tooltips. Lists have no placeholder rows while loading, and those of Stash, Compare,
  Rebase, Reset changes, Remotes and Worktrees no Retry (opening the dialog again reads again).
- "Select in left panel" selects one ref, the original all of the commit's. Go to commit searches 5,000 commits past the loaded ones.
- Dialogs cannot be resized. View patch and Reflog block the window behind them. The Create tag dialog is 61 px higher.
- Later (owner): Light+, Dark+ and colour-blind palettes, tooltips of the settings, arrow keys in submenus, dragging files out.

## 4. Resource track: memory, idle CPU, start-up, bundle size

Plan: `resource/PLAN.md` (cards `RES-*`, method of the ShareX Rust resource plan, adapted to this app); board and evidence:
`resource/STATUS.md`. **No card is started and nothing about RAM, CPU, start-up or size has been measured on this app yet.**

What can go wrong, first:

1. **Every gate number is a proposal.** They come from ARCHITECTURE §16 where it has one and are estimates otherwise. `RES-M5`
   writes the real baseline; the owner signs the gates (RD1) before any card reports a result.
2. **Measuring happens while the Mac is in normal use** (owner, 2026-12-25): old and new build in turn, the spread shown.
3. **The e2e suites run in the debug profile**, so their memory numbers show growth, not magnitude. Absolute numbers need a plain release
   build; `xtask e2e --release` is part of `RES-M1`.
4. **No release profile exists** (`Cargo.toml` has no `[profile.*]`): the largest cheap size win is untouched, and adding it changes every
   later number, so the baseline binary is frozen first.
5. **The renderer is glow (OpenGL), not wgpu** as ARCHITECTURE SD1 says: an owner decision (RD6) recorded in `stages/README.md` §6.
6. **`$SRC` baselines (P0-07) are BLOCKED**, so "idle memory ≤ `$SRC`" stays NOT VERIFIED (owner).

Decided in the plan: the ShareX "UI stack on demand" design is **not adopted** (GitExt has no tray or resident mode); `P10-01` and `P10-02`
consume the resource track's final report and soak suites instead of building a second harness; the execution contract (EC1-EC15) is
`RULES.md` §7 and the execution mode is direct, without sub-agents (`RULES.md` §6.7).
