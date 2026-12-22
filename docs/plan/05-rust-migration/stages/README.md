# Rust migration · main plan

Rebuild the GitExt desktop app (Electron + React + TypeScript) as one native Rust app with an `egui` UI, using the
same method as the ShareX Rust rebuild. The new app must do everything v1.2 does: the same core behaviour, windows,
layout, dialogs, settings and data. Unit tests, integration tests (real git) and E2E tests (the running app) prove
each part.

| File | What it holds |
|---|---|
| [`../ARCHITECTURE.md`](../ARCHITECTURE.md) | the new system: layers, crates, kernel, features, platform, UI, data files, test system, `$SRC` → Rust map |
| [`../RULES.md`](../RULES.md) | every rule: master rules, project rules, VERIFY, TESTING RULES, master orchestrator + sub-agent roles |
| this file | phases, decisions, and the **only status board** (§5) |
| `P0-…md` … `P10-…md` | the work list of each phase: step, what to do, `$SRC` source, Rust target, tests, done when |
| [`../parity/PLAN.md`](../parity/PLAN.md) · [`STATUS.md`](../parity/STATUS.md) | the UI parity cards (`UI-*`) against the Electron pictures, and their own status board |
| [`../resource/PLAN.md`](../resource/PLAN.md) · [`STATUS.md`](../resource/STATUS.md) | the **resource track** (`RES-*`): memory, idle CPU, start-up latency and bundle size, with measured gates and its own status board |

- **`$SRC`**: `main` @ `89f2a32` (v1.2.0), read-only. It defines the behaviour, and its tests hold the expected
  values.
- **Target**: branch `migrate_rust`. It releases as v2.0.0 with the same app id.

## 1. How the work runs (RULES §6)

1. **Master** (the orchestrator session) reads `RULES.md`, `ARCHITECTURE.md` and this file, then runs
   `git status` and `cargo xtask ci`.
2. Master picks the first step in §5 that meets all three conditions:
   - its status is `TODO`;
   - all its "Depends on" steps are `DONE`;
   - its "Runs on" matches the machine. `any` needs no display. `mac`, `win` and `linux` need that OS with a display.
     `owner` is a person.
3. Master opens the step's phase file and writes the **brief** (RULES §6.2), using the step's row: Do, Port from,
   Rust target, Tests and Done when.
4. **IMPLEMENTER** and **TESTER** sub-agents work in parallel, in separate worktrees. TESTER ports the listed `$SRC`
   tests and shows them failing. IMPLEMENTER writes the code.
5. **VERIFIER** sub-agent runs everything, does the red checks and the edge cases, and reports a verdict per task.
6. Master re-runs the "Done when" commands itself and reviews against RULES §6.4. Then it either:
   - (PASS) writes the step's **Result** note under the step in its phase file, sets §5 to `DONE <commit>`, and
     commits; or
   - (FAIL) sends the failing output back to the sub-agent, at most 3 rounds, and then sets the step to `BLOCKED`.

## 2. Phases

```
 P0 Setup + spikes
   └─► P1 Core: git libraries ─► P2 Core: other libraries + platform ─► P3 Core: kernel + features (headless)
                                                                                     │
 P4 UI foundation + walking skeleton ◄───────────────────────────────────────────────┘ (P4-01..03 may start after P0)
   └─► P5 Browse window ─► P6 Daily-work dialogs ─► P7 All other screens ─► P8 Same look + macOS native skin
                                                                                     │
                                                    P9 Windows + Linux ◄─────────────┤ (P9-01/02 may start after P3)
                                                                                     ▼
                                                                     P10 Hardening + release v2.0.0
```

| Phase | File | What the user can do when it is done | Phase done when |
|---|---|---|---|
| P0 | [`P0-setup-and-spikes.md`](P0-setup-and-spikes.md) | nothing yet; the risky parts are proven | workspace + `cargo xtask ci` green on 3 OSes; 5 spikes pass their bars; `$SRC` baselines saved |
| P1 | [`P1-core-git-libraries.md`](P1-core-git-libraries.md) | nothing visible: every git command, parser and the engine exist in Rust | 293 ported cases + argv table + engine contract suite on real git, 3 OSes |
| P2 | [`P2-core-libraries-platform.md`](P2-core-libraries-platform.md) | nothing visible: all pure features and all OS adapters exist | 373 library cases + 102 platform cases (the other 18 node cases run in P3-05); reads real v1.2 data files |
| P3 | [`P3-kernel-and-features.md`](P3-kernel-and-features.md) | nothing visible: every `$SRC` service runs headless as commands | 198 service cases + 32 cache cases as feature integration tests on real git; 8 safety policies proven |
| P4 | [`P4-ui-foundation.md`](P4-ui-foundation.md) | open a repo, see its history, restart, see it in Recent | 83 ui-kit cases; control channel works; `walking_skeleton` E2E 20/20 |
| P5 | [`P5-browse-window.md`](P5-browse-window.md) | browse history + graph, branches tree, diffs and files; auto refresh; dashboard | 15 browse-area E2E suites green |
| P6 | [`P6-daily-dialogs.md`](P6-daily-dialogs.md) | commit (file/hunk/line), branches, tags, stash, fetch/pull/push/clone with credentials | daily-work suites + `user_flows` 3× green |
| P7 | [`P7-all-other-screens.md`](P7-all-other-screens.md) | everything else v1.2 does (classic skin, macOS) | every remaining classic E2E suite green; all 64 dialogs + 14 settings pages |
| P8 | [`P8-look-and-macos-native.md`](P8-look-and-macos-native.md) | looks like v1.2: classic + native skin, light + dark | 8 native suites green; visual bar met; owner sign-off |
| P9 | [`P9-windows-linux.md`](P9-windows-linux.md) | the same on Windows and Linux | every suite green on `win-ref` and `linux-ref` |
| P10 | [`P10-hardening-release.md`](P10-hardening-release.md) | install v2.0.0 over v1.2 and keep all data | perf ≥ v1.2; 2 h soak flat; data continuity on 3 OSes; signed installers; tag `v2.0.0` |
| RES | [`../resource/PLAN.md`](../resource/PLAN.md) | nothing new: the app uses less memory, no CPU when idle, starts faster, ships smaller | every hard gate of `resource/PLAN.md` §1.2 has a measured number from the real release app; feeds P10-01 and P10-02. Cross-cutting: runs alongside P5-P8 on `mac-primary` |

