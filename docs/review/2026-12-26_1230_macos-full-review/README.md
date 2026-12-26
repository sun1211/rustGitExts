# GitExt on macOS: full review (started 2026-12-26 12:30)

Code: `9e9a498` (`main`). Compared with `b463e99`, the last version before the Linux work was merged. Machine: Apple M1, macOS 27.3. No app code was changed.
Windows and Linux are only listed: [`windows-linux-issues.md`](windows-linux-issues.md).

## 1. Result

- **Nothing is broken on macOS by the tests:** 3,007 of 3,008 core tests and 596 of 596 end-to-end tests pass. The one red test is caused by a git setting of this Mac.
- **Start-up and active use: the Linux merge did not make the Mac slower.** All limits measured for them are met but one: the first file status in a very large folder is still too slow, as before (F9).
- **Idle and memory after long use: OPEN.** They still have to be measured with the screen unlocked (section 4).
- **What needs attention:** section 5.

## 2. Tests

| Check | Result | Evidence |
|---|---|---|
| Tests outside the app window | **3,007 passed, 1 failed** | [`tests/`](evidence/tests) |
| End-to-end on the real app, 57 suites | **596 passed, 0 failed**, one round | [`e2e/`](evidence/e2e) |
| Format, layers, idle-audit, resource-rules | clean | [`gates/`](evidence/gates) |
| Lint, `cargo clippy` with the end-to-end code | exit 0 | run before this review began, output not kept |
| Pictures against the original | 9 of 90 within the tool's measure, **the same number as on 2026-12-25**; the owner approved the look | [`parity.txt`](evidence/gates/parity.txt) |
| `cargo deny` | fails, see F4 and F5 | [`advisories.txt`](evidence/gates/advisories.txt) |

- **The red test:** `reads_the_template_a_relative_path_names_and_nothing_when_unset_or_missing`. This Mac's global git settings name a commit template and the test expects none. Without the global settings:
  `test result: ok. 22 passed; 0 failed` ([output](evidence/tests/template-test-without-global-config.txt)). So it is the test that depends on the computer, not the app.
- **What a locked screen may have changed:** the suites that ended after 12:49, among them the seven that ran alone, ran with the screen locked. They passed.
- `cargo xtask ci` was run as its parts, not as one command.

## 3. Structure and logic

| Question | Finding | Evidence |
|---|---|---|
| Do the layers hold? | Yes | `layers: 54 crates checked, 0 violations` |
| Is a shell used, or git started past the runner? | No. Shipped code starts processes only in `crates/platform` | search for `Command::new` and shell names |
| Can work be lost? | The eight safety rules of `ARCHITECTURE.md` §12 each have a test against real git, all pass | `policy_1` to `policy_8` in [`core.txt`](evidence/tests/core.txt) |
| Is the test control channel in the shipped program? | No | `cargo tree` finds `gx-control` 0 times |
| Does anything grow without a limit? | None found; logs, open histories, diffs and searches have named limits | `MAX_…` constants |
| Is the code easy to change? | Mostly: 10 of 6,289 functions are longer than 200 lines. The largest with logic are `native_toolbar` (428) and `native_window` (360) | counted by script |

**What the Linux merge changed for the Mac**, read in the diff:

- The commit list wakes for a new date only when a date on screen changes, not every minute. Less work at rest.
- Author names and equal log texts are kept in memory once.
- Changes in linked worktrees are noticed now (a bug before).
- The two new memory functions do nothing on macOS.

## 4. Memory, CPU, idle, active

**Start-up and active use, screen unlocked, 15:22 to 15:29**, other programs open as usual, old and new version in turn. Middle value (lowest to highest); 10 runs each, scrolling 5:

| | Before the merge | Now | Limit | |
|---|---|---|---|---|
| Start to first frame | 192 ms (184 to 220) | 203 ms (184 to 221) | 500 ms | PASS |
| CPU time until the first frame | 130 ms (120 to 160) | 130 ms (120 to 160) | 500 ms | PASS |
| First rows after opening, 100,000 commits | 116 ms (104 to 129) | 118 ms (46 to 144) | 300 ms | PASS |
| Second launch shows its repository | 24 ms (15 to 33) | 22 ms (17 to 38) | 300 ms | PASS |
| 5 MB diff after the click | 38 ms (36 to 39) | 37 ms (37 to 38) | 200 ms | PASS |
| Memory with that diff open | 87 MB (87 to 89) | 87 MB (87 to 89) | none | |
| Drawing one frame while scrolling 100,000 commits (p95) | 3.0 ms (3.0 to 3.2) | 3.0 ms (3.0 to 3.1) | 16.7 ms | PASS |
| Memory after that scroll | 159 MB (159 to 161) | 143 MB (141 to 144) | none | 16 MB less |
| **First file status after opening, 10,000 files** | 308 ms (259 to 888) | **258 ms (232 to 966)** | 150 ms | **FAIL**, known (F9) |

