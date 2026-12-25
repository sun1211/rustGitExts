# Resource plan: RAM, idle CPU, latency and bundle size of the Rust app

Plan to **implement, test and verify** four targets on the GitExt Rust app: low memory, no CPU when idle, fast start-up and
interaction, small bundle. It is the method of the ShareX Rust resource plan (`/Users/tam/data/ai/shareX_Rust/docs/plan/v6/PLAN_v6_improve_resource_consume.md`,
Revision 4, with `PLAN_REVIEW_ui_parity_readiness.md`) **adapted to this app**: what does not exist here was dropped, what the code
shows here was added (§0.4 lists both). The UI side of the migration has its own plan, `../parity/PLAN.md`; this plan is its sibling
and shares the method: measure first, tests first, real app, evidence, one commit per card.

- **Date:** 2026-12-19 · **Branch:** `rust_migrate` @ `05cbc1f` · **Machine:** macOS 27.3 (Darwin 27.3.0), Apple M1, 16 GiB (`mac-primary`).
- **Evidence labels:** **[M]** measured, **[C]** read in code or config, **[D]** derived, **[E]** estimate, **[NV]** not verified.
  Every estimate is a hypothesis that a card must turn into a measurement.
- **How to work:** `../RULES.md` (§7 is the execution contract of this plan: EC1-EC15), `../ARCHITECTURE.md` §9.5, §15, §16, `CLAUDE.md`.
  A card is done only when its **Accept** lines and its **real-run proof** in §10 are shown true with command output.
- **Status board and evidence:** `STATUS.md` (one row per card, same convention as `../parity/STATUS.md`).

---

## 0. Read this first

### 0.1 What can go wrong (read before the first step)

1. **Nothing about memory, CPU, start-up or size has been measured on this app yet.** Every gate number in §1.2 is a *proposal* [E]
   taken from ARCHITECTURE §16 where it has one and from the ShareX app otherwise. `RES-M5` writes the real "today" column; the owner
   signs the gates after seeing it (RD1). A card never claims a gain without a before and an after from the same command (EC6).
2. **The e2e suites run in the debug profile** (`cargo xtask e2e` runs `cargo test -p gitext --features e2e`, `xtask/src/main.rs`) [C].
   A debug build holds far more memory and burns far more CPU, so its numbers show *growth* (a leak) but never a *magnitude*. Absolute
   numbers come from a plain release build only (§6). `RES-M1` adds `--release` to `xtask e2e` for the soak suites.
3. **This Mac is shared.** While this plan was written another session's app (a different project) was running its own timing tests on
   it (load average 2.9-3.3) and the data volume is 97 % full with 12 GiB free [M, §12.1]. A measurement taken while another process
   loads the machine is spoiled, and a release build plus variants may not fit. **Changed by the owner on 2026-12-25: measure while the Mac is in
   normal use; no quiet hour.** Other work on the Mac no longer stops a card. Only a nearly full disk and a locked or sleeping Mac do (STOP-0).
   How a number is taken now: old and new build in turn (old, new, old, new …), at least 5 runs each, the median and the spread of both, and
   `uptime` beside them. A difference smaller than the spread is reported as "no difference shown", never as a gain. A miss of an absolute
   time or CPU gate under load is reported with its load, and run again once before it counts.
4. **There is no `[profile.release]` at all** [C: `Cargo.toml`, `.cargo/config.toml`]: today's release build is cargo's default (no strip,
   no LTO, 16 codegen units). Adding one (`RES-Z2`) changes every number measured after it, so `$BASE` (the binary of the plan's
   start commit) is frozen first (`RES-M5`) and every later "before" is taken at the start of its own row.
5. **Hot files are shared with the UI parity work** (`crates/ui-kit`, `crates/shell`, `crates/screens`, `apps/gitext/src/compose.rs`).
   In the parity work one shared-widget change broke other screens and was found late. Every resource row that touches those crates also
   re-runs `cargo xtask e2e --suite parity` + `cargo xtask parity` and compares with `../parity/STATUS.md` (EC11).
6. **The renderer is not what ARCHITECTURE says.** SD1 names wgpu; the app is built with eframe's **glow (OpenGL)** backend
   (`apps/gitext/Cargo.toml:16`) [C]. Apple's OpenGL is deprecated [NV on macOS 27]. This plan records it (RD6) and measures; it does not switch.
7. **`$SRC` (Electron) baselines do not exist** (`P0-07` is BLOCKED), so the existing rule "idle memory ≤ `$SRC`" cannot be judged.
   That comparison is `NOT VERIFIED (owner)` until P0-07 runs; the absolute gates here stand on their own.
8. **`panic = "abort"` is tempting for size and wrong for this app**: the kernel catches a job panic and ends the job as failed
   (`crates/kernel/src/kernel.rs:474`, invariant I9). Under abort a panic mid-operation kills the process. Measured only, default no (RD5).

### 0.2 The four targets

| # | Target | Measure (precise in §1) | Gate (proposed, RD1) |
|---|---|---|---|
| T1 | Memory as low as possible, and **flat over time** | physical footprint (`footprint -p`) in named states | S0 ≤ 80 MB; growth per loaded commit; drift after a session ≤ +10 % (the P10-02 rule) |
| T2 | **No CPU when idle** | app CPU time and interrupt wake-ups over 5 min; frames in 5 s; threads; git processes started | ≤ 0.05 % CPU, ≤ 1 wake-up/s, **0 frames**, ≤ 1 git process in 5 min |
| T3 | Start-up and the contract latencies | marks (`GITEXT_PERF_LOG`), p50 of 10 | start → first frame ≤ 500 ms; first rows 100k < 300 ms; status 10k files < 150 ms; 5 MB diff < 200 ms |
| T4 | Bundle on disk as small as possible | stripped release binary, gzip/xz | never larger than the default-profile baseline; ratchet; goal −25 % |

**A target is met only when the real app, run on this Mac with the recipes of §12.3, shows its number.** `cargo xtask ci` green
never proves a target (EC4). The order of work is §10.

### 0.3 What the code already tells (facts behind the cards, details in §3)

- Idle is partly designed in: the shell requests a repaint only while messages, due timers or jobs are pending, otherwise it sleeps until the
  next kernel timer (`crates/shell/src/app.rs:92-98`); the single-instance accept thread **blocks** (`single_instance.rs:141-150`), unlike the
  ShareX app's 20 ms poll. The weak spots are elsewhere: a 16 ms repaint loop while *any* job is pending, 4 bare `request_repaint()` calls in
  release code, six pool threads started at boot, a 2 s fallback poll in the git-dir watcher (only after a part fell back), a polling watcher that walks the whole worktree.
- Memory is not designed in yet: no cap on the grid/graph rows per commit, no budget for textures, no measurement. The command log **is** capped
  (`MAX_ENTRIES 1000`, `MAX_STORED_OUTPUT_CHARS 1_000_000`, `features/core/command-log/src/log.rs:12-14`). Avatars (network images) are not built
  yet (P7-14): the budget is set before they are, so the ShareX mistake (full-size pictures cached forever) cannot happen here.
- Size is untouched: no release profile, `default_fonts` on, `FontDefinitions::default()` kept as the fallback chain, two TLS crypto
  crates and three `quick-xml` versions in `Cargo.lock` [C].
- Observability promised by ARCHITECTURE §15 (`GITEXT_PERF_LOG` marks; frames, git processes, threads, RSS in `app.metrics`) is **not
  implemented**: `app.metrics` answers only `{frames, pendingJobs}` (`apps/gitext/src/e2e.rs:309-311`) and nothing reads `GITEXT_PERF_LOG` [C].

### 0.4 What was taken from the ShareX plan, what was not, and why

| ShareX card / idea | Here | Why |
|---|---|---|
| Method: P (measure), L, C, S, G, Z, X tracks; EC1-EC15; real-run proof per step; frozen `$BASE`; STOP table; NOT VERIFIED closed list | **Taken** (§10-§12, RULES §7) | same owner rules; the parity work already uses it |
| P1 harness `cargo xtask resource`, P2 marks, P2b counters, P3 allocation tracer, P4 baseline, P5 profile, P6 final | **Taken** as RES-M1…M7 with GitExt scenarios | measure first |
| Design B (UI stack lives only while a window is wanted), B0-B10, G0 gate, `UiWaker`, `ShellCore/AppCore`, own winit loop | **Not adopted** (RD3, closed by rule unless the owner asks) | GitExt has no tray, no background-resident mode and no hotkey overlay: every user state is "a window is open", and `$SRC` v1.2 has none either. Building a resident core + on-demand UI is a new feature and a rewrite of the loop (RULES §1.9, parity first); its win does not exist for a window app |
| Tray idle, hotkey → overlay, capture warm-up (L7), 35-capture soak, toast/overlay windows (G2, C3 deferred viewports), Screen Recording, OS notification (C6) | **Not applicable** | capture features do not exist in GitExt; dialogs here are in-window panels, not parked windows |
| `rayon` replacement (C4) | **Adapted** (RES-C3: the kernel pool is already plain std threads, but eager) | no rayon here [C: `ThreadPool` in `crates/kernel/src/jobs.rs`] |
| Accept-loop polling (C1) | **Adapted** to an idle audit (RES-C1/C4) | the accept loop here blocks; other wake sources need the audit |
| wgpu items (G1 frame latency, 8k atlas, memory hints, G3 power preference) | **Replaced** by RES-G1/G2 (glow facts) | the backend is glow |
| 7.7 MB system font read to the heap (L6) | **Not applicable** | fonts are `include_bytes!` statics (`crates/ui-kit/src/fonts.rs:16-18`), file-backed, never read to the heap |
| Thumbnails / `ThumbCache` (L1) | **Adapted** as a pre-built budget for avatars and icons (RES-L2) | avatars arrive with P7-14 |
| Release on close, idle clock (L5) | **Adapted** (RES-L4): `$SRC` has `GITEXT_IDLE_RELEASE_MS` (P7-16) and the Rust parking machine exists (P3-03/P3-04) but nothing is measured end to end | verify the promise in the real app |
| Per-commit and per-diff memory | **Added** (RES-L1, RES-L3) | GitExt's data grows with the repository, ShareX's with captures |
| Watcher and git-process cost at idle, status refresh storms | **Added** (RES-C4, T2e) | GitExt's idle work is watchers, timers and git children |
| `xtask e2e` in the debug profile | **Added** `--release` (RES-M1) | F12 |