**Size of `$SRC`**: about 50k lines of TypeScript (core 15.7k, node 1.7k, ui-dom 3.8k, desktop 27.4k). It has
1,337 unit cases (core 864, node 120, ui-dom 86, desktop 219, react 32, tokens 14, i18n 7, protocol 5) and 680 E2E
entries in 56 suites. VS Code is not included.

## 3. Test counts per phase (what "all ported" means)

| `$SRC` tests | Cases | Phase |
|---|---|---|
| `packages/core/test/{domain,git,log,engines}` | 293 | P1 |
| `packages/core/test/features` | 373 | P2 |
| `packages/node/test` | 120 | P2 (102) + P3-05 (search and text-filter integration, 18) |
| `packages/core/test/services` | 198 | P3 |
| `packages/react/test/hooks.test.tsx` | 32 | P3 |
| `packages/{tokens,i18n,ui-dom}/test` | 21 + 83 (`native-menu-host` 3 → P8) | P4 |
| `apps/desktop/e2e/visual` + `perf` | 7 states + 12 scenarios + soak | P8-04, P10-01, P10-02 |
| `apps/desktop/test` | 219, split by screen | P3–P10 (each step lists its files) |
| `apps/desktop/e2e` | 680 entries / 56 suites | P4–P9 (each step lists its suites) |
| `packages/protocol/test` | 5 | not ported (no IPC); candidate in §6 |

## 4. Decisions (already taken; when the owner changes one, the master updates the affected phase files)

| Id | Decision | Why |
|---|---|---|
| D1 | Parallel rewrite on `migrate_rust`. `main` gets bug fixes only until v2.0.0, and each fix gets a row in §7 | one architecture at a time; v1.2 stays shippable |
| D2 | Same method as ShareX Rust: pure Rust core (contracts, libs, kernel, features), platform traits + fakes, `egui`/`eframe` UI, control-channel E2E | your requirement; proven on ShareX |
| D3 | Git: system `git` ≥ 2.43 through argv, same formats as `$SRC` | `$SRC` tests are argv + parsed output |
| D4 | Threads + channels, no async runtime in the core | git is a child process |
| D5 | v2 reads and writes v1's data folder and files (ARCHITECTURE §13). Remembered askpass answers are asked once more | no import step; downgrade possible |
| D6 | Same app id `dev.gitext.desktop`, version 2.0.0. Updates: check GitHub Releases and open the download page | OS integrations keep working |
| D7 | macOS first (arm64, x64), then Windows 10+ and Linux (X11; Wayland best-effort) | macOS is the dev machine |
| D8 | Visual bar: same window sizes; per screen state ≤ 3 % changed pixels vs `$SRC` at threshold 16; owner looks at a side-by-side sheet | text rendering differs from Chromium |
| D9 | `apps/vscode` stays TypeScript on `main` | out of scope |
| D10 | Machines: `mac-primary` = this Mac (arm64). The owner names `win-ref` and `linux-ref` before P9 | E2E needs real displays |
| D11 | Agents: one master orchestrator that plans, delegates, reviews, re-runs and commits, and never implements. Sub-agents IMPLEMENTER, TESTER and VERIFIER do the work (RULES §6) | independent checks |
| D12 | The resource track (`resource/PLAN.md`) is cross-cutting. Its gates are **proposals until the owner signs them after the first release baseline** (RD1); design B (resident core, UI on demand) is not adopted (RD3). The execution contract is RULES §7. Current execution mode is direct, no sub-agents (RULES §6.7), which supersedes D11 until the owner switches back | measure before promising; the owner's standing instruction |

## 5. Status (the only status board; only the master edits it)

States: `TODO` · `IN-PROGRESS <agent>` · `DONE <commit>` · `PARTIAL <missing>` · `BLOCKED <first error line>`.

The UI cards (`UI-*`) are on `../parity/STATUS.md` and the resource cards (`RES-*`) on `../resource/STATUS.md`; they are not repeated here. P10-01 and P10-02 depend on `RES-M7` (final measurement) and on `RES-X3` (soak suites).

