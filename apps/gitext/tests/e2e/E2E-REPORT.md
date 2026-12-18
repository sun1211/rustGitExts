# GitExt (Rust) E2E Test Report

Folder: `apps/gitext/tests/`

Same purpose and format as `$SRC` `apps/desktop/e2e/E2E-REPORT.md`: one row per suite, the latest result next to it.
Run a suite with `cargo xtask e2e --suite <name> [--repeat N]` (builds the `e2e` binary, runs under `xvfb-run` when there is no display).

## Ported suites

| Suite | Test file | Cases | Latest result |
|---|---|---|---|
| harness | `tests/e2e_harness.rs` | 10 | **PASS 20/20 runs**, 2026-12-18, Linux container, Xvfb 1280x800, git 2.43.0 (not run on mac-primary: BLOCKED, no macOS machine) |
| menu_toolbar | `tests/e2e_menu_toolbar.rs` | 1 (4 steps: Dashboard strip shows Start/Tools/Help only; repo opens → repo menus + toolbar buttons; refresh keeps history; Dashboard button hides repo menus) | **PASS 3/3 runs**, 2026-12-18, Linux Xvfb (mac-primary: BLOCKED) |
| walking_skeleton | `tests/e2e_walking_skeleton.rs` | 1 (5 steps) | **PASS 20/20 runs**, 2026-12-18, Linux container, Xvfb, git 2.x (mac-primary: BLOCKED, no macOS machine) |

### walking_skeleton steps
1. Fresh data folder: dashboard shows no `dashboard-repo` rows.
2. Fake folder picker answers with the recipe repo; `dashboard-open` opens it; the grid shows exactly the three recipe subjects, newest first.
3. `repositories.json` in the data folder contains the repository path.
4. Quit, restart with the same data folder: Recent lists exactly that repository; clicking it shows the same grid.
5. `toolbar-dashboard` returns to the dashboard.
Source cases: `dashboard.test.ts` case 1 (empty state, start links, search placeholder) is covered only in part (empty state, links, search field exist); `browse.test.ts` case 1 (menu bar, toolbars) is not covered yet.

### harness cases
1. launch_and_quit: app starts, settles, exits with status 0 on `app.quit`.
2. inspect_finds_a_widget_by_test_id_and_unknown_ids_are_absent: `ui.inspect` returns the tagged widget with a real rectangle.
3. click_counts_each_click: two `ui.clickId` calls change the label from `clicks: 0` to `clicks: 2`.
4. clicking_an_unknown_id_is_an_error_not_a_hang: error text names the missing id.
5. typing_reaches_the_focused_text_field: click + `ui.text` shows in the echo label.
6. key_chord_reaches_the_app: Backspace removes one character; an unknown key is an error.
7. engine_execute_runs_a_command_with_origin_control: `workspace.open` on a real repo opens one session; unknown command errors.
8. screenshot_writes_a_png_of_the_window: file starts with the PNG signature and is larger than 1 KB.
9. fake_folder_picker_answers_in_order_then_cancels: two queued answers then `(cancelled)`.
10. an_idle_app_draws_no_frames_once_settled: one idle second adds at most 4 frames.

## `$SRC` suites not yet ported (59 files, about 660 cases by grep; the original report counts 699 entries including `.each` rows)

