# Resource status (RAM, idle CPU, latency, bundle size of the Rust app)

One row per card of `PLAN.md`. States: `NOT STARTED` · `IN PROGRESS` · `DONE` · `PARTIAL <missing>` · `BLOCKED: <reason>` ·
`awaiting-verdict` (numbers written, the owner decides) · `NOT VERIFIED (owner)`. A card is `DONE` only with: tests written first
(red kept), implementation, its real-run proof of `PLAN.md` §10 shown with verbatim output, the EC11 sweep, a break-it run restored
with `diff -q`, and one commit with `Refs: RES-<id>`. Last update: 2026-12-19 (plan written; **no card started**; RES-M0 blocked by STOP-0, so every card that needs a real run waits behind it).

## Board

| Card | Status | Evidence |
|---|---|---|
| RES-M0 pre-flight, frozen red list, tools | **BLOCKED: STOP-0** (2026-12-19, first attempt) | all three triggers hold: `df -h /System/Volumes/Data` → `367Gi 325Gi 13Gi 97%` (rule: ≥ 15 GiB); `uptime` → `load averages: 2.40 2.07 1.93` (rule: ≤ 1.5 over 1 min); `pgrep -fl` shows another session's `xtask resource --scenario idle-first-run` run of a different project and the app it started (rule: none). Nothing of the plan is run on a loaded machine. Re-checked at each card boundary; the row restarts when the three lines are green, or when the owner answers RD7 (free space) and the other run ends |
| RES-M1 `cargo xtask resource` (+ fixtures, `e2e --release`) | NOT STARTED | – |
| RES-M2 perf marks `GITEXT_PERF_LOG` | NOT STARTED | – |
| RES-M3 app counters (`app.metrics`, e2e) | NOT STARTED | – |
| RES-M4 allocation tracer ≥ 1 MiB | NOT STARTED | – |
| RES-M5 baseline on frozen `$BASE` (RD1 asked here) | NOT STARTED | – |
| RES-M6 start-up profile (xctrace) | NOT STARTED | – |
| RES-M7 final measurement and report | NOT STARTED | – |
| RES-L1 memory per loaded commit, bounded caches | NOT STARTED | – |
| RES-L2 texture and avatar budget | NOT STARTED (needs P7-14 for the cache; the context setting can go earlier) | – |
| RES-L3 diff view memory | NOT STARTED | – |
| RES-L4 memory returns when a session closes or parks | NOT STARTED | – |
| RES-L5 small-allocation diet | NOT STARTED | – |
| RES-C1 idle audit + `xtask idle-audit` (warn mode) | NOT STARTED | – |
| RES-C2 repaint contract (incl. kit spinner) | NOT STARTED | – |
| RES-C3 lazy worker pools | NOT STARTED | – |
| RES-C4 watcher cost at idle | NOT STARTED | – |
| RES-C5 background QoS (verdict item) | NOT STARTED | – |
| RES-S1 start path: child processes and ordering | NOT STARTED | – |
| RES-S2 nothing optional before the first frame (a-e) | NOT STARTED | – |
| RES-G1 renderer options written down and measured | NOT STARTED | – |
| RES-G2 texture memory | NOT STARTED | – |
| RES-G3 hidden / occluded window, App Nap | NOT STARTED | – |
| RES-Z1 size measurement and ratchet | NOT STARTED | – |
| RES-Z2 release profile matrix | NOT STARTED | – |
| RES-Z3 dependency diet | NOT STARTED | – |
| RES-Z4 assets and fonts | NOT STARTED | – |
| RES-Z5 `.app` and disk image | NOT VERIFIED (owner): needs P10-06 | – |
| RES-X1 budgets file and CI job | NOT STARTED | – |
| RES-X2 guardrail checks | NOT STARTED | – |
| RES-X3 soak and idle-release suites | NOT STARTED | – |
| RES-X4 docs upkeep | NOT STARTED | – |

Closed by rule, not cards: **design B** (resident core, UI on demand) is not adopted (`PLAN.md` §0.4, RD3).

