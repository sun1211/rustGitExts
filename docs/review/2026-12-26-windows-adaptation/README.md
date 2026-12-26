# Windows adaptation review, 2026-12-26

Branch `windows-adapt` (from `main` @ `b463e99`). Windows only; macOS and Linux were not worked on and **not run**.

Machine: Windows 11 Enterprise 10.0.26200, i7-12700H (14 cores / 20 threads), 34 GB RAM, Intel Iris Xe + RTX 3060, screen at 150 %
scaling, git 2.56.1.windows.2, Rust 1.97.0.

## Update: merged with `main` (`92051ab`)

- **Menu (section 2 is settled):** `main` shows the Mac menu's items in a strip inside the window on systems without a menu bar
  (its recorded owner decision of 2026-12-25). The merge keeps that, which is choice B; this branch's Windows-menu strip is gone.
- After the merge: clippy (with and without `gitext/e2e`), format, `layers`, `idle-audit` and `resource-rules` pass; app unit tests 28/0; the
  other unit and integration tests 2960 passed, 1 failed. That one (file names Windows does not allow) was then changed and **not re-run**.
- **E2E and performance were not re-run after the merge.** The numbers below are from before it.

## 1. Verdict

- The app did not compile on Windows before this branch. It now builds, starts and works with a real repository.
- Unit and integration tests and the quality gates pass (section 4).
- **E2E does not pass** (section 5). One cause needs your decision (section 2).
- **Idle CPU and thread count are over the project's limits** (section 6). The cause is not known.

## 2. Decision needed: which menu should Windows show?

Before this branch Windows had **no menu bar at all**. Commit `9430e5e` draws the original program's Windows menu inside the window.
That menu has other item ids and fewer commands than the Mac menu (no stash, fetch, bisect, blame or compare entries), and the E2E
suites are written against the Mac menu.

Evidence (same machine, same suites, menu commit switched off and on):

```
with the menu commit:    targets 60 passed 501 failed 126      (the 31 failing suites are inside this)
without it, 31 suites:   targets 31 passed 312 failed 80
e2e_menu_bar:  (1, 8) with,  (8, 1) without        e2e_menu_dialogs: (2, 6) with,  (7, 1) without
```

Why this supports the conclusion: only the menu code differed between the two runs, so the difference (46 cases) is caused by it:
missing menu items, and a strip 22 px high that moves everything below it (`Rust 74.0, Electron 52.0`).

| Choice | Effect |
|---|---|
| A. Keep the Windows menu (now) | Matches the original on Windows and the P9 plan ("menu strip in the window"). Commands missing from it are reached by toolbar, right-click and keys. Menu E2E cases need Windows versions. |
| B. Show the Mac menu's items in the strip | Every command is in the menu and the menu E2E cases can run. Layout cases still differ by 22 px. Not the original's Windows menu. |
| C. Remove the strip | E2E closest to macOS. Windows has no menu bar again. |

## 3. What was found and fixed