### 0.5 Execution contract and owner answers

The rules are **RULES §7 (EC1-EC15)**: every step in the order given; no substitution, no extra work; done means shown running on the real
app; red first; before → after with the same command; nothing edited to pass; a closed list of stops; a gate prints how many items it
checked; a regression sweep after each product change; flakes, borderline gates and resuming after a break have rules too. The execution mode is direct (RULES §6.7).

Nothing in §9 has been answered by the owner yet. Defaults are written so the script can start; each is an owner decision that can be
changed at any time before the row that depends on it. **Ask them in one message before RES-M0** (§9 table).

---

## 1. Targets in detail: states, measures, gates

All numbers are **medians of 3 runs** (10 for latency) on a **plain release build** (`cargo build --release -p gitext`, with the profile
of the row under test), launched with an isolated config folder (`GITEXT_CONFIG_DIR`, `apps/gitext/src/compose.rs:32,44`) and no other heavy
app running (STOP-0). The `e2e` build is used for logic and *relative* numbers only.

### 1.1 States

| State | Definition |
|---|---|
| **S0 dashboard idle** | window open on the dashboard, fresh config folder, no repository; measured 30 s … 5 min after the first frame (the allocator needs time to settle: ShareX saw 47 MB in one run and 97 MB in another at +60 s) |
| **S1 repo idle** | one repository open, history loaded, nothing selected, nothing running, watchers on, ≥ 30 s after the first rows. Three fixtures: `demo` (the 8-commit repo of the parity pictures), `linear-10k`, `linear-100k` (§5 RES-M1) |
| **S2 after a session** | S1 reached again 90 s after the session workload of RR-SOAK (open and close 10 repositories, scroll the 100k grid end to end, select 200 commits, open 30 diffs incl. the 5 MB one, stage and unstage, stash, fetch from a local remote) |
| **S3 hidden** | S1 with the window fully behind another app (App Nap eligible) |
| **Active** | a git operation, a status refresh storm (`wide-10k-files` with 1,000 files touched) or a grid scroll |

### 1.2 Gates (all **proposed**; RD1 confirms or changes them after `RES-M5`, never after a card has a result)

| ID | Metric | State | Tool | Hard gate | Goal | Source | Today |
|---|---|---|---|---|---|---|---|
| T1a | physical footprint | S0, +30 s … +5 min | `footprint -p` | ≤ 80 MB | ≤ 60 MB | [E] | [NV] |
| T1b | footprint over S0 | S1 `demo` | `footprint -p` | ≤ S0 + 20 MB | ≤ S0 + 10 MB | [E] | [NV] |
| T1c | bytes per loaded commit | S1 `linear-100k` minus S1 `linear-10k`, over 90,000 | `footprint -p` | ≤ 1,000 B | ≤ 500 B | [E] | [NV] |
| T1d | drift after a session | S2 against S1 | `footprint -p` | ≤ +10 % (P10-02 rule) | ≤ +3 % | P10-02 | [NV] |
| T1e | growth over 50 open/close cycles of `linear-10k`; footprint after the last close | e2e-release | `footprint -p` | ≤ +2 MB; ≤ S0 + 10 MB | 0; ≤ S0 + 5 MB | [E] | [NV] |
| T2a | app CPU time over 5 min | S0, S1 `linear-10k` | `ps -o time` (10 ms steps), `top -l 2 -s 300` | ≤ 0.05 % (150 ms) | ≤ 0.01 % | [E] | [NV] |
| T2b | interrupt wake-ups | S0, S1, S3 | `top -stats idlew` | ≤ 1/s | ≤ 0.2/s | [E] | [NV] |
| T2c | frames drawn in 5 s, no input | S0, S1 | `app.metrics.frames` delta (e2e-release) | **0** (I12) | 0 | ARCH I12 | [NV]; the harness test allows ≤ 4 per second |
| T2d | threads | S0 / S1 | `ps -M` | ≤ 8 / ≤ 12 | ≤ 6 / ≤ 9 | [E] | [NV]; 6 pool threads start at boot [C] |
| T2e | git processes started in 5 min idle, running at the end | S1 `linear-10k` | `kidwatch` (release), `git_processes_started` (e2e) | ≤ 5, 0 (owner, 2026-12-25: one refresh is five short processes) | 1, 0 | P3-03 (5 min refresh) | [NV] |
| T3a | start → first frame | `start-window`, p50 / p95 of 10 | `GITEXT_PERF_LOG` marks | ≤ 500 / 700 ms | ≤ 300 ms | [E] | [NV] |
| T3b | open repo → first grid rows, 100k | `start-repo` | marks | < 300 ms | < 200 ms | ARCH §16 | [NV] |
| T3c | status refresh, 10k-file worktree | e2e-release, marks | marks | < 150 ms | < 100 ms | ARCH §16 | [NV] |
| T3d | open a 5 MB diff | e2e-release, marks | marks | < 200 ms | < 120 ms | ARCH §16 | [NV] |
| T3e | second launch with a path → repo shown in the running app | `wake-open`, p50 of 10 | marks `launch_received` → `repo_opened` | ≤ 300 ms | ≤ 200 ms | [E] | [NV] |
| T3f | scroll the 100k grid, frame time p95 | e2e-release | frame times | ≤ 16.7 ms | ≤ 12 ms | P0-03 bar | [NV]; P0-03 is BLOCKED |
| T3g | CPU time from spawn to first frame | `start-window` | `ps -o time` | ≤ 0.5 s | ≤ 0.3 s | [E] | [NV] |
| T4a | stripped release binary | `size` | `ls -l`, `strip` | ≤ the default-profile stripped baseline; ratchet +100 KB | ≤ 75 % of that baseline | [E] | [NV] |
| T4b | gzip -9 / xz -9e of it | `size` | `gzip`, `xz` | recorded | recorded | – | [NV] |
| T4c | `.app` / disk image | – | `du -sk`, `ls -l` | needs P10-06 | – | – | NOT VERIFIED (owner) |
| T4d | no size regression | CI | `cargo xtask resource --check` | ratchet | – | RES-X1 | – |

The ARCHITECTURE §16 line "idle memory ≤ `$SRC`" stays and is `NOT VERIFIED (owner)` until P0-07 exists.

**Reading rule.** T1a, T1b, T2a, T2b, T3a, T3g are read on a plain release build launched the way a user launches it (no control channel,
no `-NSAppSleepDisabled`). A card may take its before/after from the e2e-release build for relative numbers; the gate verdict is the release run.
**Borderline rule (EC14, from ShareX Revision 4).** If the 3-run median of a hard gate lies within ±10 % of its limit, seven more runs are made before
the verdict and the table shows min, median and max. The limit does not move and a median over it is a FAIL.

### 1.3 What "no CPU when idle" means in checks

1. S0 and S1: CPU delta over 5 min ≤ 150 ms and wake-ups ≤ 1/s, once with App Nap off (`-NSAppSleepDisabled YES`, the worst case) and once with it on.
2. Frames: `app.metrics` `frames` does not move for 5 s at S0 and S1 (a new stricter case; the existing harness case keeps its own limit).
3. No production thread loops on `sleep`/`recv_timeout` with a period below 1 s while nothing happens: `cargo xtask idle-audit` (RES-X2), allow-list with a reason per entry.
4. Git children: no git process starts at idle except the scheduled refresh (T2e).

---

## 2. Baseline (today)

Measured for this plan: **only the machine and the code facts** (§3, §12.1). Footprint, CPU, wake-ups, start-up and size were **not**
measured: a release build now would have run on a machine loaded by another session and on a nearly full disk (§0.1, point 3).

| Item | Value |
|---|---|
| Release profile | none (cargo default) [C] |
| Pool threads at boot | 4 `gx-io` + 2 `gx-cpu` (`compose.rs:124-125`, `jobs.rs` `ThreadPool::new` spawns all) [C] |
| Fonts | 3 Inter faces `include_bytes!` (assets 972 KB incl. icons/i18n), plus egui's default faces kept as fallback [C] |
| Renderer | eframe `glow`, features `x11 wayland default_fonts accesskit` [C] |
| `target/` of the repo | 18 GB, volume 97 % used [M] |
| Everything in §1.2 "Today" | [NV] until `RES-M5` |

`RES-M5` replaces every [NV] cell and adds `vmmap -summary` at +100 s (the categories `IOAccelerator`, `IOSurface`, `Malloc`, `__DATA`, the OpenGL
framework) so the memory that is not the Rust heap has an owner.

---

## 3. Findings behind the cards

