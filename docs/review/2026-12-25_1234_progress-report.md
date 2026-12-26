# Rust migration: progress report

Report date: 2026-12-25. Branch `rust_migrate`. Evidence below comes from the real app on macOS (arm64), driven by the e2e suites. The board per step is
[`stages/README.md`](../plan/05-rust-migration/stages/README.md) §5; where the two disagree, the board wins. Evidence per card: [`parity/STATUS.md`](../plan/05-rust-migration/parity/STATUS.md). Test cases: `apps/gitext/tests/e2e/E2E-REPORT.md`.
(The report of 2026-12-18, Linux only, is in git history.)

## 1. What can go wrong with this status (read first)

1. **Windows is not started and the classic (Windows-style) look is on hold** (owner). Linux runs (P9-02, P9-04); its results are in `E2E-REPORT.md` "Linux",
   the numbers in this report are from macOS.
2. **The app is not packaged.** It runs from a build folder: no installer, no signing, no Finder "open with", no `gitext://` links (P10-06).
3. **Not tried by hand:** a press on the system menu bar, real Finder drag, the system's own file panels, opening the real Finder, Terminal and browser,
   VoiceOver. The tests use stand-ins for them.
4. **Five resource limits are missed** (§4); the owner signed the limits and leaves these open.
5. **Red tests:** four in core, all known; the cause of the HTTP clone one is not known ([`resource/STATUS.md`](../plan/05-rust-migration/resource/STATUS.md) "Final test run").
   One app test failed once in three rounds. The compose and file-watcher tests hang when run from inside `target/` and are not run.

## 2. Status

| Part | Status |
|---|---|
| P1 to P4 (git layer, core, platform, UI kit) | DONE for macOS; "PARTIAL" on the board means the runs on three systems; Windows is not started |
| P5 Browse window | DONE for the native look; find bar deferred (owner) |
| P6 Commit, stash, branches, pull, push, clone | DONE for the native look |
| P7 All other dialogs, settings, hotkeys, scripts, search | DONE for the native look, with the differences in §3 |
| P8-01, P8-02 Pictures, window sizes | DONE |
| P8-03 Classic look | ON HOLD (owner) |
| P8-04 Native look compared with the original | DONE; the Dock badge, the edited dot and Quick Look since `03d60f0` |
| P8-05 Keyboard and accessibility | DONE by test; VoiceOver NOT TRIED |
| P8-06 Owner's sign-off | APPROVED by the owner, 2026-12-25 (native look, light and dark) |
| Resource track | Measured and closed for now, 2026-12-25: five limits missed, nine cards on the "later" list (owner); board in [`resource/STATUS.md`](../plan/05-rust-migration/resource/STATUS.md) |
| P9 Linux | System parts work, app suites PARTIAL: see the board |
| P9 Windows | TODO, waits for a Windows machine (owner) |
| P10 Release | NOT STARTED |

## 3. Differences from the original that stay unless the owner says otherwise

- Avatars are initials; pictures are not downloaded (owner). "Check for updates" is hidden (owner). About and Changelog are dialogs.
- A script's arguments: a commit's text never ends an argument. The external diff tool compares two picked commits with each other. A repository that opens
  late stays behind the one chosen after it, and a wheel turn does not scroll the next repository (owner, all four).
- A commit diff whose old text cannot be read is an error; the original shows the whole file as added (owner).
- File lists select one file, the original several; their rows have no tooltips. Lists have no placeholder rows while loading, and those of Stash, Compare,
  Rebase, Reset changes, Remotes and Worktrees no Retry (opening the dialog again reads again).
- "Select in left panel" selects one ref, the original all of the commit's. Go to commit searches 5,000 commits past the loaded ones.
- Dialogs cannot be resized. View patch and Reflog block the window behind them. The Create tag dialog is 61 px higher.
- Later (owner): Light+, Dark+ and colour-blind palettes, tooltips of the settings, arrow keys in submenus, dragging files out.

## 4. Resource track: memory, idle CPU, start-up, bundle size

Plan: [`resource/PLAN.md`](../plan/05-rust-migration/resource/PLAN.md) (cards `RES-*`, method of the ShareX Rust resource plan, adapted to this app); board and evidence:
[`resource/STATUS.md`](../plan/05-rust-migration/resource/STATUS.md).

What can go wrong, first:

1. **Memory after long use is still too high:** 61 MB grows to 101 MB in a working session (limit +10 %; it was 222 MB). After closing one large repository the app
   was seen to free its data while macOS kept counting it; for the whole session this was not looked at. The system call that should give it back does nothing on this macOS (BLOCKED).
2. **Also missed:** 50 times open and close grows 8 MB (limit 2); 17 threads with a repository open (limit 12); first status of 10,000 files 212 ms (limit 150).
3. **Better than before:** 100,000 commits scrolled 1,200 to 160 MB and 94 to 3.7 ms per frame; program 20.9 to 16.5 MB; threads on the Dashboard 12 to 7.
4. **Measured once, with the Mac in normal use.** The comparison with the original's memory is NOT VERIFIED (P0-07 is blocked). The CI job never ran (nothing is pushed).

Decided in the plan: the ShareX "UI stack on demand" design is **not adopted** (GitExt has no tray or resident mode); `P10-01` and `P10-02`
consume the resource track's final report and soak suites instead of building a second harness; the execution contract (EC1-EC15) is
`RULES.md` §7 and the execution mode is direct, without sub-agents (`RULES.md` §6.7).