| # | Problem | Evidence (verbatim) and why it shows the problem | Commit |
|---|---|---|---|
| 1 | Did not compile | ``error[E0433]: cannot find `unix` in `os` `` at `history-ops\src\lib.rs:398`: Unix-only API in code built everywhere | `09e822f` |
| 2 | **Security:** a path such as `/etc/hosts` could leave the repository (Quick Look / Open File) | test `quick_look_says_why_and_refuses_what_is_not_in_the_repository` failed with `{"path":"/etc/hosts"}`: on Windows it counts as relative, and `join` leaves the repository | `562bc7d` |
| 3 | Tests assumed Unix (line endings, permissions, `pgrep`, separators, git 2.56 wording) | first run: `passed 2898 failed 38` | `cc2a3a9` |
| 4 | Quality gates could not run | `layers: cannot read cargo metadata`: `\` paths did not match | `abb1974` |
| 5 | Cancel left git's child processes running; console windows flashed | cancel tests in `operations` failed before, 5/0 after adding a Windows Job Object | `514a763` |
| 6 | "Show in Explorer", "Open terminal", links did nothing | the Windows build used the "unsupported" implementation | `db3ebfa` |
| 7 | No menu bar | see section 2 | `9430e5e` |
| 8 | A window saved on a monitor that is gone opened off screen | `still off every display: WindowInfo { outer: [21844.666015625, 21844.666015625, ...` → E2E `restore_06` passes after the fix | `e911798` |
| 9 | E2E setup used `\\?\` paths, unescaped `\`, and one clone test cloned a folder into itself | `fatal: could not create leading directories of '//?/C:/...'`; `You appear to have cloned an empty repository` for a source meant to be missing | `a6b7955` |
| 10 | Refreshes with nothing to show, also for build output in ignored folders | raw events `Modify(Any) [".git\\logs"]`, `Modify(Any) ["dist"]`: Windows reports the parent folder; 6 watcher tests failed, pass after | `5506eb6` |
| 11 | Two breaks of the project's resource rules, both from commits 6 and 7 | `no-unnamed-thread ... 1 offenders`, `no-bare-repaint ... 2 offenders` → 0 | `886ac8c` |
| 12 | Resource fixtures could not be built | `resource: The system cannot find the path specified. (os error 3)` | `8831d56` |

**For your approval:** commit `514a763` adds a direct dependency, `windows-sys` 0.61 (already in `Cargo.lock`), and `e911798` turns on
one more of its features. The unsafe code is only under `crates/platform/src/native/`. Commit `886ac8c` raises one repaint
allowance in `xtask/resource-allow.toml` from 1 to 2.

## 4. Unit, integration and gates

| Check | Result |
|---|---|
| `cargo test --workspace --exclude gitext` | before fix 10: 2931 passed, 6 failed (all watcher). After it `gx-platform` watcher targets: 55/0 and 14/0, three times. Full workspace not repeated after fix 10. |
| `cargo test -p gitext --lib --bins` | 28 passed |
| `cargo xtask layers` | 54 crates checked, 0 violations |
| `cargo xtask idle-audit --enforce` | 0 offenders |
| `cargo xtask resource-rules` | 0 offenders |
| `cargo clippy --workspace --all-targets -- -D warnings` (also with `gitext/e2e`) | clean |
| `cargo fmt --all --check` | clean |
| `cargo xtask ci` as one command | NOT RUN |

## 5. E2E

Full run on the final code (`8831d56`), one test at a time, 2026-12-26, about 2 hours:
`cargo test -p gitext --features e2e --no-fail-fast -- --test-threads=1`

| Run | Passed | Failed |
|---|---|---|
| First full run (`9430e5e`) | 501 | 126 |
| Final full run (`8831d56`) | 520 | 108 |

Both totals include the 56 unit tests of the app (28 in the library, 28 in the program). 26 test targets have at least one failure.

19 cases that failed in the first run pass now (clone, credential helper, worktrees, saved window position, app start). One case failed only
in the final run: `p6_04_01_create_branch_dialog` (the new branch was not there when the test looked). Run alone three times it passed 2 and
failed 1, so it is **intermittent**; the cause is not known.

| Suite | Passed / failed | Main reason |
|---|---|---|
| layout | 85 / 31 | macOS reference layouts and labels; the menu strip's 22 px (24 failed with the strip off) |
| hotkeys_defaults | 11 / 13 | tests press the macOS Cmd/Option keys |
| menu_bar | 1 / 8 | macOS menu items and ids (section 2) |
| menu_dialogs | 2 / 6 | dialogs are opened from macOS menu items (section 2) |
| scripts | 13 / 6 | user scripts are `.sh` files; menu items |
| settings | 38 / 6 | macOS key chords and layout |
| app_dialogs | 0 / 5 | menu strip (5 / 0 with it off) |
| external_tools | 1 / 5 | fake tools are `.sh` files, which Windows cannot start |
| a11y | 3 / 4 | menu strip (7 / 0 with it off) |
| hotkeys | 2 / 3 | macOS key chords |
| parity | 0 / 3 | menu strip (3 / 0 with it off) |
| repo_banner | 10 / 2 | menu strip (12 / 0 with it off) |
| repo_tools | 3 / 2 | menu strip (5 / 0 with it off) |
| view_menu | 1 / 2 | macOS key chords and menu |
| bisect | 9 / 1 | menu strip (10 / 0 with it off) |
| browse_layout | 11 / 1 | menu strip (12 / 0 with it off) |
| command_log | 1 / 1 | macOS key chord |
| dashboard | 15 / 1 | Windows paths are not shortened to `~` |
| file_list | 3 / 1 | menu strip (4 / 0 with it off) |
| grid_columns | 4 / 1 | menu strip (5 / 0 with it off) |
| grid_selection | 1 / 1 | menu strip (2 / 0 with it off) |
| long_history | 2 / 1 | the test uses a Unix process tool |
| open_parent_folder | 5 / 1 | a path over the Windows length limit, with git's system settings off in tests |
| toolbar_widths | 2 / 1 | toolbar inset differs from macOS |
| window_details | 4 / 1 | macOS key chord (Command+Period) |
| worktrees | 14 / 1 | the layout expects long paths to wrap |

All other suites pass. The reasons are sorted by suite from the error messages and from the run with the menu strip switched off (that run
was made before the last fixes); **not every failed case was examined one by one**, so a real Windows defect may still be among them.

## 6. Performance and resources

`cargo xtask resource --scenario` is **BLOCKED** on Windows: `resource: cannot start uptime: program not found` (it also needs `footprint`,
`ps`, `top`). Measured with `measure.ps1` in this folder instead (release build; raw data in the two `.csv` files). Times come from the
app's own marks. **The limits were written for macOS**; memory here is the private working set, not macOS "footprint", so memory and
size comparisons are indications only.

| Measure | Limit (hard) | Windows | Verdict |
|---|---|---|---|
| Start to first frame | 500 ms | 200–263 ms | within |
| Open to first rows, 100,000 commits | 300 ms (goal 200) | 219 ms (1 run) | within |
| Open to first status, 10,000 files | 150 ms | 442 ms (1 run) | **over** |
| Idle CPU, % of one core, 2 min window | 0.05 | 0.34–0.56 | **over** |
| Threads, Dashboard / repository | 8 / 12 | 6 / 14–17 | Dashboard within, **repository over** |
| Private memory, Dashboard | 80 MB | 78–79 MB | within, little margin |
| Extra memory with a small repository | 20 MB | 8–13 MB | within |
| Full working set, for information | none | 155–174 MB | much higher than the private part |
| Program size | 16.5 MB (macOS build) | 21.3 MB | not comparable |

Not known: why idle CPU is above the limit, and whether driver threads explain the thread count. Not measured: wake-ups, a long
working session, open and close 50 times, a 5 MB diff, frame time while scrolling.

## 7. Not verified, and known limits

- Not tried on a real desktop: Explorer reveal, open terminal, open link, a real HTTPS login, more than one monitor, that the release
  build shows no console window.
- Custom user scripts and a custom difftool/opener on Windows: the E2E cases use `.sh` files that Windows cannot start, so these
  features are **not verified**.
- Windows refuses to rename or delete a folder that has a watched folder inside it, so while GitExt is open such a rename of a
  repository folder can fail. Seen in a test that renamed `.git`; not fixed.
- P9 names the classic skin as the only Windows skin; the app still starts in the "native" layout. Not changed.
- Some labels and shortcut texts still speak of macOS ("Terminal application (macOS)").
- The Dashboard shows full paths, not `~\...` (test `dash_13`).
- No Windows installer or signing was looked at.
- During the first test run real Git Credential Manager windows opened for fake test logins. Tests now ignore the system git
  configuration on Windows.

## 8. Tasks

| Task | State |
|---|---|
| New branch, a commit for each task | DONE |
| Analyse, review and adapt for Windows | DONE, except the items in sections 2 and 7 |
| Keep other platforms working | NOT VERIFIED: changes are behind `cfg(windows)` or neutral, nothing was run on macOS or Linux |
| E2E check | DONE (run and sorted); E2E **does not pass** |
| Performance testing | DONE with `measure.ps1`; the project's `xtask resource` scenarios BLOCKED |
| Resource consumption | DONE for memory, CPU, threads, size; wake-ups NOT STARTED |
| Review folder under `docs\review` | DONE |
| Push branch | DONE once `windows-adapt` is on `origin`; the pull request is opened from the compare page |