| ID | Finding | Evidence | Card |
|---|---|---|---|
| F1 | No release profile: no strip, no LTO, no `codegen-units = 1`, unwinding on | `Cargo.toml` and `.cargo/config.toml` have no `[profile.*]` | Z1, Z2 |
| F2 | egui's `default_fonts` is on and `fonts::definitions()` starts from `FontDefinitions::default()`, keeping egui's bundled faces behind Inter on purpose ("so a glyph Inter lacks still draws") | `apps/gitext/Cargo.toml:16`, `crates/ui-kit/Cargo.toml:13`, `crates/ui-kit/src/fonts.rs` `definitions()` | Z4 |
| F3 | The backend is glow (OpenGL); ARCHITECTURE SD1 says wgpu. `main.rs` sets only the viewport (title, 1280×800, minimum 900×560) and `..Default::default()`; eframe 0.31.1's defaults are already minimal (`vsync true`, `multisampling 0`, `depth_buffer 0`, `stencil_buffer 0`, `hardware_acceleration Preferred`) but nowhere written down | `apps/gitext/Cargo.toml:16`, `apps/gitext/src/main.rs:132-138`, `eframe-0.31.1/src/epi.rs:432-436` | G1 |
| F4 | The kernel pools are fixed and eager: `ThreadPool::new` spawns every worker when the kernel is built, 6 threads at S0 | `apps/gitext/src/compose.rs:124-125`, `crates/kernel/src/kernel.rs:108-109`, `crates/kernel/src/jobs.rs` | C3 |
| F5 | While any job is pending the shell asks for a repaint every 16 ms (about 62 frames/s for a progress state that moves far slower); otherwise it sleeps to the next kernel timer | `crates/shell/src/app.rs:92-98` | C2 |
| F6 | Nine `request_repaint*` calls outside tests: shell ×2 (F5), `revision_grid.rs:610` (60 s timer for relative dates, fine), **bare** `request_repaint()` in `ui-kit/widgets/sheet.rs:202` (one-shot after the body height is measured), `sheet.rs:231` and `screens/settings_dialog.rs:727` (both beside an `egui::Spinner` while a row is pending), `apps/gitext/src/main.rs:103` (one-shot after a cancelled pick), and two in the e2e build (`e2e.rs:51,170`). `egui::Spinner` itself calls `request_repaint()` every frame it is shown ("because it is animated", `egui-0.31.1/src/widgets/spinner.rs:40`): a pending row or sheet repaints at the display rate | `grep -rn request_repaint`; the files named | C2 |
| F7 | Idle wake sources to audit: kernel timers (status 5 min, focus gate 30 s, parking); `GitDirWatcher` worker sleeps to its next deadline and polls every **2 s** only after a part fell back (`git_dir.rs` `fall_back`, `fallback_poll`); native watcher `recv_timeout(until next deadline)` (`watch/native.rs:111`); the **polling watcher walks the whole root every interval** (`watch/polling.rs:1,147-177`) and must never be chosen on macOS for a big repo. Not a finding: the single-instance accept thread blocks; its 50 ms retry runs only in a second launch (`single_instance.rs:169`) | files named | C1, C4 |
| F8 | Memory that grows with the repository is not capped or measured: grid/graph rows, diff text and galleys, blame/grep results, status entries. The command log is capped | ARCH §16 says "paged"; no per-row budget exists; `command-log/src/log.rs:12-14` | L1, L3 |
| F9 | `egui_extras` has only `svg`: icons are rasterised by egui's image loader and stay in the texture manager (`icons.rs:242`); no `file`/`http` loader, so no full-size file reaches egui by that route. Avatars (P7-14) are not built | `crates/ui-kit/Cargo.toml:15`, `icons.rs:242` | L2, G2 |
| F10 | One `catch_unwind` in production code: the kernel job runner turns a panic into a failed job | `crates/kernel/src/kernel.rs:474` | Z2 (d), RD5 |
| F11 | ARCHITECTURE §15 promises perf marks (`GITEXT_PERF_LOG`) and metrics (frames, git processes, threads, RSS); only `frames` and `pendingJobs` exist, nothing reads the variable | `apps/gitext/src/e2e.rs:309-311`; `grep GITEXT_PERF` → none | M2, M3 |
| F12 | `cargo xtask e2e` builds and runs in the debug profile; the harness idle case allows ≤ 4 frames per second although I12 says 0; two `$SRC` `idle-release` cases are "not yet ported → P10" | `xtask/src/main.rs` e2e task; `E2E-REPORT.md:49,74` | M1, C2, X3 |
| F13 | `Cargo.lock` holds both `aws-lc-rs`/`aws-lc-sys` and `ring`, three `quick-xml`, two `png`, two `objc2`; `resvg`/`usvg`/`tiny-skia` (SVG icons), `regex`, `encoding_rs`. Their size share is [NV] | `grep -c '^name = ' Cargo.lock` | Z3 |
| F14 | `$SRC` has `GITEXT_IDLE_RELEASE_MS` (drop caches and watchers of idle sessions; P7-16); the Rust parking machine and "release when parked" exist (P3-03, P3-04) but no code reads the variable and nothing measures that memory returns | `grep GITEXT_IDLE` → none; stages P3-03/P3-04/P7-16 | L4 |
| F15 | Pre-flight today: data volume 97 % used, 12 GiB free; another session's timing run on the machine; tools `footprint vmmap heap top lsof xctrace swiftc clang atos` present | §12.1 [M] | M0, STOP-0 |

---

## 4. Rules for every card

1. **Spec first.** The card's *Spec* and *Accept* are the source of truth; tests come from them, then code. No behaviour the card does not name is changed (parity first, RULES §2.1, README D1-D9).
2. **Tests.** The fewest tests that drive the real behaviour with exact outcomes hard-coded from the card (RULES §5). Each is shown **red on the current code for the right reason**, then green, then **red-checked** (break the implementation on purpose → red → restore → `diff -q`). No sleeps that hide races: wait on `app.settle`, counters or marks. Never mock the unit under test.
3. **Evidence.** Per task: criterion, method, command, **verbatim output**, verdict PASS / FAIL / NOT VERIFIED (RULES §4). A gain that was not measured says [E].
4. **Numbers come from `cargo xtask resource`** (RES-M1) on a release build, 3-run medians, with the card's before/after in `STATUS.md`.
5. **Convention.** OS access only through `crates/platform`; `unsafe` only in `crates/platform` / `apps/gitext` with `// SAFETY:` (the layers check `scan_os_code` in `xtask/src/layers.rs` scans for it); argv only from builders and never a shell; comments on every step (RULES §2.1 rule 5); no decisions in `render_*`; no secret or repository content in marks, counters or logs (RULES §2.1 rule 3); no new dependency (xtask uses argv + std only).
6. **UI parity.** A visible change keeps the design: `cargo xtask e2e --suite parity` + `cargo xtask parity` rows equal `../parity/STATUS.md`; the layout suite stays green; no reference picture or threshold changes.
7. **Gates before a commit:** `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo xtask layers`, the card's own `cargo test` command with its `N passed` line, the e2e suites the row names, the EC11 sweep (§10), `apps/gitext/tests/e2e/E2E-REPORT.md` updated for every e2e case added or re-run (CLAUDE.md rule 7).
8. **Commits:** Conventional Commits, `Refs: RES-<id>`, **no co-author or AI trailer**, one per card or per listed sub-step, made when the card is finished (not at the end).
9. **Evidence file:** the card's row in `STATUS.md` changes in the same commit, with a "`RES-<id>` detail" section holding commands and verbatim output.

---

## 5. Cards

Format: **Depends** · **Files** (existing paths checked; *(new)* = created) · **Spec** · **Test first** · **Verify** · **Accept** · **Gain** · **Risk**.

### 5.1 Track M · Measure first

#### RES-M0 · Pre-flight, frozen red list, tools
- **Depends:** — · **Runs on:** mac-primary, screen awake · **Size:** S
- **Spec:** (1) run PF-1…PF-12 (§12.1) on the day and paste them; (2) freeze the red list: `cargo test --workspace --no-fail-fast` and the suites the plan uses, run **twice**, every failing test id with its text, a test that fails once and passes once is a flake (EC13: run alone 10 times); known at the start: 17 mac-primary baselines, 2 watcher tests, 2 `compose` tests, 9 `gx-feature-status` tests that fail only from `target/debug/deps` (`../parity/STATUS.md`, UI-S14/S15 detail). The list is the comparator for every later sweep; **nothing is fixed here** (RD2); (3) copy the five real-run tools (`inject`, `winlist`, `axclose`, `preflight`, `kidwatch`; sources in Appendix D of the ShareX plan) into `resource/tools/` and compile them outside the repo; (4) the first plain release build `cargo build --release -p gitext` into `$TGT`, time and size recorded (this is also the first T4 data point).
- **Accept:** [ ] PF table with output, none red (or STOP-0 raised); [ ] red list with ids, grouped by cause, flakes named; [ ] tools compile and `preflight` prints permissions and displays; [ ] the release binary exists and starts (`$BIN --help` or a 5 s start and `kill` by pid).

#### RES-M1 · `cargo xtask resource`: harness, fixtures, release e2e
- **Depends:** M0 · **Files:** `xtask/src/resource/{mod,sample,scenario,fixtures,report}.rs` *(new)*, `xtask/src/main.rs` (task `resource`, flag `e2e --release`), `xtask/budgets/resource.toml` *(new)*, `xtask/tests/resource.rs` *(new)*.
- **Spec:** runs a built binary (`--bin`, default `$TGT/release/gitext`) in a fresh `GITEXT_CONFIG_DIR` with `GITEXT_PERF_LOG=<tmp>`; samples **only through the OS and by argv, never a shell** (RULES §2.2): `footprint -p`, `ps -o rss=,time=`, `ps -M`, `lsof -p`, `vmmap -summary`, `top -l 2 -s <n> -pid <pid> -stats pid,cpu,idlew,power,threads,ports` (no sample inside a CPU or wake-up window). Scenarios with fixed names: `size`, `start-window`, `start-repo` (CLI path argument → `first_rows`), `idle-dashboard` (S0), `idle-repo --fixture demo|linear-10k|linear-100k` (S1), `idle-matrix` (App Nap on/off × window visible/hidden, 3 runs each), `idle-hidden` (S3), `wake-open` (second launch with a path), and on the **release-profile e2e build** `open-close-50`, `session-soak` (S2), `git-burst`, `scroll-100k`. Output `target/resource/<scenario>.json` (schema in the module doc: `scenario, commit, os, machine, runs[], median, p50, p95`) and `target/resource/report.md`. `--check` reads `resource.toml` (one row per §1.2 id: `hard`, `goal`, `ratchet`) and exits 1 naming the metric when a hard gate or a ratchet is broken; goal misses are warnings. **Fixtures** (`cargo xtask resource fixtures`): `demo`, `linear-10k`, `linear-100k` (with merges), `wide-10k-files`, `big-diff-5mb`, built by `git fast-import` through argv with fixed dates and identities, cached under `target/resource/fixtures` (never committed); each prints how many commits/files it made. `xtask e2e --release` runs the suite with `cargo test --release`.
- **Test first** (fixtures copied from real command output): `reads_the_footprint_and_categories_from_footprint_output`, `reads_cpu_wakeups_threads_from_a_top_window`, `check_names_the_metric_that_breaks_a_hard_gate` (footprint 47 MB vs `hard = 40` → exit 1 and the id; `hard = 50` → exit 0), `idle_matrix_runs_each_flag_combination_exactly_once`, `fixtures_make_exactly_the_commit_and_file_counts_they_name` (red: absent). Red check: change a parser unit and the comparison.
- **Verify:** `cargo test -p xtask resource`; `cargo xtask resource --scenario idle-dashboard --runs 1` prints a table whose +30 s footprint is within **±1 MB** of a manual `footprint -p <pid>` taken the same second (both outputs pasted); `git rev-list --count HEAD` in the fixtures prints 10000 and 100000.
- **Accept:** [ ] every scenario runs once and leaves its JSON; [ ] `--check` exits 1 with T1a set below the measured value and 0 at the gate; [ ] the module doc records the exact meaning of each `top` column from one real `top -l 2 -s 10` run; [ ] `xtask e2e --release --suite harness` passes.
- **Risk:** `top` column units differ by macOS version: recorded from one real run, not assumed.

