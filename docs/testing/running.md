# Running the tests

## One-time setup

```sh
pnpm install                                   # Node 22 recommended (.nvmrc); Node 24 also works with a warning
git --version                                  # git 2.43+ must be on PATH (the app and the tests use it)
git config --global user.name  "Your Name"     # only needed if git has no identity (the tests set their own in temp repos)
git config --global user.email you@example.com
```

Linux without a desktop needs `xvfb` (`sudo apt-get install xvfb`); the runner script uses it
automatically when `DISPLAY` is empty. macOS and Windows need nothing extra.

## Everything at once

```sh
pnpm check                          # boundaries + typecheck + lint + all unit tests (turbo)
pnpm lint:render                    # no inline conditions in JSX (convention §8)
pnpm boundaries                     # dependency rules (core ← protocol/react ← ui-dom ← apps)
pnpm check:e2e-coverage             # every UI test id is used by an e2e test (or allow-listed with a reason)
pnpm --filter @gitext/desktop build
pnpm --filter @gitext/desktop test:e2e
```

Or from the repo root, `pnpm test:e2e` (builds the desktop app, then runs the same suite) and
`pnpm test:e2e:visual` (builds, then runs the screenshot comparison) do the last two steps in one command.

> **The e2e tests run `dist/`, not the sources.** After changing any file under `apps/desktop/src` or
> `packages/*/src`, run `pnpm --filter @gitext/desktop build` (it also needs `pnpm build` in the changed
> package if you edited `@gitext/core`, `@gitext/ui-dom`, …; `pnpm check` builds them). Forgetting this
> is the most common cause of "my fix did nothing".

## Coverage audit and expected failures

- `pnpm check:e2e-coverage` needs no display. It scans the UI sources for static `data-testid` / `testId`
  values and fails when one is used by no file in `apps/desktop/e2e` and is not in
  `apps/desktop/e2e/coverage-allowlist.json` (each entry has a reason). It also fails on stale entries.
- Tests written with `it.fails` are open defects: they report as passed while the bug exists. If one reports
  *"Expect test to fail"*, the bug was fixed: turn it into `it`. See [`known-defects.md`](known-defects.md).
- Full Linux run: 582 tests run, 69 macOS-only are skipped (651 in 40 files), about 8 minutes with 4 apps at a time.
- Sign a run off with [`verification-checklist.md`](verification-checklist.md).

## Selecting tests

Run from `apps/desktop`:

```sh
cd apps/desktop
npx vitest run --config vitest.e2e.config.ts e2e/remote.test.ts                 # one file
npx vitest run --config vitest.e2e.config.ts e2e/remote.test.ts -t "pushes a tag"   # tests whose name contains this
npx vitest run --config vitest.e2e.config.ts e2e/browse.test.ts e2e/commit.test.ts  # several files
```

Tests inside a file share one app and run **in order** (later tests build on earlier ones), so
`-t` on a test that depends on earlier steps can fail on its own: run the whole file when in doubt.

## Packages

```sh
pnpm --filter @gitext/core test                 # core unit tests
pnpm --filter @gitext/core test -- app-menu     # only files matching "app-menu"
pnpm --filter @gitext/ui-dom test               # component tests
pnpm --filter @gitext/desktop test              # desktop unit tests
pnpm --filter @gitext/core test:browser         # core in Chromium
```

## macOS: the whole suite in the native layout

```sh
pnpm --filter @gitext/desktop test:e2e                          # classic layout
GITEXT_E2E_LAYOUT=native pnpm --filter @gitext/desktop test:e2e # the same suites in the native macOS layout
```

## macOS-only suites

| Command | What |
|---|---|
| `npx vitest run --config vitest.e2e.config.ts e2e/native-menu.test.ts` | The native menu bar: structure, accelerators, enabled/checked state |
| `npx vitest run --config vitest.e2e.config.ts e2e/native-ui.test.ts` | Native window/UI: toolbar, colors, context menus, sheets, popover, Quick Look, open-file, drag |
| `npx vitest run --config vitest.e2e.config.ts e2e/native-toolbar.test.ts e2e/native-dashboard.test.ts e2e/native-windows.test.ts e2e/native-diff.test.ts` | The native toolbar, Dashboard, utility windows and diff toolbar |
| `pnpm --filter @gitext/desktop test:visual` | Screenshot comparison (see below) |
| `pnpm --filter @gitext/desktop dist:mac:dir` then `npx vitest run --config vitest.e2e.config.ts e2e/packaged-app.test.ts` | The packaged app (needs the unpacked build first) |

On Windows/Linux these files report as *skipped*.

## Screenshot (visual) tests

```sh
pnpm --filter @gitext/desktop test:visual                       # compare with baselines
UPDATE_SNAPSHOTS=1 pnpm --filter @gitext/desktop test:visual    # re-record after an intended visual change
```

- Baselines live in `apps/desktop/e2e/visual/__screenshots__/mac-darwin<N>/` (`<N>` = the kernel major
  version, e.g. 24 = macOS 15). A machine with a different macOS version records its own set.
- A missing baseline is **recorded** on a developer machine and is a **failure** when `CI` is set.
- On failure, `apps/desktop/test-results/<name>-actual.png` and `-diff.png` are written. Open the diff:
  red pixels are the changes. If the change is intended, re-record and commit the new PNGs.
- These tests run alone (their own config) because window focus changes selection colors.

## Packaging checks

```sh
cd apps/desktop
pnpm dist:mac:dir                   # unsigned, unpacked GitExt.app in release/mac-arm64 (or mac/)
plutil -p release/mac-arm64/GitExt.app/Contents/Info.plist | grep -E "URL|Document|Minimum"
node scripts/gen-mac-icons.mjs      # regenerate the template icons after adding a new icon name
sh scripts/gen-app-icon.sh          # regenerate build/icon.icns from build/icon.svg
```

## Running the app by hand (for exploratory checking)

```sh
pnpm --filter @gitext/desktop build && pnpm --filter @gitext/desktop start          # the built app
GITEXT_INTERFACE_STYLE=classic pnpm --filter @gitext/desktop start                 # force the classic layout
pnpm dev                                                                            # dev server with hot reload
```

To reproduce what a test sees, create a repo with real history:

```sh
cd /tmp && git init -b main demo && cd demo
git commit --allow-empty -m "First" && echo hi > a.txt && git add . && git commit -m "Add a"
echo change >> a.txt          # an uncommitted change for the Commit/Diff tabs
```

then open it from the app (File ▸ Open Repository, ⌘O on macOS / Ctrl+O elsewhere).

## In CI

`.github/workflows/ci.yml`:

| Job | Runs |
|---|---|
| `check` (Linux) | `pnpm check`, `pnpm lint:render`, `pnpm boundaries`, `pnpm check:e2e-coverage` |
| `e2e` (Linux, macOS 13, macOS 14) | build, then `test:e2e`; screenshots of failures are uploaded as artifacts |
| `packaged-mac` (macOS 14) | unpacked build + the packaged-app suite |

Signing/notarization is a separate workflow (`release-mac.yml`, see `../release/mac-signing.md`).
As of this writing the workflows have not been run on GitHub yet.

## Speed and parallelism

The runner starts up to **3 Electron apps at once** (`maxForks: 3` in `vitest.e2e.config.ts`). More than
that makes timing-based waits flaky on a laptop. A full run takes about a minute on a recent Mac for the macOS suites alone; with all 40 files on Linux expect about 8 minutes.
