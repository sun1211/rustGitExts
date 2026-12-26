# 4. Performance on Linux (RAM, CPU, idle, active)

## Verdict

- **At rest the app is quiet:** 0 % CPU and 0 wake-ups a second in all five idle states; 39–48 MB of its own memory.
- **Active work is where it costs:** scrolling 100,000 commits uses about 3 of 4 cores, **92 % of that in software drawing** (no GPU here).
- **4 of 21 limits fail:** threads (2), program size, and first rows of a 100,000-commit repository **when git's `commit-graph` file is missing**.

## How it was measured

Machine: cloud container, 4 cores Intel Xeon 2.3 GHz, 16 GB, Ubuntu 24.04, X11 on a virtual display, software OpenGL (llvmpipe). Release build of `d8b805a` product code.
This is **not** a desktop session: no window manager, no GPU, no other desktop programs. Load average before the run: 0.86.
The limits in `xtask/budgets/resource.toml` were set for a Mac; no Linux limits exist.

```bash
xvfb-run -a -s "-screen 0 1600x1200x24 -noreset" cargo xtask resource --window 120 --scenario size,start-window,start-repo,start-wide,wake-open,idle-dashboard,idle-demo,idle-linear-10k,idle-linear-100k,idle-wide-10k-files,open-close-50,session-soak,git-burst,scroll-100k,diff-5mb
```

Values are medians (3 or 10 runs). **Own memory** = private dirty pages + swap. RSS/PSS also count shared libraries.

## Idle (window open, nobody touching it, 120 s)

| State | CPU % of a core | Wake-ups/s | Own memory MB | RSS MB | PSS MB | Threads |
|---|---|---|---|---|---|---|
| Dashboard | 0 | 0 | 39.4 | 124.8 | 120.0 | 12 |
| Small repository | 0 | 0 | 46.7 | 132.7 | 127.9 | 17 |
| 10,000 commits | 0 | 0 | 47.5 | 133.1 | 128.3 | 20 |
| 100,000 commits | 0 | 0 | 47.9 | 133.4 | 128.5 | 20 |
| 10,000 files | 0 | 0 | 45.3 | 130.3 | 125.5 | 17 |

## Active

| Action | Time | Memory | CPU |
|---|---|---|---|
| Start to first frame | 56 ms (p95 59) | | 50 ms CPU time |
| Open 10,000-file repository, to status | 94 ms after open | | |
| Second launch shows its repository | 22 ms | | |
| Open 100,000 commits, to first rows | **about 110 ms with `commit-graph`, 385 ms without** | | |
| Scroll to the end of 100,000 commits | 24.9 s; frame p95 7.5 ms | 47.9 → 139.7 MB | 75.3 CPU-seconds |
| Open a 5 MB diff | 118 ms (105–139); frame p95 6.2 ms | 46.6 → 68.2 MB, peak 155.6 MB | |
| Burst of git changes | shown after 670 ms, 1 git process; frame p95 6.4 ms | | 1.0 CPU-second |
| Long working session | | 47.4 → 51.2 MB at rest (+8.0 %), 80.4 MB while busy | |
| 50 × open and close a repository | | +1.3 MB; ends 1.7 MB above the start | |

### CPU and RAM over time (second pass, 1 run each, sampled every 0.5 s)

| Scenario | Peak CPU (100 = one core) | Peak RSS MB | Peak own memory MB | Peak threads |
|---|---|---|---|---|
| idle-dashboard | 6 | 124 | 40 | 12 |
| idle-linear-10k | 56 (while loading) | 134 | 48 | 24 |
| git-burst | 147 | 137 | 50 | 24 |
| diff-5mb | 185 | 156 | 68 | 23 |
| open-close-50 | 212 | 137 | 50 | 31 |
| session-soak | 320 | 230 | 143 | 35 |
| scroll-100k | 320 | 228 | 142 | 27 |

`start-repo` lives shorter than two samples, so its file is empty: NOT MEASURED by this method.

Scroll CPU by thread (`raw/timeline/scroll-100k-threads.txt`): `llvmpipe-0..3` 17.9 + 17.9 + 17.7 + 17.6 s, app main thread 5.7 s, all 77.6 s.
`llvmpipe` threads are Mesa drawing on the CPU. With a graphics card this work moves off the CPU; **that case was not measured**.