#### RES-M2 · Perf marks (`GITEXT_PERF_LOG`)
- **Depends:** M0 · **Files:** `apps/gitext/src/perf.rs` *(new)*, `apps/gitext/src/{main,compose}.rs`, `crates/shell/src/app.rs` (first-frame hook through the composition root only, RULES §3.7), `apps/gitext/tests/e2e_perf_marks.rs` *(new)*.
- **Spec:** the variable named in ARCHITECTURE §15 enables marks written to the given file (static names, a timestamp, **no path, title, setting or repository value**): `main_entered`, `git_found`, `kernel_ready`, `window_created`, `first_frame`, `launch_received`, `repo_opened`, `first_rows`, `status_ready`, `diff_ready`. Disabled = one `OnceLock` read, nothing written. Compiled into release (RD4); if refused, behind a feature `perf-marks` and a build variant in ARCHITECTURE §18.
- **Test first:** `a_start_writes_the_start_marks_in_order` (`main_entered < git_found < kernel_ready < window_created < first_frame`, each once), `opening_a_repo_writes_repo_opened_then_first_rows`, `without_the_variable_nothing_is_written`, `no_mark_holds_a_path_or_a_value` (greps for `/` and `=`). Red: no marks exist.
- **Accept:** [ ] the four cases pass and are in `E2E-REPORT.md`; [ ] a real release launch with the variable writes the marks (cat pasted); [ ] unset → no file.

#### RES-M3 · App counters on the control channel (e2e build only)
- **Depends:** M2 · **Files:** `apps/gitext/src/e2e.rs` (`app.metrics`, today `{frames, pendingJobs}`), a `CountingGitRunner` wrapper in the composition root (e2e only), `crates/control` docs of the method, `apps/gitext/tests/e2e_harness.rs`.
- **Spec:** `app.metrics` also answers static-name counters, registered at 0: `git_processes_started`, `git_processes_running`, `sessions_open`, `watchers_running`, `watcher_fallbacks` (from the existing `on_fallback` callback), `textures_allocated` (egui texture manager), `grid_rows_loaded`, `frame_time_ms_p95`. The release build has neither counters nor the method (I13).
- **Test first:** `app_metrics_lists_every_registered_name_at_zero`, `opening_the_demo_repo_sets_sessions_open_to_one_and_counts_git_processes` (exact values from a real open on real git), red: names absent. Red check: unregister a name, the test names it.
- **Accept:** [ ] cases in `E2E-REPORT.md`; [ ] `strings $BIN | grep -c app.metrics` prints `0` on the plain release build.

#### RES-M4 · Allocation tracer for blocks ≥ 1 MiB
- **Depends:** M0 · **Files:** `crates/platform/src/alloc_trace.rs` *(new, module-scoped `allow(unsafe_code)`, `// SAFETY:` on each block)*, `apps/gitext/Cargo.toml` (feature `alloc-trace`, off by default, never shipped), `apps/gitext/src/main.rs` (the `#[global_allocator]` only under the feature).
- **Spec:** a `GlobalAlloc` wrapper over `System` that appends `size, thread name, backtrace` for every allocation ≥ 1 MiB to `GITEXT_ALLOC_TRACE_FILE` (re-entrancy guard; backtrace captured before the write); built with line tables, resolved with `atos`.
- **Test first:** `logs_one_line_for_a_3_mib_allocation`, `ignores_a_900_kib_allocation`; red check: threshold 0 breaks the second.
- **Verify:** traced runs of S0 (5 s), S1 `linear-100k` (open + first screen) and a 5 MB diff; `resource/STATUS.md` names the owner of every block ≥ 1 MiB with its top 6 frames.
- **Accept:** [ ] each large block has a named owner or "not found"; [ ] `cargo tree -p gitext` without the feature has no trace code.

#### RES-M5 · Baseline report on a frozen `$BASE`
- **Depends:** M1, M2 · **Spec:** copy the release binary built from the commit before any product change of this plan to `$BASE` and record its hash. Run **every** RES-M1 scenario on `$BASE` (`--bin`), 3 runs (10 for latency), then a second run: numbers reproduce within **±10 %** (both shown). Add `vmmap -summary` at +100 s for S0 and S1. Write the "today" column of §1.2 into `STATUS.md` and list what stayed [NV] with its command. **RD1 is asked here.**
- **Accept:** [ ] every §1.2 row has a value or an explicit NOT VERIFIED with its command; [ ] second run within ±10 %; [ ] owner told which gates are still proposals.

#### RES-M6 · Start-up profile (Instruments)
- **Depends:** M2 · **Spec:** line-tables build; `xcrun xctrace record --template 'Time Profiler' --time-limit 5s --launch -- $BIN` (PF-7 proves `xctrace` works here; `sample` is unusable on this machine class); report the main thread's wall-clock timeline up to `first_frame` (top 15 frames, waiting time shown), other threads, and every child process of the start path (`kidwatch`). No fix here.
- **Accept:** [ ] the first 300 ms are explained within 20 ms; [ ] RES-S1/S2 are sized from it.

#### RES-M7 · Final measurement and report
- **Depends:** every card `DONE` or closed · **Spec:** every scenario again on the final commit's release binary (3 runs, 10 for latency, a second run within ±10 %), the §1.2 table with baseline, result, PASS / FAIL / NOT VERIFIED and the card that moved each number; update ARCHITECTURE §16 (RES-X4). A FAIL on a hard gate is STOP-5.
- **Accept:** [ ] every hard gate has a number; [ ] P10-01 and P10-02 consume this report.

### 5.2 Track L · Memory