| Step | Title | Runs on | Depends on | Status |
|---|---|---|---|---|
| P0-01 | Branch, workspace, crate skeletons, `xtask ci` + `layers`, CI on 3 OSes | any | — | PARTIAL CI on 3 OSes not run (local: ci exit 0, layers red/green, smoke exit 0 under Xvfb) |
| P0-02 | Spike A: viewports, modals, native macOS menu, idle 0 frames | mac | P0-01 | BLOCKED needs macOS display (this machine: Linux, headless) |
| P0-03 | Spike B: revision grid + graph on 100k commits | mac | P0-01 | BLOCKED needs macOS display (this machine: Linux, headless) |
| P0-04 | Spike C: diff viewer with line checkboxes | mac | P0-01 | BLOCKED needs macOS display (this machine: Linux, headless) |
| P0-05 | Spike D: control channel drives the app by `$SRC` test ids | mac | P0-01 | BLOCKED needs macOS display (this machine: Linux, headless) |
| P0-06 | Spike E: askpass with the `gitext` binary | mac, win | P0-01 | BLOCKED needs macOS and Windows |
| P0-07 | `$SRC` baselines: perf numbers, real v1.2 data files, fixture repo recipes | mac | — | BLOCKED needs $SRC running on macOS (perf, v1.2 data files) |
| P1-01 | Contracts (ids, Origin, CancelToken, AppCommand ids, `GitRunner`) + `git-model` | any | P0-01 | PARTIAL done on Linux; 3-OS CI run not done (nextest not used: cargo test) |
| P1-02 | `redact` + `test-support` (TempRepo, FakeGitRunner) | any | P1-01 | PARTIAL redact 10 + test-support 11 tests pass; red checks 6/7 (config isolation mutation not observable here: no global/system gitconfig); TempRepo recipes of fixtures/repos not built (P0-07 blocked) |
| P1-03 | `git-commands`: ArgBuilder + path utils | any | P1-01 | PARTIAL 27 tests pass (TS 24 cases ported); red checks 5/5; 3-OS CI not run |
| P1-04 | `git-commands`: 37 read builders + argv table from `$SRC` | any | P1-03 | PARTIAL: 37/37 read builders + formats + version (7 tests) ported; argv table 37 builders/70 rows byte-equal vs real $SRC output; 18 ported unit tests; break-it 5/5 red; CI (3 OS) not run |
| P1-05 | `git-commands`: 70 local-mutation builders | any | P1-04 | PARTIAL: 70/70 local-mutation builders ported (local.rs); argv table 70 builders byte-equal vs real $SRC output; 18 ported/edge unit tests; break-it 8/8 red. Deviation: plan says changes_repo_state==true for all 70, but $SRC itself classifies 6 as read (applyPatchCheck, formatPatch, archive, fsck plain, addFiles dry-run, fsck without lostFound) - ported faithfully, asserted in local_edge_read_classified_actions. CI on 3 OSes not run |
| P1-06 | `git-commands`: 13 remote builders | any | P1-04 | PARTIAL: 13/13 remote builders ported (remote.rs); argv table 13 builders byte-equal vs real $SRC output; 18 unit tests (15 ported + 3 edge); break-it 8/8 red. Deliberate deviation (plan requires it): leading-dash remote/URL/clone path returns ArgError::OptionLikeValue ($SRC passes it through); error omits the value. NOT covered (not in plan): option-looking BRANCH/refspec/tag names. CI on 3 OSes not run |
| P1-07 | `git-parsers` A: log, refs, status, branch-tracking, tree, config, worktree, submodule | any | P1-01 | PARTIAL: 8 parsers over bytes ported (log, stash, refs, status, branch-tracking, tree, config, worktree, submodule); 35 ported cases (7+2+10+2+2+2+2+8) + 11 edge + 3 proptest no-panic (2000 cases each, random + git-alphabet bytes); break-it 6/7 red + injected byte-slice panic caught by proptest; 1 equivalent mutant (hex length bound, try_parse_object_id re-checks). Deviations: lossy UTF-8 decode; invalid parent id skips that record only ($SRC throws and loses whole output); non-numeric stage reads 0. OPEN FINDING: real git emits 'origin NUL key NL value NUL' for config --show-origin -z, $SRC parser expects tab + key=value so origin is lost on real output (kept as $SRC; decide in P1-10 with real git). LOG_RECORD_HEADER_FIELD_COUNT duplicated (9) because git-parsers may not depend on git-commands; equality to be asserted in git-engine. CI on 3 OSes not run |
| P1-08 | `git-parsers` B: diff, blame, grep, reflog, fsck, progress, credential, ignored-dirs | any | P1-01 | PARTIAL: 8 parsers B ported (diff, blame, grep, reflog, fsck, progress, credential, ignored-directories) = 33 ported cases (7+3+2+2+1+8+4+4 unit, + listIgnoredDirectories argv test in git-commands, + 1 REAL-git integration test in libs/git-engine/tests run against git 2.43); 27 edge tests; proptest extended to all 20 parser entry points (2000 cases x random + git-alphabet bytes); break-it 11/11 red (one survivor found and fixed: reflog selector-prefix guard). Deviations: numstat non-numeric count -> None (JS NaN); counts saturate at i64::MAX; FilledCredential Debug redacts password. xtask layers: gx-git-engine may use gx-test-support (tests). CI on 3 OSes not run |
| P1-09 | `git-engine`: module, execution, log stream, read slots, version | any | P1-02, P1-04, P1-07 | PARTIAL 2026-12-17: 55 tests (exec 8+edge, slots 7+edge, log-stream 6+2 edge, module 25 of 26 ported +extras; the `interactive` hooks test has no Rust equivalent, askpass is P2); CI on 3 OSes not run. Deviations: blocking API + threads, bytes not TextCodec, reads also get LC_ALL=C/LANGUAGE= (plan) besides GIT_OPTIONAL_LOCKS=0, get_state probes sequential. Break-it 7/8 red (1 equivalent mutant). |
| P1-10 | `git-engine`: `CliGitRepository` + contract suite on real git | any | P1-05, P1-06, P1-08, P1-09 | PARTIAL 2026-12-17: GitRepository trait (all $SRC members) + CliGitRepository; cli.test 7 ported + 1 edge; contract suite 30 tests on REAL git (>=1 per member; merge/rebase/cherry-pick/bisect states, submodule, worktree, stash, notes, tracking, credential helper); break-it 7/7 red. FINDINGS fixed: (1) config --show-origin -z real shape (origin NUL key NL value) lost origins + added bogus entries: parser now reads both shapes; (2) getAheadBehind used rev-parse --count (garbage on real git): now rev-list --left-right --count. FINDINGS kept as $SRC (pinned in tests): config --global on missing file exits 128 (only 1 accepted); refs-containing unknown commit exits 129 (only 128 accepted). Deviations: blocking API, bytes for file content, no interactive hooks. Expected values come from real git, not a $SRC run. CI on 3 OSes not run |
| P2-01 | `graph` | any | P1-01 | PARTIAL 2026-12-17: gx-graph (layout, incremental layout, spans, relatives/highlight, decorations, branch family) = 59 unit tests (ports of the 53 $SRC tests + edges) + differential vs real $SRC output (70 seeded histories incl. incremental steps); break-it 6/6 red. Deviation: P0-03 (3 recorded histories) is BLOCKED, so the seeded fixture fixtures/graph/cases.json replaces it. |
| P2-02 | `revision-filter` + `diff-model` | any | P1-08 | PARTIAL 2026-12-17: gx-revision-filter (filter, grid default, text pattern: 20 unit tests = ports of filter 7 + text-pattern 9 + grid 2 + edges; the 3rd grid test drives RevisionService -> moves to P3-04; differential vs real $SRC: 300 filters incl. dates, 104 patterns) and gx-diff-model (diff line model 9 + patch builder 7 + edges = 19 unit tests; differential vs real $SRC: 400 seeded diffs, ~1800 selections; real-git test: patches pass git apply --check and stage exactly the selected lines for 10 scenarios incl. first/last line, no-newline-at-EOF, CRLF, new file). Break-it 8/8 red. Deviations: LogQuery is the crate's own copy of LogOptions (layer rule: revision-filter depends on git-model only); dates are epoch ms; 2 fixes vs $SRC found by tests: (1) a '--- '/'+++ ' line inside a hunk body is content, not a file header; (2) the no-newline marker of a dropped added line is dropped (git refused the patch). Layer table: diff-model may use gx-test-support (dev). |
| P2-03 | `settings-model` + `GitExtensions.settings` import | any | P1-01 | PARTIAL 2026-12-17: gx-settings-model: schema (zod rules re-implemented: ranges, enums, defaults), registry (14 pages, 43 settings), accessors, and a new GitExtensions.settings importer (quick-xml; size/depth limits, entities, BOM; 11 mapped booleans from $ORIG AppSettings.cs; the real $ORIG file imports). 21 unit tests (registry 5 + schema 4 ported + edges + import tests) + differential vs real $SRC (14 pages, 41 stored texts, reads/patches/accessors over 37 settings objects). Break-it 9/9 red. Deviations: unknown keys are kept at every object level (zod strips them; codec rule); a '__proto__' key is an ordinary key. NOT DONE: round trip of fixtures/data/v1.2/settings.json (P0-04 fixtures blocked; covered by an inline v1.2-shaped test); links in RevisionLinkDefs are left to P2-06. |
| P2-04 | `hotkeys-model`, `scripts-model`, `menu-model` | any | P1-01 | PARTIAL: hotkeys-model (24 unit + 6 differential: 480 bindings/960 events/7680 resolves/400 conflict cases), scripts-model (19 unit + 4 differential: 321 splits/600 substitutions/200 plans/77 script files), menu-model (30 unit + 5 differential: 120 menu trees over 2 specs x 4 keymaps, 98 labels, 120 contexts, 150 separator lists, hotkey bridge); break-it 20 mutants red (2 equivalent survivors noted: classic go-merge-base inside a menu hidden without repo). Deviations: stored hotkeys keep unknown entries; scripts keep rejected entries; one-pass token substitution; blocking prompt; menu predicates/labels are closed enums. Real v1.2 files (P0-04) not tested: blocked |
| P2-05 | `search` | any | P1-01 | PARTIAL: libs/search (128 ported + 12 differential vs $SRC, 7/7 break-it mutants red). Deviations: surrogate-pair cuts drop the half; astral letter before a whole-word needle counts as word char ($SRC misses it); local-time injected for since:/until:; embed is sync; relevance tested on pipeline composition, SearchService is P3-05 |
| P2-06 | `repo-model`, `links`, `desktop-model` | any | P1-01 | PARTIAL 2026-12-17: gx-repo-model (54 ported + 6 differential), gx-links (27 + 4), gx-desktop-model (53 + 7) vs real $SRC fixtures; break-it 17+15+23 mutants red (3 equivalent/dead guards removed or explained). Deviations: links run on the Rust regex engine (look-around/back-refs skipped like an invalid regex; \d \w \b Unicode-aware); string cuts that would split a surrogate pair drop the pair; repo history keeps unknown keys like $SRC; DockBadgeMode/InterfaceStyle come from settings-model (layer table updated). NOT DONE: argv half of external-tools test (lives in git-commands), RevisionLinkDefs XML import (not in the P2-06 plan row), updates version compare/feed (absent in $SRC). |
| P2-07 | Platform: traits + fakes; `StdGitRunner`, discovery, text codec | any | P1-10 | PARTIAL 2026-12-17 (Linux only): gx-platform StdGitRunner (process-group kill on cancel: a test proves git AND its grandchild die, checked with ps), git discovery (+ Node path.posix/win32 port, differential vs real Node on 1,427 win32 + posix cases), TextCodec over encoding_rs (differential vs iconv-lite on 3,090 decodes). 14 discovery + 13 runner + 10 codec + 4 differential tests; 23 mutants red. Deviations: encoding_rs follows WHATWG (iso-8859-1/latin1 = windows-1252; undefined windows-125x bytes are C1 controls not U+FFFD; no utf-32/cp437); a cancel on Windows kills only the child (Job Object is P9). NOT RUN: 3-OS CI, macOS shim case; the 2 askpass runner tests belong to P2-10. |
| P2-08 | Platform: file system, atomic KV store, data folder, v1.2 files | any | P2-07, P0-07 | PARTIAL: FileSystem (atomic write), JSON KeyValueStore (order-preserving, unknown keys kept), Paths, Clock, FileLogSink; 32 tests, 13/15 mutants red (2 equivalent: fsync, no-op). Linux only; fixtures/data/v1.2 absent (P0-04 BLOCKED) so v1.2 files are inline |
| P2-09 | Platform: repo watcher, ignored folders, repo scanner | any | P2-07 | PARTIAL: RepoScanner (33 tests), git-path rules, IgnoredFolders, polling + notify native watchers, GitDirWatcher with thread coordinator; watch 55 + thread-leak test; 27/32 mutants red (rest equivalent or cost-only). Linux only; 3-OS CI not run; apps/desktop repo-watcher feature tests belong to P3-03 |
| P2-10 | Platform: askpass server, keychain, launcher, dialogs, HTTP, single instance, paths | mac | P2-07, P0-06 | PARTIAL: askpass (token, loopback), launcher, HTTP (cap, timeout), single instance, secure store (memory + keyring), Unsupported traits for dialogs/os-integration/native menu/system colors; ~95 tests, mutants red. BLOCKED: macOS native impls (muda, rfd, objc2), real OS keychain run (no keyring in container: NOT VERIFIED), Windows/Linux native until P9, 3-OS CI |
| P3-01 | Kernel + test kernel harness | any | P1-01 | PARTIAL (Linux only: 35 invariant/pipeline tests I1,I2,I3,I6,I8,I9; 8/9 mutants red, 1 equivalent comment; discarded-completion branch is defensive: a replaced job is cancelled first) |
| P3-02 | Core features: settings, hotkeys, scripts, recent, command-log, appearance | any | P3-01, P2-03, P2-04, P2-08 | PARTIAL (Linux only; 6 core features done: 31 ported cases (command-log 20, settings 2, hotkeys 4, scripts 5) + written; 70+ mutants red; BLOCKED: fixtures/data/v1.2 (P0-04, inline v1.2 files used), 3-OS CI, before/after-hook running belongs to P3-06) |
| P3-03 | `workspace` + `status` (status monitor, repo watcher, session parking) | any | P3-02, P2-06, P2-09 | PARTIAL (Linux only): workspace (open/close/current, parking machine on kernel timers, init, scan, dashboard) 36 integration + 23 unit tests (9 ported workspace-service, 14 session-parking, 5 head-branch + written); status (refresh gating 30 s, 5 min periodic / 60 s WSL, branch + repo state, RepoChanged debounce/pause/resume) 37 tests (4 ported) + platform RepoWatch 14 real-FS tests (OS half of repo-watcher); kernel timers added (Ctx::timer_after/every/cancel); mutants red except equivalent ones. NOT DONE: clone (P3-09 remote), before/after script hooks (P3-06). BLOCKED: 3-OS CI, fixtures/data/v1.2 |
| P3-04 | `revisions` (revision service, commit graph, latest-wins caches) | any | P3-03, P2-01, P2-02 | PARTIAL (Linux only): revisions (load/invalidate/locate/resolve/merge-base, cached streaming git log, HEAD once per change, preview bodies, release when parked) + commit-graph scheduling (first page+2s / 5s fallback / 10s after history event; full/split/skip table, 200-state cap, core.commitgraph=false). Tests: 34 + 17 integration (real git, fake clock) + 22 unit; break-it all red. Not needed: incremental token pages + skip fallback (no IPC; engine streams). Deviations: graph state in a kernel slice; a write covers the generation it started with. getOverview -> P3-05. NOT DONE: 100k-commit timing test. BLOCKED: 3-OS CI |
| P3-05 | `refs`, `files`, `search` | any | P3-03, P2-05 | DONE (refs, files, search): search = engine port (59 tests) + kernel feature on real git (16) + revisions text-filter integration (8). Not ported (N/A or covered otherwise): injected-provider tests (built-in hashing provider only), event-loop-yield tests (synchronous), dispose (slice drop), shared-build (keyed job). quickLook* -> P4-04. |
| P3-06 | `operations` (queue, progress, scripts hooks, command log) | any | P3-03 | DONE: operations (queue, multi-step, state guards, when-dirty steps, before/after hooks, live progress, cancel kills tree, Finished + RepoChanged, AwaitingUser). Shared OperationSpec in libs/git-commands. 24 tests on real git (9 ported); mutants red except unreadable-status fallback. Deviations: hooks passed in as ready plans (I4); setBusy -> shell P4-04. |
| P3-07 | `commit` (+ line staging), `branches`, `stash` | any | P3-06, P2-02 | DONE: commit+staging (commit.create/fixup/stage/unstage/discard/flags/stopTracking/lines/readTemplate, 19 tests), branches (checkout with stash steps+undo, create/orphan/rename/delete, tags, 15 tests), stash (save/apply/pop/drop/list, 12 tests). Ported: commit-service 5, checkout-service 6, staging 5 mapped; rest written on real git. Mutants red except equivalents (stale-seq guards, blank-template guard, redundant apply --check). Deviations in crate docs (stdin instead of temp files, stash only for tracked changes, undo of stash on failed checkout). 3-OS run NOT DONE (Linux only). |
| P3-08 | `history-ops`, `reset-clean`, `repo-tools` | any | P3-06 | DONE: history-ops (merge/rebase/cherry-pick/revert/am/bisect/resolve/conflicts, 15 tests), reset-clean (reset/resetBranch/clean preview==clean, 10+1 tests), repo-tools (submodule/worktree/sparse/archive/patch/add/gc/fsck/prune/notes, repo+working files, index.lock, 15 tests); safety mutants red; mergetool -> P3-10; 3-OS run NOT DONE |
| P3-09 | `remote` + credential flow (askpass end to end, headless) | mac | P3-06, P2-10 | DONE: remote (fetch/pull merge|rebase|fetch-only/push plain|force-with-lease|force[confirm]/pushAll/pushTags/pushRefs/deleteBranches[confirm]/remotes add,remove,rename,setUrl,setColor,prune/clone[cancel kills tree, busy, open]) + credentials: CredentialBroker (platform) + askpass bridge in operations + remote.answerCredential; 20 feature tests incl. local smart-HTTP server (prompted password, wrong, cancel, remembered), 9 broker tests; mutants red except stale-prompt guard. NOT DONE: native askpass on mac-primary, 3-OS run, script-hook bridging |
| P3-10 | `external`, `updates`, `integration` + safety-policy suite | any | P3-07, P3-08, P3-09 | DONE: external (difftool/mergetool via git with -c overrides, launch editor/gitk/git gui, terminal, reveal, openExternal http/https/mailto only; 8 tests, real difftool run), updates (feed check latest.yml/rc.yml, weekly rule, sanitized errors, download page; 9 tests with local HTTP feed), integration (cli/secondInstance/openUrl/openFile -> workspace.open + Integration.Intent; 7 tests), safety suite features/tests/safety_policies.rs 8/8 on real git, each red-checked by removing its guard (remote force confirm, stash pop undo, branch --force, reset hard confirm, clean confirm, stash drop confirm, discard confirm, state gating, --no-verify, apply --check, branch name guard); survivors: redundant libs option-like check (feature guard in front), notify_on_failure on a non-changing tool. Not needed here: in-app download/install (page opened instead), openPath = reveal (platform trait has no open-with-default), dock-menu data -> shell P4-04, script-hook bridging + catalog install order deferred, 3-OS run NOT DONE |
| P4-01 | Tokens, i18n catalog, fonts, icons, light/dark | any | P0-01 | PARTIAL: tokens (59 colours, 3 palettes, graph lanes; differential vs $SRC fixture) + i18n catalog (en, lookup/placeholders) done; fonts, icons, spacing scale NOT DONE |
| P4-02 | ui-kit part 1: controls, modal, list box, popover, tooltip, segmented, tabs | mac | P4-01 | PARTIAL: widgets part 1 (controls, dialog+modal stack, list box, popover, tooltip model, segmented, tabs) with 58 kittest/behaviour tests (60 ported cases; DOM-only cases folded); mutants red; tooltip host not wired to egui hover (model + placement only); icons are placeholders |
| P4-03 | ui-kit part 2: menu + menu model, tool strip, tree view, split container, virtual grid | mac | P4-02 | PARTIAL: menu model + menu entries, tool strip (overflow), tree view, split container, virtual grid (100k rows draw <60) with 37 tests; mutants red; column resize UI and menu accelerators dispatch go to P4-04; no split ratio persistence yet |
| P4-04 | Shell + `apps/gitext` composition root: viewports, window state, menus, command + hotkey dispatch, modal stack | mac | P3-10, P4-03 | PARTIAL: features/catalog install_all (173 commands), gx-shell (viewport registry, hotkey scopes, menu strip model->widgets with disabled reason, modal stack per window, banners, idle repaint), apps/gitext composition root + askpass/single-instance modes; --smoke-exit exit 0 under Xvfb; NOT DONE: window-state save on close, native macOS menu, drawn menu bar in app, message sheets/pickers, context-menu host drawing |
| P4-05 | Control channel, `e2e-client`, fixture repos, git HTTP server, E2E-REPORT | mac | P4-04, P0-05 | PARTIAL: gx-control protocol (auth, framing, 8 tests, mutants red), gx-e2e-client (launch_app, inspect, wait_for, click/dbl/right, type_into, key, screenshot, fake picker, quit), e2e backend in apps/gitext (feature e2e), xtask e2e --suite/--repeat; suite harness 10 cases 20/20 on Linux Xvfb; E2E-REPORT lists 59 $SRC files not yet ported; NOT DONE: ui.drag/wheel, platform.fake clock/watcher/launcher calls, per-test fixture repos from fixtures/repos, mac-primary run |
| P4-06 | Walking skeleton: dashboard → open → history → restart → recent | mac | P4-05 | DONE (Linux/Xvfb only): walking skeleton through real kernel: dashboard -> picked folder -> grid with recipe subjects in order -> quit -> restart -> Recent -> open; suite walking_skeleton 20/20 on Linux Xvfb (mac-primary run BLOCKED); screens live in new L4 crate crates/screens (layers forbid egui in feature crates), real native folder picker NOT DONE (e2e fake only) |
| P5-01 | Browse frame: menu strip, toolbars, banners, layout | mac | P4-06 | PARTIAL: menu strip drawn from menu-model (Windows spec, state-derived context for has-repo + recents), toolbar (Dashboard/branch/refresh/pull/push/commit/search/settings) with command mapping; e2e menu_toolbar 3/3; layout persistence DONE (2026-12-22, P5-01c: the two splitters, the panel's visibility, the lower tab and the category toggles are remembered; e2e suite `browse_layout` 9 cases, 3 of 3 runs, 8 break-its red); NOT DONE: mac menu, enabled rules from repo state/selection, split buttons, popovers, banners, dialogs, the columns' widths |
| P5-02 | Revision grid, graph, columns, ref labels, context menu | mac | P5-01 | TODO |
| P5-03 | Left panel (repo objects tree) | mac | P5-01 | TODO |
| P5-04 | Lower pane: commit info, diff tab, file tree tab, file status list, file viewer | mac | P5-01 | TODO |
| P5-05 | Refresh: auto refresh, focus refresh, head jump | mac | P5-02 | **DONE for the ported cases** (2026-12-21): the OS watcher now sees repositories opened through a symlink, Refresh fetches every remote and returns to HEAD, the grid follows a changed HEAD, the window asks the watcher to look on focus; `cargo xtask e2e --suite refresh --repeat 3` 3 of 3. Case 1 of `head-jump-on-checkout` (Checkout revision dialog) is BLOCKED on P7-03; scroll to the jumped row, the page widening and the failure toast are not built; the grid's context-menu rows, banners and layout persistence listed with this card in the work list stay open |
| P5-06 | Dashboard, open/init, recent + favourites, pick repos, session restore | mac | P5-01 | **DONE for the native layout** (2026-12-22; only the classic-layout group menus are open): pick repositories DONE (P5-06a: the "Open repositories" dialog, 5 of 5 `open-parent-folder` cases + 1 added, 10 of 10 view-logic unit tests, `cargo xtask e2e --suite open_parent_folder --repeat 3` 3 of 3); the dashboard's row menu DONE (P5-06b: Open, Show in folder, Pin, Categories ▸ with the Prompt's validation, Remove; the pinned rail, categories first, the empty sentence; e2e suite `dashboard` 12 cases, 3 of 3 runs, 12 break-its red); the row's caption with the `~` path and the branch, the missing-folder row with "Locate…" DONE (P5-06c: e2e suite `dashboard` 16 cases, 3 of 3 runs, 8 break-its red); session restore DONE (P5-06d: the last repository on start with the setting on, quietly; the window's size and position; e2e suite `session_restore` 5 cases, 3 of 3 runs, 12 break-its red; the several-displays rule is P8-02, NOT STARTED); the group menus (Rename / Delete category, Clear all recent repositories; classic layout only, the original skips them in the native layout) NOT STARTED |
| P6-01 | Dialog base: alert, confirm, prompt, operation dialog, dialog rules | mac | P5-01 | PARTIAL: Alert (e2e `p6_01_01`), Confirm (`ui_s16`) and Prompt (`ui_s17`) built to the original's CSS; missing: "don't ask again" suppression, OperationDialog, the `app-dialogs` rules suite; pixels NOT VERIFIED (no pictures). Detail: `parity/STATUS.md` "P6-01 detail" |
| P6-02 | Process dialog + credential prompt | mac | P6-01 | PARTIAL: credential prompt built and proven on real git over HTTP (e2e `p6_02_01`, `p6_02_02`); process sheet built as UI-S9, not re-verified; the clone's question is built (P6-06d, e2e `p6_06_20`); missing: error line, busy indicator, command-log case (P7-11); pixels NOT VERIFIED. Detail: `parity/STATUS.md` "P6-02 detail" |
| P6-03 | Commit dialog, templates, staging by file/hunk/line | mac | P6-01, P5-04 | TODO |
| P6-04 | Branch and tag dialogs | mac | P6-01, P5-03 | PARTIAL: Create, Checkout, Rename, Delete branch, Delete remote branch, Create tag, Delete tag, the left panel's branch and tag menus and the revision grid's context menu (its branch and tag rows) built and proven on real git (e2e `p6_04_01`..`06`, `p5_05_01`, `operation_dialog` shared kit, core `refs.checkMerged`, core fix for `remote.pushRefs` deleting refs); missing: Checkout revision (P7-03, also the tag menu's first row), the "Choose…" button, the grid menu's merge/rebase/reset/cherry-pick/copy/compare rows (P7); pixels NOT VERIFIED (no pictures). Detail: `parity/STATUS.md` "P6-04a detail", "P6-04b detail", "P6-04c detail", "P6-04d detail", "P6-04e detail", "P6-04f detail" |
| P6-05 | Stash dialog | mac | P6-01, P5-04 | PARTIAL: the dialog (both tabs, list, files, patch, Apply, Pop, Drop asking, Stash all / selected, keep index, untracked, remembered split and boxes) and the left panel's stash menus built and proven on real git (e2e `p6_05_01`..`04`); missing: "create branch from stash" (not in the original's dialog, only in this card's text), the FileViewer's header and word diff, a resizable sheet; evidence in `parity/STATUS.md` "P6-05 detail" |
| P6-06 | Pull, push, clone, remotes | mac | P6-02 | PARTIAL: (a) the Fetch caret menu and the Pull dialog, (b) the Push dialog's tabs (tags, several branches) with the force and push questions and (c) the Remotes dialog behind "Manage remotes" (remotes list, add / rename / URL / push URL / colour / delete / prune, default pull behavior) and (d) Clone's sheet (Working… / Done / Failed / Stopped with git's log and Stop), its two Browse buttons and the clone's credential question built and proven on real git (e2e `p6_06_01`..`20`, break-its recorded); missing: the operating system's folder dialog behind Browse (BLOCKED: platform code that e2e cannot drive; a real build cancels the picker as "Open Repository…" does), git's live percentage in the running sheet; pixels NOT VERIFIED (no pictures). Detail: `parity/STATUS.md` "P6-06a detail", "P6-06b detail", "P6-06c detail", "P6-06d detail" |
| P6-07 | Daily user flows | mac | P6-03..06, P5-05, P5-06 | **DONE for the 7 cases whose features exist** (2026-12-21): P6-07a the Merge branches dialog (the board makes P7-01 depend on P6-07, so the dialog case 4 needs is built here), P6-07b the `user_flows` suite, cases 1-5, 8, 12 of the original, 3 of 3 runs, and the question before a tab closes. Cases 6, 7, 9, 11 wait for P7-01 and case 10 for P7-02 (their features are not built); the dependencies P5-05 (banners, layout persistence, refresh behaviour) and P5-06 (dashboard leftovers) keep their own open gaps |
| P7-01 | Merge, rebase, cherry-pick, revert, conflicts | mac | P6-07 | **PARTIAL** (2026-12-22): merge dialog DONE (P6-07a); **cherry pick and revert dialogs DONE (P7-01a**: the two sheets with the merge-parent list, the grid menu's two rows, the quiet process window; e2e suite `history_operations` 9 cases 3 of 3 runs, user-flow case 11, 10 break-its red); **in-progress banner and the merge hand-over DONE (P7-01c**: the strip with Resolve / Continue / Skip / Abort for merge, rebase, cherry-pick, revert and mailbox apply, the body under it, a conflicting merge from the Merge dialog closing the dialog for the banner; e2e suite `repo_banner` 12 cases, 20 break-its red); **conflicts resolver DONE (P7-01b**: the Resolve merge conflicts panel with the list, ours / theirs, edit by hand, mark resolved, delete, rescan and mergetool, opened from the Commit dialog's "Solve merge conflicts" button; e2e suite `conflicts` 8 cases 3 of 3 runs, 13 break-its red). **Rebase dialog and interactive todo editor DONE (P7-01d**: the 860 x 620 panel with the options, the commits as rows of action, id and subject with ↑/↓, reword boxes, the refused-list reasons, the left menu's "Rebase current branch on…"; core `history.rebase` takes the arranged todo and `revisions.range` lists the commits; e2e suite `rebase` 13 cases 3 of 3 runs, 21 break-its red). NOT BUILT: the grid menu's "Advanced" submenu row (needs submenu support); NOT VERIFIED: the Pull and Apply patch hand-overs to the banner |
| P7-02 | Reset, reset another branch, reset changes, cleanup | mac | P6-07 | **PARTIAL** (2026-12-22): Reset current branch and Reset another branch dialogs DONE (**P7-02a**: the two sheets, the grid menu's two rows, the left menu's row; e2e suite `reset_clean` 8 cases 3 of 3 runs, 9 break-its red); Reset changes DONE (**P7-02b**: the sheet, the uncommitted rows' menu, `reset_clean` 14 cases 3 of 3 runs, 6 break-its red; its Commands-menu and file-menu entries NOT BUILT); Cleanup (**P7-02c**) **BLOCKED: its only entry in the original is the Commands menu** (`more-menu.tsx`, the toolbar and the grid menus have no Cleanup row), the menu bar is planned in P8-04 and the owner decided on 2026-12-21 that the menu needs no host before that; a dialog nobody can open cannot be run in the real app, so it is not built. **To unblock (owner's choice):** host the Commands menu earlier (the classic strip with a dialog host, or an in-window menu on the native layout), or accept the dialog with unit tests only |
| P7-03 | Revision dialogs: go to commit, checkout revision, compare, quick selector, choose commit, filter | mac | P6-07 | **PARTIAL** (2026-12-22): Checkout revision DONE (**P7-03a**: the sheet, the grid menu's "Checkout this commit…" and the tag menu's "Checkout (detached HEAD)…"; e2e suite `revision_dialogs` 7 cases, 6 break-its red; head-jump case 1 now ported); Choose commit DONE (**P7-03b**: the 760 × 480 panel, core `revisions.recent`, the card's "Choose…" button on Create branch, Checkout revision, Create tag and Cherry pick; e2e `revision_dialogs` 11 cases then, 8 break-its for the chooser red; after an independent review 7 findings fixed — topological order, tinted selection on a white list, 30 px rows, arrow keys, kept selection, the card's height — and 3 more cases, 12 more break-its); Go to commit DONE (**P7-03c**: submenus in the kit's popover menu, the grid menu's Navigate ▸ rows, the 560 px sheet; core `revisions.resolve` answers are numbered; e2e `revision_dialogs` now 16 cases, 5 break-its red); Compare DONE (**P7-03d**: the grid menu's Compare ▸ rows, the 460 px Compare to branch sheet and the 1040 × 680 Compare dialog with the merge-base box, swap, chooser and splitter; core `revisions.resolve` has answer slots; e2e `revision_dialogs` now 23 cases, 10 break-its red; the dialog is modal and fixed in size where the original is neither); Advanced DONE (**P7-03e**: fixup, squash and amend commits and "Rebase current branch on this commit…"; e2e `revision_dialogs` now 25 cases, 4 break-its red); revision filter DONE (**P7-03f**: the funnel's menu and the Advanced filter dialog; e2e `revision_dialogs` now 29 cases, 12 break-its red; the four "what the field matches" rows wait for the field's own filtering); the quick selector BLOCKED-NO-ENTRY (the original never calls `quickSelect`); the grid menu's Copy to clipboard rows DONE (**P7-03g**, e2e `revision_dialogs` now 30 cases; the press NOT VERIFIED), "Select in left panel" and "View" NOT STARTED |
| P7-04 | File history, blame, grep, reflog | mac | P6-07 | TODO |
| P7-05 | Patches, archive, bisect, notes, verify / recover lost objects | mac | P6-07 | TODO |
| P7-06 | Submodules, worktrees, sparse checkout | mac | P6-07 | TODO |
| P7-07 | Repo tools: add files, gitignore, edit repo file, init, open directory, gc, index.lock | mac | P6-07 | TODO |
| P7-08 | Settings dialog (14 pages) + recent repos settings | mac | P6-07 | TODO |
| P7-09 | Hotkeys page + dispatch | mac | P7-08 | TODO |
| P7-10 | Scripts page + running scripts | mac | P7-08 | TODO |
| P7-11 | Command log (dialog + utility window) | mac | P6-02 | TODO |
| P7-12 | About, changelog, check for updates, small components | mac | P6-07 | TODO |
| P7-13 | Smart search | mac | P6-07 | TODO |
| P7-14 | Avatars, external links, external refs, external tools | mac | P6-07 | TODO |
| P7-15 | CLI verbs, single instance, open-file, drag and drop | mac | P6-07 | TODO |
| P7-16 | Interface style switch, idle release, frame and process counts | mac | P6-07 | TODO |
| P8-01 | Export `$SRC` screenshots of every screen state | mac | P7-16 | TODO |
| P8-02 | Window sizes, minimum sizes, remembered bounds | mac | P7-16 | TODO |
| P8-03 | Visual parity, classic skin (kit first, then screens) | mac | P8-01, P8-02 | TODO |
| P8-04 | macOS native skin: menu bar, toolbar, sheets, system colours, dock | mac | P8-03 | TODO |
| P8-05 | Accessibility and keyboard | mac | P8-03 | TODO |
| P8-06 | Owner visual sign-off | owner | P8-04, P8-05 | TODO |
| P9-01 | Windows platform backends | win | P3-10 | TODO |
| P9-02 | Linux platform backends | linux | P3-10 | TODO |
| P9-03 | Every E2E suite on Windows | win | P9-01, P7-16 | TODO |
| P9-04 | Every E2E suite on Linux | linux | P9-02, P7-16 | TODO |
| P9-05 | Classic-skin visual check on Windows and Linux | win, linux | P9-03, P9-04, P8-03 | TODO |
| P10-01 | Performance budgets vs `$SRC` | mac, win, linux | P9-04, P0-07, RES-M7 | TODO |
| P10-02 | Two-hour soak | mac | P8-06, RES-X3 | TODO |
| P10-03 | Parser robustness (proptest / fuzz) | any | P1-10 | TODO |
| P10-04 | Security and privacy review | any | P7-16 | TODO |
| P10-05 | Data continuity from real v1.2 files on 3 OSes | mac, win, linux | P9-04 | TODO |
| P10-06 | Installers, signing, notarization, OS integrations | mac, win, linux, owner | P9-04 | TODO |
| P10-07 | v1.2.x "GitExt 2 is available" notice | mac | P10-06 | TODO |
| P10-08 | Release candidate on 3 OSes, merge, tag v2.0.0 | owner | P10-01..07 | TODO |

## 6. Approved differences from `$SRC`

| Id | Difference | Approved by / date |
|---|---|---|
| — | — | — |

Candidates waiting for the owner:

- React render counts (`render-counts` E2E) become frame and repaint counts.
- `packages/protocol` tests are not ported (no IPC).
- Remembered askpass answers are asked once more after the upgrade (D5).
- `graph-cell-props-cache` (a React memo) is not ported.
- The renderer is eframe's **glow (OpenGL)** backend, not wgpu as ARCHITECTURE SD1 says (`apps/gitext/Cargo.toml:16`). Owner decision RD6 of `resource/PLAN.md`: record glow as approved, or require wgpu.

## 7. `$SRC` fixes on `main` after `89f2a32` that must be ported

| `main` commit | What changed | Port in step | Ported? |
|---|---|---|---|
| — | — | — | — |
