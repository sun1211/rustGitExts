# P10 · Hardening and release v2.0.0

**Goal:** the Rust app is at least as fast and stable as v1.2. It installs over v1.2 on 3 OSes and keeps every user
file. It is signed and released as v2.0.0, with the same app id.

**Read first:** `../ARCHITECTURE.md` §13 (data files), §15, §16 (budgets), §19; README D5, D6, §6, §7.
**Resource track:** `../resource/PLAN.md` owns the measurement harness (`cargo xtask resource`), the gates (§1.2) and the soak sampler. P10-01 and P10-02 **consume** its final report (`RES-M7`) and soak suites (`RES-X3`); they do not build a second harness.

## Steps

| Step | Do | Port from (`$SRC`) | Tests | Done when |
|---|---|---|---|---|
| P10-01 | Port the 12 perf scenarios to `xtask perf` (release build, control channel, same fixture repos and steps; **reuse the `RES-M1` sampler, fixtures and `RES-M7` gate table**); compare with the `$SRC` medians from P0-07 (`fixtures/perf/<machine>.json`); add the ARCHITECTURE §16 budgets as hard limits | `e2e/perf/scenarios.perf.ts` | `cargo xtask perf --repeat 3` | each scenario's median ≤ the `$SRC` median **and** within the §16 budget on `mac-primary`, `win-ref`, `linux-ref`; table with both numbers in the Result note |
| P10-02 | Port the soak test (idle / running / load / recover phases, 50k-commit repo, editor saves, build bursts in an ignored folder, terminal commits) to `xtask soak` (**the sampler and the S2 drift gate of `RES-X3`**); record RSS, threads, handles, git processes, frames per minute | `e2e/perf/{soak.perf.ts,soak-stats.ts}` (incl. the report rebuild case) | `cargo xtask soak --minutes 120` | after "recover", RSS within +10 % of the end of "idle"; threads and handles back to their idle count; 0 git processes left; idle phases draw 0 frames; report.md written |
| P10-03 | Parser robustness: `proptest` for every parser of P1-07/08 (arbitrary bytes, truncated records, huge fields) and `cargo fuzz` targets for log, status, diff, blame | `packages/core/src/git/parsers/*` | `cargo xtask fuzz --time 600` per target | no panic, no hang (> 1 s per input), no unbounded memory; found crashes become regression tests in P1 crates |
| P10-04 | Security and privacy review against RULES §2.1 and ARCHITECTURE §12: no `shell: true` equivalent (`Command::new("sh")` banned by a `xtask layers` rule), argv option injection (user values after `--` or rejected), redaction in logs and command log, askpass token checks, keychain service names, HTTP only to the update feed + avatar hosts, release build without `gx-control`, `cargo deny` (licences, advisories) | `docs/convention.md` §11, §13 | write tests for every gap found; `cargo deny check` | VERIFIER report lists each check with the command and output; 0 open high findings |
| P10-05 | Data continuity: on each OS, start v1.2 → create the P0-07 data set → quit → install v2 → start → every setting, recent/favourite repo + category, script, hotkey and window bound is there; change one of each in v2 → start v1.2 again → it still reads them (downgrade); remembered askpass answers are asked once (D5) | `fixtures/data/v1.2/<os>/` | E2E `data_continuity` per OS (uses the real v1.2 build from the `$SRC` release) | 3/3 OSes pass; result per OS in the Result note |
| P10-06 | Packaging with `cargo-packager`: macOS `.dmg` + `.zip` (arm64, x64; hardened runtime, `build/entitlements.mac.plist` port, sign + notarize), Windows NSIS `.exe` (signed), Linux AppImage + `.deb`; app id `dev.gitext.desktop`, icons from `apps/desktop/build`, file associations / `gitext` CLI on PATH as v1.2; port `packaged-app` E2E (packaged build named GitExt, no dev menu items, update feed configured, newer version found); release workflow from `release-mac.yml` | `apps/desktop/electron-builder.yml`, `apps/desktop/build/*`, `.github/workflows/release-mac.yml`, `e2e/packaged-app.test.ts` (**4**) | `cargo xtask dist`; `packaged_app` E2E on each installer | installers install, start and pass `packaged_app` 4/4 on 3 OSes; `spctl -a -vv` accepts the mac app; Windows signature valid; the owner holds the signing keys and runs the signed step |
| P10-07 | v1.2.x notice: on `main`, a small release v1.2.x whose update check shows "GitExt 2 is available" with the download page (no auto-install across the rewrite); added to README §7 | `apps/desktop/src/main/updater.ts` | `$SRC` E2E for the notice (in `$SRC`'s own suite, per its CLAUDE.md rule 7) | v1.2.x released by the owner; the notice shows on a test feed |
| P10-08 | Release candidate: full `cargo xtask ci`, full E2E on 3 OSes, perf, 2 h soak, data continuity, all on the same commit; README §5 all `DONE`; README §6 approved; §7 every `main` fix ported; then remove `spikes/`, `apps/desktop` and the Electron workflows from `migrate_rust` (`packages/` stays, because `apps/vscode` uses `@gitext/core`, `node`, `protocol` and `tokens`); merge to `main`; tag `v2.0.0` | — | everything above, on the tagged commit | owner approves the RC; tag `v2.0.0` exists; release assets published; `pnpm --filter ./apps/vscode build` and its tests still pass on the merged `main` (D9) |

## Phase done result

- [ ] Perf ≥ v1.2 in every scenario on 3 OSes. The 2 h soak is flat.
- [ ] No parser panics under fuzzing. Security review closed.
- [ ] v1.2 → v2.0.0 keeps all data on 3 OSes, and downgrade works.
- [ ] Signed installers. `packaged_app` 4/4. Tag `v2.0.0`.
