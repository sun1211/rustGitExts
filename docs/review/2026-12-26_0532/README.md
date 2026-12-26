# Review of GitExt (Rust), Linux, 2026-12-26

Reviewed code: `d8b805a`. The review itself changed no product code; **F1 and F3 were fixed afterwards** on request. Windows and macOS: on hold by request.

## Start here: what can go wrong, what to do

1. **FIXED:** discard could throw away, or delete, a second file (names with `[ ]`, `*`, `?`). → [F1](02-logic.md)
2. **FIXED:** "Force" on one branch force-pushed all rows of a multi-branch push. Force-with-lease still does, but the dialog never sends it. → [F3](02-logic.md)
3. **Checkout with stash can pop an old stash**; **line staging changes non-UTF-8 bytes**. → [F4, F2](02-logic.md)
4. Partial unstage fails; saving drops the executable bit; a wrong saved password repeats; one delete path lacks confirmation. → [F5–F8](02-logic.md)
5. Performance: idle is clean. First open of a large repository without `commit-graph` is slow (385 ms); scrolling uses 3 cores without a GPU. → [04](04-performance.md)

## Reports

| File | Content |
|---|---|
| [01-structure.md](01-structure.md) | layers, sizes, structural weak points |
| [02-logic.md](02-logic.md) | 6 reproduced defects, 2 from code reading |
| [03-linux-regression.md](03-linux-regression.md) | CI 3,021 passed; end to end 586 of 590 |
| [04-performance.md](04-performance.md) | RAM, CPU, idle, active, limits |
| [raw/](raw/) | logs, JSON, CSV, reproduction scripts |

## Tested, assumed, open

- **Tested:** the commands shown in reports 03 and 04, and the reproductions in 02.
- **Assumed:** a virtual X11 display in a container stands in for "normal operation of the OS". It has no GPU, window manager or other desktop load.
- **Open:** real desktop and Wayland; comparison with the old `$SRC` app; the per-frame costs in 04; F7 and F8 are not reproduced;
  the code review did not cover all of the code (not reviewed: parts of `git-engine`, most parsers, the watchers, abort/continue paths).
- **Owner to decide:** Linux limits for threads and program size; fixing F2 and F4–F8 (not started, not requested).

## Task status

| # | Task | State |
|---|---|---|
| 1 | Analyze and evaluate the structure | DONE |
| 2 | Analyze and evaluate the logic | DONE (within the coverage above) |
| 3 | Check the current logic still works on Linux | DONE (4 red cases, explained in 03) |
| 4 | Benchmarks: RAM, CPU, idle, active | DONE (virtual display; not on a real desktop) |
| 5 | Reports in a dated folder under `docs/review/` | DONE |

Notes: the folder is `docs/review/` in the repository (`~/docs` did not exist). `.log` files are force-added because `.gitignore` excludes `*.log`.
The request ended with a lone "F"; if something was cut off there, it has not been done.