## Failed limits

| Limit | Measured | Allowed | What it means | What to do |
|---|---|---|---|---|
| Threads, Dashboard (T2d-s0) | 12 | 8 | 4 are `llvmpipe` here | set a Linux limit that leaves out software drawing (owner) |
| Threads, repository (T2d-s1) | 20 | 12 | same | same |
| Program size (T4a) | 25.5 MB (7.8 MB as xz) | 16.6 MB | the limit is the Mac program's size | set a Linux limit (owner) |
| First rows, 100,000 commits (T3b) | 385.6 ms | 300 ms | see below | decide whether the first open without `commit-graph` must meet the limit |

**T3b, checked three times on an idle machine:**

| State of the fixture | `first_rows` from start (10 runs, median) | Minus `repo_opened` |
|---|---|---|
| As first measured (no `commit-graph` yet) | 446 ms | 386 ms |
| After the app had written `commit-graph` | 171 ms and 177 ms | about 110 ms |
| `commit-graph` deleted again | 447 ms | 385 ms |

So the number depends on that git file, not on machine load. The app writes it in the background (`features/domain/revisions/src/commit_graph.rs`);
in this scenario the app is closed before that happens. A user sees the slow case on the first open of a large repository that has none.

**The benchmark tool has an order effect:** its result depends on whether an earlier scenario left a `commit-graph` in the shared fixture.
Delete `target/resource/fixtures` before comparing T3b between two versions.

## Compared with the earlier Linux record (`resource/STATUS.md`)

| | Before | Now |
|---|---|---|
| Dashboard memory | 39–40 MB | 39.4 MB |
| Bytes per loaded commit | 960 | 963 |
| Memory after long session | +6.2 % | +8.0 % (limit 10 %) |
| 50 × open/close growth | 1.3–1.4 MB | 1.3 MB |
| Idle CPU / wake-ups | 0 / 0 | 0 / 0 |
| 5 MB diff | 142 ms | 118 ms |
| Scroll frame p95 | 16.1 ms | 7.5 ms |
| First rows, 100,000 commits | 137–178 ms | 110 ms or 385 ms (above) |

The product code is the same in intent, but the machine is not (2.1 vs 2.3 GHz) and the old commits are not in this repository's history,
so these differences are **not** proven code changes.

## Code paths that redo work on every frame (read, NOT measured)

egui redraws on every mouse move, scroll or key press. These rebuild their data each time (from a static review; I checked the quoted lines exist):

| Where (`crates/screens/src/`) | Verbatim | Grows with | What to do |
|---|---|---|---|
| `left_panel.rs:573` | `let visible = rows(&input, &state.sidebar);` | number of branches and tags | keep the result until refs or filter change |
| `revision_grid.rs:519,534` | `refs_by_object.entry(...).or_default().push(r);`, `.position(\|r\| r.object_id.as_str() == head)` | refs, loaded commits | same |
| `revision_grid.rs:579` | `children: children_of(&data.page.revisions, ...)` | depth of the selected commit | same |
| `commit_patch.rs:284` | `let longest = hunks` (walks all diff lines) | diff size | compute once per diff |
| `file_tree_tab.rs:600` | `let lines: Vec<&str> = text.lines().collect();` | file size | same |
| `diff_tab.rs:263` | `changed_files(view, session, p)` | number of changed files | same |

No benchmark here moves the mouse over a repository with many refs, so their cost is unknown. Measure before changing.

## Not measured

A real desktop with GPU, Wayland, a hidden or minimised window (`idle-hidden`, `idle-matrix` are macOS only), disk I/O, battery,
kernel inotify memory in repositories with large ignored folders, more than one repository tab at once over time.

Raw data: [`raw/resource/`](raw/resource/) (JSON per scenario, `run.log`, `check.txt`), [`raw/timeline/`](raw/timeline/) (CSV),
[`raw/sample_proc.py`](raw/sample_proc.py), [`raw/sample_threads.py`](raw/sample_threads.py).
