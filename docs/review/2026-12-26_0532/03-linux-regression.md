# 3. Does the app still work on Linux?

**Yes, as far as the tests reach.** No product file was changed by this review, so behaviour is the same as at `d8b805a`.

Machine: cloud container, 4 cores, Ubuntu 24.04, X11 on a virtual display (Xvfb 1600×1200, no window manager), software OpenGL, git 2.43.0.

| Check | Command | Result (verbatim) | Verdict |
|---|---|---|---|
| Format, lint, layer rules, tests, release check | `xvfb-run … cargo xtask ci` | `passed=3021 failed=0 ignored=1 suites=250`, `EXIT 0` | PASS |
| End to end, real window | `LP_NUM_THREADS=1 xvfb-run -a -s "-screen 0 1600x1200x24 -noreset" cargo test -p gitext --features e2e --no-fail-fast --test 'e2e_*' -- --test-threads=4` | `passed=586 failed=4 ignored=0 suites=57` | 586 PASS, 4 below |

## After the two fixes (`23b18ca`)

`cargo xtask ci`: `passed=3025 failed=0 ignored=1`. End to end, same command: `passed=587 failed=3`.
Red: the two accepted pixel cases, and `ss_05_every_toggle_explains_itself` (tooltip timeout with one render thread, as `E2E-REPORT.md` already
records; alone with four threads 3 of 3 passed). Log: [`raw/e2e_after_fixes.log`](raw/e2e_after_fixes.log).
One earlier run (`568 of 590`) is void: it was started from a shell that still had `GIT_AUTHOR_NAME=a` exported by a reproduction.

## After all fixes (`d638edc`)

`cargo xtask ci`: `passed=3035 failed=0 ignored=1`. End to end, same command: `passed=586 failed=4`.

| Case | Output (verbatim) | Alone, four render threads |
|---|---|---|
| `ui_s6_05_branch_popover_pixels` | `shadow at (393,360): Rust [231, 235, 242], Electron [226, 232, 239]` | not repeated; accepted by the owner |
| `ui_s14_02_settings_dialog_pixels` | chevron and check-detail ink boxes differ | not repeated; accepted by the owner |
| `ss_05_every_toggle_explains_itself` | `timed out waiting for the tooltip of match-case` | 3 of 3 pass |
| `a_spinner_draws_at_most_22_frames_per_second_and_stops_with_its_job` | `13.73495762064381 frames per second` (14 to 22 wanted) | 10 of 10 pass |

The last two also failed this way before the fixes (`E2E-REPORT.md`, "Linux (2026-12-25)"). Log: [`raw/e2e_all_fixes.log`](raw/e2e_all_fixes.log).

## The 4 red cases (first run, before the fixes)

| Case | Output (verbatim) | Judgement |
|---|---|---|
| `ui_s6_05_branch_popover_pixels` | `shadow at (393,360): Rust [231, 235, 242], Electron [226, 232, 239]` | known; accepted by the owner (`E2E-REPORT.md`, UI-3) |
| `ui_s14_02_settings_dialog_pixels` | chevron and check-detail ink boxes differ | known; same acceptance |
| `an_idle_app_draws_no_frames_once_settled` | `frames kept running while idle: 11 -> 16` | alone: 10 of 10 pass → load-sensitive |
| `an_idle_window_draws_no_frame_in_5_seconds` | `a repository: 3 frames in 5 s, 2 in 0.3 s`, `left: 1 right: 0` | alone: 10 of 10 pass → load-sensitive |

The two idle cases are new in this run. 10 green repeats show they are not steady bugs; they do not prove that the extra frames under load are harmless.
Repeats used four render threads and one case at a time.

## Setup problem found on the way

First run: `passed=0 failed=590`. Cause: `Library libxkbcommon-x11.so could not be loaded`. The package is listed in `README.md:167`;
it was not in the container. After `apt-get install libxkbcommon-x11-0` the run above followed.
Note: `cargo xtask ci` was green **without** the library, so CI alone does not show that the app can start.

## Not tested

A real desktop session (window manager, GPU, HiDPI), Wayland, other distributions. Windows and macOS: on hold by request.

Logs: [`raw/ci_linux.log`](raw/ci_linux.log), [`raw/e2e_linux.log`](raw/e2e_linux.log), [`raw/e2e_flake_10x.log`](raw/e2e_flake_10x.log).
