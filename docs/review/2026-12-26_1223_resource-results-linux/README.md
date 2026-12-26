# Raw results of the resource measurements on Linux (2026-12-25 and 2026-12-26)

What the "Linux" numbers in [`resource/STATUS.md`](../../plan/05-rust-migration/resource/STATUS.md) were read from. Written by `cargo xtask resource`; only the
folder of the program was cut from `"binary"`.

| Folder | Program |
|---|---|
| `linux-e5c7d23/` | the app of `e5c7d23` on Linux; `report.txt` is the table of all limits |
| `linux-after-memory-fix/` | the same after the memory fix; its `"commit"` is the one before the fix |
| `linux-ee29305/` | the whole measurement once more with the committed fix |
| `linux-82a9dc8/` | after the second round of fixes: memory, idle, scrolling and the 5 MB diff. Its `"commit"` is wrong (the runs had folders of their own); the program is the one of `82a9dc8` |
