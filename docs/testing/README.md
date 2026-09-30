# Testing GitExt

Everything about the automated tests: what exists, how to run them by hand, how to write new ones, how to
check that every component and flow is covered, and how to use them to verify a release.

| Read this | When |
|---|---|
| [`overview.md`](overview.md) | You want to understand how the automation works and which layer tests what |
| [`running.md`](running.md) | You want to run all or some tests, on a laptop or in CI |
| [`writing-tests.md`](writing-tests.md) | You added a feature and need to add tests (with templates, helpers and the patterns that keep them stable) |
| [`suites.md`](suites.md) | You want to know which suite covers which feature (all 40 e2e files, with counts) and the test-id map |
| [`coverage-matrix.md`](coverage-matrix.md) | You ask "is this component / function / flow tested end to end, and where?" |
| [`verification-checklist.md`](verification-checklist.md) | You want to **check the tests themselves**: every suite (old and new) ticked green, audits run, expected failures still expected |
| [`known-defects.md`](known-defects.md) | You want the bugs the tests found (all fixed now) and how to record a new one |
| [`release-verification.md`](release-verification.md) | You are about to release: step-by-step verification, automated and manual |
| [`troubleshooting.md`](troubleshooting.md) | A test hangs, flakes or fails in a strange way |

Related: the tick-box list of every feature is
[`../review/desktop-feature-checklist.md`](../review/desktop-feature-checklist.md); the macOS
VoiceOver script is [`../review/macos-accessibility-script.md`](../review/macos-accessibility-script.md).

## What is covered

The end-to-end suites drive the **real built app** through its UI and check the result with **real git**:

- **Every component** of the classic layout: each menu entry, toolbar button and menu, the left panel and all of its context menus, the revision grid and its context menu, the lower pane (commit info, Diff, File tree), the Dashboard, every dialog and its options, every settings page and control, every default shortcut.
- **Every function** behind them: staging, committing, branching, merging, rebasing, cherry-picking, stashing, tagging, pushing, pulling, cloning, patches, submodules, worktrees, sparse checkout, archive, recovery, scripts, hotkeys, filters.
- **Whole flows**: clone → branch → commit → push → amend → force push → merge → tag → clean up; conflicts (merge, rebase) resolved, continued or aborted; history editing and recovery; open / close / reopen.
- The macOS layout has its own suites (native menu, native UI, design refresh, screenshots, packaged app); they only run on a Mac.

Numbers, per file, are in [`suites.md`](suites.md): **653 e2e tests in 40 files** (582 run on Linux, 69 are macOS-only) plus the unit tests.
[`coverage-matrix.md`](coverage-matrix.md) maps each element to its suite, and `pnpm check:e2e-coverage`
fails if a UI control is not touched by any e2e test.

## The short version

```sh
pnpm install
pnpm check                                    # types (incl. e2e files), lint, unit tests, architecture rules (no display needed)
pnpm lint:render && pnpm boundaries           # the two repository-specific rules
pnpm check:e2e-coverage                       # every UI test id is used by an e2e test (or allow-listed with a reason)

pnpm --filter @gitext/desktop build           # e2e tests run the BUILT app: rebuild after every code change
pnpm --filter @gitext/desktop test:e2e        # all end-to-end suites (opens real windows; ~8 minutes, 4 apps at a time)
pnpm --filter @gitext/desktop test:visual     # macOS screenshot comparison (run alone)

# Or, from the repo root (builds first, then runs):
pnpm test:e2e                                 # same as the two build+test:e2e lines above
pnpm test:e2e:visual                          # same, for the screenshot comparison

# One suite (from apps/desktop): npx vitest run --config vitest.e2e.config.ts e2e/menu-strip.test.ts
# Linux without a desktop: the runner uses xvfb automatically; by hand: xvfb-run -a npx vitest run --config vitest.e2e.config.ts
```

Then work through [`verification-checklist.md`](verification-checklist.md) to sign the run off, and the manual
parts of the feature checklist that no test can see (native macOS chrome, real key presses, signing).
[`release-verification.md`](release-verification.md) lists them in order.

## What "the script" is

There is no single script. The automation is:

1. **Unit tests** (Vitest) for pure logic in `packages/*/test` and `apps/desktop/test`.
2. **End-to-end tests** (Vitest + Playwright driving the real Electron app) in `apps/desktop/e2e`.
   They start the built app, open real temporary git repositories and local remotes, click through
   the UI, and check the result with real `git`.
3. **Visual tests**: screenshots of the macOS skin compared with recorded baselines.
4. **Static rules and audits**: TypeScript, ESLint, the no-inline-conditions-in-JSX rule, dependency-cruiser, and the test-id coverage audit.
5. **CI workflows** in `.github/workflows` that run all of the above on GitHub.

## Expected failures

None are open today. A test written with `it.fails(...)` asserts the **correct** behavior of something that is broken today: it
passes while the bug exists and turns red when somebody fixes it, which is the signal to turn it into a
plain `it`. All of them are listed, with the fixed defects, in [`known-defects.md`](known-defects.md).