#### RES-L1 · Memory per loaded commit, and bounds on everything that grows with the repository
- **Depends:** M3, M5 · **Files:** `features/domain/revisions`, `libs/graph`, `crates/screens/src/grid_model.rs`, whichever structures the M4 trace names.
- **Spec:** **Step 0 (no code):** list every structure that grows with repository size (log pages, grid rows, graph layout, decorations, status entries, blame/grep/search results) with its owner and whether it has a named limit and a test (conv §11.6, RULES §2.2); measure T1c from `linear-10k`/`linear-100k` and the heap by owner with `heap -s` + the tracer. Then, only for owners the numbers justify: compact types (interned ids, `u32` indices, `Box<str>`), rows kept only for loaded pages, one cache per session with a byte or entry limit as a `SCREAMING_SNAKE_CASE` const with a doc comment and a test.
- **Test first:** `a_100k_history_stays_under_the_per_commit_budget` (counting allocator, bytes per commit ≤ the signed T1c hard gate; red on today's code if over), `every_session_cache_has_a_named_limit` (table-driven over the list of step 0). Red check: raise a limit past the test.
- **Accept:** [ ] T1c measured before and after; [ ] the step 0 list is in `STATUS.md`; [ ] `linear-100k` first rows still < 300 ms (T3b) and lanes still equal `$SRC` (the graph differential test unedited).
- **Gain:** the largest single memory number in the app [E].

#### RES-L2 · Texture and avatar budget (set now, enforced when P7-14 lands)
- **Depends:** M3 · **Files:** `crates/ui-kit/src/icons.rs`, a future `crates/ui-kit/src/image_cache.rs` *(new, with P7-14)*, `crates/ui-kit/src/…` context setup.
- **Spec:** (1) `ctx.options_mut(|o| o.reduce_texture_memory = true)` where the context is created (measured, kept only if it lowers `textures_allocated` bytes or footprint, G2); (2) the **rule for P7-14**: an avatar is decoded at its display size (≤ 64 px), cached in one LRU with a **byte budget (default 8 MB)**, evicted textures are forgotten, a network image never reaches egui at source size, no `egui_extras` `file`/`http`/`image` feature is enabled (checked by RES-X2). (3) Icons: the SVG loader's textures counted in `textures_allocated`; a ceiling is set from M5.
- **Test first:** `the_image_cache_never_exceeds_its_byte_budget`, `an_avatar_is_decoded_at_display_size` (when the cache exists); until P7-14 the row is `blocked (P7-14)`, which is not a STOP.
- **Accept:** [ ] icon texture count and bytes recorded; [ ] the P7-14 row in the stage README names this card.

#### RES-L3 · Diff view memory
- **Depends:** M3, M5 · **Files:** `libs/diff-model`, `crates/screens/src/diff_model.rs`, `diff_tab.rs`.
- **Spec:** measure peak and settled footprint when a 5 MB diff (`big-diff-5mb`) opens and closes; ARCHITECTURE §16 promises a virtualised text view with cached galleys and a named size limit. Fix only what the numbers show (galley cache limit, text kept once, hunks streamed).
- **Test first:** `closing_a_5_mb_diff_returns_the_footprint_to_within_5_mb` (e2e-release, relative); red if the cache keeps it. T3d must not regress.
- **Accept:** [ ] before/after peak and settled numbers; [ ] T3d ≤ 200 ms (≤ 5 % worse than before at most).

#### RES-L4 · Memory returns when a session closes or parks (idle release, end to end)
- **Depends:** M3, M5; P7-16 for the env switch · **Files:** `features/domain/workspace` (parking), `features/domain/revisions` (release when parked), `apps/gitext/src/compose.rs`.
- **Spec:** the promise of P3-03/P3-04 and of `$SRC` `GITEXT_IDLE_RELEASE_MS` is checked in the real app: open `linear-100k`, close it, wait 60 s, footprint ≤ S0 + 10 MB (T1e). If it fails, find the owner (tracer, `heap`) and release it. **Premise check:** run the test below on today's code first; if it is already green, stop and report (STOP-2). If the allocator keeps freed large blocks (a flat footprint after close while the heap shows them free), the fix is a large-block router (`mmap` for ≥ 1 MiB) in `apps/gitext` — only with a measurement that proves retention, and the imaging-style latency gates (T3b-T3d) within 5 %.
- **Test first:** `closing_a_100k_session_returns_the_footprint_near_the_dashboard` (e2e-release, `footprint` read by the harness, ≤ S0 + 10 MB; red expected if sessions are retained), `an_idle_parked_session_holds_no_watcher` (`watchers_running` falls to 0).
- **Accept:** [ ] T1e both lines; [ ] `watchers_running` and `sessions_open` fall to 0 after close; [ ] release real run: open via the CLI path, close the window with `axclose`, footprint recorded.

#### RES-L5 · Small-allocation diet (measure first)
- **Depends:** M4, M5 · **Spec:** at S0 and S1 run `heap -s`, `vmmap -summary` and the tracer at 64 KiB; write the top 10 owners of the Rust heap and of the OpenGL/AppKit share into `STATUS.md`. One fix card per owner larger than 1 MB that is not needed at S0 (lazy init, `OnceLock`, smaller table), each with its own red test and before/after footprint. No change without a number.
- **Accept:** [ ] owners named; [ ] each follow-up lists its measured saving.

### 5.3 Track C · CPU and wake-ups: nothing runs when nothing happens

#### RES-C1 · Idle audit and `cargo xtask idle-audit` (registered in warn mode)
- **Depends:** M1 · **Files:** `xtask/src/idle_audit.rs` *(new, source scan like `layers.rs`)*, `xtask/resource-allow.toml` *(new)*.
- **Spec:** the scan lists every `thread::sleep`, `recv_timeout`, `park_timeout`, `wait_timeout`, `request_repaint_after` and `Condvar` timeout in non-test production code with a constant below 1 s; each must sit in the allow-list with a reason ("bounded by a request", "shutdown wait", "scheduled refresh", "fixed by RES-Cn"). Today's findings are F5-F7. Warn mode first (prints offenders, exit 0); each fixing card deletes its entries and the check turns enforcing **in that card's commit** (invariant I15).
- **Test first:** one failing and one passing fixture per rule (exit 1 and `file:line`); then the real repo prints its offender count (> 0, so the check can fail: EC12). Red check: add a 20 ms sleep to a production file, the check names it.
- **Accept:** [ ] the offender list in `STATUS.md`; [ ] `cargo xtask ci` runs it and stays green.

#### RES-C2 · Repaint contract (F5, F6)
- **Depends:** C1, M3 · **Files:** `crates/shell/src/app.rs:92-98`, `crates/ui-kit/src/widgets/sheet.rs:202,231`, `crates/screens/src/settings_dialog.rs:727`, `apps/gitext/src/main.rs:103`.
- **Spec:** a frame is requested only for input (egui does it), an animation with a deadline, or a state change. While a job is pending the shell repaints at the **animation period of what is on screen** (progress ≤ 10 fps = 100 ms; a spinner 50 ms), not every 16 ms. `egui::Spinner` asks for a frame on every frame (F6): the kit gets its own spinner that draws the same arc from the clock and asks for `request_repaint_after(50 ms)`, and the two call sites use it. Each remaining bare `request_repaint()` is reviewed: a one-shot with a reason (`sheet.rs:202`, `main.rs:103`) goes into the allow-list, anything that can repeat gets a deadline; after the last animation no frame is requested.
- **Test first:** `an_idle_window_draws_no_frame_in_5_seconds` (e2e-release, S0 and S1, new case: 0, I12), `a_running_job_draws_at_most_12_frames_per_second_while_it_waits`, and a kittest for each fixed site naming the event that now triggers its frame. Red today: F5. Red check: put `request_repaint()` back in `sheet.rs`.
- **Accept:** [ ] T2c = 0 at S0, S1 and with each dialog open once; [ ] CPU of an idle visible window ≤ 0.05 % (release, `top`); [ ] sheet and settings animations unchanged in `cargo xtask parity`; [ ] the old harness case still passes unedited; [ ] check `no-bare-repaint` enforcing.
- **Risk:** a screen that relied on the accidental redraw shows stale content: each fixed site carries its own test.

#### RES-C3 · Lazy worker pools (F4)
- **Depends:** M1 · **Files:** `crates/kernel/src/jobs.rs` (`ThreadPool`), `crates/kernel/src/kernel.rs:108-109`, `apps/gitext/src/compose.rs:124-125`, `crates/kernel/tests/`.
- **Spec:** start with **0 workers**; queuing a task spawns a worker when none is idle and fewer than `max` run; a worker idle for **30 s** exits. `max` stays 4 (io) and 2 (cpu): the io cap is also the limit of concurrent git processes, so it is behaviour. Thread names stay. Job semantics are unchanged (priorities, cancel, latest-wins live in `JobManager`; I9 holds).
- **Test first:** `a_new_kernel_has_no_pool_threads`, `a_burst_of_8_tasks_starts_at_most_the_pool_max_and_they_leave_after_idle` (fake clock injected), `a_task_is_never_dropped_when_the_last_worker_exits` (1,000 rounds), `a_panic_that_reaches_the_pool_does_not_kill_the_worker`. Red today: 6 threads at construction. Red check: remove the exit rule.
- **Accept:** [ ] T2d at S0 ≤ 8; [ ] the kernel invariant tests (I1-I9) unedited and green; [ ] T3b-T3d not worse than +5 %.

#### RES-C4 · Watcher cost at idle (F7)
- **Depends:** M3, C1 · **Files:** `crates/platform/src/watch/{git_dir,native,polling,ignored_folders}.rs`, `features/domain/status`.
- **Spec:** measure on S1 `linear-10k` and `wide-10k-files`: wake-ups and CPU with the native watcher, `watcher_fallbacks` (expected 0 on macOS), the 2 s fallback poll if a part fell back, the polling watcher's cost per walk. Fix only what shows: no 2 s poll while the native watch of that part works; the polling backend is never selected on macOS; the ignored-folders worker sleeps until an event. T2e is checked here (git children at idle).
- **Test first:** `a_quiet_repository_wakes_the_watchers_at_most_once_per_second_for_a_minute` (counter, e2e-release), `on_macos_no_part_falls_back_to_polling` (counter = 0, real repo). Red only if the measurement finds the problem; otherwise the card closes as "measured, no change" (EC3).
- **Accept:** [ ] wake-ups and CPU before/after at S1; [ ] T2e ≤ 5 git processes in 5 min.

#### RES-C5 · Background QoS (verdict item)
- **Depends:** C3 · **Spec:** git reader threads and watchers at `QOS_CLASS_UTILITY`/`BACKGROUND` through a `crates/platform` helper (one `// SAFETY:` call), the UI thread unchanged. Kept only if `top` power or CPU drops on the `git-burst` scenario and T3c-T3d do not worsen; otherwise `awaiting-verdict` (the owner decides to drop it).

### 5.4 Track S · Start-up

#### RES-S1 · The start path: child processes and ordering
- **Depends:** M2, M6 · **Spec:** **Step 0:** `kidwatch` on five real launches of `$BASE` lists every child process before `first_frame` and traces each to its call site (expected: the git discovery `git --version`, ARCHITECTURE §9.1 step 4; maybe more). The discovery and any other probe not needed to draw the first frame moves to a worker that the first command which needs git waits for; the first frame does not. If P5/M6 shows a child costs ≤ 5 ms, the card shrinks to "off the critical path".
- **Test first:** `the_first_frame_does_not_wait_for_the_git_probe` (slow fake runner of 500 ms: the `first_frame` mark is earlier than the probe's end), `a_command_that_needs_git_waits_for_the_probe`. Red today if the probe is synchronous.
- **Accept:** [ ] T3a improved by the measured amount; [ ] 0 children before `first_frame` or the remaining ones named with their cost; [ ] "no git ≥ 2.43" still shows the error window as `$SRC`.

#### RES-S2 · Nothing optional before the first frame
- **Depends:** S1, M6 · **Spec:** from the profile, in this order, each as its own commit with its own number: (a) loading the five v1.2 files not needed for the dashboard; (b) `install_all` of the 173 commands (registry build); (c) icon rasterisation (render on first use); (d) font atlas and `FontDefinitions` build; (e) features nobody uses at S0 built on first use. A sub-step with no measured gain is `awaiting-verdict` and not kept. A first-use latency may grow by ≤ 20 ms.
- **Test first:** per sub-step a mark-order test (`window_created` before the work moves), and `first_use_of_<x>_costs_at_most_20_ms`.
- **Accept:** [ ] `start-window` p50 before/after for each sub-step (≥ 3 runs, 10 for p50); [ ] data-file behaviour unchanged (unknown keys kept, I10); [ ] full `cargo xtask e2e` green.

### 5.5 Track G · Renderer and window

#### RES-G1 · Record and measure the renderer (F3)
- **Depends:** M5 · **Spec:** the shipped options are eframe's defaults, already minimal (F3): the card makes them explicit in one `native_options()` function (title, 1280×800, minimum 900×560, `vsync true`, `multisampling 0`, `depth_buffer 0`, `stencil_buffer 0`) and writes them in ARCHITECTURE §19; measure `vmmap` (`IOAccelerator`, `IOSurface`, OpenGL framework) of S0 at the default window size and at the largest display size, to see how much of the footprint is the GL surface and not the Rust heap. A wgpu build of the same screen is measured only as a spike (`spikes/`, outside the workspace) if the owner asks (RD6). Nothing is switched by this card.
- **Test first:** `the_native_options_are_the_ones_written_down` (reads `native_options()`; red: the function does not exist, the values sit in a struct literal with `..Default::default()`).
- **Accept:** [ ] the options and their memory effect are in `STATUS.md`; [ ] RD6 is answered or listed as open in the final report.

#### RES-G2 · Texture memory
- **Depends:** G1, L2 · **Spec:** measure `reduce_texture_memory` (L2 (1)) and the font atlas size on the first screens with the three Inter faces; set what lowers the footprint by ≥ 1 MB in 3 runs, revert what does not (numbers in `STATUS.md`).
- **Accept:** [ ] each setting kept or reverted with its number; [ ] parity rows unchanged.

#### RES-G3 · No frames and no CPU while hidden or occluded; App Nap
- **Depends:** C2 · **Spec:** with the window behind another app or minimised, frames stay 0 and wake-ups ≤ 1/s with `-NSAppSleepDisabled YES` (the worst case) and with App Nap on; fix any redraw eframe/winit still requests while occluded.
- **Test first:** `a_hidden_window_draws_no_frame_in_5_seconds` (e2e-release; the other app is brought forward with `osascript`, the harness only reads counters). **Accept:** [ ] S3 numbers in `STATUS.md`.

### 5.6 Track Z · Bundle size

Each variant is built in its own scratch `CARGO_TARGET_DIR` and **deleted after its size is read** (the disk, §0.1). A variant is kept only if it passes the **size rule**: ≥ 0.5 MB smaller, T3b-T3d medians within 5 % of before (the latency scenarios are this app's performance bench), `cargo xtask e2e --suite harness --suite walking_skeleton --release` green, no `$SRC` behaviour removed.

#### RES-Z1 · Size measurement and ratchet
- **Depends:** M1 · **Files:** `xtask/src/resource/size.rs` *(new)*, `xtask/budgets/resource.toml` (`T4a`, `T4b`).
- **Spec:** `cargo xtask resource --scenario size` reads a binary and prints bytes, `size -m` sections, gzip -9 and xz -9e (by argv; "not measured" if `xz` is absent), and with `--by-crate` the code size per crate from a symbol build (`nm -n` address deltas attributed by the demangled path; `cargo-bloat` is not installed and not to be installed). The ratchet stores the last accepted size; `--check` fails on growth beyond 100 KB; `--update-ratchet` is for a human.
- **Test first:** `sections_and_crate_attribution_from_a_fixture` (a tiny binary built in the test with two crates of known sizes, within 10 %), `the_ratchet_rejects_growth_and_accepts_shrinking`. Red check: invert the comparison.
- **Accept:** [ ] the baseline (cargo default release) sizes are recorded; [ ] the CI step prints the table.

#### RES-Z2 · Release profile matrix (F1, F10)
- **Depends:** Z1, M5 · **Files:** `Cargo.toml` (`[profile.release]`, with a comment for each setting, RULES §2.1 rule 5).
- **Variants, each alone and then the passing ones together:** (a) `strip = true`; (b) `lto = "thin"` and `"fat"`; (c) `codegen-units = 1`; (d) `opt-level = "s"` through `[profile.release.package.<name>]` for cold crates only (TLS, XML, `keyring`, `resvg`; **not** `gx-graph`, parsers, the grid); (e) `-C link-arg=-Wl,-dead_strip_dylibs`; (f) `panic = "abort"` **measured, not adopted** (RD5): `panic_boundary` test shows the kernel job test failing under abort, proving why.
- **Test first:** the table in `STATUS.md` is the test; the card fails if a column is missing (size, gzip, T3b-T3d medians, suite result). `crates/kernel/tests/jobs_panic.rs::a_panicking_job_completes_as_failed` (added if none exists) and the same under abort must fail.
- **Accept:** [ ] T4a ≤ the baseline and the goal tried; [ ] every rejected variant has its reason with numbers; [ ] debug and test profiles untouched.
- **Gain:** (a) + (b) + (c) are the usual large share [E].

#### RES-Z3 · Feature and dependency diet (F13)
- **Depends:** Z1 · **Spec:** step 0: `cargo tree -d`, `cargo tree -e features` and the by-crate table; then per change, each with bytes saved and the proof that what it served is unused: which TLS crypto provider is linked (two exist in the lock), duplicate `quick-xml`/`png`/`objc2` versions aligned in `[workspace.dependencies]` where a dependency allows, egui/eframe default features not used, `regex` Unicode tables only if a measurement asks. No `$SRC` feature is removed; a new crate or version change needs the one-line reason of README §19.
- **Accept:** [ ] each removal has bytes saved; [ ] the crate's own tests unedited and green; [ ] `cargo xtask layers` green.

#### RES-Z4 · Assets and fonts (F2)
- **Depends:** Z1 · **Spec:** measure the binary with egui's `default_fonts` off and `FontDefinitions::empty()` plus the three Inter faces, and decide with the glyph inventory of every string the UI draws (arrows, ⌘/⌥/⌃ come from icons, emoji in commit messages need a fallback): keep a fallback only for glyphs the UI or git data can need. Icons and images: lossless size only if a tool is present; otherwise skip.
- **Test first:** a unit test that every glyph used by a screen string, by the i18n catalog and by the demo repo's subjects is present in the chain (no tofu); visual rows unchanged.
- **Accept:** [ ] bytes saved per item; [ ] parity rows unchanged; [ ] a commit message with an emoji still draws a fallback glyph or is recorded as an approved limit.

#### RES-Z5 · `.app` and disk image (after P10-06)
- **Depends:** P10-06 · **NOT VERIFIED (owner) until packaging exists.** Command pack: `du -sk GitExt.app`, `ls -l GitExt.dmg`, `hdiutil create -format UDZO|ULFO|ULMO` size comparison. Gate T4c.

### 5.7 Track X · Guardrails

#### RES-X1 · Budgets file and CI job
- **Depends:** M1, Z1 · **Files:** `xtask/budgets/resource.toml`, `.github/workflows/rust.yml` (one new job), ARCHITECTURE §16.
- **Spec:** one row per §1.2 id: `{ id, metric, hard, goal, ratchet, scope = "ci" | "local" }`. CI enforces only what does not depend on the machine's speed (binary size, footprint relative to S0, thread count, frames, wake-ups); latency gates are `local` and warn in CI. A budget changes only in a commit that says why; a ratchet moves down, never up, without the owner.
- **Test first:** `a_ci_scope_row_fails_the_job_and_a_local_scope_row_only_warns`. **Accept:** [ ] a deliberate +3 MB binary (not committed) makes the check fail; [ ] the GitHub run itself is NOT VERIFIED (owner), §12.2.

#### RES-X2 · Guardrail checks
- **Depends:** C1 · **Files:** `xtask/src/resource_rules.rs` *(new)*, `xtask/resource-allow.toml`.
- **Checks:** (1) `idle-audit` (C1, I15); (2) `no-bare-repaint`: `request_repaint()` only in allow-listed places; (3) `no-egui-extras-io`: no `file`/`http`/`image` feature of `egui_extras` (L2); (4) `bounded-caches`: a `HashMap`/`Vec` field named `*cache*` in a feature crate has a `*_LIMIT`/`MAX_*` const in the same module (L1); (5) `no-unnamed-thread`: `thread::spawn` outside tests must be a named `Builder` or in the allow-list (C3).
- **Rollout:** a check that is red on today's repo is registered in **warn mode**; the card that removes the last offender flips it in the same commit. A check with no offender is enforcing from the start. **Test first:** per check a failing and a passing fixture, then the real repo (offender counts printed > 0 for 1, 2, 4, 5 today). **Accept:** [ ] `cargo xtask ci` runs them and stays green in every wave; [ ] every allow-list entry has a reason and the card that deletes it.

#### RES-X3 · Soak and idle-release suites
- **Depends:** L1, L4, C2, M3 · **Files:** `apps/gitext/tests/e2e_idle_release.rs` *(new)*, `xtask` (`soak`, shared with P10-02).
- **Spec:** the two `$SRC` `idle-release` cases ("not yet ported → P10") and the soak of P10-02 become Rust suites on the release-profile e2e build: `open_close_50_cycles_grow_at_most_2_mb`, `a_closed_session_returns_the_footprint`, `an_idle_app_returns_to_its_start_footprint_and_draws_no_frame` (90 s idle after the others), `a_100k_session_workload_drifts_at_most_10_percent` (S2); absolute numbers on this build are not gates, only deltas inside one run. Red check: break L1, L4 and C2 once each; the matching case fails.
- **Accept:** [ ] cases in `E2E-REPORT.md` with date and result; [ ] the P7-16 `idle_release` row points here; [ ] P10-02's 2 h soak reuses the same sampler.

#### RES-X4 · Docs upkeep
- **Depends:** each track · **Spec:** at the end of every track: ARCHITECTURE §15/§16/§18/§20 updated with the final numbers; RULES §2.3 gets four code rules (no sub-second polling at idle, repaint only for a reason, caches with a named limit, no unnamed thread); `PROGRESS-REPORT.md` and `../parity/README.md` link to this plan.

---

## 6. Verification matrix: which build proves what

| Claim | Build | Method | Command | Run by |
|---|---|---|---|---|
| Logic, state machines, parsers, pool rules | dev | unit / kernel harness with fakes and real git | `cargo test --workspace`, `cargo xtask ci` | the agent |
| Behaviour, counters (frames, git processes, sessions, watchers, textures), **relative** memory inside one run | **e2e, release profile** | real app with the control channel | `cargo xtask e2e --release --suite <name>` | the agent |
| Pixels unchanged | e2e | parity pictures and measure | `cargo xtask e2e --suite parity`, `cargo xtask parity` | the agent |
| **Absolute** footprint, CPU, wake-ups, start-up, size | **plain release** (`$TGT/release/gitext`) | OS tools, no control channel | `cargo xtask resource --scenario … --check` | the agent |
| Real open by CLI path, window close, hidden window | plain release | `$BIN <path>`, `axclose`, `osascript` raise of another app | RR-2 … RR-6 | the agent |
| Windows, Linux, Retina, `$SRC` baselines, `.app`, hosted CI | – | NOT VERIFIED here | §12.2 | owner |

Rules: (1) an absolute number is never taken from a dev or e2e build; (2) a state only the control channel can reach is measured there as a delta; (3) every card's STATUS entry repeats its `cargo xtask resource` line before and after.

---

## 7. Order, lanes, hot files

### 7.1 Waves

| Wave | Cards | Gate to leave the wave |
|---|---|---|
| **0** | M0, M1, M2, M3 | `resource` prints a table for the release build; marks and counters exist |
| **1** | C1 (audit only), Z1, M4, M5 (`$BASE` frozen), M6 | baseline accepted; **RD1 asked** |
| **2** | Z2, C2, C3, C4, S1, L1, L4, G1 | T2c = 0, T2d and T4a measured against the baseline |
| **3** | L3, L5, S2, G2, G3, Z3, Z4, C5, X1, X2, X3, L2 (when P7-14 exists) | every §1.2 hard gate has a number; FAILs recorded with their owning card (not a stop) |
| **4** | X4, M7 final, Z5 (NOT VERIFIED), final report | §13 |

This plan runs **alongside P5-P8** on `mac-primary`; it does not wait for them except RES-L2 (P7-14), RES-L4's env switch (P7-16), RES-Z5 (P10-06). It **gates** P10-01/P10-02 (they consume RES-M7). A resource row never starts while a parity card is mid-edit in the same hot file (`git status` first, RULES §3.10).

### 7.2 Hot files

| File | Cards | Order |
|---|---|---|
| `apps/gitext/src/compose.rs`, `main.rs` | M2, M3, C2, C3, S1, S2, G1 | M2 → M3 → C3 → S1 → S2 → C2 → G1 |
| `crates/shell/src/app.rs` | M2, C2 | M2 → C2 |
| `crates/kernel/src/{jobs,kernel}.rs` | C3 | – |
| `crates/ui-kit/src/{fonts,icons}.rs`, `widgets/sheet.rs` | L2, C2, Z4, G2 | C2 → G2 → L2 → Z4; each with the parity sweep |
| `Cargo.toml`, `apps/gitext/Cargo.toml` | Z2, Z3, Z4, M4 | Z2 → Z3 → Z4; M4 adds a feature only |
| `xtask/src/main.rs` | M1, C1, X1, X2 | M1 first, then one command each |

One build directory per task: measurement builds use `CARGO_TARGET_DIR=$TGT` on the system volume (never the repo's debug `target/`), and each variant's directory is deleted after its number is read.

---

## 8. Risks and rollback

| # | Risk | Detected by | Answer |
|---|---|---|---|
| R1 | The e2e numbers are mistaken for release numbers | §6 rule 1; the harness refuses a dev binary for `--check` | `resource` prints the profile of the binary it measured |
| R2 | A measurement is spoiled by another session or a locked screen | old and new build measured in turn, median and spread, load written down (owner, 2026-12-25); STOP-0 for a locked screen | a difference inside the spread is no result |
| R3 | A profile change (LTO, `opt-level = "s"`) slows git-heavy paths | T3b-T3d within 5 % in Z2 | drop the variant, numbers recorded |
| R4 | Lazy pools drop a task at the last worker's exit | the 1,000-round race test | keep the fixed pool and record |
| R5 | A repaint fix leaves a stale screen | per-site tests + parity sweep | restore the repaint with a deadline |
| R6 | A gain is smaller than estimated | before/after | the plan reports what was measured, not the goal |
| R7 | `reduce_texture_memory` or a cache budget changes how a screen looks | parity rows | revert that setting |
| R8 | OpenGL on macOS stops working in a future OS | G1 record | owner decision RD6 (wgpu spike) |
| R9 | Gates proposed here are wrong | RES-M5 baseline, RD1 before any card result | the owner changes them before results; a card never edits one (EC7) |
| R10 | Hot-file conflict with the parity work | §7.2, `git status` first | one card per file at a time |
| R11 | A fix removes something `$SRC` did | e2e + parity | the card's Accept names the behaviour that stays; the owner decides any exception (README §6) |

---

## 9. Owner decisions (not answered one by one; the owner said on 2026-12-22 "unblock all to fully implement", so the defaults below apply)

| ID | Question | Default if not answered | Blocks |
|---|---|---|---|
| RD1 | Confirm or change the **gates of §1.2** (proposals [E]). Asked again with the real baseline at RES-M5; fixed before any card reports a result | as proposed; changes allowed only before wave 2 results | final verdict of M7 |
| RD2 | The red list at the start (17 mac-primary baselines, 2 watcher tests, 2 `compose` tests, environment-slow tests): **freeze** it as the comparator, or fix it first (the ShareX owner chose "fix first") | freeze (EC3: no extra work); every sweep means "no new failures" | M0 |
| RD3 | Design B (resident core, UI on demand, menu-bar mode) | **not adopted** (§0.4) | nothing |
| RD4 | Perf marks (names + timings, no content) compiled into the release build | yes | M2 |
| RD5 | `panic = "abort"` in release | **no** (measured only) | Z2 (f) |
| RD6 | Renderer: record glow as an approved deviation from ARCHITECTURE SD1 (README §6), or require wgpu and measure a spike | record glow; no spike | G1 |
| RD7 | May the AI delete rebuildable artifacts in this repo's `target/` (debug incremental, `target/tmp`) when free space is below 15 GiB? | no; STOP-0 below 15 GiB | M0, Z2 |
| RD8 | Execution mode: direct (one agent implements, tests and verifies; the owner's standing instruction) or master + sub-agents (RULES §6) | direct (RULES §6.7) | – |

---

## 10. Execution script: every step, in order, with its real-run proof

The order of work. Symbols: `$TGT` a scratch target directory on the system volume outside the repo; `$BIN` = `$TGT/release/gitext`; `$BASE` the release
binary frozen at RES-M5; `$RR` a fresh run folder; TOOLS the five helpers of RES-M0; `RR-n` the recipes of §12.3.

### 10.1 Rules that apply to every row

1. **A row is `done` only when:** (a) its new tests were shown red for the right reason, green, then red-checked (EC5); (b) **every real-run proof line below is shown PASS** with pasted output (EC4); (c) each number has its before and after from the same command (EC6); (d) `cargo fmt --check`, clippy, `cargo xtask layers`, the card's own `cargo test` line with its `N passed`, and the suites it names pass; (e) the **EC11 sweep**: binary size, one `idle-dashboard` run and the suites of the previous `done` row, plus `cargo xtask e2e --suite parity` and `cargo xtask parity` equal to `../parity/STATUS.md` if the row touched `ui-kit`, `screens` or `shell`; a number worse than the ±10 % band of RES-M5 (T4a: +100 KB) is a FAIL of the row; (f) `E2E-REPORT.md` and the `STATUS.md` row change in the same commit as the code.
2. **The "before" of a row** is measured at its start on the binary built from the commit before it.
3. **Rows are not reordered, merged or split** except where this table lists a sub-step.
4. **A red the row cannot explain** (EC13) is run alone 10 times: 10 of 10 green is a flake, written to `STATUS.md` "Flakes" with the command and count, and the row goes on; any red among the 10 is a bug of the row. A flaky test is never wrapped in a retry or ignored.
5. **Two attempts**, then the row is `BLOCKED: <reason>` and the script moves on (STOP-3); a different approach or workaround needs the owner (STOP-4).
6. **Resume after a break** (EC15): the state is `STATUS.md`. A new session reads RULES §7, §10.1, §11, §12, then **only its row and its card**. Before the first command: `git status`, `git log -1`, PF-4, PF-5, PF-13.

### 10.2 The script

| Step | Card | Real-run proof: every line must be shown PASS | Stops |
|---|---|---|---|
| 1 | RES-M0 | PF-1…PF-12 pasted, none red; red list written twice, flakes named; TOOLS compiled and `preflight` output pasted; the first `cargo build --release -p gitext` log with time and the binary's size | any PF red → STOP-0 |
| 2 | RES-M1 | On the real release binary: `idle-dashboard --runs 1` footprint at +30 s within ±1 MB of a manual `footprint -p` of the same second (both pasted); each scenario runs once and leaves JSON; `--check` exits 1 with T1a below the value and 0 at the gate; fixtures print 10000 / 100000 commits; `xtask e2e --release --suite harness` passes | – |
| 3 | RES-M2 | RR-1 launch with `GITEXT_PERF_LOG`: marks in order (cat pasted); the same launch without the variable leaves no file; no mark holds `/` or `=` (grep pasted); a real open by path adds `launch_received`, `repo_opened`, `first_rows` | – |
| 4 | RES-M3 | `cargo xtask e2e --release --suite harness`: the registered names listed at 0; after opening the demo repo `sessions_open == 1` and `git_processes_started` equals the number of git calls counted independently in the command log; `strings $BIN \| grep -c app.metrics` → `0` | – |
| 5 | RES-C1 (audit, warn mode) | the check prints its offender list (> 0) and exits 0; a deliberate 20 ms sleep makes it name the file (red check); `cargo xtask ci` still green | – |
| 6 | RES-Z1 | `size` on the default-profile release binary prints bytes, sections, gzip, xz; the ratchet rejects +100 KB and accepts a shrink (red check) | – |
| 7 | RES-M4 | traced runs of S0, S1 `linear-100k` and the 5 MB diff; the report names the owner of each ≥ 1 MiB block; the feature is absent from `cargo tree -p gitext` without it | no owner found → recorded |
| 8 | RES-M5 | **8.0** copy the release binary of the commit before any product change to `$BASE`, record the hash. Every scenario on `$BASE`, 3 runs (10 latency), a second run within ±10 % (both shown); `vmmap` at +100 s for S0 and S1; the "today" column written; **RD1 asked** | – |
| 9 | RES-M6 | `xctrace` Time Profiler on a line-tables build; the first 300 ms explained within 20 ms; every child process of the start path listed with its time | xctrace fails → STOP-2 |
| 10 | RES-Z2 | each variant built in its own scratch target and sized (`ls -l`, `gzip -9`), T3b-T3d medians and `harness` + `walking_skeleton` run on that binary, then the target deleted; the table has every column; `panic = "abort"` shown failing the panic-boundary test; the kept set built and compared with `$BASE` | a variant failing the size rule → `awaiting-verdict` |
| 11 | RES-C2 | e2e-release: 0 frames in 5 s at S0, S1 and with each dialog open once; a running job draws ≤ 12 frames/s; **release RR-3**: `top -l 2 -s 60` CPU ≤ 0.05 % with the window open and idle; parity rows equal STATUS | – |
| 12 | RES-C3 | `idle-dashboard` thread count ≤ 8 (BASE: measured) and `ps -M` pasted; the four pool tests; T3b-T3d within 5 %; kernel invariant tests unedited | the first test is green on today's code → STOP-2 |
| 13 | RES-C4 | S1 `linear-10k` and `wide-10k-files`: wake-ups and CPU before/after; `watcher_fallbacks == 0`; T2e: ≤ 5 git children in 5 min with `kidwatch` (owner, 2026-12-25); "measured, no change" is a valid result | – |
| 14 | RES-S1 | **Step 0:** `kidwatch` on five launches of `$BASE`; after: 0 children before `first_frame` (or each named with its cost) and `start-window` p50 improved by the measured amount; no-git case still shows the error window | a child cannot be moved without a different approach → STOP-4 |
| 15 | RES-L1 | step 0 list written; T1c before/after on `linear-10k` and `linear-100k`; the new tests; T3b < 300 ms and the graph differential unedited | – |
| 16 | RES-L4 | premise check: the test on today's code first (green → STOP-2); real: **RR-4** open `linear-100k` by path, close with `axclose`, wait 60 s, `footprint` ≤ S0 + 10 MB; `watchers_running` 0 | – |
| 17 | RES-G1 | the options written down and the memory effect measured (3 runs each); the test; RD6 answered or listed | – |
| 18 | RES-L3 | 5 MB diff peak and settled footprint before/after; T3d ≤ 200 ms | – |
| 19 | RES-L5 | `heap -s`, `vmmap`, tracer at 64 KiB for S0 and S1; the owner list; each follow-up with a saving | – |
| 20 | RES-S2 | sub-steps **a** data files, **b** command catalog, **c** icons, **d** fonts, **e** unused features: after each, `start-window` p50 before/after and the mark-order test; first-use ≤ 20 ms; `cargo xtask e2e` full | a sub-step with no gain → `awaiting-verdict` |
| 21 | RES-G2 | each setting kept or reverted with its footprint number (3 runs); parity rows equal | – |
| 22 | RES-G3 | **RR-6** window behind another app and minimised: frames 0 in 5 s, wake-ups ≤ 1/s with and without `-NSAppSleepDisabled`; the e2e case | – |
| 23 | RES-Z3 | per change: bytes saved, the crate's tests unedited, layers green | an item with no saving → `awaiting-verdict` |
| 24 | RES-Z4 | per item: bytes saved; glyph inventory test; parity rows equal | an item with no saving → `awaiting-verdict` |
| 25 | RES-C5 | `git-burst` `top` power/CPU before/after; T3c-T3d not worse | no difference → `awaiting-verdict` |
| 26 | RES-X1 | `resource.toml` has a row per §1.2 id; `--check` passes at scope `ci` and fails with a deliberate +3 MB binary (not committed) | the GitHub run → NOT VERIFIED (owner) |
| 27 | RES-X2 | all five checks registered; offender counts printed; each fixture fails with `file:line`; checks without an offender are enforcing; allow-list count printed | – |
| 28 | RES-X3 | the four suites pass on the release-profile e2e; red checks: break L1, L4, C2 once each; the `$SRC` `idle-release` ids closed in `E2E-REPORT.md` | – |
| 29 | RES-L2 | when P7-14 exists: the cache tests; until then `blocked (P7-14)` | – |
| 30 | **Wave-3 gate** | `$BIN` of the final wave-3 commit: `idle-dashboard`, `idle-repo` ×3 fixtures, `start-window` ×10, `size`: the §1.2 table PASS/FAIL against the (signed) gates with the owning card of each FAIL; a FAIL is recorded and the script goes on | – |
| 31 | RES-X4 | docs updated; `cargo xtask ci` green | – |
| 32 | RES-M7 | final measurement as the card says; second run within ±10 % | a hard FAIL → STOP-5 |
| 33 | RES-Z5 | command pack written; state `NOT VERIFIED (owner)` | – |
| 34 | Final report | RULES §4 table per step, failures and re-runs, full-suite counts against the frozen red list, the §1.2 before → after table, the NOT VERIFIED list with commands, open decisions | – |

---

## 11. STOP table: the only places that may stop the script

| ID | Where | Trigger | Ready | Owner answers |
|---|---|---|---|---|
| STOP-0 | RES-M0 and before every real run | a pre-flight line is red: less than 15 GiB free, the Mac locked or asleep (load and other sessions' work no longer count: owner, 2026-12-25) | the failing command and output | fix the machine state, free space (RD7), or say how to go on |
| STOP-1 | RES-M5 | RD1 is wanted and still open when wave 2 would report a result | the table of proposals against the baseline | confirm or change the gates |
| STOP-2 | any row | a card's own premise check fails ("if already green, stop and report"), or a required tool fails | the output | how to proceed |
| STOP-3 | any row | two attempts failed on the same error | both attempts with evidence | how to proceed (row is `BLOCKED: <reason>`) |
| STOP-4 | any row | the only way to finish is a different approach or a workaround | why the written approach cannot work | explicit approval, or another instruction |
| STOP-5 | RES-M7 | a hard gate FAILs in the final run | the table, the owning card, what is left | accept, or approve more work |

**Verdict items** (`awaiting-verdict`: numbers written, the AI neither drops nor reverts them): Z2 variants rejected by the size rule, Z3/Z4 items with no saving, S2 sub-steps with no gain, C5, G2 settings below the threshold, the wave-3 gate FAILs. The owner answers them at the wave-3 gate at the latest.

---

## 12. Pre-flight, NOT VERIFIED list, real-run recipes

### 12.1 Pre-flight (read-only lines run on 2026-12-19 [M]; RES-M0 re-runs all of them on the day)

| # | Check | Command | Result on 2026-12-19 | If red |
|---|---|---|---|---|
| PF-1 | Tools exist | `command -v footprint vmmap heap top lsof xctrace swiftc clang atos` | all present | STOP-0 |
| PF-2 | Memory tools run | `footprint -p <pid>`, `vmmap -summary <pid>` on a running app | not run yet (needs the release binary) | STOP-0 |
| PF-3 | Permissions of the launching shell (Accessibility for `inject`, `axclose`) | `TOOLS/preflight` | not run yet (tools not built) | STOP-0 |
| PF-4 | Displays | `TOOLS/preflight` | not re-read today; the parity captures ran at scale 1 (1280×773) | STOP-0 |
| PF-5 | Disk | `df -h /Users/tam/tmp` | **`/dev/disk4s5` 367 GiB, 327 GiB used, 12 GiB free, 97 %**: below the 15 GiB rule | STOP-0 |
| PF-6 | Release build | `CARGO_TARGET_DIR=$TGT cargo build --release -p gitext` | not run (machine loaded, PF-5, PF-13) | – |
| PF-7 | Instruments | `xcrun xctrace record --template 'Time Profiler' --launch -- <binary>` | `xctrace` present; run at RES-M6 | STOP-2 |
| PF-8 | Real open by path | `$BIN <repo-path>` into a running instance (ARCHITECTURE §9.1 step 3) | not run | – |
| PF-9 | Real window close | `TOOLS/axclose <pid>` | not run | – |
| PF-10 | Child-process probe | `TOOLS/kidwatch 4 -- $BIN` | not run | – |
| PF-11 | Own app not already running | `pgrep -x gitext` | nothing named `gitext` running | STOP-0 |
| PF-12 | Load, written down only (owner, 2026-12-25: normal use is fine) | `uptime`, `pgrep -fl` for other timing runs | **load averages 2.94 3.27 6.33; another session's `sharex-desktop` e2e timing run is active** | – |
| PF-13 | Start line | `cargo test --workspace --no-fail-fast` on HEAD | 2147 passed, 30 failed at `05cbc1f` (17 mac baselines, 2 watcher, 2 `compose`, 9 environment-slow) per `../parity/STATUS.md` | RD2 |

### 12.2 `NOT VERIFIED (owner)`: the closed list

They never count as done and never hold up a later step; the final report lists each with its command.

| Item | Card | Owner command |
|---|---|---|
| Windows and Linux numbers | P9, RES-M7 | on that OS: `cargo build --release -p gitext`; `cargo xtask resource --scenario idle-dashboard,start-window --runs 3` with that OS's sampler (the sampler is behind a trait) |
| `$SRC` (Electron v1.2) baselines for "≤ `$SRC`" | P0-07, ARCH §16 | run `$SRC` on `mac-primary` as P0-07 says |
| Retina display numbers | T1a, T3a | on a Retina Mac: the same scenarios |
| `.app` and disk image size | Z5 | after P10-06: `du -sk`, `ls -l`, `hdiutil` comparison |
| CI proof on the hosted runner | X1 | push the branch; watch the new job |

### 12.3 Real-run recipes (argv only; touch only processes the step started, by pid; never `pkill` by name)

- **RR-1 Build and launch.** `CARGO_TARGET_DIR=$TGT cargo build --release -p gitext`; `RR=$(mktemp -d)`; `GITEXT_CONFIG_DIR=$RR GITEXT_PERF_LOG=$RR/perf.txt $BIN &` and `PID=$!`. Add `-NSAppSleepDisabled YES` for the worst-case scenarios.
- **RR-2 Sample.** At +5, +15, +30, +60, +90 s: `footprint -p $PID` (read `phys_footprint`), `ps -o rss=,time= -p $PID`, `ps -M -p $PID`, `lsof -p $PID | wc -l`; at +100 s `vmmap -summary $PID`. No sample inside a CPU window.
- **RR-3 CPU window.** `top -l 2 -s <seconds> -pid $PID -stats pid,cpu,idlew,power,threads,ports`; read the second sample.
- **RR-4 Open and close.** Open a fixture by path with a second launch `$BIN <path>` (it forwards to the running instance, exit code 0); `TOOLS/winlist $PID` shows the window; close with `TOOLS/axclose $PID`.
- **RR-5 Children.** `TOOLS/kidwatch <seconds> -- $BIN` with the RR-1 environment: prints each child process and when it started.
- **RR-6 Hidden.** Bring another app forward with `osascript -e 'tell application "Finder" to activate'`; `winlist` shows the window not on screen; samples as RR-2/RR-3.
- **RR-SOAK Session workload.** Through the release-profile e2e build: open and close 10 repositories, scroll the 100k grid end to end, select 200 commits, open 30 diffs (one 5 MB), stage and unstage, stash, fetch from a local remote; footprint 90 s after.
- **RR-7 Stop.** `kill $PID` (SIGTERM), wait 5 s, check with `ps -o pid= -p $PID`. Never touch a process the step did not start (the other session's app is not ours).
- **RR-8 Awake.** `caffeinate -d -i -t <seconds> &` for the length of the run; windows appear on the owner's displays; runs over 10 minutes are announced first.

---

## 13. Closing: final report

At the end of each card and of the plan, RULES §4 table: per task criterion · method · command · **verbatim output** · PASS / FAIL / NOT VERIFIED; failures found and fixes with re-run output; full-suite counts against the frozen red list; **the §1.2 before → after table of every gate** from `cargo xtask resource` (3-run medians) with the baseline; the NOT VERIFIED list with its exact commands (§12.2); the open owner decisions of §9.
