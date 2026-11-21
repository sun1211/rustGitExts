# P0 · Setup and spikes

**Goal:** the workspace builds on 3 OSes with the layer check in CI. The five risky parts are proven before any
feature code. `$SRC` baselines exist, so later tests have real expected values.

**Read first:** `../ARCHITECTURE.md` §4, §5, Appendix A; `../RULES.md`.

Each step follows RULES §4: write the acceptance criteria, run the check, paste the real output into the step's Result
note, and give a verdict.

```
 P0-01 workspace + CI ──┬─► P0-02 spike A: windows / modals / native menu
                        ├─► P0-03 spike B: grid + graph, 100k commits
                        ├─► P0-04 spike C: diff viewer + line staging UI
                        ├─► P0-05 spike D: control channel E2E driver
                        └─► P0-06 spike E: askpass with the gitext binary
 P0-07 $SRC baselines (independent)
```

Spike code lives in `spikes/<name>/`, outside the workspace members, and is deleted in P10-08. A spike that misses its
bar is reported to the owner with the measured numbers and 2 options, and the dependent phases wait.

## Steps

| Step | Do | `$SRC` / reference | Rust target | Done when |
|---|---|---|---|---|
| P0-01 | 1. `git switch -c migrate_rust main`. 2. Root `Cargo.toml` workspace with every crate of ARCHITECTURE Appendix A as an empty crate (`gx-` names, `publish = false`, `[lints] workspace = true`), `rust-toolchain.toml` (stable, pinned), `clippy.toml` (deny `unwrap_used`, `expect_used`, `panic` outside tests), `rustfmt.toml`, `deny.toml`. 3. `xtask` with `ci` (fmt, clippy `-D warnings`, `layers`, `nextest`, release-build-has-no-`gx-control` check) and `layers` (reads `cargo metadata`, enforces ARCHITECTURE §5.1–§5.3). 4. `.github/workflows/rust.yml`: `cargo xtask ci` on macos-latest, windows-latest, ubuntu-latest. 5. `apps/gitext` opens an empty eframe window and exits on `--smoke-exit`. 6. On this branch `CLAUDE.md` gets one line pointing to `docs/plan/05-rust-migration/RULES.md` | ShareX `xtask/` (layers, ci) as the model | workspace root, `xtask/`, `.github/workflows/rust.yml` | `cargo xtask ci` → exit 0 locally; CI run on `migrate_rust` → 3 green jobs; `cargo xtask layers` goes red on a test edge `gx-git-model → egui` (red check), then green; `cargo run -p gitext -- --smoke-exit` → exit 0 |
| P0-02 | Spike A. In `eframe` multi-viewport: 2 browse windows + 1 utility window (command log size 640×420) open and close independently; a modal stack in one window (Escape closes only the top); a `muda` macOS menu bar whose items send command ids to the focused window; Cmd shortcuts; window bounds saved and restored. Count frames while idle | `apps/desktop/src/main/{index.ts,utility-windows.ts,native-menu.ts,menu-controller.ts,window-state.ts}`; `packages/core/src/features/window-chrome.ts` | `spikes/a-windows/` + `REPORT.md` | report shows: 3 windows independent; menu item reaches the focused window; **0 frames drawn in 10 s idle**; min size 900×560 enforced. Bar missed → owner decides before P4 |
| P0-03 | Spike B. Revision grid with graph lanes painted by `egui::Painter` from a graph layout (a quick port of `features/graph/layout.ts` is allowed), virtual rows (`show_rows`), 5 columns, on a 100k-commit repo (`git clone` of a large public repo, or `git fast-import` of a generated history). Log streamed in pages from real git | `packages/core/src/features/graph/*`, `apps/desktop/src/renderer/browse/revision-grid/{revision-grid,graph-cell}.tsx` | `spikes/b-grid/` + `REPORT.md` | **first rows < 300 ms** after open; scroll at 60 fps (frame time p95 < 16.7 ms) on `mac-primary`; memory grows with loaded pages only; lanes match `$SRC` for 3 small histories (merge, octopus, long branch) |
| P0-04 | Spike C. Diff/text viewer: 5 MB unified diff, unified + side-by-side, word highlight, a gutter checkbox per line, select + copy, CJK + emoji + RTL text in a commit message | `apps/desktop/src/renderer/browse/diff/{diff-tab,file-viewer,text-viewer}.tsx`, `features/diff/*` | `spikes/c-diff/` + `REPORT.md` | open a 5 MB diff **< 200 ms**; scroll 60 fps; line checkboxes give the right line ranges; text selection and copy work; CJK/emoji/RTL render |
| P0-05 | Spike D. Control channel (ARCHITECTURE §17.3) in a small egui app: AccessKit node `author_id` = test id; `ui.inspect`, `ui.clickId`, `ui.text`, `ui.key`, `engine.execute`, `ui.screenshot`, settled signal; client in Rust. Re-implement 3 `$SRC` cases: `browse` case 1, `menu-strip` case 1, `commit` case 1 against a fake UI with the same test ids | `apps/desktop/e2e/support/{harness,ui,layout}.ts`; ShareX `crates/control`, `crates/e2e-client` | `spikes/d-control/` + `REPORT.md` | the 3 cases pass **20/20** with no sleep; release build of the spike has no control symbols (`nm` or `cargo tree` check); a native menu item is driven by `engine.execute` |
| P0-06 | Spike E. `GIT_ASKPASS` and `SSH_ASKPASS` (+ `SSH_ASKPASS_REQUIRE=force`) set to the spike binary with argument `askpass <token>`; helper talks to the app over a local socket; one token per operation; cancel | `packages/node/src/askpass-bridge.ts`, `apps/desktop/src/main/credential-bridge.ts`, `e2e/credentials.test.ts`, `e2e/credential-helper.test.ts`, `e2e/support/git-http-server.ts` | `spikes/e-askpass/` + `REPORT.md` | on macOS **and** Windows: HTTPS push to a local git HTTP server with a prompted password succeeds; wrong password fails with git's auth error; cancel ends git within 2 s (never hangs); an SSH key with passphrase is prompted |
| P0-07 | `$SRC` baselines, all from running `$SRC` on `mac-primary`: 1. perf: run `apps/desktop/e2e/perf/scenarios.perf.ts` (12 scenarios) 3× and save the medians; 2. data: start v1.2 with a clean data dir, set non-default settings, 3 recent + 1 favourite repo with a category, 2 scripts, 2 custom hotkeys, move the window, then copy `settings.json`, `repositories.json`, `scripts.json`, `hotkeys.json`, `window-state.json`; 3. repo recipes: port the fixture repo builders of `e2e/support/harness.ts` and `packages/core/test` helpers into recipe files (commands only, no binaries) | `apps/desktop/e2e/perf/*`, `apps/desktop/e2e/support/harness.ts`, `apps/desktop/src/main/create-services.ts:54-57`, `index.ts:281,290` | `fixtures/perf/mac-primary.json`, `fixtures/data/v1.2/<os>/*.json` + `README.md` (how they were made), `fixtures/repos/*.recipe` | every file exists and its `README.md` lists the command that produced it; the v1.2 files contain the non-default values set in step 2 (checked by `jq`); no secrets or personal paths in the files |

## Phase done result

- [ ] `cargo xtask ci` green on 3 OSes in CI (link to the run in P0-01 Result).
- [ ] 5 spike reports with measured numbers, each PASS or decided by the owner.
- [ ] `fixtures/perf`, `fixtures/data/v1.2`, `fixtures/repos` committed.