## Gates (`PLAN.md` §1.2): today

Every "today" value is **NOT VERIFIED** until RES-M5. The gate numbers are proposals (RD1), not results.

## Pre-flight facts found while writing the plan (2026-12-19, read-only)

| Fact | Evidence (verbatim) | Consequence |
|---|---|---|
| Data volume nearly full | `/dev/disk4s5   367Gi   327Gi    12Gi    97%    3.3M  130M    3%   /System/Volumes/Data` | below the 15 GiB rule: STOP-0 at RES-M0 unless space is freed (RD7); variants are built one at a time and deleted |
| `target/` of the repo is large | `18G	target` | debug build products; not touched by this plan without RD7 |
| Another session is timing its own app on this Mac | `uptime`: `load averages: 2.94 3.27 6.33`; `pgrep -fl` showed an e2e test run and a `sharex-desktop -multi -NSAppSleepDisabled YES` process of a different project | no release build and no measurement was started for this plan; every real run needs a quiet machine (STOP-0); that session's processes are never touched |
| Tools for the real-run proofs exist | `command -v` found `footprint vmmap heap top lsof xctrace swiftc clang atos` | PF-1 passes; PF-2/3/4/6-10 run at RES-M0 |
| The workspace test run at the plan's base commit | `cargo test --workspace --no-fail-fast` (UI-S15 run, `../parity/STATUS.md`): 2147 passed, 30 failed = 17 mac baselines + 2 watcher + 2 `compose` + 9 `gx-feature-status` that fail only from `target/debug/deps` | frozen as the comparator by RES-M0 (RD2); not fixed by this plan |

## Code facts the plan rests on (read from the tree at `05cbc1f`)

| Fact | Where |
|---|---|
| No `[profile.*]` section: cargo's default release | `Cargo.toml`, `.cargo/config.toml` |
| eframe features `glow x11 wayland default_fonts accesskit`; egui `default-features = true` | `apps/gitext/Cargo.toml:16`, `crates/ui-kit/Cargo.toml:13` |
| Fonts: 3 Inter faces `include_bytes!`, egui defaults kept behind them | `crates/ui-kit/src/fonts.rs:16-18`, `definitions()` |
| Pools: 4 io + 2 cpu threads started at boot | `apps/gitext/src/compose.rs:124-125`, `crates/kernel/src/jobs.rs` |
| Repaint: 16 ms while pending; sleeps to the next timer otherwise | `crates/shell/src/app.rs:92-98` |
| `egui::Spinner` repaints every frame | `egui-0.31.1/src/widgets/spinner.rs:40` |
| Bare repaints | `ui-kit/src/widgets/sheet.rs:202,231`, `screens/src/settings_dialog.rs:727`, `apps/gitext/src/main.rs:103` |
| Single-instance accept blocks; the 50 ms retry is the second launch's | `crates/platform/src/single_instance.rs:141-150,169` |
| Git-dir watcher polls every 2 s only after a fallback; polling watcher walks the root | `crates/platform/src/watch/git_dir.rs`, `watch/polling.rs` |
| Command log capped (1000 entries, 1,000,000 stored output chars) | `features/core/command-log/src/log.rs:12-14` |
| `app.metrics` = `{frames, pendingJobs}`; nothing reads `GITEXT_PERF_LOG` | `apps/gitext/src/e2e.rs:309-311` |
| One production `catch_unwind` (kernel job runner) | `crates/kernel/src/kernel.rs:474` |
| `xtask e2e` runs `cargo test -p gitext --features e2e` (debug profile) | `xtask/src/main.rs` |
| Lock file: `aws-lc-rs` + `ring`, 3 × `quick-xml`, 2 × `png`, 2 × `objc2` | `Cargo.lock` |
| `GITEXT_IDLE_RELEASE_MS` is not read by any Rust code | `grep -rn GITEXT_IDLE` → none |

## Flakes

None recorded yet. Format: test id · command · `N of 10 green` · date.

## Findings outside cards

None yet.