- **Slower than before? No difference shown.** For every time in the table the two ranges overlap. Only the memory after the long scroll differs clearly, and it is lower now; the cause was not looked for.
- Many git changes at once: one git process, 140 ms CPU, seen after 684 ms, the same in both versions.
- The two times "after opening" are taken inside each run, then the middle value; the tool subtracts the two middle values and gets 319 and 260 ms for the file status.
- Raw data: [`base/`](evidence/resource/base), [`head/`](evidence/resource/head), load beside each run in [`log.txt`](evidence/resource/log.txt).

**Program size:** 16,543,000 bytes, 16 more than before the merge; limit 16,642,984. PASS. This does not depend on the screen.

**OPEN: idle, and memory after long use, have to be measured again with the screen unlocked.** `resource/PLAN.md` stops a measurement on a locked Mac. What was taken is kept in [`locked-screen/`](evidence/resource/locked-screen) and is a hint, not a result:

| Screen locked, 5 runs each | Before the merge | Now | Limit |
|---|---|---|---|
| Highest memory near the end of a long session | 146 MB | 110 MB | none |
| Memory after it and 90 s of rest | 87 MB (67 to 112) | 98 MB (80 to 102) | +10 % over 60 MB |
| Growth over 50 times open and close | 7 MB | 6 MB | 2 MB |
| Over the Dashboard after that | 14 MB | 11 MB | 10 MB |

**The memory that stays after a long session is not a leak.** In use by the app: `26895129 bytes` before, `27601025 bytes` after, 0.7 MB more. Charged by macOS: `59.8M` before, `97.8M` after. The
difference is freed memory that macOS's allocator keeps: 17 MB large empty blocks, 14 MB gaps between small blocks, 6 MB small empty blocks
([before](evidence/resource/locked-screen/vmmap-start.txt), [after](evidence/resource/locked-screen/vmmap-end.txt)). This answers "for the whole session this was not looked at" in `resource/STATUS.md`.

## 5. Findings, nothing was fixed

| # | Weight | What can go wrong | What to do |
|---|---|---|---|
| F1 | Medium | Memory after long use stays far over its limit (+10 %). It is freed memory, not a leak | Owner: change the limit to count memory in use, or allow work on how large blocks are given back |
| F2 | Low | The window's place is written directly, not through `write_atomic`. A crash in that moment loses it, only it. `ARCHITECTURE.md` I10 wants every file written atomically (`apps/gitext/src/session.rs:283`) | Use the existing `write_atomic` |
| F3 | Low | "Open" in the Diff file menu asks the disk on the window's thread (`crates/screens/src/native_window.rs:574`). On a slow network drive the window could stop for that moment; not measured. Principle P5 forbids it | Move the check into the command |
| F4 | Low | `chrono` is no longer maintained (RUSTSEC-2026-0543); no fixed version exists | Decide on a replacement before the release |
| F5 | Low | `cargo deny check licenses` fails: the project's own crates name no license | Choose a license; the README says none is chosen |
| F6 | Low | `cargo xtask ci` does not run `cargo deny`, so F4 and F5 stay unseen | Owner decides |
| F7 | Low | The README says three crates can hang on a Mac. They did not in 4 of 4 rounds ([output](evidence/tests/hang-check.txt)) | Correct the README |
| F8 | Low | One core test depends on the computer's git settings (section 2) | Give the test settings of its own |
| F9 | Medium | In a folder with 10,000 files the first status takes 258 ms after opening; the limit is 150 ms. Known and left open by the owner on 2026-12-25 (212 ms then); the merge did not cause it | Owner: allow work on it, or change the limit |

## 6. Status of each task

| Task | State |
|---|---|
| Structure and logic analysed | DONE |
| Tests on the real app | DONE, one round |
| Start-up and active use in normal use | DONE |
| Idle CPU and memory after long use, in normal use | **NOT STARTED** with a valid screen; waits for the other measurements on this Mac |
| Did the merge make the Mac slower? | Start-up and active use: DONE, no. Idle and long use: open |
| Repeat of the seven suites that ran with a locked screen | **NOT STARTED** |
| Windows and Linux listed only | DONE |
| Earlier reviews renamed by date and time | DONE, [`docs/review`](../README.md) |

**Not tested:** VoiceOver, Intel Macs, dragging from the real Finder, the system's own file dialogs, wake-ups (the counter of `top` proves nothing on a busy Mac).
