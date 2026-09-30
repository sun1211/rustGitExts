# Verification checklist for the automated tests

Use this to **check the test automation itself**: that every suite exists, runs and is green, for the
old tests and the new ones. Copy it into the release issue or a dated review and tick as you go. For the
manual (human) pass see [`release-verification.md`](release-verification.md); for what each suite covers
see [`suites.md`](suites.md) and [`coverage-matrix.md`](coverage-matrix.md).

Record: date ______  commit ______  OS ______  git ______  Node ______  Electron ______

## 0. Setup

- [ ] `pnpm install --frozen-lockfile`
- [ ] `pnpm build` (builds the packages) then `pnpm --filter @gitext/desktop build` (the e2e suites run `dist/`)
- [ ] Linux without a desktop: `xvfb` installed (the runner uses it automatically)
- [ ] No stray apps: `pkill -f "dist/main/index.mjs"`

## 1. Static and unit gates (no display)

| # | Command | Expect | Done |
|---|---|---|---|
| 1 | `pnpm check` | boundaries, typecheck (includes the e2e files), lint, all unit tests green | [ ] |
| 2 | `pnpm lint:render` | no output beyond the banner | [ ] |
| 3 | `pnpm boundaries` | no violations | [ ] |
| 4 | `pnpm check:e2e-coverage` | "399 static test ids… 0 problems": every UI test id is used by an e2e test or allow-listed | [ ] |
| 5 | `pnpm --filter @gitext/core test` | ~600 tests; includes the regression tests for the defects fixed in [`known-defects.md`](known-defects.md) (reflog order, URL redaction, remote tag deletion) | [ ] |

## 2. Every e2e suite, old and new

Run all: `pnpm test:e2e` (builds, then runs all files, 4 at a time, ~8 minutes on 4 cores). Expect
**0 failed**; on Linux the macOS suites report *skipped* (69 tests). Tick each file when it is green; to
re-run one: `cd apps/desktop && npx vitest run --config vitest.e2e.config.ts e2e/<file>`.

### New suites (component-by-component and flow-by-flow)

- [ ] `menu-strip.test.ts` (77): every menu entry
- [ ] `toolbars.test.ts` (39): main, filter and scripts toolbars
- [ ] `dashboard.test.ts` (21): Dashboard and Prompt dialog
- [ ] `app-dialogs.test.ts` (34): About, Changelog, Donate, Updates, Command log, Init, Open, dialog rules
- [ ] `left-panel.test.ts` (37): every node type and menu
- [ ] `revision-grid.test.ts` (50): grid and its context menu
- [ ] `lower-pane.test.ts` (31): commit info, Diff tab, File tree
- [ ] `remote-dialogs.test.ts` (29): Pull, Push, Clone options
- [ ] `revision-dialogs.test.ts` (29): Merge, Tags, Checkout, Stash, Cherry-pick/Revert, Rebase, Compare
- [ ] `tools-dialogs.test.ts` (28): Go to, Commit extras, Conflicts, Archive, Recover, Remotes, Patch, Worktree, Submodule, Sparse, Reflog
- [ ] `misc-components.test.ts` (9): small components and options
- [ ] `settings-pages.test.ts` (48): every settings page and control, persistence across restart
- [ ] `hotkeys-defaults.test.ts` (22, not macOS): every default shortcut
- [ ] `user-flows.test.ts` (12): end-to-end journeys
- [ ] macOS only: `mac-components.test.ts` (6): **first run on a Mac: fix selectors if needed**

### Existing suites

- [ ] `browse` (14) · [ ] `graph-highlight` (6) · [ ] `commit` (8) · [ ] `branches-tags` (10) · [ ] `remote` (8)
- [ ] `credentials` (3) · [ ] `history-operations` (8) · [ ] `file-history-blame` (5) · [ ] `patches` (5) · [ ] `grep` (4)
- [ ] `submodules` (4) · [ ] `repo-tools` (5) · [ ] `settings-dashboard` (14) · [ ] `hotkeys` (4) · [ ] `interface-style` (4)
- [ ] `session-restore` (3) · [ ] `ui-components` (4) · [ ] `auto-refresh` (1) · [ ] `branch-checkout-external` (1) · [ ] `head-jump-on-checkout` (2)
- [ ] macOS: `native-menu` (15) · [ ] `mac-design` (25) · [ ] `native-ui` (18) · [ ] `credential-helper` (4)
- [ ] macOS, run alone: `pnpm --filter @gitext/desktop test:visual` (4) · [ ] packaged: `dist:mac:dir` then `packaged-app` (4)

## 3. Stability (a flaky test is a bug)

- [ ] Run step 2 **twice**; the second run is also green. A test that passes once and fails once is fixed or has a documented `retry` ([`troubleshooting.md`](troubleshooting.md))
- [ ] Failures left pictures in `apps/desktop/test-results/*.png`: none remain from the final run

## 4. Expected failures are still expected

- [ ] `grep -rn 'it\.fails("' apps/desktop/e2e | wc -l` equals the number of open rows in [`known-defects.md`](known-defects.md) (10 open defects → 11 tests, defect 1 has two)
- [ ] If an `it.fails` test now reports *"Expect test to fail"*, the defect was fixed: change it to `it`, delete its row
- [ ] New defects found during this run are added to `known-defects.md` with a test

## 5. Coverage of new work

- [ ] Every new menu item, dialog, setting, shortcut or control has an e2e test (see [`writing-tests.md`](writing-tests.md))
- [ ] `pnpm check:e2e-coverage` is green (no new untested test id; no stale allow-list entry)
- [ ] The row for the change is in [`coverage-matrix.md`](coverage-matrix.md) and the feature checklist line carries its `E2E:<suite>` tag

## 6. CI

- [ ] `.github/workflows/ci.yml`: `check`, `e2e` (Linux, macOS) and `packaged-mac` green on the commit

Sign-off: ____________________   Date: ____________
