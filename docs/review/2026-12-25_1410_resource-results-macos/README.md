# Raw results of the resource measurements on macOS (2026-12-25)

What the numbers in [`resource/STATUS.md`](../../plan/05-rust-migration/resource/STATUS.md) were read from. Written by `cargo xtask resource`; only the folder of the program was cut from `"binary"`.

| Folder | Program |
|---|---|
| `before/` | the program frozen before the first change |
| `after-ac7c933/` | the final measurement |
| `after-03d60f0/` | size, start-up and idle again after the last fixes; `report.md` is the table of all limits, the other rows from `ac7c933` |

- **`"commit"` in `before/` is wrong:** the tool writes the commit of the folder it runs in, not of the program. `before/` is one and the same old program.
- **Not kept as JSON:** ten of the "before" scenarios have only their printed table (`.txt`) (middle, lowest and highest value, without the single runs).
- **Not here:** `idle-matrix` (never ran), T1c "before" (an early run, only in [`resource/STATUS.md`](../../plan/05-rust-migration/resource/STATUS.md)), and the first pass of the start-up numbers of `ac7c933`.
- `after-03d60f0/` idle files are one run with a window of 20 s; in `after-ac7c933/` `idle-linear-100k`, `idle-wide-10k-files` and `idle-hidden` are one run of 60 s.
