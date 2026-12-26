# Review of GitExt (Rust), Linux, 2026-12-26

Reviewed code: `d8b805a`. The review itself changed no product code; **all findings were fixed afterwards** on request. Windows and macOS: on hold by request.

## Start here: what can go wrong, what to do

1. **FIXED:** eight logic defects (F1–F8), force-with-lease covering every branch, and file names read as patterns. Limits that remain
   are listed per fix. → [02](02-logic.md#fixed-after-the-review-on-request)
2. **Your call:** the Push dialog asks no separate question before deleting a ticked remote branch. → [02](02-logic.md#fixed-after-the-review-on-request)
3. **Performance (not changed):** idle is clean. First open of a large repository without `commit-graph` is slow (385 ms); scrolling uses
   3 cores without a GPU. → [04](04-performance.md)

## Reports

| File | Content |
|---|---|
| [01-structure.md](01-structure.md) | layers, sizes, structural weak points |
| [02-logic.md](02-logic.md) | 6 reproduced defects, 2 from code reading |
| [03-linux-regression.md](03-linux-regression.md) | review run: CI 3,021, end to end 586 of 590; after the fixes: 3035, 586 of 590 |
| [04-performance.md](04-performance.md) | RAM, CPU, idle, active, limits |
| [raw/](raw/) | logs, JSON, CSV, reproduction scripts |

## Tested, assumed, open

- **Tested:** the commands shown in reports 03 and 04, and the reproductions in 02.
- **Assumed:** a virtual X11 display in a container stands in for "normal operation of the OS". It has no GPU, window manager or other desktop load.
- **Open:** real desktop and Wayland; comparison with the old `$SRC` app; the per-frame costs in 04; the code review did not cover all of the code (not reviewed: parts of `git-engine`, most parsers, the watchers, abort/continue paths).
- **Owner to decide:** Linux limits for threads and program size; a delete question in the Push dialog.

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