| `$SRC` file | Cases (grep) | Status | Owner step |
|---|---|---|---|
| `app-dialogs.test.ts` | 36 | not yet ported | P6 |
| `auto-refresh.test.ts` | 1 | not yet ported | P5 |
| `avatar-requests.test.ts` | 1 | not yet ported | P5 |
| `branch-checkout-external.test.ts` | 1 | not yet ported | P6 |
| `branches-tags.test.ts` | 10 | not yet ported | P6 |
| `browse.test.ts` | 13 | not yet ported | P5 |
| `commit.test.ts` | 8 | not yet ported | P6 |
| `credential-helper.test.ts` | 4 | not yet ported | P6 |
| `credentials.test.ts` | 3 | not yet ported | P6 |
| `dashboard.test.ts` | 10 | not yet ported | P7 |
| `external-refs.test.ts` | 3 | not yet ported | P6 |
| `external-tools.test.ts` | 9 | not yet ported | P6 |
| `file-history-blame.test.ts` | 5 | not yet ported | P5 |
| `graph-highlight.test.ts` | 6 | not yet ported | P5 |
| `grep.test.ts` | 4 | not yet ported | P5 |
| `head-jump-on-checkout.test.ts` | 3 | not yet ported | P5 |
| `history-operations.test.ts` | 8 | not yet ported | P6 |
| `hotkeys-defaults.test.ts` | 14 | not yet ported | P7 |
| `hotkeys.test.ts` | 4 | not yet ported | P7 |
| `idle-release.test.ts` | 2 | not yet ported | P10 |
| `interface-style.test.ts` | 3 | not yet ported | P8 |
| `left-panel.test.ts` | 36 | not yet ported | P5 |
| `long-history.test.ts` | 5 | not yet ported | P10 |
| `lower-pane.test.ts` | 29 | not yet ported | P5 |
| `mac-components.test.ts` | 7 | not yet ported | P8 |
| `mac-design.test.ts` | 25 | not yet ported | P8 |
| `menu-strip.test.ts` | 39 | 2 of 39 covered (hidden menus on Dashboard, repo menus appear) in `menu_toolbar`; rest not yet ported | P5 |
| `misc-components.test.ts` | 9 | not yet ported | P6 |
| `native-dashboard.test.ts` | 9 | not yet ported | P8 |
| `native-diff.test.ts` | 6 | not yet ported | P8 |
| `native-menu.test.ts` | 15 | not yet ported | P8 |
| `native-toolbar.test.ts` | 14 | not yet ported | P8 |
| `native-ui.test.ts` | 18 | not yet ported | P8 |
| `native-windows.test.ts` | 9 | not yet ported | P8 |
| `open-parent-folder.test.ts` | 5 | not yet ported | P5 |
| `packaged-app.test.ts` | 4 | not yet ported | P10 |
| `patches.test.ts` | 5 | not yet ported | P6 |
| `perf-counts.test.ts` | 3 | not yet ported | P10 |
| `perf/scenarios.perf.ts` | 0 | not yet ported | P10 |
| `perf/soak.perf.ts` | 2 | not yet ported | P10 |
| `refresh-fetch-and-focus.test.ts` | 2 | not yet ported | P5 |
| `remote-dialogs.test.ts` | 29 | not yet ported | P6 |
| `remote.test.ts` | 8 | not yet ported | P6 |
| `render-counts.test.ts` | 3 | not yet ported | P10 |
| `repo-tools.test.ts` | 5 | not yet ported | P6 |
| `revision-dialogs.test.ts` | 29 | not yet ported | P6 |
| `revision-grid.test.ts` | 34 | not yet ported | P5 |
| `session-restore.test.ts` | 3 | not yet ported | P5 |
| `settings-dashboard.test.ts` | 14 | not yet ported | P7 |
| `settings-effects.test.ts` | 12 | not yet ported | P7 |
| `settings-help.test.ts` | 2 | not yet ported | P7 |
| `settings-pages.test.ts` | 18 | not yet ported | P7 |
| `smart-search.test.ts` | 19 | not yet ported | P6 |
| `submodules.test.ts` | 4 | not yet ported | P6 |
| `toolbars.test.ts` | 39 | 2 of 39 covered (button presence, refresh) in `menu_toolbar`; rest not yet ported | P5/P6 |
| `tools-dialogs.test.ts` | 28 | not yet ported | P6 |
| `ui-components.test.ts` | 4 | not yet ported | P6 |
| `user-flows.test.ts` | 12 | not yet ported | P6 |
| `visual/mac-visual.test.ts` | 7 | not yet ported | P8 |
