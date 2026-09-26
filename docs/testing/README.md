# Testing GitExt

Everything about the automated tests: what exists, how to run them by hand, how to write new ones, and
how to use them to verify a release.

| Read this | When |
|---|---|
| [`overview.md`](overview.md) | You want to understand how the automation works and which layer tests what |
| [`running.md`](running.md) | You want to run all or some tests, on a laptop or in CI |
| [`writing-tests.md`](writing-tests.md) | You added a feature and need to add tests (with templates) |
| [`suites.md`](suites.md) | You want to know which suite covers which feature, and what is not covered |
| [`release-verification.md`](release-verification.md) | You are about to release: step-by-step verification |
| [`troubleshooting.md`](troubleshooting.md) | A test hangs, flakes or fails in a strange way |

Related: the tick-box list of every feature is
[`../review/desktop-feature-checklist.md`](../review/desktop-feature-checklist.md); the macOS
VoiceOver script is [`../review/macos-accessibility-script.md`](../review/macos-accessibility-script.md).

## The short version

```sh
pnpm install
pnpm check                                    # types, lint, unit tests, architecture rules (no display needed)
pnpm lint:render && pnpm boundaries           # the two repository-specific rules

pnpm --filter @gitext/desktop build           # e2e tests run the BUILT app: rebuild after every code change
pnpm --filter @gitext/desktop test:e2e        # all end-to-end suites (opens real windows; ~1 minute)
pnpm --filter @gitext/desktop test:visual     # macOS screenshot comparison (run alone)

# Or, from the repo root (builds first, then runs):
pnpm test:e2e                                 # same as the two build+test:e2e lines above
pnpm test:e2e:visual                          # same, for the screenshot comparison
```

Then work through the manual parts of the checklist that no test can see (native macOS chrome,
real key presses, signing). [`release-verification.md`](release-verification.md) lists them in order.

## What "the script" is

There is no single script. The automation is:

1. **Unit tests** (Vitest) for pure logic in `packages/*/test` and `apps/desktop/test`.
2. **End-to-end tests** (Vitest + Playwright driving the real Electron app) in `apps/desktop/e2e`.
   They start the built app, open real temporary git repositories and local remotes, click through
   the UI, and check the result with real `git`.
3. **Visual tests**: screenshots of the macOS skin compared with recorded baselines.
4. **Static rules**: TypeScript, ESLint, the no-inline-conditions-in-JSX rule, and dependency-cruiser.
5. **CI workflows** in `.github/workflows` that run all of the above on GitHub.
